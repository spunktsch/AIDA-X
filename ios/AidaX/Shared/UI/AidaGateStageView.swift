import SwiftUI

/// Compact iOS Noise Gate stage (`GATE_BYPASS_ID = 24` .. `GATE_LOOKAHEAD_ID = 34`, `TICKET-041`).
public struct AidaGateStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    @ObservedObject var telemetry: AidaTelemetryState
    let isWide: Bool
    let isCompact: Bool
    let embedded: Bool

    public init(viewModel: AidaViewModel, isWide: Bool, isCompact: Bool, embedded: Bool = false) {
        self.viewModel = viewModel
        self.telemetry = viewModel.telemetry
        self.isWide = isWide
        self.isCompact = isCompact
        self.embedded = embedded
    }

    public var body: some View {
        let lookaheadOn = viewModel.gateLookaheadEnabled && !viewModel.isBlockBypassed(.gate)
        let keyNorm = viewModel.gateKeyLevelNormalized
        let grNorm = viewModel.isBlockBypassed(.gate) ? 0.0 : viewModel.gateGainReductionNormalized
        let knobSize: CGFloat = embedded ? 44 : (isCompact ? 50 : 56)

        let content = VStack(spacing: embedded ? 6 : 12) {
            if !embedded {
                AidaBlockStageHeader(
                    viewModel: viewModel,
                    block: .gate,
                    badgeText: lookaheadOn ? "1.5 ms PDC" : nil,
                    badgeColor: AidaTheme.freezeCyan,
                    badgeFill: AidaTheme.freezeFill
                )
            }

            Group {
                if isWide || embedded {
                    HStack(spacing: embedded ? 10 : 24) {
                        thresholdKnob(size: embedded ? 52 : 82, keyNorm: viewModel.isBlockBypassed(.gate) ? nil : keyNorm)
                        gateTelemetryAndSwitches(grNorm: grNorm)
                    }
                } else {
                    VStack(spacing: 12) {
                        thresholdKnob(size: isCompact ? 68 : 78, keyNorm: viewModel.isBlockBypassed(.gate) ? nil : keyNorm)
                        gateTelemetryAndSwitches(grNorm: grNorm)
                    }
                }
            }

            let columns = Array(repeating: GridItem(.flexible(), spacing: 6), count: isWide ? 6 : 3)
            LazyVGrid(columns: columns, spacing: embedded ? 4 : 10) {
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRelease, label: "RELEASE", dialSize: knobSize, tooltipOnlyReadout: true)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHold, label: "HOLD", dialSize: knobSize, tooltipOnlyReadout: true)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRange, label: "FLOOR", dialSize: knobSize, tooltipOnlyReadout: true)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateAttack, label: "ATTACK", dialSize: knobSize, tooltipOnlyReadout: true)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHyst, label: "HYSTERESIS", dialSize: knobSize, tooltipOnlyReadout: true)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateScHpf, label: "SC HPF", dialSize: knobSize, tooltipOnlyReadout: true)
            }
            .padding(.top, 8)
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
                .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
        }
    }

    private func thresholdKnob(size: CGFloat, keyNorm: Double?) -> some View {
        AidaTouchRotaryKnob(
            viewModel: viewModel,
            address: AidaExtParamAddr.gateThresh,
            label: "THRESHOLD",
            dialSize: size,
            keyRingNormalized: keyNorm,
            tooltipOnlyReadout: true
        )
    }

    private func gateTelemetryAndSwitches(grNorm: Double) -> some View {
        let stateColor: Color = {
            if viewModel.isBlockBypassed(.gate) { return AidaTheme.pillBypassedLed }
            switch viewModel.telemetrySnapshot.gate_state {
            case 2: return AidaTheme.acidLimeFocus
            case 1: return AidaTheme.warnAmber
            default: return AidaTheme.muteRed
            }
        }()
        let stateLabel: String = {
            if viewModel.isBlockBypassed(.gate) { return "BYP" }
            switch viewModel.telemetrySnapshot.gate_state {
            case 2: return "OPEN"
            case 1: return "HOLD"
            default: return "CLOSED"
            }
        }()

        return VStack(spacing: 10) {
            VStack(spacing: 4) {
                HStack {
                    HStack(spacing: 5) {
                        Circle().fill(stateColor).frame(width: 8, height: 8)
                        Text(stateLabel)
                            .font(AidaTheme.silkscreenFont(11, weight: .bold))
                            .foregroundStyle(stateColor)
                    }
                    Spacer()
                    Text(String(format: "GR %.1f dB", viewModel.isBlockBypassed(.gate) ? 0.0 : viewModel.telemetrySnapshot.gate_gr_db))
                        .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                        .foregroundStyle(AidaTheme.warnAmber)
                }
                GeometryReader { barGeo in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 4)
                            .fill(Color(red: 0x10 / 255.0, green: 0x10 / 255.0, blue: 0x0E / 255.0))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                        RoundedRectangle(cornerRadius: 3)
                            .fill(LinearGradient(colors: [AidaTheme.warnAmber, AidaTheme.muteRed], startPoint: .leading, endPoint: .trailing))
                            .frame(width: max(0, (barGeo.size.width - 4) * grNorm))
                            .padding(2)
                    }
                }
                .frame(height: 12)
            }

            AidaExtSegmentedControl(
                viewModel: viewModel,
                address: AidaExtParamAddr.gatePos,
                fallbackLabels: ["PRE", "POST", "DUAL"]
            )

            HStack(spacing: 8) {
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.gateMode,
                    fallbackLabels: ["MANUAL", "ADAPTIVE"]
                )
                AidaExtTogglePill(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.gateLookahead,
                    label: "LOOKAHEAD",
                    activeColor: AidaTheme.freezeCyan,
                    activeFill: AidaTheme.freezeFill
                )
            }
        }
        .frame(maxWidth: .infinity)
    }
}
