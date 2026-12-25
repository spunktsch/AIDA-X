import SwiftUI

/// Compact iOS Cabinet IR stage (`CABSIMBYPASS = 16`, `.wav`/`.flac` switcher & import, `TICKET-041`).
/// Spatial IR Grid (`axis_mask` / 2-mic blend) is intentionally excluded from compact iOS v1.
public struct AidaCabStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let isCompact: Bool

    public init(viewModel: AidaViewModel, isCompact: Bool) {
        self.viewModel = viewModel
        self.isCompact = isCompact
    }

    public var body: some View {
        let bypassed = viewModel.isBlockBypassed(.cab)
        let activeItem = viewModel.cabinetPresets.indices.contains(viewModel.selectedCabinetIndex)
            ? viewModel.cabinetPresets[viewModel.selectedCabinetIndex]
            : AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")

        VStack(spacing: 12) {
            AidaBlockStageHeader(viewModel: viewModel, block: .cab)

            // Stylized Impulse-Response Trace
            Canvas { context, size in
                let midY = size.height * 0.5
                var axis = Path()
                axis.move(to: CGPoint(x: 0, y: midY))
                axis.addLine(to: CGPoint(x: size.width, y: midY))
                context.stroke(axis, with: .color(AidaTheme.slotBorder.opacity(0.6)), lineWidth: 1)

                let samples: [CGFloat] = [0, 0, 0.82, -0.78, 0.62, -0.52, 0.36, -0.30, 0.22, -0.16, 0.12, -0.08, 0.05, -0.03, 0.01, 0, 0]
                var trace = Path()
                for (idx, amp) in samples.enumerated() {
                    let x = size.width * (CGFloat(idx) / CGFloat(samples.count - 1))
                    let y = midY - amp * (size.height * 0.42)
                    if idx == 0 {
                        trace.move(to: CGPoint(x: x, y: y))
                    } else {
                        trace.addLine(to: CGPoint(x: x, y: y))
                    }
                }
                context.stroke(
                    trace,
                    with: .color(bypassed ? AidaTheme.silkscreenDim : AidaTheme.acidLimeFocus),
                    style: StrokeStyle(lineWidth: 2, lineJoin: .round)
                )
            }
            .frame(height: isCompact ? 54 : 68)
            .padding(.horizontal, 12)
            .background(Color(red: 0x10 / 255.0, green: 0x10 / 255.0, blue: 0x0E / 255.0), in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Cabinet Stepper Row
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

                VStack(spacing: 2) {
                    Text(activeItem.displayName)
                        .font(AidaTheme.monoReadoutFont(12, weight: .semibold))
                        .foregroundStyle(viewModel.cabinetErrorBanner != nil ? AidaTheme.meterRed : AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text(viewModel.cabinetErrorBanner ?? "\(viewModel.hostAudioStatusText) · Two-Stage FFT · 15 ms Crossfade")
                        .font(AidaTheme.monoReadoutFont(11))
                        .foregroundStyle(viewModel.cabinetErrorBanner != nil ? AidaTheme.meterRed : AidaTheme.silkscreenMuted)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity)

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

            Button {
                viewModel.activeDocumentPicker = .cabinetIR
                AidaHaptics.lightTap()
            } label: {
                Label("Import Cabinet IR (.wav / .flac)", systemImage: "square.and.arrow.down")
                    .font(AidaTheme.silkscreenFont(12, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
            }
            .buttonStyle(.plain)

            Text("Note: Spatial IR Grid (2-mic blend & axis_mask) is excluded from compact iOS v1.")
                .font(AidaTheme.silkscreenFont(11, weight: .regular))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .overlay(
                    RoundedRectangle(cornerRadius: 8)
                        .strokeBorder(style: StrokeStyle(lineWidth: 1, dash: [4, 4]))
                        .foregroundStyle(AidaTheme.slotBorder)
                )
        }
        .padding(isCompact ? 10 : 14)
        .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
    }
}
