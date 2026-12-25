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

    private let graphPtr: OpaquePointer
    private let renderScratch: UnsafeMutablePointer<AidaRenderScratch>

    private var inputBus: AUAudioUnitBus
    private var outputBus: AUAudioUnitBus
    private var _inputBusses: AUAudioUnitBusArray!
    private var _outputBusses: AUAudioUnitBusArray!
    private var _parameterTree: AUParameterTree?
    private var lastReportedLatencySamples: UInt32 = 0
    public private(set) var parameterSpecs: [AidaBridgedParamSpec] = []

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
        scratchPtr.initialize(to: AidaRenderScratch(
            input_left: nil,
            input_right: nil,
            fallback_out_left: nil,
            fallback_out_right: nil,
            max_frames: 0,
            input_channels: 0,
            input_channel_mode: 0,
            render_calls: 0,
            last_pull_status: 0,
            last_peak_in: 0.0,
            last_peak_out: 0.0,
            test_tone_enabled: 0,
            test_tone_phase: 0.0
        ))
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
        let required = aidadx_ios_graph_last_load_error(graphPtr, nil, 0)
        guard required > 0 else { return nil }
        var buf = [CChar](repeating: 0, count: required)
        _ = aidadx_ios_graph_last_load_error(graphPtr, &buf, buf.count)
        let msg = String(cString: buf)
        return msg.isEmpty ? nil : msg
    }

    public func exportStateJsonString() -> String? {
        let required = aidadx_ios_graph_save_state_json(graphPtr, nil, 0)
        guard required > 0 else { return nil }
        var buf = [CChar](repeating: 0, count: required)
        _ = aidadx_ios_graph_save_state_json(graphPtr, &buf, buf.count)
        return String(cString: buf)
    }

    public func restoreStateJsonString(_ json: String) {
        _ = json.withCString { cStr in
            aidadx_ios_graph_load_state_json(graphPtr, cStr)
        }
        syncParameterTreeFromEngine()
        refreshLatencyIfNeeded()
    }

    public func setInputChannelMode(_ mode: UInt32) {
        renderScratch.pointee.input_channel_mode = mode
    }

    public func setTestToneEnabled(_ enabled: Bool) {
        renderScratch.pointee.test_tone_enabled = enabled ? 1 : 0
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
