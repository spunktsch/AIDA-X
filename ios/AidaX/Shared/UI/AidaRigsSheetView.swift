import SwiftUI

/// Rigs, saved user presets (`0..=75` + model/IR paths), and `.aidax`/`.json`/`.wav`/`.flac`
/// document import sheet (`TICKET-042`).
public struct AidaRigsSheetView: View {
    @ObservedObject var viewModel: AidaViewModel
    let onDismiss: () -> Void

    @State private var selectedTab: Int = 0
    @State private var searchText: String = ""
    @State private var newRigName: String = ""
    @State private var renameTarget: AidaUserRig?
    @State private var renameDraft: String = ""

    public init(viewModel: AidaViewModel, onDismiss: @escaping () -> Void) {
        self.viewModel = viewModel
        self.onDismiss = onDismiss
    }

    private var normalizedQuery: String {
        searchText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var filteredUserRigs: [AidaUserRig] {
        let q = normalizedQuery
        guard !q.isEmpty else { return viewModel.userRigs }
        return viewModel.userRigs.filter {
            $0.name.localizedCaseInsensitiveContains(q)
                || $0.modelName.localizedCaseInsensitiveContains(q)
                || $0.cabinetName.localizedCaseInsensitiveContains(q)
        }
    }

    private var filteredModelPresets: [(Int, AidaPresetItem)] {
        let enumerated = Array(viewModel.modelPresets.enumerated())
        let q = normalizedQuery
        guard !q.isEmpty else { return enumerated }
        return enumerated.filter { $0.element.displayName.localizedCaseInsensitiveContains(q) }
    }

    private var filteredCabinetPresets: [(Int, AidaPresetItem)] {
        let enumerated = Array(viewModel.cabinetPresets.enumerated())
        let q = normalizedQuery
        guard !q.isEmpty else { return enumerated }
        return enumerated.filter { $0.element.displayName.localizedCaseInsensitiveContains(q) }
    }

    public var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                // Segmented 3-Tab Picker: RIGS (0) | AMPS (1) | CABS (2)
                HStack(spacing: 6) {
                    rigsTabButton(title: "RIGS", count: viewModel.userRigs.count, tag: 0)
                    rigsTabButton(title: "AMPS", count: viewModel.modelPresets.count, tag: 1)
                    rigsTabButton(title: "CABS", count: viewModel.cabinetPresets.count, tag: 2)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 8)
                .background(AidaTheme.headerCharcoal)
                .overlay(alignment: .bottom) {
                    Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                }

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

                    if selectedTab == 0 {
                        rigsTabSections
                            .listRowBackground(AidaTheme.footerCharcoal)
                    } else if selectedTab == 1 {
                        ampsTabSections
                            .listRowBackground(AidaTheme.footerCharcoal)
                    } else {
                        cabsTabSections
                            .listRowBackground(AidaTheme.footerCharcoal)
                    }
                }
                .scrollContentBackground(.hidden)
            }
            .background(AidaTheme.stageObsidian)
            .navigationTitle("Rigs & Presets")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(
                text: $searchText,
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Search rigs, .nam, IRs..."
            )
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        onDismiss()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 30, height: 30)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .accessibilityLabel("Close")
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

    private func rigsTabButton(title: String, count: Int, tag: Int) -> some View {
        let active = selectedTab == tag
        return Button {
            selectedTab = tag
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: 4) {
                Text(title)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .tracking(0.6)
                Text("\(count)")
                    .font(AidaTheme.monoReadoutFont(10, weight: .semibold))
                    .foregroundStyle(active ? AidaTheme.acidLimeFocus.opacity(0.85) : AidaTheme.silkscreenDim)
            }
            .foregroundStyle(active ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
            .frame(maxWidth: .infinity, minHeight: 34)
            .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 7))
            .overlay(
                RoundedRectangle(cornerRadius: 7)
                    .strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private var rigsTabSections: some View {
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
        Section("User Rigs") {
            if filteredUserRigs.isEmpty {
                Text(normalizedQuery.isEmpty ? "No saved rigs yet — save your current tone above." : "No rigs matching \"\(normalizedQuery)\"")
                    .font(AidaTheme.monoReadoutFont(11.5))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .frame(minHeight: 40)
            } else {
                ForEach(filteredUserRigs) { rig in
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
    }

    @ViewBuilder
    private var ampsTabSections: some View {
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

            if filteredModelPresets.isEmpty {
                Text("No amp models matching \"\(normalizedQuery)\"")
                    .font(AidaTheme.monoReadoutFont(11.5))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .frame(minHeight: 40)
            } else {
                ForEach(filteredModelPresets, id: \.1.id) { idx, item in
                    Button {
                        viewModel.selectModelPreset(at: idx)
                        AidaHaptics.lightTap()
                    } label: {
                        HStack(spacing: 8) {
                            Text(item.displayName)
                                .font(AidaTheme.monoReadoutFont(12))
                                .foregroundStyle(idx == viewModel.selectedModelIndex ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer(minLength: 4)
                            formatPill(for: item.displayName)
                            if idx == viewModel.selectedModelIndex {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 12, weight: .bold))
                                    .foregroundStyle(AidaTheme.acidLimeFocus)
                            }
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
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
    }

    @ViewBuilder
    private var cabsTabSections: some View {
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

            if filteredCabinetPresets.isEmpty {
                Text("No cabinet IRs matching \"\(normalizedQuery)\"")
                    .font(AidaTheme.monoReadoutFont(11.5))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .frame(minHeight: 40)
            } else {
                ForEach(filteredCabinetPresets, id: \.1.id) { idx, item in
                    Button {
                        viewModel.selectCabinetPreset(at: idx)
                        AidaHaptics.lightTap()
                    } label: {
                        HStack(spacing: 8) {
                            Text(item.displayName)
                                .font(AidaTheme.monoReadoutFont(12))
                                .foregroundStyle(idx == viewModel.selectedCabinetIndex ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer(minLength: 4)
                            formatPill(for: item.displayName)
                            if idx == viewModel.selectedCabinetIndex {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 12, weight: .bold))
                                    .foregroundStyle(AidaTheme.acidLimeFocus)
                            }
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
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

    @ViewBuilder
    private func formatPill(for filename: String) -> some View {
        let ext = URL(fileURLWithPath: filename).pathExtension.lowercased()
        if !ext.isEmpty {
            let (label, color): (String, Color) = {
                switch ext {
                case "nam": return (".NAM", AidaTheme.acidLimeFocus)
                case "aidax": return (".AIDAX", AidaTheme.silkscreenBrass)
                case "json": return (".JSON", AidaTheme.silkscreenBrass)
                case "wav": return (".WAV", AidaTheme.freezeCyan)
                case "flac": return (".FLAC", AidaTheme.acidLime)
                default: return (".\(ext.uppercased())", AidaTheme.silkscreenMuted)
                }
            }()
            Text(label)
                .font(AidaTheme.monoReadoutFont(9.5, weight: .bold))
                .foregroundStyle(color)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(color.opacity(0.14), in: Capsule())
                .overlay(Capsule().strokeBorder(color.opacity(0.45), lineWidth: 0.75))
                .fixedSize()
        }
    }
}
