import SwiftUI

/// Compact iOS Tone Stack & EQ stage (`EQBYPASS = 3` .. `PRESENCE = 14`, `TICKET-041`).
public struct AidaEqStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let isWide: Bool
    let isCompact: Bool

    @State private var showFrequencies: Bool = false

    public init(viewModel: AidaViewModel, isWide: Bool, isCompact: Bool) {
        self.viewModel = viewModel
        self.isWide = isWide
        self.isCompact = isCompact
    }

    public var body: some View {
        let knobSize: CGFloat = isCompact ? 54 : (isWide ? 64 : 62)

        VStack(spacing: 12) {
            AidaBlockStageHeader(
                viewModel: viewModel,
                block: .eq,
                badgeText: viewModel.plainValue(.eqPos) > 0.5 ? "PRE" : "POST"
            )

            // 3D Acid-Lime bat-handle toggle switches matching Amp Head (`PRE/POST` & `PEAK/BP`)
            HStack(spacing: 28) {
                AidaComp3BatSwitch(
                    viewModel: viewModel,
                    address: AidaParamAddr.eqPos.rawValue,
                    topPoleLabel: "PRE",
                    bottomPoleLabel: "POST",
                    invertUpPole: true,
                    switchSize: isCompact ? 34 : 40
                )
                AidaComp3BatSwitch(
                    viewModel: viewModel,
                    address: AidaParamAddr.mType.rawValue,
                    topPoleLabel: "PEAK",
                    bottomPoleLabel: "BP",
                    invertUpPole: false,
                    switchSize: isCompact ? 34 : 40
                )
            }

            // Compact page toggle so Portrait labels never crowd
            HStack(spacing: 4) {
                pageButton(title: "TONE", selected: !showFrequencies) { showFrequencies = false }
                pageButton(title: "FREQ / Q", selected: showFrequencies) { showFrequencies = true }
            }
            .padding(3)
            .background(Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x11 / 255.0), in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))

            if !showFrequencies {
                if isWide {
                    HStack(spacing: 12) {
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .bass, label: "BASS", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .mid, label: "MID", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .treble, label: "TREBLE", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .depth, label: "DEPTH", dialSize: knobSize, tooltipOnlyReadout: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .presence, label: "PRESENCE", dialSize: knobSize, tooltipOnlyReadout: true)
                    }
                    .frame(maxWidth: .infinity)
                } else {
                    VStack(spacing: 10) {
                        HStack(spacing: 8) {
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .bass, label: "BASS", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true).frame(maxWidth: .infinity)
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .mid, label: "MID", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true).frame(maxWidth: .infinity)
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .treble, label: "TREBLE", scaleStyle: .centerZero, dialSize: knobSize, tooltipOnlyReadout: true).frame(maxWidth: .infinity)
                        }
                        HStack(spacing: 16) {
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .depth, label: "DEPTH", dialSize: knobSize, tooltipOnlyReadout: true)
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .presence, label: "PRESENCE", dialSize: knobSize, tooltipOnlyReadout: true)
                        }
                    }
                }
            } else {
                let cols = Array(repeating: GridItem(.flexible(), spacing: 8), count: isWide ? 4 : 2)
                LazyVGrid(columns: cols, spacing: 12) {
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .bFreq, label: "BASS FREQ", dialSize: knobSize, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .mFreq, label: "MID FREQ", dialSize: knobSize, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .midQ, label: "MID Q", dialSize: knobSize, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .tFreq, label: "TREBLE FREQ", dialSize: knobSize, tooltipOnlyReadout: true)
                }
            }
        }
        .padding(isCompact ? 10 : 14)
        .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
    }

    private func pageButton(title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button {
            action()
            AidaHaptics.lightTap()
        } label: {
            Text(title)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(selected ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                .padding(.horizontal, 16)
                .frame(minHeight: 36)
                .background(selected ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(selected ? AidaTheme.acidLimeFocus : Color.clear, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}
