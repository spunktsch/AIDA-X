import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Distinguishes `.json` Neural Amp Model vs `.wav` / `.flac` Cabinet IR document pickers.
public enum AidaFileSlotKind: Identifiable {
    case neuralModel
    case cabinetIR

    public var id: String {
        switch self {
        case .neuralModel: return "neuralModel"
        case .cabinetIR: return "cabinetIR"
        }
    }

    public var subdirectoryName: String {
        switch self {
        case .neuralModel: return "Models"
        case .cabinetIR: return "Cabinets"
        }
    }

    public var defaultDisplayName: String {
        switch self {
        case .neuralModel: return "tw40_california_clean.json"
        case .cabinetIR: return "V30-P2-audix-i5.wav"
        }
    }

    public var allowedContentTypes: [UTType] {
        switch self {
        case .neuralModel:
            var types: [UTType] = [.json]
            if let aidax = UTType(filenameExtension: "aidax") {
                types.append(aidax)
            }
            return types
        case .cabinetIR:
            var types: [UTType] = [.wav, .audio]
            if let flac = UTType(filenameExtension: "flac") {
                types.insert(flac, at: 1)
            }
            return types
        }
    }

    public func matchesExtension(_ ext: String) -> Bool {
        let lower = ext.lowercased()
        switch self {
        case .neuralModel:
            return lower == "json" || lower == "aidax"
        case .cabinetIR:
            return lower == "wav" || lower == "flac"
        }
    }
}

/// Native iOS `UIDocumentPickerViewController` wrapper importing `.json` models and `.wav`/`.flac`
/// IRs (`asCopy: true`) into the shared App Group / Documents preset directory (`TICKET-011`).
public struct AidaDocumentPicker: UIViewControllerRepresentable {
    public let slot: AidaFileSlotKind
    public let onPickedURL: (URL) -> Void
    public let onCancel: () -> Void

    public init(
        slot: AidaFileSlotKind,
        onPickedURL: @escaping (URL) -> Void,
        onCancel: @escaping () -> Void = {}
    ) {
        self.slot = slot
        self.onPickedURL = onPickedURL
        self.onCancel = onCancel
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(slot: slot, onPickedURL: onPickedURL, onCancel: onCancel)
    }

    public func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker = UIDocumentPickerViewController(
            forOpeningContentTypes: slot.allowedContentTypes,
            asCopy: true
        )
        picker.allowsMultipleSelection = false
        picker.delegate = context.coordinator
        return picker
    }

    public func updateUIViewController(
        _ uiViewController: UIDocumentPickerViewController,
        context: Context
    ) {}

    public final class Coordinator: NSObject, UIDocumentPickerDelegate {
        private let slot: AidaFileSlotKind
        private let onPickedURL: (URL) -> Void
        private let onCancel: () -> Void

        init(
            slot: AidaFileSlotKind,
            onPickedURL: @escaping (URL) -> Void,
            onCancel: @escaping () -> Void
        ) {
            self.slot = slot
            self.onPickedURL = onPickedURL
            self.onCancel = onCancel
        }

        public func documentPicker(
            _ controller: UIDocumentPickerViewController,
            didPickDocumentsAt urls: [URL]
        ) {
            guard let sourceURL = urls.first else {
                onCancel()
                return
            }
            let persisted = Self.copyIntoPresetContainer(sourceURL: sourceURL, slot: slot) ?? sourceURL
            onPickedURL(persisted)
        }

        public func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
            onCancel()
        }

        /// Copies the picked temporary document into the persistent App Group (or Documents)
        /// directory so both Standalone and AUv3 `fullState` reloads retain read access.
        public static func copyIntoPresetContainer(sourceURL: URL, slot: AidaFileSlotKind) -> URL? {
            let fm = FileManager.default
            let baseDir = fm.containerURL(
                forSecurityApplicationGroupIdentifier: AidaAudioUnit.appGroupIdentifier
            ) ?? fm.urls(for: .documentDirectory, in: .userDomainMask).first
            guard let baseDir else { return nil }

            let targetDir = baseDir.appendingPathComponent(slot.subdirectoryName, isDirectory: true)
            do {
                try fm.createDirectory(at: targetDir, withIntermediateDirectories: true)
                let dst = targetDir.appendingPathComponent(sourceURL.lastPathComponent)
                if fm.fileExists(atPath: dst.path) {
                    try fm.removeItem(at: dst)
                }
                try fm.copyItem(at: sourceURL, to: dst)
                return dst
            } catch {
                return nil
            }
        }
    }
}
