import SwiftUI

/// Compact iOS Stereo Delay stage (`DELAY_BYPASS_ID = 40` .. `DELAY_TRAILS_ID = 55`, `TICKET-041`).
public struct AidaDelayStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let isWide: Bool
    let isCompact: Bool

    @State private var showVoicing: Bool = false

    public init(viewModel: AidaViewModel, isWide: Bool, isCompact: Bool) {
        self.viewModel = viewModel
        self.isWide = isWide
        self.isCompact = isCompact
    }

    public var body: some View {
        let syncOn = viewModel.plainValue(address: AidaExtParamAddr.delaySync) > 0.5
        let hostSynced = syncOn && viewModel.isHostTempoActive
        let syncAccent = hostSynced ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus
        let syncFill = hostSynced ? AidaTheme.freezeFill : AidaTheme.pillActiveOlive
        let badge = hostSynced
            ? "HOST \(Int(viewModel.activeBpm.rounded())) BPM"
            : "\(Int(viewModel.activeBpm.rounded())) BPM"
        let knobSize: CGFloat = isCompact ? 54 : 62

        VStack(spacing: 12) {
            AidaBlockStageHeader(
                viewModel: viewModel,
                block: .delay,
                badgeText: badge,
                badgeColor: syncAccent,
                badgeFill: hostSynced ? AidaTheme.freezeFill : AidaTheme.chainStripBg
            )

            // 5-Mode Horizontal Selector (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`)
            ScrollView(.horizontal, showsIndicators: false) {
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.delayMode,
                    fallbackLabels: ["DIGITAL", "TAPE", "BBD", "PING-PONG", "DUAL"]
                )
            }

            // Primary Row: TIME / SUBDIV, FEEDBACK (amber arc > 100%), MIX
            let primaryCols = Array(repeating: GridItem(.flexible(), spacing: 6), count: isWide ? 4 : 3)
            LazyVGrid(columns: primaryCols, spacing: 10) {
                if syncOn {
                    subdivisionStepper()
                } else {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayTimeMs, label: "TIME", dialSize: knobSize)
                }
                AidaTouchRotaryKnob(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.delayFeedback,
                    label: "FEEDBACK",
                    dialSize: knobSize,
                    warnAbove: 100.0
                )
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayMix, label: "MIX", dialSize: knobSize)
                if isWide {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDuck, label: "DUCK", dialSize: knobSize)
                }
            }

            HStack(spacing: 8) {
                AidaExtTogglePill(viewModel: viewModel, address: AidaExtParamAddr.delaySync, label: "SYNC", activeColor: syncAccent, activeFill: syncFill)
                AidaExtTogglePill(viewModel: viewModel, address: AidaExtParamAddr.delayTrails, label: "TRAILS")
                Button {
                    viewModel.handleTapTempo()
                } label: {
                    Text("TAP")
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 40)
                        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            // Secondary page toggle covering all remaining Delay parameters (`RATIO`, `DUCK`, `WIDTH`, `LOCUT`, `HICUT`, `MOD`, `DRIVE`)
            HStack(spacing: 4) {
                pageButton(title: "MAIN", selected: !showVoicing) { showVoicing = false }
                pageButton(title: "VOICING & MOD", selected: showVoicing) { showVoicing = true }
            }
            .padding(3)
            .background(Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x11 / 255.0), in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))

            let secCols = Array(repeating: GridItem(.flexible(), spacing: 6), count: isWide ? 4 : 3)
            if !showVoicing {
                LazyVGrid(columns: secCols, spacing: 10) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayRatio, label: "RATIO", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDuck, label: "DUCK", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayWidth, label: "WIDTH", dialSize: 52)
                }
            } else {
                LazyVGrid(columns: secCols, spacing: 10) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayLoCut, label: "LO CUT", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayHiCut, label: "HI CUT", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModRate, label: "MOD RATE", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModDepth, label: "MOD DEPTH", dialSize: 52)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDrive, label: "DRIVE", dialSize: 52)
                }
            }
        }
        .padding(isCompact ? 10 : 14)
        .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
    }

    private func subdivisionStepper() -> some View {
        let count = max(viewModel.specsByAddress[AidaExtParamAddr.delaySubdiv]?.enumLabels.count ?? 18, 1)
        let idx = Int(viewModel.plainValue(address: AidaExtParamAddr.delaySubdiv).rounded())
        let label = viewModel.formattedReadout(address: AidaExtParamAddr.delaySubdiv)

        return VStack(spacing: 4) {
            Text("SUBDIV")
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
            HStack(spacing: 4) {
                Button {
                    let prev = (idx - 1 + count) % count
                    viewModel.setPlainValue(address: AidaExtParamAddr.delaySubdiv, plain: Float(prev))
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "minus")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(width: 34, height: 42)
                        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous subdivision")

                Text(label)
                    .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                    .foregroundStyle(viewModel.isHostTempoActive ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus)
                    .frame(minWidth: 44)
                    .lineLimit(1)

                Button {
                    let next = (idx + 1) % count
                    viewModel.setPlainValue(address: AidaExtParamAddr.delaySubdiv, plain: Float(next))
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "plus")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(width: 34, height: 42)
                        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next subdivision")
            }
            Text("\(Int(viewModel.activeBpm.rounded())) BPM")
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.silkscreenMuted)
        }
        .frame(minWidth: 88, minHeight: 92)
    }

    private func pageButton(title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button {
            action()
            AidaHaptics.lightTap()
        } label: {
            Text(title)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(selected ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                .padding(.horizontal, 14)
                .frame(minHeight: 36)
                .background(selected ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(selected ? AidaTheme.acidLimeFocus : Color.clear, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}
