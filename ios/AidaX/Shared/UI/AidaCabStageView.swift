import SwiftUI

/// Compact iOS Cabinet IR stage (`CABSIMBYPASS = 16`, `.wav`/`.flac` switcher & import, `TICKET-041`).
/// Spatial IR Grid (`axis_mask` / 2-mic blend) is intentionally excluded from compact iOS v1.
public struct AidaCabStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let isCompact: Bool
    let embedded: Bool

    public init(viewModel: AidaViewModel, isCompact: Bool, embedded: Bool = false) {
        self.viewModel = viewModel
        self.isCompact = isCompact
        self.embedded = embedded
    }

    public var body: some View {
        let bypassed = viewModel.isBlockBypassed(.cab)
        let presets = viewModel.cabinetPresets
        let selectedIdx = viewModel.selectedCabinetIndex
        let activeItem = presets.indices.contains(selectedIdx)
            ? presets[selectedIdx]
            : AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")
        let recentDirs = viewModel.recentCabinetDirs
        let defaultDir = viewModel.defaultCabinetDir

        let content = VStack(spacing: 10) {
            if !embedded {
                AidaBlockStageHeader(viewModel: viewModel, block: .cab)
            }

            // Cabinet Stepper Row with direct IR dropdown menu
            HStack(spacing: 4) {
                Button {
                    viewModel.stepPreset(slot: .cabinetIR, delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 14, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous cabinet IR")

                Menu {
                    if !recentDirs.isEmpty || defaultDir != nil {
                        Section("Recent Folders (\(recentDirs.count))") {
                            ForEach(recentDirs, id: \.self) { dir in
                                let isDef = (defaultDir == dir)
                                let folderName = URL(fileURLWithPath: dir).lastPathComponent
                                Button {
                                    viewModel.selectRecentCabinetFolder(dir)
                                    AidaHaptics.lightTap()
                                } label: {
                                    Text(isDef ? "\(folderName) (Default)" : folderName)
                                }
                            }
                        }
                    }

                    Section("Cabinet IRs") {
                        ForEach(Array(presets.enumerated()), id: \.element.id) { idx, item in
                            Button {
                                viewModel.selectCabinetPreset(at: idx)
                                AidaHaptics.lightTap()
                            } label: {
                                HStack {
                                    Text(item.displayName)
                                    if idx == selectedIdx {
                                        Image(systemName: "checkmark")
                                    }
                                }
                            }
                        }
                    }
                } label: {
                    VStack(spacing: 2) {
                        HStack(spacing: 5) {
                            Text(activeItem.displayName)
                                .font(AidaTheme.monoReadoutFont(12, weight: .semibold))
                                .foregroundStyle(
                                    viewModel.cabinetErrorBanner != nil
                                        ? AidaTheme.meterRed
                                        : (bypassed ? AidaTheme.silkscreenDim : AidaTheme.silkscreenIvory)
                                )
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Image(systemName: "chevron.up.chevron.down")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(AidaTheme.silkscreenBrass)
                        }
                        Text(viewModel.cabinetErrorBanner ?? "\(viewModel.hostAudioStatusText) · Two-Stage FFT · 15 ms Crossfade")
                            .font(AidaTheme.monoReadoutFont(11))
                            .foregroundStyle(viewModel.cabinetErrorBanner != nil ? AidaTheme.meterRed : AidaTheme.silkscreenMuted)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Button {
                    viewModel.stepPreset(slot: .cabinetIR, delta: 1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 14, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next cabinet IR")
            }
            .padding(.horizontal, 4)
            .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            // Quick-Pick Cabinet IR Strip
            if !presets.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(Array(presets.enumerated()), id: \.element.id) { idx, item in
                            let isSelected = (idx == selectedIdx)
                            Button {
                                viewModel.selectCabinetPreset(at: idx)
                                AidaHaptics.lightTap()
                            } label: {
                                Text(item.displayName)
                                    .font(AidaTheme.monoReadoutFont(11, weight: isSelected ? .bold : .medium))
                                    .foregroundStyle(
                                        isSelected
                                            ? (bypassed ? AidaTheme.silkscreenDim : AidaTheme.acidLimeFocus)
                                            : AidaTheme.silkscreenMuted
                                    )
                                    .lineLimit(1)
                                    .padding(.horizontal, 10)
                                    .frame(minHeight: 32)
                                    .background(
                                        isSelected ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                                        in: Capsule()
                                    )
                                    .overlay(
                                        Capsule()
                                            .strokeBorder(
                                                isSelected
                                                    ? (bypassed ? AidaTheme.slotBorder : AidaTheme.acidLimeFocus)
                                                    : AidaTheme.slotBorder,
                                                lineWidth: 1
                                            )
                                    )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.vertical, 1)
                }
            }

            // Recent Cabinet Folders (when available)
            if !recentDirs.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("FOLDERS")
                            .font(AidaTheme.silkscreenFont(10, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        ForEach(recentDirs, id: \.self) { dir in
                            let isDef = (defaultDir == dir)
                            let folderName = URL(fileURLWithPath: dir).lastPathComponent
                            Button {
                                viewModel.selectRecentCabinetFolder(dir)
                                AidaHaptics.lightTap()
                            } label: {
                                Label(folderName, systemImage: isDef ? "folder.fill" : "folder")
                                    .font(AidaTheme.silkscreenFont(10.5, weight: .semibold))
                                    .foregroundStyle(isDef ? AidaTheme.silkscreenBrass : AidaTheme.silkscreenIvory)
                                    .lineLimit(1)
                                    .padding(.horizontal, 9)
                                    .frame(minHeight: 28)
                                    .background(AidaTheme.pillSurface, in: Capsule())
                                    .overlay(Capsule().strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.vertical, 1)
                }
            }

            Button {
                viewModel.activeDocumentPicker = .cabinetIR
                AidaHaptics.lightTap()
            } label: {
                Label("Import Cabinet IR (.wav / .flac)", systemImage: "square.and.arrow.down")
                    .font(AidaTheme.silkscreenFont(12, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .frame(maxWidth: .infinity, minHeight: 42)
                    .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
            }
            .buttonStyle(.plain)
        }

        if embedded {
            content
                .padding(isCompact ? 8 : 10)
        } else {
            content
                .padding(isCompact ? 10 : 14)
                .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
                .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
        }
    }
}
