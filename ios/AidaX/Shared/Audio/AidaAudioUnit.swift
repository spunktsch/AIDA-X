import AudioToolbox
import AVFoundation
import Foundation

/// Canonical AUv3 Audio Unit wrapping `aidadx_ios` (`AidaIosGraph`) and pure-C `AidaCreateInternalRenderBlock`.
public final class AidaAudioUnit: AUAudioUnit {
    /// AUv3 component description (`aufx` / `aida` / `AIDA`, matching DPF unique ID `"aida"`).
    public static let componentDescription = AudioComponentDescription(
        componentType: kAudioUnitType_Effect,
        componentSubType: fourCharCode("aida"),
        componentManufacturer: fourCharCode("AIDA"),
        componentFlags: 0,
        componentFlagsMask: 0
    )

    public static let appGroupIdentifier = "group.cc.aidadsp.rt-neural-loader"

    /// Resolves the bundled `drums/` folder inside either the host app or AUv3 extension bundle.
    public static func bundledDrumsDirectoryURL() -> URL? {
        let bundles = [Bundle(for: AidaAudioUnit.self), Bundle.main]
        for bundle in bundles {
            if let res = bundle.resourceURL {
                let direct = res.appendingPathComponent("drums", isDirectory: true)
                if FileManager.default.fileExists(atPath: direct.path) {
                    return direct
                }
                let nested = res.appendingPathComponent("files/drums", isDirectory: true)
                if FileManager.default.fileExists(atPath: nested.path) {
                    return nested
                }
            }
        }
        return nil
    }

    private let graphPtr: OpaquePointer
    private let renderScratch: UnsafeMutablePointer<AidaRenderScratch>

    private var inputBus: AUAudioUnitBus
    private var outputBus: AUAudioUnitBus
    private var _inputBusses: AUAudioUnitBusArray!
    private var _outputBusses: AUAudioUnitBusArray!
    private var _parameterTree: AUParameterTree?
    private var lastReportedLatencySamples: UInt32 = 0
    public private(set) var parameterSpecs: [AidaBridgedParamSpec] = []
    public private(set) var cpuLoadNorm: Float = 0.0
    public private(set) var blockSize: UInt32 = 128
    /// Invoked asynchronously on the main queue after `fullState` is restored by an AUv3 host.
    public var onExternalStateRestored: (() -> Void)?

    public override init(
        componentDescription: AudioComponentDescription,
        options: AudioComponentInstantiationOptions = []
    ) throws {
        guard let defaultFormat = AVAudioFormat(standardFormatWithSampleRate: 48_000.0, channels: 2) else {
            throw NSError(
                domain: NSOSStatusErrorDomain,
                code: Int(kAudioUnitErr_FormatNotSupported)
            )
        }
        if let drumsDir = Self.bundledDrumsDirectoryURL() {
            drumsDir.path.withCString { cStr in
                aidadx_ios_set_bundled_drums_dir(cStr)
            }
        }
        guard let created = aidadx_ios_graph_create(48_000.0, 4096) else {
            throw NSError(
                domain: NSOSStatusErrorDomain,
                code: Int(kAudioUnitErr_FailedInitialization)
            )
        }

        self.graphPtr = created
        self.inputBus = try AUAudioUnitBus(format: defaultFormat)
        self.inputBus.supportedChannelCounts = [1, 2]
        self.outputBus = try AUAudioUnitBus(format: defaultFormat)
        self.outputBus.supportedChannelCounts = [1, 2]

        let scratchPtr = UnsafeMutablePointer<AidaRenderScratch>.allocate(capacity: 1)
        scratchPtr.initialize(to: AidaRenderScratch())
        self.renderScratch = scratchPtr

        try super.init(componentDescription: componentDescription, options: options)

        self.maximumFramesToRender = 4096
        self._inputBusses = AUAudioUnitBusArray(
            audioUnit: self,
            busType: .input,
            busses: [inputBus]
        )
        self._outputBusses = AUAudioUnitBusArray(
            audioUnit: self,
            busType: .output,
            busses: [outputBus]
        )

        let built = AidaParameterTreeBuilder.buildParameterTree(
            graph: created,
            onLatencyParamChanged: { [weak self] in
                self?.refreshLatencyIfNeeded()
            }
        )
        self._parameterTree = built.tree
        self.parameterSpecs = built.specs
    }

    deinit {
        AidaRenderScratchFree(renderScratch)
        renderScratch.deinitialize(count: 1)
        renderScratch.deallocate()
        aidadx_ios_graph_destroy(graphPtr)
    }

    public override var inputBusses: AUAudioUnitBusArray { _inputBusses }
    public override var outputBusses: AUAudioUnitBusArray { _outputBusses }

    public override var parameterTree: AUParameterTree? {
        get { _parameterTree }
        set { _parameterTree = newValue }
    }

    public override var canProcessInPlace: Bool { false }

    public override var latency: TimeInterval {
        let samples = aidadx_ios_graph_latency_samples(graphPtr)
        return Double(samples) / activeSampleRateHz()
    }

    public override func allocateRenderResources() throws {
        try super.allocateRenderResources()

        let outRate = outputBus.format.sampleRate > 0 ? outputBus.format.sampleRate : 48_000.0
        let maxFrames = UInt32(max(maximumFramesToRender, 64))
        let inputChannels = UInt32(inputBus.format.channelCount)

        guard AidaRenderScratchInit(renderScratch, maxFrames, inputChannels) else {
            throw NSError(
                domain: NSOSStatusErrorDomain,
                code: Int(kAudioUnitErr_FailedInitialization)
            )
        }
        self.blockSize = maxFrames
        aidadx_ios_graph_prepare(graphPtr, outRate, maxFrames)
        refreshLatencyIfNeeded()
    }

    public override func deallocateRenderResources() {
        aidadx_ios_graph_reset(graphPtr)
        AidaRenderScratchFree(renderScratch)
        refreshLatencyIfNeeded()
        super.deallocateRenderResources()
    }

    public override var internalRenderBlock: AUInternalRenderBlock {
        AidaCreateInternalRenderBlock(
            graphPtr,
            renderScratch,
            self.musicalContextBlock,
            self.transportStateBlock
        )
    }

    // MARK: - State Persistence (`fullState`, backward-compatible `json` & `cabinet` keys)

    public override var fullState: [String: Any]? {
        get {
            var dict = super.fullState ?? [:]
            if let jsonState = exportStateJsonString() {
                dict["aidadx_state_json"] = jsonState
            }
            dict["json"] = activeFilePath(slot: 0)
            dict["cabinet"] = activeFilePath(slot: 1)
            return dict
        }
        set {
            super.fullState = newValue
            guard let dict = newValue else { return }
            if let blob = dict["aidadx_state_json"] as? String {
                restoreStateJsonString(blob)
            } else {
                if let modelPath = dict["json"] as? String {
                    _ = loadModel(pathOrDefault: modelPath)
                }
                if let cabPath = dict["cabinet"] as? String {
                    _ = loadCabinet(pathOrDefault: cabPath)
                }
            }
            syncParameterTreeFromEngine()
            refreshLatencyIfNeeded()
            DispatchQueue.main.async { [weak self] in
                self?.onExternalStateRestored?()
            }
        }
    }

    public override var fullStateForDocument: [String: Any]? {
        get { fullState }
        set { fullState = newValue }
    }

    // MARK: - SwiftUI Bridge Helpers

    public func pollMeters() -> AidaIosMeterSnapshot {
        var snapshot = AidaIosMeterSnapshot()
        _ = aidadx_ios_graph_poll_meters(graphPtr, &snapshot)
        return snapshot
    }

    public func pollTelemetry() -> AidaIosTelemetrySnapshot {
        var snapshot = AidaIosTelemetrySnapshot()
        _ = aidadx_ios_graph_poll_telemetry(graphPtr, &snapshot)
        cpuLoadNorm = snapshot.cpu_load_norm
        if snapshot.block_size > 0 {
            blockSize = snapshot.block_size
        }
        if snapshot.latency_samples != lastReportedLatencySamples {
            notifyLatencyChanged(snapshot.latency_samples)
        }
        return snapshot
    }

    public func setManualBpm(_ bpm: Double) -> Bool {
        aidadx_ios_graph_set_manual_bpm(graphPtr, bpm)
    }

    public func latencySamples() -> UInt32 {
        aidadx_ios_graph_latency_samples(graphPtr)
    }

    public func loadModel(pathOrDefault: String) -> Bool {
        pathOrDefault.withCString { cStr in
            aidadx_ios_graph_load_model(graphPtr, cStr)
        }
    }

    public func loadCabinet(pathOrDefault: String) -> Bool {
        pathOrDefault.withCString { cStr in
            aidadx_ios_graph_load_cabinet(graphPtr, cStr)
        }
    }

    public func activeFilePath(slot: UInt8) -> String {
        let required = aidadx_ios_graph_active_file_path(graphPtr, slot, nil, 0)
        guard required > 0 else { return "default" }
        var buf = [CChar](repeating: 0, count: required)
        _ = aidadx_ios_graph_active_file_path(graphPtr, slot, &buf, buf.count)
        return String(cString: buf)
    }

    public func lastLoaderError() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_last_load_error(graphPtr, buf, cap)
        }
    }

    /// Returns the most recent neural model load error (cleared when a model load succeeds).
    public func lastModelError() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_last_model_error(graphPtr, buf, cap)
        }
    }

    /// Returns the most recent cabinet IR load error (cleared when a cabinet load succeeds).
    public func lastCabinetError() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_last_cabinet_error(graphPtr, buf, cap)
        }
    }

    // MARK: - Rock & Metal Drum Machine Bridge

    /// Triggers a wait-free one-shot pad audition hit (`pad: 0..<12`, `velocity: 1...127`).
    @discardableResult
    public func drumAuditionPad(_ pad: UInt8, velocity: UInt8 = 120) -> Bool {
        aidadx_ios_graph_drum_audition_pad(graphPtr, pad, velocity)
    }

    /// Selects a built-in Drum Sequencer preset (`0...9`, or `10` for Custom), optionally applying
    /// the preset's recommended BPM, and synchronizes `AUParameterTree`.
    @discardableResult
    public func drumSelectPreset(_ presetIndex: UInt8, applyPresetBpm: Bool = true) -> Bool {
        let ok = aidadx_ios_graph_drum_select_preset(graphPtr, presetIndex, applyPresetBpm)
        if ok {
            syncParameterTreeFromEngine()
        }
        return ok
    }

    /// Serializes the active Step Sequencer pattern as compact UTF-8 JSON.
    public func drumGetPatternJson() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_drum_get_pattern_json(graphPtr, buf, cap)
        }
    }

    /// Publishes an updated compact Step Sequencer pattern JSON string to the real-time drum engine.
    @discardableResult
    public func drumSetPatternJson(_ json: String) -> Bool {
        let ok = json.withCString { cStr in
            aidadx_ios_graph_drum_set_pattern_json(graphPtr, cStr)
        }
        if ok {
            syncParameterTreeFromEngine()
        }
        return ok
    }

    /// Serializes the active `DrumRuntimeConfig` (count-in, MIDI map, per-pad mixer) as UTF-8 JSON.
    public func drumGetConfigJson() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_drum_get_config_json(graphPtr, buf, cap)
        }
    }

    /// Publishes an updated `DrumRuntimeConfig` JSON string to the real-time drum engine.
    @discardableResult
    public func drumSetConfigJson(_ json: String) -> Bool {
        json.withCString { cStr in
            aidadx_ios_graph_drum_set_config_json(graphPtr, cStr)
        }
    }

    /// Loads an external Standard MIDI File (`.mid`) off-RT (pass `""` to clear the loaded groove).
    @discardableResult
    public func drumLoadMidi(path: String) -> Bool {
        path.withCString { cStr in
            aidadx_ios_graph_drum_load_midi(graphPtr, cStr)
        }
    }

    /// Quantizes the currently loaded `.mid` groove to the `Custom` (`10`) Step Sequencer grid.
    @discardableResult
    public func drumQuantizeMidiToGrid() -> Bool {
        let ok = aidadx_ios_graph_drum_quantize_midi_to_grid(graphPtr)
        if ok {
            syncParameterTreeFromEngine()
        }
        return ok
    }

    /// Exports the active compiled `.mid` groove metadata & note events as UTF-8 JSON.
    public func drumGetGrooveJson() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_drum_get_groove_json(graphPtr, buf, cap)
        }
    }

    /// Loads a custom `.wav`/`.flac` sample off-RT into `pad` (`0..<12`), or reverts to Starter on `""`/`"default"`.
    @discardableResult
    public func drumLoadSample(pad: UInt8, pathOrDefault: String) -> Bool {
        pathOrDefault.withCString { cStr in
            aidadx_ios_graph_drum_load_sample(graphPtr, pad, cStr)
        }
    }

    /// Loads a `.aidax-kit.json` manifest off-RT (or `"default"` / `""` for the bundled Starter kit).
    @discardableResult
    public func drumLoadKit(pathOrDefault: String) -> Bool {
        pathOrDefault.withCString { cStr in
            aidadx_ios_graph_drum_load_kit(graphPtr, cStr)
        }
    }

    /// Exports `{ kit_name, kit_ram_bytes, ram_warning, midi_filename, last_error }` as UTF-8 JSON.
    public func drumGetStatusJson() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_drum_get_status_json(graphPtr, buf, cap)
        }
    }

    // MARK: - Full State JSON Import / Export

    /// Exports the complete v3 state JSON (`0..=86` params, model/cab paths, and drum state).
    public func exportStateJsonString() -> String? {
        readOptionalCString { buf, cap in
            aidadx_ios_graph_save_state_json(graphPtr, buf, cap)
        }
    }

    /// Imports a v1/v2/v3 state JSON string and synchronizes `AUParameterTree` + PDC latency.
    @discardableResult
    public func importStateJsonString(_ json: String) -> Bool {
        let ok = json.withCString { cStr in
            aidadx_ios_graph_load_state_json(graphPtr, cStr)
        }
        syncParameterTreeFromEngine()
        refreshLatencyIfNeeded()
        return ok
    }

    public func restoreStateJsonString(_ json: String) {
        _ = importStateJsonString(json)
    }

    private func readOptionalCString(
        _ fetch: (UnsafeMutablePointer<CChar>?, Int) -> Int
    ) -> String? {
        let required = fetch(nil, 0)
        guard required > 0 else { return nil }
        var buf = [CChar](repeating: 0, count: required)
        let written = buf.withUnsafeMutableBufferPointer { ptr in
            fetch(ptr.baseAddress, ptr.count)
        }
        guard written > 0 else { return nil }
        let msg = String(cString: buf)
        return msg.isEmpty ? nil : msg
    }

    /// Configures supported multi-channel input counts (up to `kAidaMaxInputChannels = 16`)
    /// for Standalone hardware routing while keeping AUv3 defaults at `[1, 2]`.
    public func configureStandaloneInputChannels(_ channelCount: Int, sampleRate: Double? = nil, exactFormat: AVAudioFormat? = nil) {
        let clamped = max(1, min(Int(kAidaMaxInputChannels), channelCount))
        if clamped > 2 {
            inputBus.supportedChannelCounts = [1, 2, NSNumber(value: clamped)]
        } else {
            inputBus.supportedChannelCounts = [1, 2]
        }
        if let exactFormat, exactFormat.channelCount == clamped {
            if (try? inputBus.setFormat(exactFormat)) != nil {
                return
            }
        }
        let rate = (sampleRate ?? activeSampleRateHz())
        let safeRate = rate > 0 ? rate : 48_000.0
        let targetChannels = max(clamped, 2)
        let format: AVAudioFormat?
        if targetChannels <= 2 {
            format = AVAudioFormat(
                standardFormatWithSampleRate: safeRate,
                channels: AVAudioChannelCount(targetChannels)
            )
        } else if let layout = AVAudioChannelLayout(
            layoutTag: kAudioChannelLayoutTag_DiscreteInOrder | AudioChannelLayoutTag(targetChannels)
        ) {
            format = AVAudioFormat(
                commonFormat: .pcmFormatFloat32,
                sampleRate: safeRate,
                interleaved: false,
                channelLayout: layout
            )
        } else {
            format = nil
        }
        if let format {
            try? inputBus.setFormat(format)
        }
    }

    public func setInputChannelMode(_ mode: UInt32) {
        renderScratch.pointee.input_channel_mode = mode
    }

    public func setTestToneEnabled(_ enabled: Bool) {
        renderScratch.pointee.test_tone_enabled = enabled ? 1 : 0
    }

    public func setInputMuted(_ muted: Bool) {
        renderScratch.pointee.input_muted = muted ? 1 : 0
    }

    public func renderDiagnostics() -> (calls: UInt32, pullStatus: Int32, inputChannels: UInt32, peakIn: Float, peakOut: Float) {
        (
            renderScratch.pointee.render_calls,
            renderScratch.pointee.last_pull_status,
            renderScratch.pointee.input_channels,
            renderScratch.pointee.last_peak_in,
            renderScratch.pointee.last_peak_out
        )
    }

    public func activeSampleRateHz() -> Double {
        outputBus.format.sampleRate > 0 ? outputBus.format.sampleRate : 48_000.0
    }

    private func refreshLatencyIfNeeded() {
        let current = aidadx_ios_graph_latency_samples(graphPtr)
        if current != lastReportedLatencySamples {
            notifyLatencyChanged(current)
        }
    }

    private func notifyLatencyChanged(_ nextSamples: UInt32) {
        DispatchQueue.main.async { [weak self] in
            guard let self = self else { return }
            self.willChangeValue(forKey: "latency")
            self.lastReportedLatencySamples = nextSamples
            self.didChangeValue(forKey: "latency")
        }
    }

    private func syncParameterTreeFromEngine() {
        guard let tree = _parameterTree else { return }
        for spec in parameterSpecs where !spec.isOutput {
            if let param = tree.parameter(withAddress: spec.address) {
                param.value = aidadx_ios_graph_get_param(graphPtr, UInt32(spec.address))
            }
        }
    }

    private static func fourCharCode(_ text: String) -> FourCharCode {
        var result: FourCharCode = 0
        for byte in text.utf8.prefix(4) {
            result = (result << 8) | FourCharCode(byte)
        }
        return result
    }
}
