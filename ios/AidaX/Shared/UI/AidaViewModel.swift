import AudioToolbox
import Combine
import Foundation
import SwiftUI

/// Selectable preset item in the `.aidax`/`.json` Neural Model or `.wav`/`.flac` Cabinet IR slot.
public struct AidaPresetItem: Identifiable, Equatable {
    public let displayName: String
    public let stateValue: String
    public var id: String { stateValue }
}

/// Saved user Rig encapsulating complete parameter state (`0..=75`) and model/cabinet paths.
public struct AidaUserRig: Identifiable, Codable, Equatable {
    public let id: UUID
    public var name: String
    public var stateJson: String
    public var modelName: String
    public var cabinetName: String
    public var updatedAt: Date

    public init(
        id: UUID = UUID(),
        name: String,
        stateJson: String,
        modelName: String,
        cabinetName: String,
        updatedAt: Date = Date()
    ) {
        self.id = id
        self.name = name
        self.stateJson = stateJson
        self.modelName = modelName
        self.cabinetName = cabinetName
        self.updatedAt = updatedAt
    }
}

/// Canonical 6-block compact iOS signal-chain order (`GATE -> AMP -> EQ -> CAB -> DELAY -> REVERB`).
public enum AidaSignalBlock: String, CaseIterable, Identifiable {
    case gate
    case amp
    case eq
    case cab
    case delay
    case reverb

    public var id: String { rawValue }

    public var shortTitle: String {
        switch self {
        case .gate: return "GATE"
        case .amp: return "AMP"
        case .eq: return "EQ"
        case .cab: return "CAB"
        case .delay: return "DELAY"
        case .reverb: return "REVERB"
        }
    }

    public var subtitle: String {
        switch self {
        case .gate: return "Raw-DI Key Sidechain · Hysteresis FSM"
        case .amp: return "Front-Plate Gain & Conditioning"
        case .eq: return "Tone Stack & Mid Filter"
        case .cab: return "Zero-Latency Two-Stage FFT Convolver"
        case .delay: return "Mono-to-Stereo FX Loop"
        case .reverb: return "Vintage Algorithmic Reverb"
        }
    }

    public var bypassAddress: UInt32 {
        switch self {
        case .gate: return AidaExtParamAddr.gateBypass
        case .amp: return AidaParamAddr.netBypass.rawValue
        case .eq: return AidaParamAddr.eqBypass.rawValue
        case .cab: return AidaParamAddr.cabBypass.rawValue
        case .delay: return AidaExtParamAddr.delayBypass
        case .reverb: return AidaExtParamAddr.reverbBypass
        }
    }
}

/// Canonical legacy parameter address enum matching `aidadx_core::pipeline::ParameterIndex` (`0..=20`).
public enum AidaParamAddr: UInt32, CaseIterable {
    case inLpf = 0
    case inLevel = 1
    case netBypass = 2
    case eqBypass = 3
    case eqPos = 4
    case bass = 5
    case bFreq = 6
    case mid = 7
    case mFreq = 8
    case midQ = 9
    case mType = 10
    case treble = 11
    case tFreq = 12
    case depth = 13
    case presence = 14
    case outLevel = 15
    case cabBypass = 16
    case globalBypass = 17
    case param1 = 18
    case param2 = 19
    case dcBlocker = 20
}

/// Canonical extended parameter address constants (`24..=75`) matching `aidadx_core::pipeline`.
public enum AidaExtParamAddr {
    // Noise Gate (`24..=34`)
    public static let gateBypass: UInt32 = 24
    public static let gateThresh: UInt32 = 25
    public static let gateHyst: UInt32 = 26
    public static let gateAttack: UInt32 = 27
    public static let gateHold: UInt32 = 28
    public static let gateRelease: UInt32 = 29
    public static let gateRange: UInt32 = 30
    public static let gateScHpf: UInt32 = 31
    public static let gatePos: UInt32 = 32
    public static let gateMode: UInt32 = 33
    public static let gateLookahead: UInt32 = 34

    // Chromatic Tuner (`35..=39`)
    public static let tunerActive: UInt32 = 35
    public static let tunerMute: UInt32 = 36
    public static let tunerRefA4: UInt32 = 37
    public static let tunerDisplay: UInt32 = 38
    public static let tunerAccidentals: UInt32 = 39

    // Stereo Delay (`40..=55`)
    public static let delayBypass: UInt32 = 40
    public static let delayMode: UInt32 = 41
    public static let delaySync: UInt32 = 42
    public static let delayTimeMs: UInt32 = 43
    public static let delaySubdiv: UInt32 = 44
    public static let delayRatio: UInt32 = 45
    public static let delayFeedback: UInt32 = 46
    public static let delayMix: UInt32 = 47
    public static let delayLoCut: UInt32 = 48
    public static let delayHiCut: UInt32 = 49
    public static let delayModRate: UInt32 = 50
    public static let delayModDepth: UInt32 = 51
    public static let delayDrive: UInt32 = 52
    public static let delayDuck: UInt32 = 53
    public static let delayWidth: UInt32 = 54
    public static let delayTrails: UInt32 = 55

    // Vintage Reverb (`56..=75`)
    public static let reverbBypass: UInt32 = 56
    public static let reverbMode: UInt32 = 57
    public static let reverbColor: UInt32 = 58
    public static let reverbMix: UInt32 = 59
    public static let reverbPreDelay: UInt32 = 60
    public static let reverbDecay: UInt32 = 61
    public static let reverbSize: UInt32 = 62
    public static let reverbAttack: UInt32 = 63
    public static let reverbDiffEarly: UInt32 = 64
    public static let reverbDiffLate: UInt32 = 65
    public static let reverbDampHf: UInt32 = 66
    public static let reverbDampHs: UInt32 = 67
    public static let reverbDampBf: UInt32 = 68
    public static let reverbDampBm: UInt32 = 69
    public static let reverbModRate: UInt32 = 70
    public static let reverbModDepth: UInt32 = 71
    public static let reverbLoCut: UInt32 = 72
    public static let reverbHiCut: UInt32 = 73
    public static let reverbFreeze: UInt32 = 74
    public static let reverbTrails: UInt32 = 75
}

/// Reactive SwiftUI view-model shared identically between `AidaXApp` (Standalone) and
/// `AidaXAUv3` (`AUViewController`), binding `AUParameterTree` (`0..=75`), 60 fps
/// `AidaIosTelemetrySnapshot`, Tap Tempo, 6-block compact navigation, and
/// `UIDocumentPickerViewController` preset slots (`TICKET-011`, `TICKET-040`).
@MainActor
public final class AidaViewModel: ObservableObject {
    @Published public private(set) var plainValues: [UInt32: Float] = [:]
    @Published public private(set) var specsByAddress: [UInt32: AidaBridgedParamSpec] = [:]
    @Published public private(set) var meterSnapshot = AidaIosMeterSnapshot()
    @Published public private(set) var telemetrySnapshot = AidaIosTelemetrySnapshot()

    @Published public var focusedBlock: AidaSignalBlock = .amp
    @Published public var manualBpm: Double = 120.0

    @Published public private(set) var modelPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
    ]
    @Published public private(set) var selectedModelIndex: Int = 0

    @Published public private(set) var cabinetPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")
    ]
    @Published public private(set) var selectedCabinetIndex: Int = 0

    @Published public var activeDocumentPicker: AidaFileSlotKind?
    @Published public var pendingDocumentPicker: AidaFileSlotKind?
    @Published public var showRigsSheet: Bool = false
    @Published public var showTunerOverlay: Bool = false
    @Published public var showFineTuneSheet: Bool = false
    @Published public var showAudioSettingsSheet: Bool = false
    @Published public private(set) var loaderErrorBanner: String?
    @Published public private(set) var userRigs: [AidaUserRig] = []

    private weak var audioUnit: AidaAudioUnit?
    private var parameterTree: AUParameterTree?
    private var observerToken: AUParameterObserverToken?
    private var tapTimestamps: [TimeInterval] = []
    private static let userRigsDefaultsKey = "aida_x_user_rigs_v1"

    public init(audioUnit: AidaAudioUnit? = nil) {
        AidaTheme.registerBundledFontsIfNeeded()
        for spec in AidaParameterTreeBuilder.introspectAllParameters() {
            specsByAddress[UInt32(spec.address)] = spec
            if !spec.isOutput {
                plainValues[UInt32(spec.address)] = spec.defaultValue
            }
        }
        refreshStoredPresets()
        loadUserRigs()
        if let audioUnit {
            attach(audioUnit: audioUnit)
        }
    }

    public func attach(audioUnit: AidaAudioUnit) {
        detach()
        self.audioUnit = audioUnit
        self.parameterTree = audioUnit.parameterTree

        if let tree = audioUnit.parameterTree {
            for param in tree.allParameters {
                plainValues[UInt32(param.address)] = param.value
            }
            observerToken = tree.token(byAddingParameterObserver: { [weak self] address, value in
                Task { @MainActor in
                    self?.plainValues[UInt32(address)] = value
                }
            })
        }

        syncSelectedFilePathsFromAudioUnit()
        pollMetersTick()
    }

    public func detach() {
        if let token = observerToken, let tree = parameterTree {
            tree.removeParameterObserver(token)
        }
        observerToken = nil
        parameterTree = nil
        audioUnit = nil
    }

    // MARK: - 60 fps Display-Rate Telemetry Polling (`TimelineView` / `Timer`)

    public func pollMetersTick() {
        guard let au = audioUnit else { return }
        let tel = au.pollTelemetry()
        telemetrySnapshot = tel
        meterSnapshot = tel.meters
        if let err = au.lastLoaderError() {
            loaderErrorBanner = err
        }
    }

    // MARK: - Compact 6-Block Navigation & Bypass Helpers

    public func selectBlock(_ block: AidaSignalBlock) {
        guard focusedBlock != block else { return }
        focusedBlock = block
        AidaHaptics.lightTap()
    }

    public func stepFocusedBlock(delta: Int) {
        let all = AidaSignalBlock.allCases
        guard let idx = all.firstIndex(of: focusedBlock) else { return }
        let next = (idx + delta + all.count) % all.count
        selectBlock(all[next])
    }

    public func isBlockBypassed(_ block: AidaSignalBlock) -> Bool {
        plainValue(address: block.bypassAddress) > 0.5
    }

    public func toggleBlockBypass(_ block: AidaSignalBlock) {
        toggleSwitch(address: block.bypassAddress)
        AidaHaptics.mediumImpact()
    }

    public func signalBlockTitle(_ block: AidaSignalBlock) -> String {
        if block == .eq && plainValue(.eqPos) > 0.5 {
            return "PRE EQ"
        }
        return block.shortTitle
    }

    public func handleTapTempo() {
        let now = ProcessInfo.processInfo.systemUptime
        tapTimestamps = tapTimestamps.filter { now - $0 < 2.0 }
        tapTimestamps.append(now)
        if tapTimestamps.count >= 2 {
            let diffs = zip(tapTimestamps.dropFirst(), tapTimestamps).map { $0 - $1 }
            let avg = diffs.reduce(0.0, +) / Double(diffs.count)
            if avg > 0.15 {
                let bpm = min(max((60.0 / avg).rounded(), 40.0), 240.0)
                manualBpm = bpm
                _ = audioUnit?.setManualBpm(bpm)
            }
        }
        AidaHaptics.lightTap()
    }

    // MARK: - Derived Telemetry & Display Properties

    public var activeBpm: Double {
        let telBpm = telemetrySnapshot.active_bpm
        return (telBpm >= 20.0 && telBpm <= 300.0) ? telBpm : manualBpm
    }

    public var isHostTempoActive: Bool {
        telemetrySnapshot.host_playing
    }

    public var isTunerMuted: Bool {
        plainValue(address: AidaExtParamAddr.tunerMute) > 0.5
    }

    public var isReverbFrozen: Bool {
        plainValue(address: AidaExtParamAddr.reverbFreeze) > 0.5
    }

    public var gateLookaheadEnabled: Bool {
        plainValue(address: AidaExtParamAddr.gateLookahead) > 0.5
    }

    public var gateGainReductionNormalized: Double {
        let gr = Double(abs(telemetrySnapshot.gate_gr_db))
        return min(max(gr / 60.0, 0.0), 1.0)
    }

    public var activeReverbEraColor: Color {
        if isReverbFrozen {
            return AidaTheme.freezeCyan
        }
        let idx = Int(plainValue(address: AidaExtParamAddr.reverbColor).rounded())
        switch idx {
        case 0: return AidaTheme.era1970sAccent
        case 1: return AidaTheme.era1980sAccent
        default: return AidaTheme.acidLimeFocus
        }
    }

    public var activeReverbEraFill: Color {
        if isReverbFrozen {
            return AidaTheme.freezeFill
        }
        let idx = Int(plainValue(address: AidaExtParamAddr.reverbColor).rounded())
        switch idx {
        case 0: return AidaTheme.era1970sFill
        case 1: return AidaTheme.era1980sFill
        default: return AidaTheme.pillActiveOlive
        }
    }

    public var activeRigDisplayName: String {
        guard modelPresets.indices.contains(selectedModelIndex) else {
            return "California Clean"
        }
        let item = modelPresets[selectedModelIndex]
        if item.stateValue == "default" {
            return "California Clean"
        }
        return URL(fileURLWithPath: item.displayName).deletingPathExtension().lastPathComponent
    }

    public var activeModelInputCount: Int {
        Int(meterSnapshot.model_input_size)
    }

    // MARK: - Parameter Reading, Editing, Double-Tap Reset, & Locking (`0..=75`)

    public func isLocked(_ addr: AidaParamAddr) -> Bool {
        switch addr {
        case .param1:
            return meterSnapshot.param1_locked
        case .param2:
            return meterSnapshot.param2_locked
        default:
            return false
        }
    }

    public func isLocked(address: UInt32) -> Bool {
        if let legacy = AidaParamAddr(rawValue: address) {
            return isLocked(legacy)
        }
        return false
    }

    public func plainValue(_ addr: AidaParamAddr) -> Float {
        plainValue(address: addr.rawValue)
    }

    public func plainValue(address: UInt32) -> Float {
        if let v = plainValues[address] {
            return v
        }
        return specsByAddress[address]?.defaultValue ?? 0.0
    }

    public func normalizedValue(_ addr: AidaParamAddr) -> Double {
        normalizedValue(address: addr.rawValue)
    }

    public func normalizedValue(address: UInt32) -> Double {
        Double(aidadx_ios_plain_to_normalized(address, plainValue(address: address)))
    }

    public func setNormalizedValue(_ addr: AidaParamAddr, normalized: Double) {
        setNormalizedValue(address: addr.rawValue, normalized: normalized)
    }

    public func setNormalizedValue(address: UInt32, normalized: Double) {
        guard !isLocked(address: address) else { return }
        let clamped = Float(min(max(normalized, 0.0), 1.0))
        let plain = aidadx_ios_normalized_to_plain(address, clamped)
        setPlainValue(address: address, plain: plain)
    }

    public func setPlainValue(_ addr: AidaParamAddr, plain: Float) {
        setPlainValue(address: addr.rawValue, plain: plain)
    }

    public func setPlainValue(address: UInt32, plain: Float) {
        guard !isLocked(address: address) else { return }
        plainValues[address] = plain
        if let param = parameterTree?.parameter(withAddress: AUParameterAddress(address)) {
            if let token = observerToken {
                param.setValue(plain, originator: token)
            } else {
                param.value = plain
            }
        }
    }

    public func toggleSwitch(_ addr: AidaParamAddr) {
        toggleSwitch(address: addr.rawValue)
    }

    public func toggleSwitch(address: UInt32) {
        let next: Float = plainValue(address: address) > 0.5 ? 0.0 : 1.0
        setPlainValue(address: address, plain: next)
    }

    public func resetToDefault(_ addr: AidaParamAddr) {
        resetToDefault(address: addr.rawValue)
    }

    public func resetToDefault(address: UInt32) {
        guard !isLocked(address: address), let spec = specsByAddress[address] else { return }
        setPlainValue(address: address, plain: spec.defaultValue)
        AidaHaptics.lightTap()
    }

    public func resetAllParameters() {
        for (addr, spec) in specsByAddress where !spec.isOutput {
            setPlainValue(address: addr, plain: spec.defaultValue)
        }
    }

    public func formattedReadout(_ addr: AidaParamAddr) -> String {
        formattedReadout(address: addr.rawValue)
    }

    public func formattedReadout(address: UInt32) -> String {
        if isLocked(address: address) {
            return "LOCKED"
        }
        return AidaParameterTreeBuilder.formatValue(
            address: address,
            plainValue: plainValue(address: address)
        )
    }

    public var isGlobalBypassed: Bool {
        plainValue(.globalBypass) > 0.5
    }

    public var toneEqNodeTitle: String {
        plainValue(.eqPos) > 0.5 ? "TONE EQ · PRE" : "TONE EQ"
    }

    public var inMeterDbText: String {
        let text = AidaParameterTreeBuilder.decodeFixedCString(meterSnapshot.in_db_text)
        return text.isEmpty ? "-inf dB" : text
    }

    public var outMeterDbText: String {
        let text = AidaParameterTreeBuilder.decodeFixedCString(meterSnapshot.out_db_text)
        return text.isEmpty ? "-inf dB" : text
    }

    // MARK: - Model & Cabinet IR Loading (`UIDocumentPickerViewController` + `<`/`>` Steppers)

    public func presentPendingDocumentPickerIfNeeded() {
        guard let pending = pendingDocumentPicker else { return }
        pendingDocumentPicker = nil
        activeDocumentPicker = pending
    }

    public func handleImportedDocument(url: URL, slot: AidaFileSlotKind) {
        loaderErrorBanner = nil
        refreshStoredPresets()
        let path = url.path
        switch slot {
        case .neuralModel:
            if !modelPresets.contains(where: { $0.stateValue == path }) {
                modelPresets.append(
                    AidaPresetItem(displayName: url.lastPathComponent, stateValue: path)
                )
            }
            if let idx = modelPresets.firstIndex(where: { $0.stateValue == path }) {
                selectModelPreset(at: idx)
            }
        case .cabinetIR:
            if !cabinetPresets.contains(where: { $0.stateValue == path }) {
                cabinetPresets.append(
                    AidaPresetItem(displayName: url.lastPathComponent, stateValue: path)
                )
            }
            if let idx = cabinetPresets.firstIndex(where: { $0.stateValue == path }) {
                selectCabinetPreset(at: idx)
            }
        }
    }

    public func selectModelPreset(at index: Int) {
        guard modelPresets.indices.contains(index) else { return }
        loaderErrorBanner = nil
        selectedModelIndex = index
        _ = audioUnit?.loadModel(pathOrDefault: modelPresets[index].stateValue)
    }

    public func selectCabinetPreset(at index: Int) {
        guard cabinetPresets.indices.contains(index) else { return }
        loaderErrorBanner = nil
        selectedCabinetIndex = index
        _ = audioUnit?.loadCabinet(pathOrDefault: cabinetPresets[index].stateValue)
    }

    public func stepPreset(slot: AidaFileSlotKind, delta: Int) {
        switch slot {
        case .neuralModel:
            guard !modelPresets.isEmpty else { return }
            let next = (selectedModelIndex + delta + modelPresets.count) % modelPresets.count
            selectModelPreset(at: next)
        case .cabinetIR:
            guard !cabinetPresets.isEmpty else { return }
            let next = (selectedCabinetIndex + delta + cabinetPresets.count) % cabinetPresets.count
            selectCabinetPreset(at: next)
        }
    }

    private func refreshStoredPresets() {
        modelPresets = Self.scanPresets(for: .neuralModel)
        cabinetPresets = Self.scanPresets(for: .cabinetIR)
        selectedModelIndex = min(selectedModelIndex, max(modelPresets.count - 1, 0))
        selectedCabinetIndex = min(selectedCabinetIndex, max(cabinetPresets.count - 1, 0))
    }

    private func syncSelectedFilePathsFromAudioUnit() {
        guard let au = audioUnit else { return }
        let modelPath = au.activeFilePath(slot: 0)
        if let idx = modelPresets.firstIndex(where: { $0.stateValue == modelPath }) {
            selectedModelIndex = idx
        } else if modelPath != "default" && !modelPath.isEmpty {
            let name = URL(fileURLWithPath: modelPath).lastPathComponent
            modelPresets.append(AidaPresetItem(displayName: name, stateValue: modelPath))
            selectedModelIndex = modelPresets.count - 1
        }

        let cabPath = au.activeFilePath(slot: 1)
        if let idx = cabinetPresets.firstIndex(where: { $0.stateValue == cabPath }) {
            selectedCabinetIndex = idx
        } else if cabPath != "default" && !cabPath.isEmpty {
            let name = URL(fileURLWithPath: cabPath).lastPathComponent
            cabinetPresets.append(AidaPresetItem(displayName: name, stateValue: cabPath))
            selectedCabinetIndex = cabinetPresets.count - 1
        }
    }

    private static func scanPresets(for slot: AidaFileSlotKind) -> [AidaPresetItem] {
        var items = [AidaPresetItem(displayName: slot.defaultDisplayName, stateValue: "default")]
        let fm = FileManager.default
        let baseDir = fm.containerURL(
            forSecurityApplicationGroupIdentifier: AidaAudioUnit.appGroupIdentifier
        ) ?? fm.urls(for: .documentDirectory, in: .userDomainMask).first
        guard let dir = baseDir?.appendingPathComponent(slot.subdirectoryName, isDirectory: true),
              let urls = try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)
        else {
            return items
        }

        let sorted = urls
            .filter { slot.matchesExtension($0.pathExtension) }
            .sorted {
                $0.lastPathComponent.localizedCaseInsensitiveCompare($1.lastPathComponent) == .orderedAscending
            }
        for url in sorted {
            items.append(AidaPresetItem(displayName: url.lastPathComponent, stateValue: url.path))
        }
        return items
    }

    // MARK: - User Rig Persistence (`0..=75` + model/IR paths)

    public func saveCurrentRig(name: String) {
        let modelName = modelPresets.indices.contains(selectedModelIndex)
            ? modelPresets[selectedModelIndex].displayName
            : "default"
        let cabinetName = cabinetPresets.indices.contains(selectedCabinetIndex)
            ? cabinetPresets[selectedCabinetIndex].displayName
            : "default"
        let stateJson = audioUnit?.exportStateJsonString() ?? "{}"
        let rig = AidaUserRig(
            name: name,
            stateJson: stateJson,
            modelName: modelName,
            cabinetName: cabinetName,
            updatedAt: Date()
        )
        userRigs.insert(rig, at: 0)
        persistUserRigs()
    }

    public func loadUserRig(_ rig: AidaUserRig) {
        guard let au = audioUnit else { return }
        au.restoreStateJsonString(rig.stateJson)
        if let tree = parameterTree {
            for param in tree.allParameters {
                plainValues[UInt32(param.address)] = param.value
            }
        }
        syncSelectedFilePathsFromAudioUnit()
        pollMetersTick()
    }

    public func renameUserRig(id: UUID, newName: String) {
        guard let idx = userRigs.firstIndex(where: { $0.id == id }) else { return }
        userRigs[idx].name = newName
        userRigs[idx].updatedAt = Date()
        persistUserRigs()
    }

    public func deleteUserRig(id: UUID) {
        userRigs.removeAll { $0.id == id }
        persistUserRigs()
    }

    private func sharedDefaults() -> UserDefaults {
        UserDefaults(suiteName: AidaAudioUnit.appGroupIdentifier) ?? .standard
    }

    private func loadUserRigs() {
        guard let data = sharedDefaults().data(forKey: Self.userRigsDefaultsKey),
              let decoded = try? JSONDecoder().decode([AidaUserRig].self, from: data)
        else {
            return
        }
        userRigs = decoded
    }

    private func persistUserRigs() {
        guard let encoded = try? JSONEncoder().encode(userRigs) else { return }
        sharedDefaults().set(encoded, forKey: Self.userRigsDefaultsKey)
    }
}
