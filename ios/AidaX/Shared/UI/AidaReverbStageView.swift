import SwiftUI

/// Compact iOS Vintage Reverb stage (`REVERB_BYPASS_ID = 56` .. `REVERB_TRAILS_ID = 75`, `TICKET-041`).
public struct AidaReverbStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let isWide: Bool
    let isCompact: Bool
    let embedded: Bool

    @State private var showVoicing: Bool = false

    public init(viewModel: AidaViewModel, isWide: Bool, isCompact: Bool, embedded: Bool = false) {
        self.viewModel = viewModel
        self.isWide = isWide
        self.isCompact = isCompact
        self.embedded = embedded
    }

    public var body: some View {
        let eraAccent = viewModel.activeReverbEraColor
        let eraFill = viewModel.activeReverbEraFill
        let freezeActive = viewModel.isReverbFrozen
        let knobSize: CGFloat = embedded ? 44 : (isCompact ? 54 : 62)
        let secKnobSize: CGFloat = embedded ? 44 : 54
        let modeLabels = viewModel.specsByAddress[AidaExtParamAddr.reverbMode]?.enumLabels
            ?? ["CONCERT HALL", "PLATE", "ROOM", "CHAMBER", "AMBIENCE", "DIRTY HALL", "NONLIN", "CATHEDRAL"]
        let currentMode = Int(viewModel.plainValue(address: AidaExtParamAddr.reverbMode).rounded())
        let modeTitle = modeLabels.indices.contains(currentMode) ? modeLabels[currentMode] : "CONCERT HALL"

        let content = VStack(spacing: embedded ? 6 : 12) {
            if !embedded {
                AidaBlockStageHeader(
                    viewModel: viewModel,
                    block: .reverb,
                    badgeText: freezeActive ? "FREEZE" : eraLabel(),
                    badgeColor: eraAccent,
                    badgeFill: eraFill
                )
            }

            // Era Color Selector (`1970s`, `1980s`, `NOW`) + 8-Mode Menu
            HStack(spacing: 8) {
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.reverbColor,
                    fallbackLabels: ["1970s", "1980s", "NOW"],
                    activeColor: eraAccent,
                    activeFill: eraFill
                )

                Spacer(minLength: 4)

                Menu {
                    ForEach(Array(modeLabels.enumerated()), id: \.offset) { idx, name in
                        Button {
                            viewModel.setPlainValue(address: AidaExtParamAddr.reverbMode, plain: Float(idx))
                            AidaHaptics.lightTap()
                        } label: {
                            HStack {
                                Text(name)
                                if idx == currentMode {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 6) {
                        Text(modeTitle)
                            .font(AidaTheme.silkscreenFont(11, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                        Image(systemName: "chevron.up.chevron.down")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(eraAccent)
                    }
                    .padding(.horizontal, 10)
                    .frame(minHeight: 40)
                    .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
            }

            // Two-tier clean layout covering all 20 Reverb parameters (6 in CORE, 9 in DIFF & EQ)
            HStack(spacing: 4) {
                pageButton(title: "CORE", selected: !showVoicing, accent: eraAccent, fill: eraFill) { showVoicing = false }
                pageButton(title: "DIFF & EQ", selected: showVoicing, accent: eraAccent, fill: eraFill) { showVoicing = true }
            }
            .padding(3)
            .background(Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x11 / 255.0), in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))

            let cols = Array(repeating: GridItem(.flexible(), spacing: 6), count: isWide ? 4 : 3)
            if !showVoicing {
                LazyVGrid(columns: cols, spacing: embedded ? 4 : 10) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbMix, label: "MIX", dialSize: knobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDecay, label: "DECAY", dialSize: knobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbPreDelay, label: "PRE-DELAY", dialSize: knobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbSize, label: "SIZE", dialSize: secKnobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbAttack, label: "ATTACK", dialSize: secKnobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHf, label: "DAMP HF", dialSize: secKnobSize, accentColor: eraAccent, compactMode: embedded, tooltipOnlyReadout: true)
                }
            } else {
                LazyVGrid(columns: cols, spacing: embedded ? 4 : 10) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBf, label: "DAMP BF", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffEarly, label: "DIFF EARLY", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffLate, label: "DIFF LATE", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHs, label: "DAMP HS", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBm, label: "DAMP BM", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModRate, label: "MOD RATE", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModDepth, label: "MOD DEPTH", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbLoCut, label: "LO CUT", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbHiCut, label: "HI CUT", dialSize: 52, accentColor: eraAccent, tooltipOnlyReadout: true)
                }
            }

            HStack(spacing: 10) {
                AidaExtTogglePill(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.reverbFreeze,
                    label: "FREEZE",
                    activeColor: AidaTheme.freezeCyan,
                    activeFill: AidaTheme.freezeFill
                )
                AidaExtTogglePill(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.reverbTrails,
                    label: "TRAILS",
                    activeColor: eraAccent,
                    activeFill: eraFill
                )
            }
            .padding(.top, 6)
            .overlay(alignment: .top) {
                Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.65)).frame(height: 1)
            }
        }

        if embedded {
            content
                .padding(isCompact ? 8 : 10)
        } else {
            content
                .padding(isCompact ? 10 : 14)
                .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
                .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(eraAccent.opacity(0.45), lineWidth: 1.2))
        }
    }

    private func eraLabel() -> String {
        switch Int(viewModel.plainValue(address: AidaExtParamAddr.reverbColor).rounded()) {
        case 0: return "1970s"
        case 1: return "1980s"
        default: return "NOW"
        }
    }

    private func pageButton(title: String, selected: Bool, accent: Color, fill: Color, action: @escaping () -> Void) -> some View {
        Button {
            action()
            AidaHaptics.lightTap()
        } label: {
            Text(title)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(selected ? accent : AidaTheme.silkscreenMuted)
                .padding(.horizontal, 14)
                .frame(minHeight: 36)
                .background(selected ? fill : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(selected ? accent : Color.clear, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}
