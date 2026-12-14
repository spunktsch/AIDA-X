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

    private let graphPtr: UnsafeMutablePointer<AidaIosGraph>
    private var renderScratch = AidaRenderScratch(
        input_left: nil,
        input_right: nil,
        fallback_out_left: nil,
        fallback_out_right: nil,
        max_frames: 0
    )

    private var inputBus: AUAudioUnitBus
    private var outputBus: AUAudioUnitBus
    private var _inputBusses: AUAudioUnitBusArray!
    private var _outputBusses: AUAudioUnitBusArray!
    private var _parameterTree: AUParameterTree?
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
        guard let created = aidadx_ios_graph_create(48_000.0, 1024) else {
            throw NSError(
                domain: NSOSStatusErrorDomain,
                code: Int(kAudioUnitErr_FailedInitialization)
            )
        }

        self.graphPtr = created
        self.inputBus = try AUAudioUnitBus(format: defaultFormat)
        self.outputBus = try AUAudioUnitBus(format: defaultFormat)

        try super.init(componentDescription: componentDescription, options: options)

        self.maximumFramesToRender = 1024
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

        let built = AidaParameterTreeBuilder.buildParameterTree(graph: created)
        self._parameterTree = built.tree
        self.parameterSpecs = built.specs
    }

    deinit {
        AidaRenderScratchFree(&renderScratch)
        aidadx_ios_graph_destroy(graphPtr)
    }

    public override var inputBusses: AUAudioUnitBusArray { _inputBusses }
    public override var outputBusses: AUAudioUnitBusArray { _outputBusses }

    public override var parameterTree: AUParameterTree? {
        get { _parameterTree }
        set { _parameterTree = newValue }
    }

    public override var canProcessInPlace: Bool { true }

    public override func allocateRenderResources() throws {
        try super.allocateRenderResources()

        let outRate = outputBus.format.sampleRate > 0 ? outputBus.format.sampleRate : 48_000.0
        let maxFrames = UInt32(max(maximumFramesToRender, 64))

        guard AidaRenderScratchInit(&renderScratch, maxFrames) else {
            throw NSError(
                domain: NSOSStatusErrorDomain,
                code: Int(kAudioUnitErr_FailedInitialization)
            )
        }
        aidadx_ios_graph_prepare(graphPtr, outRate, maxFrames)
    }

    public override func deallocateRenderResources() {
        aidadx_ios_graph_reset(graphPtr)
        AidaRenderScratchFree(&renderScratch)
        super.deallocateRenderResources()
    }

    public override var internalRenderBlock: AUInternalRenderBlock {
        AidaCreateInternalRenderBlock(graphPtr, &renderScratch)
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
    }

    public func activeSampleRateHz() -> Double {
        outputBus.format.sampleRate > 0 ? outputBus.format.sampleRate : 48_000.0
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
