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

    private let engine = AVAudioEngine()
    private var avAudioUnitNode: AVAudioUnit?
    private var observers: [NSObjectProtocol] = []

    public init() {
        AUAudioUnit.registerSubclass(
            AidaAudioUnit.self,
            as: AidaAudioUnit.componentDescription,
            name: "AIDA DSP: AIDA-X",
            version: 0x0001_0200
        )
        refreshPermissionStatus()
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
            updateTelemetryFromSession()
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
            with: AidaAudioUnit.componentDescription,
            options: .loadInProcess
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

        do {
            try session.setCategory(
                .playAndRecord,
                mode: .measurement,
                options: [.defaultToSpeaker, .allowBluetoothA2DP, .mixWithOthers]
            )
            try session.setPreferredSampleRate(48_000.0)
            let desiredDuration = Double(bufferFrames) / 48_000.0
            try session.setPreferredIOBufferDuration(desiredDuration)
            try session.setActive(true)

            engine.stop()
            engine.reset()
            if avUnit.engine == nil {
                engine.attach(avUnit)
            }

            let hwRate = session.sampleRate > 0 ? session.sampleRate : 48_000.0
            guard let stereoFormat = AVAudioFormat(standardFormatWithSampleRate: hwRate, channels: 2) else {
                return
            }

            if withInput {
                let inputNode = engine.inputNode
                let inputHWFormat = inputNode.inputFormat(forBus: 0)
                if inputHWFormat.channelCount > 0 {
                    let bridgeFormat = AVAudioFormat(
                        standardFormatWithSampleRate: inputHWFormat.sampleRate > 0 ? inputHWFormat.sampleRate : hwRate,
                        channels: min(max(inputHWFormat.channelCount, 1), 2)
                    ) ?? stereoFormat
                    engine.connect(inputNode, to: avUnit, format: bridgeFormat)
                }
            }
            engine.connect(avUnit, to: engine.mainMixerNode, format: stereoFormat)

            engine.prepare()
            try engine.start()

            isInputEnabled = withInput
            updateTelemetryFromSession()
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
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                if self.isInputEnabled {
                    self.updateTelemetryFromSession()
                }
            }
        }

        observers = [interruption, routeChange]
    }
}
