import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Distinguishes `.json`/`.aidax` Neural Amp Model, `.wav`/`.flac` Cabinet IR,
/// Drum MIDI/Sample/Kit, and Folder pickers for Recent/Default folder workflows.
public enum AidaFileSlotKind: Identifiable, Equatable, Hashable {
    case neuralModel
    case cabinetIR
    case drumMidi
    case drumSample(pad: Int)
    case drumKit
    case modelFolder
    case cabinetFolder

    public var id: String {
        switch self {
        case .neuralModel: return "neuralModel"
        case .cabinetIR: return "cabinetIR"
        case .drumMidi: return "drumMidi"
        case .drumSample(let pad): return "drumSample_\(pad)"
        case .drumKit: return "drumKit"
        case .modelFolder: return "modelFolder"
        case .cabinetFolder: return "cabinetFolder"
        }
    }

    public var subdirectoryName: String {
        switch self {
        case .neuralModel, .modelFolder: return "Models"
        case .cabinetIR, .cabinetFolder: return "Cabinets"
        case .drumMidi: return "DrumMIDI"
        case .drumSample: return "DrumSamples"
        case .drumKit: return "DrumKits"
        }
    }

    public var defaultDisplayName: String {
        switch self {
        case .neuralModel: return "tw40_california_clean.json"
        case .cabinetIR: return "V30-P2-audix-i5.wav"
        case .drumMidi: return "No MIDI"
        case .drumSample: return "Starter Sample"
        case .drumKit: return "AIDA-X Metal Starter"
        case .modelFolder: return "Models"
        case .cabinetFolder: return "Cabinets"
        }
    }

    public var isFolderPicker: Bool {
        switch self {
        case .modelFolder, .cabinetFolder: return true
        default: return false
        }
    }

    public var allowedContentTypes: [UTType] {
        switch self {
        case .neuralModel:
            var types: [UTType] = [.json, .data]
            if let aidax = UTType(filenameExtension: "aidax") {
                types.insert(aidax, at: 0)
            }
            if let nam = UTType(filenameExtension: "nam") {
                types.insert(nam, at: 0)
            }
            return types
        case .cabinetIR, .drumSample:
            var types: [UTType] = [.wav, .audio]
            if let flac = UTType(filenameExtension: "flac") {
                types.insert(flac, at: 1)
            }
            return types
        case .drumMidi:
            var types: [UTType] = [.midi]
            if let mid = UTType(filenameExtension: "mid") {
                types.append(mid)
            }
            if let midi = UTType(filenameExtension: "midi") {
                types.append(midi)
            }
            return types
        case .drumKit:
            var types: [UTType] = [.json]
            if let kit = UTType(filenameExtension: "aidax-kit") {
                types.append(kit)
            }
            return types
        case .modelFolder, .cabinetFolder:
            return [.folder]
        }
    }

    public func matchesExtension(_ ext: String) -> Bool {
        let lower = ext.lowercased()
        switch self {
        case .neuralModel, .modelFolder:
            return lower == "json" || lower == "aidax" || lower == "nam"
        case .cabinetIR, .cabinetFolder, .drumSample:
            return lower == "wav" || lower == "flac"
        case .drumMidi:
            return lower == "mid" || lower == "midi"
        case .drumKit:
            return lower == "json"
        }
    }
}

/// Persists security-scoped bookmarks for user-selected model/cabinet folders so Recent Folders
/// & Selectable Default Folder survive sandboxed iOS app relaunches.
public enum AidaFolderBookmarkStore {
    private static let defaultsKey = "aidadx_folder_bookmarks_v1"
    private static let lock = NSLock()
    nonisolated(unsafe) private static var activeScopedURLs: [String: URL] = [:]

    private static func sharedDefaults() -> UserDefaults {
        UserDefaults(suiteName: AidaAudioUnit.appGroupIdentifier) ?? .standard
    }

    public static func saveBookmark(for folderURL: URL) {
        let accessed = folderURL.startAccessingSecurityScopedResource()
        if accessed {
            lock.lock()
            if activeScopedURLs[folderURL.path] == nil {
                activeScopedURLs[folderURL.path] = folderURL
            } else {
                folderURL.stopAccessingSecurityScopedResource()
            }
            lock.unlock()
        }
        guard let data = try? folderURL.bookmarkData(
            options: [],
            includingResourceValuesForKeys: nil,
            relativeTo: nil
        ) else {
            return
        }
        var dict = sharedDefaults().dictionary(forKey: defaultsKey) as? [String: Data] ?? [:]
        dict[folderURL.path] = data
        sharedDefaults().set(dict, forKey: defaultsKey)
    }

    /// Resolves a previously bookmarked folder URL and retains security-scoped access for the
    /// lifetime of the active/recent folder so background Rust `FileLoader` reads succeed on
    /// sandboxed iOS devices.
    @discardableResult
    public static func retainAccess(forPathOrBookmark path: String) -> URL {
        lock.lock()
        if let existing = activeScopedURLs[path] {
            lock.unlock()
            return existing
        }
        lock.unlock()

        let dict = sharedDefaults().dictionary(forKey: defaultsKey) as? [String: Data] ?? [:]
        let candidate: URL
        if let data = dict[path] {
            var isStale = false
            if let resolved = try? URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &isStale
            ) {
                candidate = resolved
                if isStale {
                    saveBookmark(for: resolved)
                }
            } else {
                candidate = URL(fileURLWithPath: path, isDirectory: true)
            }
        } else {
            candidate = URL(fileURLWithPath: path, isDirectory: true)
        }

        if candidate.startAccessingSecurityScopedResource() {
            lock.lock()
            if activeScopedURLs[path] == nil {
                activeScopedURLs[path] = candidate
            } else {
                candidate.stopAccessingSecurityScopedResource()
            }
            lock.unlock()
        }
        return candidate
    }

    /// Releases retained security-scoped access for `path` (e.g. when a default folder is cleared).
    public static func releaseAccess(forPath path: String) {
        lock.lock()
        let removed = activeScopedURLs.removeValue(forKey: path)
        lock.unlock()
        removed?.stopAccessingSecurityScopedResource()
    }

    /// Resolves a previously bookmarked folder URL while retaining security-scoped access in
    /// `activeScopedURLs` (`didStartAccess` is `false` so callers never stop access prematurely).
    public static func resolveFolder(path: String) -> (url: URL, didStartAccess: Bool) {
        (retainAccess(forPathOrBookmark: path), false)
    }
}

/// Native iOS `UIDocumentPickerViewController` wrapper importing `.json`/`.aidax` models,
/// `.wav`/`.flac` IRs, `.mid` drum grooves, `.wav`/`.flac` drum samples, `.aidax-kit.json` kits,
/// or security-scoped folders into the shared App Group / Documents container (`TICKET-011`).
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
        let picker: UIDocumentPickerViewController
        if slot.isFolderPicker {
            picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        } else {
            picker = UIDocumentPickerViewController(
                forOpeningContentTypes: slot.allowedContentTypes,
                asCopy: true
            )
        }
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
            if slot.isFolderPicker {
                AidaFolderBookmarkStore.saveBookmark(for: sourceURL)
                onPickedURL(sourceURL)
                return
            }
            let persisted = Self.copyIntoPresetContainer(sourceURL: sourceURL, slot: slot) ?? sourceURL
            onPickedURL(persisted)
        }

        public func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
            onCancel()
        }

        /// Returns the shared App Group (or Documents) subdirectory URL for `slot`.
        public static func containerDirectory(for slot: AidaFileSlotKind) -> URL? {
            let fm = FileManager.default
            let baseDir = fm.containerURL(
                forSecurityApplicationGroupIdentifier: AidaAudioUnit.appGroupIdentifier
            ) ?? fm.urls(for: .documentDirectory, in: .userDomainMask).first
            return baseDir?.appendingPathComponent(slot.subdirectoryName, isDirectory: true)
        }

        /// Copies the picked temporary document into the persistent App Group (or Documents)
        /// directory so both Standalone and AUv3 `fullState` reloads retain read access.
        public static func copyIntoPresetContainer(sourceURL: URL, slot: AidaFileSlotKind) -> URL? {
            guard !slot.isFolderPicker else { return sourceURL }
            let fm = FileManager.default
            guard let targetDir = containerDirectory(for: slot) else { return nil }
            let accessed = sourceURL.startAccessingSecurityScopedResource()
            defer {
                if accessed {
                    sourceURL.stopAccessingSecurityScopedResource()
                }
            }

            do {
                try fm.createDirectory(at: targetDir, withIntermediateDirectories: true)
                let dst: URL
                if case .drumSample(let pad) = slot {
                    let padDir = targetDir.appendingPathComponent("pad_\(pad)", isDirectory: true)
                    try fm.createDirectory(at: padDir, withIntermediateDirectories: true)
                    dst = padDir.appendingPathComponent(sourceURL.lastPathComponent)
                } else {
                    dst = targetDir.appendingPathComponent(sourceURL.lastPathComponent)
                }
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
