import AudioToolbox
import AVFAudio
import AVFoundation
import Combine
import Foundation

/// Standalone iOS low-latency `AVAudioSession` (`.playAndRecord`, `< 10 ms` round-trip target)
/// and `AVAudioEngine` host instantiating `AidaAudioUnit` in-process (`TICKET-011`).
@MainActor
public final class AidaStandaloneAudioManager: ObservableObject {
    public static let supportedBufferFrames: [Int] = [64, 128, 256, 512]

    @Published public private(set) var audioUnit: AidaAudioUnit?
    @Published public private(set) var isInputEnabled: Bool = false
    @Published public private(set) var permissionGranted: Bool = false
    @Published public private(set) var permissionDenied: Bool = false
    @Published public private(set) var sampleRateHz: Double = 48_000.0
    @Published public private(set) var bufferFrames: Int = 128
    @Published public private(set) var estimatedRoundTripLatencyMs: Double = 5.3
    @Published public private(set) var routeDescription: String = "Initializing..."
    @Published public private(set) var availableInputs: [AVAudioSessionPortDescription] = []
    @Published public private(set) var activeInputPortUID: String?
    /// 0 = Ch 1+2 (Mix), 1 = Ch 1, 2 = Ch 2
    @Published public private(set) var inputChannelMode: Int = 0
    @Published public private(set) var isTestToneEnabled: Bool = false

    private var engine = AVAudioEngine()
    private var inputMixer = AVAudioMixerNode()
    private var avAudioUnitNode: AVAudioUnit?
    private var preferredInputUID: String?
    nonisolated(unsafe) private var observers: [NSObjectProtocol] = []
    private var lastConfigureTimestamp: Date = .distantPast

    public init() {
        AUAudioUnit.registerSubclass(
            AidaAudioUnit.self,
            as: AidaAudioUnit.componentDescription,
            name: "AIDA DSP: AIDA-X",
            version: 0x0001_0200
        )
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
            enableAudioInput()
        }
    }

    public func enableAudioInput() {
        AVAudioApplication.requestRecordPermission { [weak self] granted in
            Task { @MainActor in
                guard let self else { return }
                self.permissionGranted = granted
                self.permissionDenied = !granted
                guard granted else {
                    self.isInputEnabled = false
                    self.routeDescription = "Microphone access denied in iOS Settings"
                    return
                }
                self.configureAndStartEngine(withInput: true)
            }
        }
    }

    public func disableAudioInput() {
        isInputEnabled = false
        engine.stop()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        routeDescription = "Audio Input Muted — tap Enable Audio Input to play"
    }

    public func selectBufferFrames(_ frames: Int) {
        guard Self.supportedBufferFrames.contains(frames) else { return }
        bufferFrames = frames
        if isInputEnabled {
            configureAndStartEngine(withInput: true)
        } else {
            let rate = sampleRateHz > 0 ? sampleRateHz : 48_000.0
            estimatedRoundTripLatencyMs = (Double(frames) * 2.0 / rate) * 1000.0
        }
    }

    public func selectInputPort(_ port: AVAudioSessionPortDescription) {
        preferredInputUID = port.uid
        activeInputPortUID = port.uid
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playAndRecord, mode: .measurement, options: [.defaultToSpeaker])
        try? session.setPreferredInput(port)
        if isInputEnabled {
            configureAndStartEngine(withInput: true)
        } else {
            refreshAvailableInputs()
        }
    }

    public func selectInputChannelMode(_ mode: Int) {
        let clamped = max(0, min(2, mode))
        inputChannelMode = clamped
        audioUnit?.setInputChannelMode(UInt32(clamped))
    }

    public func toggleTestTone() {
        isTestToneEnabled.toggle()
        audioUnit?.setTestToneEnabled(isTestToneEnabled)
        if isTestToneEnabled && !isInputEnabled {
            enableAudioInput()
        }
    }

    public func refreshAvailableInputs() {
        let session = AVAudioSession.sharedInstance()
        availableInputs = session.availableInputs ?? []
        activeInputPortUID = session.currentRoute.inputs.first?.uid ?? preferredInputUID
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
            with: AidaAudioUnit.componentDescription,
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
                self.routeDescription = "Audio Input Muted — tap Enable Audio Input to play"
            }
        }
    }

    private func configureAndStartEngine(withInput: Bool) {
        guard let avUnit = avAudioUnitNode else { return }
        let session = AVAudioSession.sharedInstance()
        lastConfigureTimestamp = Date()

        do {
            if session.category != .playAndRecord || session.mode != .default {
                try session.setCategory(
                    .playAndRecord,
                    mode: .default,
                    options: [.defaultToSpeaker]
                )
            }
            try session.setPreferredSampleRate(48_000.0)
            let desiredDuration = Double(bufferFrames) / 48_000.0
            try session.setPreferredIOBufferDuration(desiredDuration)
            try session.setActive(true)

            if let uid = preferredInputUID,
               session.currentRoute.inputs.first?.uid != uid,
               let port = session.availableInputs?.first(where: { $0.uid == uid }) {
                try? session.setPreferredInput(port)
            }

            engine.stop()
            if avUnit.engine != nil {
                engine.detach(avUnit)
            }
            if inputMixer.engine != nil {
                engine.detach(inputMixer)
            }
            engine = AVAudioEngine()
            inputMixer = AVAudioMixerNode()
            engine.attach(inputMixer)
            engine.attach(avUnit)

            let hwRate = session.sampleRate > 0 ? session.sampleRate : 48_000.0
            guard let stereoFormat = AVAudioFormat(standardFormatWithSampleRate: hwRate, channels: 2) else {
                return
            }

            var hasLiveInput = false
            if withInput {
                let inputNode = engine.inputNode
                let inputHWFormat = inputNode.inputFormat(forBus: 0)
                let inputOutFormat = inputNode.outputFormat(forBus: 0)
                if inputHWFormat.channelCount > 0 || inputOutFormat.channelCount > 0 {
                    engine.connect(inputNode, to: inputMixer, format: nil)
                    engine.connect(inputMixer, to: avUnit, format: stereoFormat)
                    inputMixer.outputVolume = 1.0
                    hasLiveInput = true
                }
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

            if withInput && !hasLiveInput {
                isInputEnabled = false
                sampleRateHz = hwRate
                routeDescription = "No audio input device — DSP output active"
            } else {
                isInputEnabled = withInput
                updateTelemetryFromSession()
            }
        } catch {
            isInputEnabled = false
            routeDescription = "Audio session error: \(error.localizedDescription)"
        }
    }

    private func updateTelemetryFromSession() {
        let session = AVAudioSession.sharedInstance()
        let rate = session.sampleRate > 0 ? session.sampleRate : 48_000.0
        sampleRateHz = rate
        let actualFrames = Int((session.ioBufferDuration * rate).rounded())
        if actualFrames > 0 {
            bufferFrames = actualFrames
        }
        let roundTripSec = session.inputLatency + session.outputLatency + (2.0 * session.ioBufferDuration)
        estimatedRoundTripLatencyMs = max(roundTripSec * 1000.0, (Double(bufferFrames) * 2.0 / rate) * 1000.0)

        let inPort = session.currentRoute.inputs.first?.portName ?? "Input"
        let outPort = session.currentRoute.outputs.first?.portName ?? "Speaker"
        routeDescription = String(
            format: "%@ -> %@ (%.1f ms RT)",
            inPort,
            outPort,
            estimatedRoundTripLatencyMs
        )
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
                    if opts.contains(.shouldResume) && self.isInputEnabled {
                        self.configureAndStartEngine(withInput: true)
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
                guard self.isInputEnabled else { return }
                let reason = rawReason.flatMap(AVAudioSession.RouteChangeReason.init(rawValue:))
                let recentlyConfigured = Date().timeIntervalSince(self.lastConfigureTimestamp) < 1.5
                switch reason {
                case .newDeviceAvailable, .oldDeviceUnavailable, .wakeFromSleep:
                    if !recentlyConfigured {
                        self.configureAndStartEngine(withInput: true)
                    } else {
                        self.updateTelemetryFromSession()
                    }
                case .categoryChange, .override, .routeConfigurationChange:
                    if !recentlyConfigured && !self.engine.isRunning {
                        self.configureAndStartEngine(withInput: true)
                    } else {
                        self.updateTelemetryFromSession()
                    }
                default:
                    self.updateTelemetryFromSession()
                }
            }
        }

        observers = [interruption, routeChange]
    }
}
