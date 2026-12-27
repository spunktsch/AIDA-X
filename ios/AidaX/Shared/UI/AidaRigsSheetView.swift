import SwiftUI

/// Rigs, saved user presets (`0..=75` + model/IR paths), and `.aidax`/`.json`/`.wav`/`.flac`
/// document import sheet (`TICKET-042`).
public struct AidaRigsSheetView: View {
    @ObservedObject var viewModel: AidaViewModel
    let onDismiss: () -> Void

    @State private var newRigName: String = ""
    @State private var renameTarget: AidaUserRig?
    @State private var renameDraft: String = ""

    public init(viewModel: AidaViewModel, onDismiss: @escaping () -> Void) {
        self.viewModel = viewModel
        self.onDismiss = onDismiss
    }

    public var body: some View {
        NavigationStack {
            List {
                if viewModel.modelErrorBanner != nil || viewModel.cabinetErrorBanner != nil || viewModel.loaderErrorBanner != nil {
                    Section("Load Errors") {
                        if let mErr = viewModel.modelErrorBanner {
                            Text("AMP: \(mErr)")
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.meterRed)
                        }
                        if let cErr = viewModel.cabinetErrorBanner {
                            Text("CAB: \(cErr)")
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.meterRed)
                        }
                        if viewModel.modelErrorBanner == nil && viewModel.cabinetErrorBanner == nil,
                           let err = viewModel.loaderErrorBanner {
                            Text(err)
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.meterRed)
                        }
                    }
                }

                // Save Current Rig
                Section("Save Current Rig") {
                    HStack(spacing: 8) {
                        TextField("Rig name (e.g. 5150 Lead)", text: $newRigName)
                            .font(AidaTheme.silkscreenFont(13, weight: .regular))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .textInputAutocapitalization(.words)
                        Button("Save") {
                            let trimmed = newRigName.trimmingCharacters(in: .whitespacesAndNewlines)
                            let name = trimmed.isEmpty ? viewModel.activeRigDisplayName : trimmed
                            viewModel.saveCurrentRig(name: name)
                            newRigName = ""
                            AidaHaptics.successLock()
                        }
                        .font(AidaTheme.silkscreenFont(12, weight: .bold))
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                        .frame(minWidth: 56, minHeight: 44)
                    }
                }

                // Saved User Rigs (load, rename, delete)
                if !viewModel.userRigs.isEmpty {
                    Section("User Rigs") {
                        ForEach(viewModel.userRigs) { rig in
                            Button {
                                viewModel.loadUserRig(rig)
                                AidaHaptics.lightTap()
                                onDismiss()
                            } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(rig.name)
                                        .font(AidaTheme.silkscreenFont(13, weight: .bold))
                                        .foregroundStyle(AidaTheme.silkscreenIvory)
                                    Text("\(rig.modelName) · \(rig.cabinetName)")
                                        .font(AidaTheme.monoReadoutFont(11))
                                        .foregroundStyle(AidaTheme.silkscreenMuted)
                                        .lineLimit(1)
                                }
                                .frame(minHeight: 44)
                            }
                            .swipeActions(edge: .trailing) {
                                Button(role: .destructive) {
                                    viewModel.deleteUserRig(id: rig.id)
                                } label: {
                                    Label("Delete", systemImage: "trash")
                                }
                                Button {
                                    renameTarget = rig
                                    renameDraft = rig.name
                                } label: {
                                    Label("Rename", systemImage: "pencil")
                                }
                                .tint(AidaTheme.warnAmber)
                            }
                        }
                    }
                }

                // Neural Amp Models
                Section("Neural Amp Model (.aidax / .nam / .json)") {
                    if !viewModel.recentModelDirs.isEmpty || viewModel.defaultModelDir != nil {
                        DisclosureGroup("Recent Folders (\(viewModel.recentModelDirs.count))") {
                            ForEach(viewModel.recentModelDirs, id: \.self) { dir in
                                let isDef = (viewModel.defaultModelDir == dir)
                                Button {
                                    viewModel.selectRecentModelFolder(dir)
                                    AidaHaptics.lightTap()
                                } label: {
                                    HStack {
                                        Text(URL(fileURLWithPath: dir).lastPathComponent)
                                            .font(AidaTheme.monoReadoutFont(12))
                                            .foregroundStyle(isDef ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                                        Spacer()
                                        if isDef {
                                            Text("★ DEFAULT")
                                                .font(AidaTheme.silkscreenFont(10, weight: .bold))
                                                .foregroundStyle(AidaTheme.acidLimeFocus)
                                        }
                                    }
                                    .frame(minHeight: 40)
                                }
                            }
                            if viewModel.defaultModelDir != nil {
                                Button(role: .destructive) {
                                    viewModel.clearDefaultModelFolder()
                                } label: {
                                    Label("Clear Default Model Folder", systemImage: "xmark.circle")
                                }
                            }
                        }
                        .tint(AidaTheme.acidLimeFocus)
                    }

                    ForEach(Array(viewModel.modelPresets.enumerated()), id: \.element.id) { idx, item in
                        Button {
                            viewModel.selectModelPreset(at: idx)
                            AidaHaptics.lightTap()
                            onDismiss()
                        } label: {
                            HStack {
                                Text(item.displayName)
                                    .font(AidaTheme.monoReadoutFont(12))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                    .lineLimit(1)
                                Spacer()
                                if idx == viewModel.selectedModelIndex {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(AidaTheme.acidLimeFocus)
                                }
                            }
                            .frame(minHeight: 44)
                        }
                    }
                    Button {
                        viewModel.pendingDocumentPicker = .neuralModel
                        onDismiss()
                    } label: {
                        Label("Import Amp Model (.aidax / .nam / .json)", systemImage: "plus.circle")
                            .foregroundStyle(AidaTheme.acidLime)
                            .frame(minHeight: 44)
                    }
                    Button {
                        viewModel.pendingDocumentPicker = .modelFolder
                        onDismiss()
                    } label: {
                        Label("Select Default Model Folder...", systemImage: "folder.badge.plus")
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                            .frame(minHeight: 44)
                    }
                }

                // Cabinet IRs
                Section("Cabinet IR (.wav / .flac)") {
                    if !viewModel.recentCabinetDirs.isEmpty || viewModel.defaultCabinetDir != nil {
                        DisclosureGroup("Recent Folders (\(viewModel.recentCabinetDirs.count))") {
                            ForEach(viewModel.recentCabinetDirs, id: \.self) { dir in
                                let isDef = (viewModel.defaultCabinetDir == dir)
                                Button {
                                    viewModel.selectRecentCabinetFolder(dir)
                                    AidaHaptics.lightTap()
                                } label: {
                                    HStack {
                                        Text(URL(fileURLWithPath: dir).lastPathComponent)
                                            .font(AidaTheme.monoReadoutFont(12))
                                            .foregroundStyle(isDef ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                                        Spacer()
                                        if isDef {
                                            Text("★ DEFAULT")
                                                .font(AidaTheme.silkscreenFont(10, weight: .bold))
                                                .foregroundStyle(AidaTheme.acidLimeFocus)
                                        }
                                    }
                                    .frame(minHeight: 40)
                                }
                            }
                            if viewModel.defaultCabinetDir != nil {
                                Button(role: .destructive) {
                                    viewModel.clearDefaultCabinetFolder()
                                } label: {
                                    Label("Clear Default Cabinet Folder", systemImage: "xmark.circle")
                                }
                            }
                        }
                        .tint(AidaTheme.acidLimeFocus)
                    }

                    ForEach(Array(viewModel.cabinetPresets.enumerated()), id: \.element.id) { idx, item in
                        Button {
                            viewModel.selectCabinetPreset(at: idx)
                            AidaHaptics.lightTap()
                        } label: {
                            HStack {
                                Text(item.displayName)
                                    .font(AidaTheme.monoReadoutFont(12))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                    .lineLimit(1)
                                Spacer()
                                if idx == viewModel.selectedCabinetIndex {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(AidaTheme.acidLimeFocus)
                                }
                            }
                            .frame(minHeight: 44)
                        }
                    }
                    Button {
                        viewModel.pendingDocumentPicker = .cabinetIR
                        onDismiss()
                    } label: {
                        Label("Import Cabinet IR (.wav / .flac)", systemImage: "plus.circle")
                            .foregroundStyle(AidaTheme.acidLime)
                            .frame(minHeight: 44)
                    }
                    Button {
                        viewModel.pendingDocumentPicker = .cabinetFolder
                        onDismiss()
                    } label: {
                        Label("Select Default Cabinet Folder...", systemImage: "folder.badge.plus")
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                            .frame(minHeight: 44)
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .background(AidaTheme.stageObsidian)
            .navigationTitle("Rigs & Presets")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { onDismiss() }
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                }
            }
            .alert("Rename Rig", isPresented: Binding(
                get: { renameTarget != nil },
                set: { if !$0 { renameTarget = nil } }
            )) {
                TextField("New name", text: $renameDraft)
                Button("Cancel", role: .cancel) { renameTarget = nil }
                Button("Save") {
                    if let target = renameTarget {
                        let cleaned = renameDraft.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !cleaned.isEmpty {
                            viewModel.renameUserRig(id: target.id, newName: cleaned)
                        }
                    }
                    renameTarget = nil
                }
            }
        }
    }
}
