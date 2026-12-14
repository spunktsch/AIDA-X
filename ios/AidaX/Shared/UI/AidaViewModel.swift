import AudioToolbox
import Combine
import Foundation
import SwiftUI

/// Selectable preset item in the top/stacked `.json` Neural Model or `.wav`/`.flac` Cabinet IR slot.
public struct AidaPresetItem: Identifiable, Equatable {
    public let displayName: String
    public let stateValue: String
    public var id: String { stateValue }
}

/// Canonical parameter address enum matching `aidadx_core::pipeline::ParameterIndex` (`0..=20`).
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

/// Reactive SwiftUI view-model shared identically between `AidaXApp` (Standalone) and
/// `AidaXAUv3` (`AUViewController`), binding `AUParameterTree`, 60 fps `MeterBallistics`,
/// `ModelInputSize` locking, and `UIDocumentPickerViewController` preset slots (`TICKET-011`).
@MainActor
public final class AidaViewModel: ObservableObject {
    @Published public private(set) var plainValues: [UInt32: Float] = [:]
    @Published public private(set) var specsByAddress: [UInt32: AidaBridgedParamSpec] = [:]
    @Published public private(set) var meterSnapshot = AidaIosMeterSnapshot()

    @Published public private(set) var modelPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
    ]
    @Published public private(set) var selectedModelIndex: Int = 0

    @Published public private(set) var cabinetPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")
    ]
    @Published public private(set) var selectedCabinetIndex: Int = 0

    @Published public var activeDocumentPicker: AidaFileSlotKind?
    @Published public var showFineTuneSheet: Bool = false
    @Published public var showAudioSettingsSheet: Bool = false
    @Published public private(set) var loaderErrorBanner: String?

    private weak var audioUnit: AidaAudioUnit?
    private var parameterTree: AUParameterTree?
    private var observerToken: AUParameterObserverToken?

    public init(audioUnit: AidaAudioUnit? = nil) {
        AidaTheme.registerBundledFontsIfNeeded()
        for spec in AidaParameterTreeBuilder.introspectAllParameters() {
            specsByAddress[UInt32(spec.address)] = spec
            if !spec.isOutput {
                plainValues[UInt32(spec.address)] = spec.defaultValue
            }
        }
        refreshStoredPresets()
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

    // MARK: - 60 fps Display-Rate Meter & Lock Polling (`TimelineView`)

    public func pollMetersTick() {
        guard let au = audioUnit else { return }
        meterSnapshot = au.pollMeters()
        if let err = au.lastLoaderError() {
            loaderErrorBanner = err
        }
    }

    // MARK: - Parameter Reading, Editing, Double-Tap Reset, & Locking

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

    public func plainValue(_ addr: AidaParamAddr) -> Float {
        if let v = plainValues[addr.rawValue] {
            return v
        }
        return specsByAddress[addr.rawValue]?.defaultValue ?? 0.0
    }

    public func normalizedValue(_ addr: AidaParamAddr) -> Double {
        Double(aidadx_ios_plain_to_normalized(addr.rawValue, plainValue(addr)))
    }

    public func setNormalizedValue(_ addr: AidaParamAddr, normalized: Double) {
        guard !isLocked(addr) else { return }
        let clamped = Float(min(max(normalized, 0.0), 1.0))
        let plain = aidadx_ios_normalized_to_plain(addr.rawValue, clamped)
        setPlainValue(addr, plain: plain)
    }

    public func setPlainValue(_ addr: AidaParamAddr, plain: Float) {
        guard !isLocked(addr) else { return }
        plainValues[addr.rawValue] = plain
        if let param = parameterTree?.parameter(withAddress: AUParameterAddress(addr.rawValue)) {
            if let token = observerToken {
                param.setValue(plain, originator: token)
            } else {
                param.value = plain
            }
        }
    }

    public func toggleSwitch(_ addr: AidaParamAddr) {
        let next: Float = plainValue(addr) > 0.5 ? 0.0 : 1.0
        setPlainValue(addr, plain: next)
    }

    public func resetToDefault(_ addr: AidaParamAddr) {
        guard !isLocked(addr), let spec = specsByAddress[addr.rawValue] else { return }
        setPlainValue(addr, plain: spec.defaultValue)
    }

    public func resetAllParameters() {
        for addr in AidaParamAddr.allCases {
            if let spec = specsByAddress[addr.rawValue] {
                setPlainValue(addr, plain: spec.defaultValue)
            }
        }
    }

    public func formattedReadout(_ addr: AidaParamAddr) -> String {
        if isLocked(addr) {
            return "LOCKED"
        }
        return AidaParameterTreeBuilder.formatValue(
            address: addr.rawValue,
            plainValue: plainValue(addr)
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
        selectedModelIndex = index
        _ = audioUnit?.loadModel(pathOrDefault: modelPresets[index].stateValue)
    }

    public func selectCabinetPreset(at index: Int) {
        guard cabinetPresets.indices.contains(index) else { return }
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
}
