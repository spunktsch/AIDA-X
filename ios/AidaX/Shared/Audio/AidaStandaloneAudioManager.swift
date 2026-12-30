import AudioToolbox
import AVFAudio
import AVFoundation
import Combine
import Foundation

/// Standalone iOS low-latency `AVAudioSession` (`.playAndRecord` / `.playback`, `< 10 ms`
/// round-trip target) and `AVAudioEngine` host instantiating `AidaAudioUnit` in-process
/// (`TICKET-011`).
@MainActor
public final class AidaStandaloneAudioManager: ObservableObject {
    public static let supportedBufferFrames: [Int] = [64, 128, 256, 512, 1024]

    public static let sessionStateDefaultsKey = "aidadx_standalone_session_v1"
    public static let manualBpmDefaultsKey = "aidadx_standalone_manual_bpm_v1"
    private static let bufferFramesDefaultsKey = "aidadx_standalone_buffer_frames_v1"
    private static let inputChannelModeDefaultsKey = "aidadx_standalone_input_channel_mode_v1"
    private static let preferredInputUidDefaultsKey = "aidadx_standalone_preferred_input_uid_v1"

    /// Dedicated in-process component description (`'aufx'` / `'aidS'` / `'AIDA'`) so Standalone
    /// resolves `AidaAudioUnit.self` directly without colliding with the embedded `.appex` (`'aida'`).
    private static let standaloneComponentDescription = AudioComponentDescription(
        componentType: kAudioUnitType_Effect,
        componentSubType: 0x6169_6453, // 'aidS'
        componentManufacturer: 0x4149_4441, // 'AIDA'
        componentFlags: 0,
        componentFlagsMask: 0
    )

    private static let registerStandaloneSubclassOnce: Void = {
        AUAudioUnit.registerSubclass(
            AidaAudioUnit.self,
            as: standaloneComponentDescription,
            name: "AIDA DSP: AIDA-X (Standalone)",
            version: 0x0001_0200
        )
    }()

    @Published public private(set) var audioUnit: AidaAudioUnit?
    @Published public private(set) var isInputEnabled: Bool = false
    @Published public private(set) var permissionGranted: Bool = false
    @Published public private(set) var permissionDenied: Bool = false
    @Published public private(set) var sampleRateHz: Double = 48_000.0
    @Published public private(set) var bufferFrames: Int = 128
    @Published public private(set) var estimatedRoundTripLatencyMs: Double = 5.3
    @Published public private(set) var routeDescription: String = "Initializing..."
    @Published public private(set) var outputPortName: String = "Speaker"
    @Published public private(set) var availableInputs: [AVAudioSessionPortDescription] = []
    @Published public private(set) var activeInputPortUID: String?
    /// Dynamic input channel count detected for the active input port (`>= 1`).
    @Published public private(set) var maxInputChannels: Int = 2
    /// `0` = Mix (`Ch 1+2`), `1..=maxInputChannels` = Mono channel selection.
    @Published public private(set) var inputChannelMode: Int = 0
    @Published public private(set) var isTestToneEnabled: Bool = false
    @Published public private(set) var manualBpm: Double = 120.0

    private var engine = AVAudioEngine()
    private var inputMixer = AVAudioMixerNode()
    private var avAudioUnitNode: AVAudioUnit?
    private var preferredInputUID: String?
    private let autoEnableInput: Bool
    nonisolated(unsafe) private var observers: [NSObjectProtocol] = []
    private var lastConfigureTimestamp: Date = .distantPast

    public init(autoEnableInput: Bool = true) {
        self.autoEnableInput = autoEnableInput
        _ = Self.registerStandaloneSubclassOnce
        loadPersistedAudioPreferences()
        refreshPermissionStatus()
        refreshAvailableInputs()
        registerSessionNotifications()
        instantiateInProcessAudioUnit()
    }

    deinit {
        for token in observers {
            NotificationCenter.default.removeObserver(token)
        }
        engine.stop()
    }

    public func toggleAudioInput() {
        if isInputEnabled {
            disableAudioInput()
        } else {
            enableAudioInput(respectFeedbackGuard: false)
        }
    }

    public func enableAudioInput(respectFeedbackGuard: Bool = false) {
        AVAudioApplication.requestRecordPermission { [weak self] granted in
            Task { @MainActor in
                guard let self else { return }
                self.permissionGranted = granted
                self.permissionDenied = !granted
                guard granted else {
                    self.isInputEnabled = false
                    self.configureAndStartEngine(withInput: false)
                    self.routeDescription = "Microphone access denied — output-only active"
                    return
                }
                self.configureAndStartEngine(
                    withInput: true,
                    respectFeedbackGuard: respectFeedbackGuard
                )
            }
        }
    }

    public func disableAudioInput() {
        audioUnit?.setInputMuted(true)
        isInputEnabled = false
        configureAndStartEngine(withInput: false)
    }

    /// Returns `true` when the active iOS audio route uses the built-in microphone together with
    /// the built-in speaker (no USB audio interface and no headphones connected), which would
    /// cause instant howling acoustic feedback through a high-gain guitar amp.
    public func isFeedbackProneRoute() -> Bool {
        let session = AVAudioSession.sharedInstance()
        let route = session.currentRoute

        let hasExternalInput = route.inputs.contains(where: { $0.portType != .builtInMic })
            || (session.availableInputs?.contains(where: { $0.portType != .builtInMic }) ?? false)
        let hasIsolatedOutput = route.outputs.contains(where: {
            $0.portType != .builtInSpeaker && $0.portType != .builtInReceiver
        })

        return !hasExternalInput && !hasIsolatedOutput
    }

    public func selectBufferFrames(_ frames: Int) {
        guard Self.supportedBufferFrames.contains(frames) else { return }
        bufferFrames = frames
        persistAudioPreferences()
        configureAndStartEngine(withInput: isInputEnabled)
    }

    public func selectInputPort(_ port: AVAudioSessionPortDescription) {
        preferredInputUID = port.uid
        activeInputPortUID = port.uid
        persistAudioPreferences()
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
        try? session.setPreferredInput(port)
        if isInputEnabled {
            configureAndStartEngine(withInput: true, respectFeedbackGuard: false)
        } else {
            enableAudioInput(respectFeedbackGuard: false)
        }
    }

    public func selectInputChannelMode(_ mode: Int) {
        let upperBound = max(maxInputChannels, 2)
        let clamped = max(0, min(upperBound, mode))
        inputChannelMode = clamped
        audioUnit?.setInputChannelMode(UInt32(clamped))
        persistAudioPreferences()
    }

    public func toggleTestTone() {
        isTestToneEnabled.toggle()
        audioUnit?.setTestToneEnabled(isTestToneEnabled)
        if isTestToneEnabled && !engine.isRunning {
            configureAndStartEngine(withInput: isInputEnabled)
        }
    }

    public func updateManualBpm(_ bpm: Double) {
        guard bpm.isFinite, bpm >= 20.0, bpm <= 300.0 else { return }
        manualBpm = bpm
        _ = audioUnit?.setManualBpm(bpm)
        saveSessionState(manualBpm: bpm)
    }

    /// Persists the active Standalone `AidaAudioUnit` v3 state JSON and manual BPM.
    public func saveSessionState(manualBpm overrideBpm: Double? = nil) {
        let defaults = sharedDefaults()
        if let overrideBpm, overrideBpm.isFinite {
            manualBpm = min(max(overrideBpm, 20.0), 300.0)
        }
        defaults.set(manualBpm, forKey: Self.manualBpmDefaultsKey)
        if let json = audioUnit?.exportStateJsonString() {
            defaults.set(json, forKey: Self.sessionStateDefaultsKey)
        }
    }

    /// Restores persisted Standalone `AidaAudioUnit` v3 state JSON and manual BPM, if present.
    public func restoreSessionState() {
        let defaults = sharedDefaults()
        if let savedBpm = defaults.object(forKey: Self.manualBpmDefaultsKey) as? Double,
           savedBpm.isFinite, savedBpm >= 20.0, savedBpm <= 300.0 {
            manualBpm = savedBpm
            _ = audioUnit?.setManualBpm(savedBpm)
        }
        if let json = defaults.string(forKey: Self.sessionStateDefaultsKey), !json.isEmpty {
            _ = audioUnit?.importStateJsonString(json)
        }
    }

    public func refreshAvailableInputs() {
        let session = AVAudioSession.sharedInstance()
        availableInputs = session.availableInputs ?? []
        activeInputPortUID = session.currentRoute.inputs.first?.uid ?? preferredInputUID

        let activePort = session.currentRoute.inputs.first
            ?? availableInputs.first(where: { $0.uid == activeInputPortUID })
            ?? availableInputs.first
        let portChannels = activePort?.channels?.count ?? 0
        let sessionChannels = session.inputNumberOfChannels
        maxInputChannels = min(Int(kAidaMaxInputChannels), max(portChannels, sessionChannels, 1))
        if let outPort = session.currentRoute.outputs.first?.portName, !outPort.isEmpty {
            outputPortName = outPort
        }
    }

    private func sharedDefaults() -> UserDefaults {
        UserDefaults(suiteName: AidaAudioUnit.appGroupIdentifier) ?? .standard
    }

    private func loadPersistedAudioPreferences() {
        let defaults = sharedDefaults()
        let savedBuffer = defaults.integer(forKey: Self.bufferFramesDefaultsKey)
        if Self.supportedBufferFrames.contains(savedBuffer) {
            bufferFrames = savedBuffer
        }
        let savedChannelMode = defaults.integer(forKey: Self.inputChannelModeDefaultsKey)
        inputChannelMode = max(0, savedChannelMode)
        preferredInputUID = defaults.string(forKey: Self.preferredInputUidDefaultsKey)
        if let savedBpm = defaults.object(forKey: Self.manualBpmDefaultsKey) as? Double,
           savedBpm.isFinite, savedBpm >= 20.0, savedBpm <= 300.0 {
            manualBpm = savedBpm
        }
    }

    private func persistAudioPreferences() {
        let defaults = sharedDefaults()
        defaults.set(bufferFrames, forKey: Self.bufferFramesDefaultsKey)
        defaults.set(inputChannelMode, forKey: Self.inputChannelModeDefaultsKey)
        if let preferredInputUID {
            defaults.set(preferredInputUID, forKey: Self.preferredInputUidDefaultsKey)
        }
    }

    private func refreshPermissionStatus() {
        switch AVAudioApplication.shared.recordPermission {
        case .granted:
            permissionGranted = true
            permissionDenied = false
        case .denied:
            permissionGranted = false
            permissionDenied = true
        case .undetermined:
            permissionGranted = false
            permissionDenied = false
        @unknown default:
            break
        }
    }

    private func instantiateInProcessAudioUnit() {
        AVAudioUnit.instantiate(
            with: Self.standaloneComponentDescription,
            options: []
        ) { [weak self] avUnit, error in
            Task { @MainActor in
                guard let self else { return }
                if let error {
                    self.routeDescription = "AU init failed: \(error.localizedDescription)"
                    return
                }
                guard let avUnit, let aidaAU = avUnit.auAudioUnit as? AidaAudioUnit else {
                    self.routeDescription = "Unexpected AU instance type"
                    return
                }
                self.avAudioUnitNode = avUnit
                self.audioUnit = aidaAU
                self.audioUnit?.setInputMuted(true)
                self.restoreSessionState()
                let isRunningTests = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
                if self.autoEnableInput && !isRunningTests {
                    // Activate .playAndRecord first so iOS enumerates USB interfaces in
                    // `availableInputs`/`currentRoute`, then apply Feedback Guard on the real route.
                    self.enableAudioInput(respectFeedbackGuard: true)
                } else {
                    self.configureAndStartEngine(withInput: false)
                }
            }
        }
    }

    private func configureAndStartEngine(withInput: Bool, respectFeedbackGuard: Bool = false) {
        guard let avUnit = avAudioUnitNode else { return }
        let session = AVAudioSession.sharedInstance()
        lastConfigureTimestamp = Date()

        // Hard-mute live input on the RT thread immediately and tear down the running
        // AVAudioEngine BEFORE switching AVAudioSession categories (switching .playAndRecord
        // -> .playback while AVAudioEngine is running throws on iOS and would leave the old
        // engine active!).
        audioUnit?.setInputMuted(true)
        engine.stop()
        if avUnit.engine != nil {
            engine.detach(avUnit)
        }
        if inputMixer.engine != nil {
            engine.detach(inputMixer)
        }

        do {
            if withInput {
                if session.category != .playAndRecord || session.mode != .default {
                    try session.setCategory(
                        .playAndRecord,
                        mode: .default,
                        options: [.defaultToSpeaker]
                    )
                }
            } else {
                if session.category != .playback || session.mode != .default {
                    try session.setCategory(
                        .playback,
                        mode: .default,
                        options: []
                    )
                }
            }
            try session.setPreferredSampleRate(48_000.0)
            let desiredDuration = Double(bufferFrames) / 48_000.0
            try session.setPreferredIOBufferDuration(desiredDuration)
            try session.setActive(true)

            if withInput,
               let uid = preferredInputUID,
               session.currentRoute.inputs.first?.uid != uid,
               let port = session.availableInputs?.first(where: { $0.uid == uid }) {
                let currentIsExternal = session.currentRoute.inputs.contains(where: { $0.portType != .builtInMic })
                if !(currentIsExternal && port.portType == .builtInMic) {
                    try? session.setPreferredInput(port)
                }
            }

            // Evaluate Feedback Guard AFTER `.playAndRecord` is active so iOS has enumerated
            // any connected USB audio interface in `currentRoute` and `availableInputs`.
            let blockedByFeedbackGuard = withInput && respectFeedbackGuard && isFeedbackProneRoute()
            let effectiveWithInput = withInput && !blockedByFeedbackGuard

            engine = AVAudioEngine()
            inputMixer = AVAudioMixerNode()
            engine.attach(inputMixer)
            engine.attach(avUnit)

            let hwRate = session.sampleRate > 0 ? session.sampleRate : 48_000.0
            guard let stereoFormat = AVAudioFormat(standardFormatWithSampleRate: hwRate, channels: 2) else {
                return
            }

            var hasLiveInput = false
            if effectiveWithInput {
                let inputNode = engine.inputNode
                let inputHWFormat = inputNode.inputFormat(forBus: 0)
                let inputOutFormat = inputNode.outputFormat(forBus: 0)
                let rawChannels = Int(inputOutFormat.channelCount) > 0
                    ? Int(inputOutFormat.channelCount)
                    : Int(inputHWFormat.channelCount)
                if rawChannels > 0 {
                    let hwChannels = min(Int(kAidaMaxInputChannels), rawChannels)
                    let directFormat = (Int(inputOutFormat.channelCount) == hwChannels && inputOutFormat.sampleRate > 0)
                        ? inputOutFormat
                        : (Self.makeInputBusFormat(sampleRate: hwRate, channels: hwChannels) ?? stereoFormat)
                    audioUnit?.configureStandaloneInputChannels(
                        hwChannels,
                        sampleRate: directFormat.sampleRate,
                        exactFormat: directFormat
                    )
                    // Connect `inputNode` directly to `avUnit` (bypassing `AVAudioMixerNode`,
                    // which silently drops/zeros discrete >2ch USB interfaces like EVO8 6ch!).
                    engine.connect(inputNode, to: avUnit, format: directFormat)
                    hasLiveInput = true
                } else {
                    audioUnit?.configureStandaloneInputChannels(2, sampleRate: hwRate)
                    engine.connect(inputMixer, to: avUnit, format: stereoFormat)
                    inputMixer.outputVolume = 0.0
                }
            } else {
                // Keep AVAudioEngine running in output-only mode without touching `inputNode`
                // so Drums & Test Tone play immediately while live input stays hard-muted.
                audioUnit?.configureStandaloneInputChannels(2, sampleRate: hwRate)
                engine.connect(inputMixer, to: avUnit, format: stereoFormat)
                inputMixer.outputVolume = 0.0
            }
            engine.connect(avUnit, to: engine.mainMixerNode, format: stereoFormat)
            engine.connect(engine.mainMixerNode, to: engine.outputNode, format: nil)
            engine.mainMixerNode.outputVolume = 1.0

            engine.prepare()
            try engine.start()
            lastConfigureTimestamp = Date()

            audioUnit?.setInputChannelMode(UInt32(inputChannelMode))
            audioUnit?.setTestToneEnabled(isTestToneEnabled)
            refreshAvailableInputs()

            if blockedByFeedbackGuard {
                audioUnit?.setInputMuted(true)
                isInputEnabled = false
                sampleRateHz = hwRate
                updateTelemetryFromSession(outputOnly: true)
                routeDescription = "Feedback Guard — connect USB interface or headphones"
            } else if effectiveWithInput && !hasLiveInput {
                audioUnit?.setInputMuted(true)
                isInputEnabled = false
                sampleRateHz = hwRate
                updateTelemetryFromSession(outputOnly: true)
                routeDescription = "No audio input device — output-only active"
            } else {
                audioUnit?.setInputMuted(!effectiveWithInput)
                isInputEnabled = effectiveWithInput
                updateTelemetryFromSession(outputOnly: !effectiveWithInput)
            }
        } catch {
            audioUnit?.setInputMuted(true)
            isInputEnabled = false
            routeDescription = "Audio session error: \(error.localizedDescription)"
        }
    }

    private func updateTelemetryFromSession(outputOnly: Bool = false) {
        let session = AVAudioSession.sharedInstance()
        let rate = session.sampleRate > 0 ? session.sampleRate : 48_000.0
        sampleRateHz = rate
        let actualFrames = Int((session.ioBufferDuration * rate).rounded())
        if actualFrames > 0, Self.supportedBufferFrames.contains(actualFrames) {
            bufferFrames = actualFrames
        }
        let roundTripSec = session.inputLatency + session.outputLatency + (2.0 * session.ioBufferDuration)
        estimatedRoundTripLatencyMs = max(roundTripSec * 1000.0, (Double(bufferFrames) * 2.0 / rate) * 1000.0)

        let outPort = session.currentRoute.outputs.first?.portName ?? "Speaker"
        outputPortName = outPort
        if outputOnly || !isInputEnabled {
            routeDescription = String(
                format: "Output Only -> %@ (Drums & Tone Active)",
                outPort
            )
        } else {
            let inPort = session.currentRoute.inputs.first?.portName ?? "Input"
            routeDescription = String(
                format: "%@ -> %@ (%.1f ms RT)",
                inPort,
                outPort,
                estimatedRoundTripLatencyMs
            )
        }
    }

    private func registerSessionNotifications() {
        let nc = NotificationCenter.default
        let interruption = nc.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: AVAudioSession.sharedInstance(),
            queue: .main
        ) { [weak self] note in
            let rawType = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt
            let rawOpts = note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt
            Task { @MainActor in
                guard let self,
                      let rawType,
                      let type = AVAudioSession.InterruptionType(rawValue: rawType)
                else { return }
                switch type {
                case .began:
                    self.engine.pause()
                case .ended:
                    let opts = AVAudioSession.InterruptionOptions(rawValue: rawOpts ?? 0)
                    if opts.contains(.shouldResume) {
                        self.configureAndStartEngine(withInput: self.isInputEnabled)
                    }
                @unknown default:
                    break
                }
            }
        }

        let routeChange = nc.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: AVAudioSession.sharedInstance(),
            queue: .main
        ) { [weak self] note in
            let rawReason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            Task { @MainActor in
                guard let self else { return }
                self.refreshAvailableInputs()
                let reason = rawReason.flatMap(AVAudioSession.RouteChangeReason.init(rawValue:))
                let recentlyConfigured = Date().timeIntervalSince(self.lastConfigureTimestamp) < 1.5
                switch reason {
                case .oldDeviceUnavailable:
                    // Feedback Guard: if USB interface or headphones were unplugged and we fell back
                    // to built-in mic + built-in speaker, mute input immediately!
                    if self.isInputEnabled && self.isFeedbackProneRoute() {
                        self.disableAudioInput()
                        self.routeDescription = "Feedback Guard — USB/Headphones unplugged (Input Muted)"
                    } else if !recentlyConfigured {
                        self.configureAndStartEngine(withInput: self.isInputEnabled)
                    } else {
                        self.updateTelemetryFromSession(outputOnly: !self.isInputEnabled)
                    }
                case .newDeviceAvailable:
                    if !self.isInputEnabled && self.permissionGranted {
                        self.enableAudioInput(respectFeedbackGuard: true)
                    } else if !recentlyConfigured {
                        self.configureAndStartEngine(withInput: self.isInputEnabled)
                    } else {
                        self.updateTelemetryFromSession(outputOnly: !self.isInputEnabled)
                    }
                case .wakeFromSleep:
                    if !recentlyConfigured {
                        self.configureAndStartEngine(withInput: self.isInputEnabled)
                    } else {
                        self.updateTelemetryFromSession(outputOnly: !self.isInputEnabled)
                    }
                case .categoryChange, .override, .routeConfigurationChange:
                    if !recentlyConfigured && !self.engine.isRunning {
                        self.configureAndStartEngine(withInput: self.isInputEnabled)
                    } else {
                        self.updateTelemetryFromSession(outputOnly: !self.isInputEnabled)
                    }
                default:
                    self.updateTelemetryFromSession(outputOnly: !self.isInputEnabled)
                }
            }
        }

        observers = [interruption, routeChange]
    }

    private static func makeInputBusFormat(sampleRate: Double, channels: Int) -> AVAudioFormat? {
        let clamped = max(1, min(Int(kAidaMaxInputChannels), channels))
        if clamped <= 2 {
            return AVAudioFormat(
                standardFormatWithSampleRate: sampleRate,
                channels: AVAudioChannelCount(clamped)
            )
        }
        let tag = kAudioChannelLayoutTag_DiscreteInOrder | AudioChannelLayoutTag(clamped)
        if let layout = AVAudioChannelLayout(layoutTag: tag) {
            return AVAudioFormat(
                commonFormat: .pcmFormatFloat32,
                sampleRate: sampleRate,
                interleaved: false,
                channelLayout: layout
            )
        }
        return AVAudioFormat(standardFormatWithSampleRate: sampleRate, channels: 2)
    }
}
