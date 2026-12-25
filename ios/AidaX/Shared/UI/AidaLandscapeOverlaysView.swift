import AVFAudio
import SwiftUI

// MARK: - 1. Comp 3 Gate Drawer Overlay (`AidaGateDrawer`)

/// Landscape Comp 3 Key-Input Noise Gate overlay matching `crates/aidadx_ui/src/widgets.rs::AidaGateDrawer`.
public struct AidaGateBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let bypassed = viewModel.isBlockBypassed(.gate)
        let grDb: Float = bypassed || !viewModel.telemetrySnapshot.gate_gr_db.isFinite
            ? 0.0
            : min(max(viewModel.telemetrySnapshot.gate_gr_db, -80.0), 0.0)
        let grNorm = viewModel.isBlockBypassed(.gate) ? 0.0 : viewModel.gateGainReductionNormalized
        let keyDb: Float = bypassed || !viewModel.telemetrySnapshot.gate_key_db.isFinite
            ? -120.0
            : min(max(viewModel.telemetrySnapshot.gate_key_db, -120.0), 0.0)

        let (stateLabel, stateColor): (String, Color) = {
            if bypassed { return ("BYPASSED", AidaTheme.gateLedOff) }
            switch viewModel.telemetrySnapshot.gate_state {
            case 2: return ("OPEN", AidaTheme.gateLedOpen)
            case 1: return ("HOLD", AidaTheme.gateLedHold)
            default: return ("CLOSED", AidaTheme.gateLedClosed)
            }
        }()

        let accent = bypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus
        let heroKnobSize: CGFloat = compact ? 42 : min(72 * layout.scale, 76)
        let secKnobSize: CGFloat = compact ? 28 : min(48 * layout.scale, 52)

        VStack(spacing: compact ? 5 : 8) {
            // Header
            HStack(spacing: compact ? 6 : 10) {
                Button {
                    viewModel.toggleBlockBypass(.gate)
                } label: {
                    Text(bypassed ? "BYP" : "ON")
                        .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                        .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.silkscreenIvory)
                        .frame(width: 48, height: compact ? 22 : 26)
                        .background(bypassed ? AidaTheme.slotRecess : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(bypassed ? AidaTheme.slotBorder : AidaTheme.acidLimeFocus, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Text("NOISE GATE")
                    .font(AidaTheme.condensedFont(compact ? 12 : 14, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)

                // Live State Badge
                HStack(spacing: 5) {
                    Circle().fill(stateColor).frame(width: 6.5, height: 6.5)
                    Text(stateLabel)
                        .font(AidaTheme.compactMonoFont(10.5, weight: .bold))
                        .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.silkscreenIvory)
                }
                .padding(.horizontal, 8)
                .frame(height: compact ? 20 : 24)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(bypassed ? AidaTheme.slotBorder : stateColor, lineWidth: 1))

                Spacer()

                Button {
                    for addr in [
                        AidaExtParamAddr.gateThresh,
                        AidaExtParamAddr.gateHyst,
                        AidaExtParamAddr.gateAttack,
                        AidaExtParamAddr.gateHold,
                        AidaExtParamAddr.gateRelease,
                        AidaExtParamAddr.gateRange,
                        AidaExtParamAddr.gateScHpf,
                        AidaExtParamAddr.gatePos,
                        AidaExtParamAddr.gateMode,
                        AidaExtParamAddr.gateLookahead,
                    ] {
                        viewModel.resetToDefault(address: addr)
                    }
                } label: {
                    Text("RESET")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .padding(.horizontal, 8)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 8)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            // Primary Card: THRESHOLD knob (with key ring) + Horizontal 32-segment GR Meter
            HStack(spacing: compact ? 8 : 14) {
                AidaTouchRotaryKnob(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.gateThresh,
                    label: "THRESHOLD",
                    dialSize: heroKnobSize,
                    accentColor: accent,
                    keyRingNormalized: bypassed ? nil : viewModel.gateKeyLevelNormalized,
                    compactMode: true
                )
                .frame(maxWidth: .infinity)
                .frame(maxWidth: compact ? 150 : 220)

                Rectangle()
                    .fill(AidaTheme.barBorder)
                    .frame(width: 1)
                    .padding(.vertical, 6)

                VStack(spacing: compact ? 4 : 8) {
                    HStack {
                        Text("GAIN REDUCTION")
                            .font(AidaTheme.condensedFont(compact ? 11 : 12, extraBold: false))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                        Spacer()
                        Text(abs(grDb) < 0.05 ? "0.0 dB" : String(format: "%.1f dB", grDb))
                            .font(AidaTheme.compactMonoFont(compact ? 11 : 13, weight: .bold))
                            .foregroundStyle(grNorm > 0.02 ? AidaTheme.gateGrFillStart : AidaTheme.silkscreenIvory)
                    }

                    // 32-segment horizontal GR bar growing leftward from 0 dB
                    GeometryReader { _ in
                        let segments = 32
                        let litCount = grNorm > 0.005 ? Int(ceil(grNorm * Double(segments))) : 0
                        HStack(spacing: 2) {
                            ForEach(0..<segments, id: \.self) { idx in
                                let revIdx = segments - 1 - idx
                                let isLit = revIdx < litCount
                                let t = Double(revIdx) / Double(max(segments - 1, 1))
                                let segColor: Color = isLit
                                    ? (t > 0.55 ? AidaTheme.gateGrFillDeep : AidaTheme.gateGrFillStart)
                                    : AidaTheme.meterUnlit
                                RoundedRectangle(cornerRadius: 1.5)
                                    .fill(segColor)
                            }
                        }
                        .padding(3)
                        .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
                    }
                    .frame(height: compact ? 18 : 26)

                    HStack {
                        Text("-80")
                        Spacer()
                        Text("-60")
                        Spacer()
                        Text("-40")
                        Spacer()
                        Text("-20")
                        Spacer()
                        Text("0 dB")
                    }
                    .font(AidaTheme.compactMonoFont(9.5))
                    .foregroundStyle(AidaTheme.silkscreenMuted)

                    HStack {
                        Text((bypassed || keyDb <= -119.5) ? "KEY  -inf dB" : String(format: "KEY  %.1f dB", keyDb))
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                        Spacer()
                        HStack(spacing: 5) {
                            Circle().fill(stateColor).frame(width: 6, height: 6)
                            Text(stateLabel)
                                .font(AidaTheme.compactMonoFont(10.5))
                                .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.silkscreenIvory)
                        }
                    }
                }
                .padding(.trailing, 8)
            }
            .padding(compact ? 6 : 10)
            .frame(maxHeight: .infinity)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Secondary Card: 6 knobs (`RELEASE`, `HOLD`, `FLOOR`, `ATTACK`, `HYSTERESIS`, `SC HPF`)
            HStack(spacing: 4) {
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRelease, label: "RELEASE", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHold, label: "HOLD", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRange, label: "FLOOR", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateAttack, label: "ATTACK", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHyst, label: "HYSTERESIS", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.gateScHpf, label: "SC HPF", dialSize: secKnobSize, accentColor: accent, compactMode: true)
                    .frame(maxWidth: .infinity)
            }
            .padding(.horizontal, compact ? 4 : 8)
            .padding(.vertical, compact ? 4 : 6)
            .frame(maxHeight: .infinity)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Bottom Bar: PRE/POST/DUAL, MANUAL/ADAPTIVE, LOOKAHEAD 1.5 ms
            HStack(spacing: compact ? 6 : 12) {
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.gatePos,
                    fallbackLabels: ["PRE", "POST", "DUAL"],
                    activeColor: accent,
                    activeFill: bypassed ? AidaTheme.pillSurface : AidaTheme.pillActiveOlive
                )

                Spacer(minLength: 4)

                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.gateMode,
                    fallbackLabels: ["MANUAL", "ADAPTIVE"],
                    activeColor: accent,
                    activeFill: bypassed ? AidaTheme.pillSurface : AidaTheme.pillActiveOlive
                )

                Spacer(minLength: 4)

                HStack(spacing: 6) {
                    if viewModel.gateLookaheadEnabled {
                        Text("1.5 ms")
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.gateLookaheadAccent)
                    }
                    AidaExtTogglePill(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.gateLookahead,
                        label: "LOOKAHEAD",
                        activeColor: AidaTheme.gateLookaheadAccent,
                        activeFill: AidaTheme.gateLookaheadFill
                    )
                }
            }
            .padding(.horizontal, compact ? 6 : 10)
            .padding(.vertical, compact ? 3 : 5)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        }
        .padding(compact ? 8 : 12)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(alignment: .top) {
            RoundedRectangle(cornerRadius: 1)
                .fill(bypassed ? AidaTheme.barBorder : stateColor)
                .frame(height: 2)
                .padding(.horizontal, 8)
                .padding(.top, 1)
        }
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
    }
}

// MARK: - 2. Comp 3 Stereo Delay Bay Overlay (`AidaDelayBay`)

/// Landscape Comp 3 Stereo Delay overlay matching `crates/aidadx_ui/src/widgets.rs::AidaDelayBay`.
public struct AidaDelayBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    private let modes = ["DIGITAL", "TAPE", "BBD", "PING-PONG", "DUAL"]

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let bypassed = viewModel.isBlockBypassed(.delay)
        let accent = bypassed ? AidaTheme.silkscreenMuted : AidaTheme.delayLedOn
        let syncOn = viewModel.plainValue(address: AidaExtParamAddr.delaySync) > 0.5
        let trailsOn = viewModel.plainValue(address: AidaExtParamAddr.delayTrails) > 0.5
        let curModeIdx = Int(viewModel.plainValue(address: AidaExtParamAddr.delayMode).rounded())
        let isDual = (curModeIdx == 4)
        let hostActive = viewModel.isHostTempoActive

        let heroKnobSize: CGFloat = compact ? 44 : min(72 * layout.scale, 76)
        let toneKnobSize: CGFloat = compact ? 28 : min(44 * layout.scale, 48)

        VStack(spacing: compact ? 5 : 8) {
            // Header: ON/BYP, DELAY title, 5 mode tabs, SYNC, TAP + BPM, TRAILS, RESET, CLOSE
            HStack(spacing: compact ? 4 : 6) {
                Button {
                    viewModel.toggleBlockBypass(.delay)
                } label: {
                    Text(bypassed ? "BYP" : "ON")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.silkscreenIvory)
                        .frame(width: compact ? 38 : 48, height: compact ? 22 : 26)
                        .background(bypassed ? AidaTheme.slotRecess : AidaTheme.delayActiveFill, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(bypassed ? AidaTheme.slotBorder : accent, lineWidth: 1))
                }
                .buttonStyle(.plain)

                if !compact {
                    let modeName = modes.indices.contains(curModeIdx) ? modes[curModeIdx] : "TAPE"
                    Text("DELAY · \(modeName)")
                        .font(AidaTheme.condensedFont(13, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                } else {
                    Text("DELAY")
                        .font(AidaTheme.condensedFont(11.5, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                }

                // 5-way mode tabs
                HStack(spacing: 2) {
                    ForEach(Array(modes.enumerated()), id: \.offset) { idx, title in
                        let sel = (idx == curModeIdx)
                        Button {
                            viewModel.setPlainValue(address: AidaExtParamAddr.delayMode, plain: Float(idx))
                            AidaHaptics.lightTap()
                        } label: {
                            Text(compact && title == "PING-PONG" ? "PING" : title)
                                .font(AidaTheme.compactSilkscreenFont(compact ? 9 : 10, weight: .bold))
                                .foregroundStyle(sel ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                                .padding(.horizontal, compact ? 4 : 7)
                                .frame(height: compact ? 22 : 26)
                                .background(sel ? AidaTheme.delayActiveFill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(sel ? accent : AidaTheme.slotBorder, lineWidth: sel ? 1.2 : 1))
                        }
                        .buttonStyle(.plain)
                    }
                }

                Spacer(minLength: 2)

                // SYNC
                Button {
                    viewModel.toggleSwitch(address: AidaExtParamAddr.delaySync)
                    AidaHaptics.lightTap()
                } label: {
                    Text("SYNC")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(syncOn ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(height: compact ? 22 : 26)
                        .background(syncOn ? AidaTheme.delayActiveFill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(syncOn ? AidaTheme.delayLedOn : AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                // TAP + BPM
                Button {
                    viewModel.handleTapTempo()
                } label: {
                    HStack(spacing: 4) {
                        Circle()
                            .fill(hostActive ? AidaTheme.delayHostSyncAccent : AidaTheme.delayLedOn)
                            .frame(width: 5.5, height: 5.5)
                        Text("TAP")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(hostActive ? AidaTheme.silkscreenMuted : AidaTheme.delayLedOn)
                        Text(String(format: "%.0f", viewModel.activeBpm))
                            .font(AidaTheme.compactMonoFont(10))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                    }
                    .padding(.horizontal, compact ? 5 : 8)
                    .frame(height: compact ? 22 : 26)
                    .background(hostActive ? AidaTheme.delayHostSyncFill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(hostActive ? AidaTheme.delayHostSyncAccent : AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                // TRAILS
                Button {
                    viewModel.toggleSwitch(address: AidaExtParamAddr.delayTrails)
                    AidaHaptics.lightTap()
                } label: {
                    Text("TRAILS")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(trailsOn ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(height: compact ? 22 : 26)
                        .background(trailsOn ? AidaTheme.delayActiveFill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(trailsOn ? AidaTheme.delayLedOn : AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                // RESET
                Button {
                    for addr in AidaExtParamAddr.delayMode...AidaExtParamAddr.delayTrails {
                        viewModel.resetToDefault(address: addr)
                    }
                } label: {
                    Text("RESET")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                // CLOSE
                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            // Hero Row: 4 large knobs (TIME or DIVISION when SYNC active, FEEDBACK w/ warnAbove: 100%, MIX, DUCK)
            VStack(alignment: .leading, spacing: compact ? 2 : 4) {
                Text(syncOn ? "MAIN  ·  TEMPO SYNC" : "MAIN  ·  FREE TIME")
                    .font(AidaTheme.condensedFont(11, extraBold: false))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .padding(.leading, 4)

                HStack(spacing: 8) {
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        address: syncOn ? AidaExtParamAddr.delaySubdiv : AidaExtParamAddr.delayTimeMs,
                        label: syncOn ? "DIVISION" : "TIME",
                        dialSize: heroKnobSize,
                        accentColor: accent,
                        compactMode: true
                    )
                    .frame(maxWidth: .infinity)

                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delayFeedback,
                        label: "FEEDBACK",
                        dialSize: heroKnobSize,
                        accentColor: accent,
                        warnAbove: 100.0,
                        compactMode: true
                    )
                    .frame(maxWidth: .infinity)

                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delayMix,
                        label: "MIX",
                        dialSize: heroKnobSize,
                        accentColor: accent,
                        compactMode: true
                    )
                    .frame(maxWidth: .infinity)

                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delayDuck,
                        label: "DUCK",
                        dialSize: heroKnobSize,
                        accentColor: accent,
                        compactMode: true
                    )
                    .frame(maxWidth: .infinity)
                }
            }
            .padding(compact ? 6 : 10)
            .frame(maxHeight: .infinity)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Tone & Character Strip: 6 knobs (`LO CUT`, `HI CUT`, `MOD RATE`, `MOD DEPTH`, `DRIVE`, `WIDTH`) + conditional `RATIO`
            VStack(alignment: .leading, spacing: compact ? 2 : 4) {
                Text(isDual ? "TONE & CHARACTER  ·  DUAL RATIO" : "TONE & CHARACTER")
                    .font(AidaTheme.condensedFont(11, extraBold: false))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .padding(.leading, 4)

                HStack(spacing: 4) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayLoCut, label: "LO CUT", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayHiCut, label: "HI CUT", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModRate, label: "MOD RATE", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModDepth, label: "MOD DEPTH", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDrive, label: "DRIVE", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayWidth, label: "WIDTH", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                        .frame(maxWidth: .infinity)
                    if isDual {
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.delayRatio, label: "RATIO", dialSize: toneKnobSize, accentColor: accent, compactMode: true)
                            .frame(maxWidth: .infinity)
                    }
                }
            }
            .padding(.horizontal, compact ? 6 : 10)
            .padding(.vertical, compact ? 4 : 6)
            .frame(maxHeight: .infinity)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        }
        .padding(compact ? 8 : 12)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(alignment: .top) {
            RoundedRectangle(cornerRadius: 1)
                .fill(accent)
                .frame(height: 2)
                .padding(.horizontal, 8)
                .padding(.top, 1)
        }
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
    }
}

// MARK: - 3. Comp 3 Vintage Reverb Bay Overlay (`AidaReverbBay`)

/// Landscape Comp 3 Valhalla-style 3-zone Algorithmic Reverb overlay matching
/// `crates/aidadx_ui/src/widgets.rs::AidaReverbBay`.
public struct AidaReverbBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    private static let fallbackModes = [
        "CONCERT HALL", "PLATE", "ROOM", "CHAMBER",
        "AMBIENCE", "DIRTY HALL", "NONLIN", "CATHEDRAL",
    ]

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let bypassed = viewModel.isBlockBypassed(.reverb)
        let eraAccent = viewModel.activeReverbEraColor
        let eraFill = viewModel.activeReverbEraFill
        let accent = bypassed ? AidaTheme.silkscreenMuted : eraAccent

        let modeLabels = (viewModel.specsByAddress[AidaExtParamAddr.reverbMode]?.enumLabels.isEmpty == false)
            ? (viewModel.specsByAddress[AidaExtParamAddr.reverbMode]?.enumLabels ?? Self.fallbackModes)
            : Self.fallbackModes
        let curModeIdx = Int(viewModel.plainValue(address: AidaExtParamAddr.reverbMode).rounded())
        let modeTitle = modeLabels.indices.contains(curModeIdx) ? modeLabels[curModeIdx] : "CONCERT HALL"
        let eraLabel: String = {
            switch Int(viewModel.plainValue(address: AidaExtParamAddr.reverbColor).rounded()) {
            case 0: return "1970s"
            case 1: return "1980s"
            default: return "NOW"
            }
        }()

        let tailLevel = viewModel.telemetrySnapshot.reverb_tail_level
        let tailGlow = tailLevel > 1e-4 ? min(max((20.0 * log10(Double(tailLevel)) + 60.0) / 60.0, 0.0), 1.0) : 0.0

        let heroKnobSize: CGFloat = compact ? 38 : min(68 * layout.scale, 72)
        let miniKnobSize: CGFloat = compact ? 23 : min(36 * layout.scale, 40)

        VStack(spacing: compact ? 4 : 8) {
            // Header
            HStack(spacing: compact ? 6 : 10) {
                Button {
                    viewModel.toggleBlockBypass(.reverb)
                } label: {
                    Text(bypassed ? "BYP" : "ON")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.silkscreenIvory)
                        .frame(width: 46, height: compact ? 22 : 26)
                        .background(bypassed ? AidaTheme.slotRecess : eraFill, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(bypassed ? AidaTheme.slotBorder : eraAccent, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Text("REVERB  ·  \(modeTitle)  ·  \(eraLabel)")
                    .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .lineLimit(1)

                Spacer()

                // Compact tail bar
                GeometryReader { g in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 2)
                            .fill(AidaTheme.meterWell)
                            .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
                        if tailGlow > 0.01 {
                            RoundedRectangle(cornerRadius: 1)
                                .fill(AidaTheme.acidLimeFocus)
                                .frame(width: max((g.size.width - 2) * tailGlow, 2))
                                .padding(1)
                        }
                    }
                }
                .frame(width: compact ? 36 : 56, height: 6)

                Button {
                    for addr in AidaExtParamAddr.reverbMode...AidaExtParamAddr.reverbTrails {
                        viewModel.resetToDefault(address: addr)
                    }
                } label: {
                    Text("RESET")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .padding(.horizontal, 8)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 8)
                        .frame(height: compact ? 22 : 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            // Split Body: Hero Left (`MIX`, `PRE-DELAY`, `DECAY`) + Right 3 Mini-Cards
            HStack(spacing: compact ? 6 : 8) {
                // Hero Left
                VStack(alignment: .leading, spacing: compact ? 2 : 4) {
                    Text("MAIN")
                        .font(AidaTheme.condensedFont(11, extraBold: false))
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    Spacer(minLength: 0)
                    HStack(spacing: 4) {
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbMix, label: "MIX", dialSize: heroKnobSize, accentColor: accent, compactMode: true)
                            .frame(maxWidth: .infinity)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbPreDelay, label: "PRE-DELAY", dialSize: heroKnobSize, accentColor: accent, compactMode: true)
                            .frame(maxWidth: .infinity)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDecay, label: "DECAY", dialSize: heroKnobSize, accentColor: accent, compactMode: true)
                            .frame(maxWidth: .infinity)
                    }
                    Spacer(minLength: 0)
                }
                .padding(compact ? 6 : 10)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

                // Right 3 Mini-Cards (`DAMPING`, `SHAPE & DIFF`, `MOD & EQ`)
                VStack(spacing: compact ? 4 : 6) {
                    reverbMiniSection(title: "DAMPING", compact: compact) {
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHf, label: "HIGH FREQ", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHs, label: "HIGH SHELF", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBf, label: "BASS FREQ", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBm, label: "BASS MULT", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                    }
                    reverbMiniSection(title: "SHAPE & DIFF", compact: compact) {
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbSize, label: "SIZE", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbAttack, label: "ATTACK", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffEarly, label: "EARLY", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffLate, label: "LATE", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                    }
                    reverbMiniSection(title: "MOD & EQ", compact: compact) {
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModRate, label: "MOD RATE", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModDepth, label: "MOD DEPTH", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbLoCut, label: "LOW CUT", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                        AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbHiCut, label: "HIGH CUT", dialSize: miniKnobSize, accentColor: accent, compactMode: true)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .layoutPriority(1.3)
            }

            // Bottom Character Bar (`MODE`, `COLOR 1970s/1980s/NOW`, `FREEZE`, `TRAILS`)
            HStack(spacing: compact ? 6 : 10) {
                Text("MODE")
                    .font(AidaTheme.condensedFont(11, extraBold: false))
                    .foregroundStyle(AidaTheme.silkscreenMuted)

                Menu {
                    ForEach(Array(modeLabels.enumerated()), id: \.offset) { idx, name in
                        Button {
                            viewModel.setPlainValue(address: AidaExtParamAddr.reverbMode, plain: Float(idx))
                            AidaHaptics.lightTap()
                        } label: {
                            HStack {
                                Text(name)
                                if idx == curModeIdx {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text(modeTitle)
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8.5, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                    }
                    .padding(.horizontal, 8)
                    .frame(minWidth: compact ? 112 : 148)
                    .frame(height: compact ? 24 : 28)
                    .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }

                Spacer(minLength: 4)

                Text("COLOR")
                    .font(AidaTheme.condensedFont(11, extraBold: false))
                    .foregroundStyle(AidaTheme.silkscreenMuted)

                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.reverbColor,
                    fallbackLabels: ["1970s", "1980s", "NOW"],
                    activeColor: eraAccent,
                    activeFill: eraFill
                )

                Spacer(minLength: 4)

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
            .padding(.horizontal, compact ? 6 : 10)
            .padding(.vertical, compact ? 3 : 5)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        }
        .padding(compact ? 8 : 12)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(alignment: .top) {
            RoundedRectangle(cornerRadius: 1)
                .fill(accent)
                .frame(height: 2)
                .padding(.horizontal, 8)
                .padding(.top, 1)
        }
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
    }

    private func reverbMiniSection<Content: View>(
        title: String,
        compact: Bool,
        @ViewBuilder content: () -> Content
    ) -> some View {
        HStack(spacing: 4) {
            Text(title)
                .font(AidaTheme.condensedFont(compact ? 9.5 : 11, extraBold: false))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .frame(width: compact ? 56 : 74, alignment: .leading)
            content()
                .frame(maxWidth: .infinity)
        }
        .padding(.horizontal, compact ? 5 : 8)
        .padding(.vertical, compact ? 2 : 4)
        .frame(maxHeight: .infinity)
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
    }
}

// MARK: - 4. Comp 3 Chromatic Tuner Modal Overlay (`AidaTunerOverlay`)

/// Landscape Comp 3 Chromatic Tuner modal overlay matching `crates/aidadx_ui/src/widgets.rs::AidaTunerOverlay`.
public struct AidaTunerModalOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var strobePhase: Double = 0.0
    @State private var lastFrameDate: Date = Date()
    @State private var wasInTune: Bool = false

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let tel = viewModel.telemetrySnapshot
        let hasNote = tel.tuner_midi_note >= 0 && tel.tuner_midi_note <= 127
        let isLocked = tel.tuner_locked && hasNote
        let isHolding = hasNote && !tel.tuner_locked
        let cents = Double(tel.tuner_cents)
        let inTune = isLocked && cents.isFinite && abs(cents) <= 2.0
        let useFlat = viewModel.plainValue(address: AidaExtParamAddr.tunerAccidentals) > 0.5
        let isStrobe = viewModel.plainValue(address: AidaExtParamAddr.tunerDisplay) > 0.5
        let refA4 = viewModel.plainValue(address: AidaExtParamAddr.tunerRefA4)
        let muted = viewModel.isTunerMuted

        let noteParts: (String, String) = hasNote
            ? Self.noteNameAndOctave(midi: Int(tel.tuner_midi_note), flat: useFlat)
            : ("—", "")

        let noteColor: Color = (!hasNote || isHolding)
            ? AidaTheme.tunerHoldDim
            : (inTune ? AidaTheme.tunerInTune : AidaTheme.silkscreenIvory)

        let centsColor: Color = (!hasNote || isHolding || !tel.tuner_cents.isFinite)
            ? AidaTheme.tunerHoldDim
            : (inTune ? AidaTheme.tunerInTune : (abs(cents) <= 15.0 ? AidaTheme.tunerAmber : AidaTheme.tunerCrimson))

        VStack(spacing: compact ? 6 : 10) {
            // 1. Header
            HStack {
                HStack(spacing: 6) {
                    Image(systemName: "tuningfork")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(inTune ? AidaTheme.tunerInTune : AidaTheme.acidLimeFocus)
                    Text("CHROMATIC TUNER")
                        .font(AidaTheme.condensedFont(compact ? 12 : 14, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                }
                Spacer()
                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 10)
                        .frame(height: 24)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            // 2. Meter Canvas (`NEEDLE` arc or 60 fps scrolling `STROBE` dual-track band)
            Group {
                if isStrobe {
                    TimelineView(.animation(minimumInterval: 1.0 / 60.0, paused: reduceMotion)) { ctx in
                        strobeTrackCanvas(
                            date: ctx.date,
                            cents: cents,
                            hasNote: hasNote,
                            isLocked: isLocked,
                            isHolding: isHolding,
                            inTune: inTune
                        )
                    }
                } else {
                    needleArcCanvas(
                        cents: cents,
                        hasNote: hasNote,
                        isHolding: isHolding,
                        inTune: inTune
                    )
                }
            }
            .frame(maxWidth: .infinity)
            .frame(height: compact ? 74 : 98)
            .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // 3. Large Note Readout + `▸ E2 ◂` Lock Chevrons + Freq & Cents
            VStack(spacing: compact ? 2 : 4) {
                HStack(spacing: 12) {
                    if inTune {
                        Text("▸")
                            .font(.system(size: compact ? 18 : 24, weight: .black))
                            .foregroundStyle(AidaTheme.tunerInTune)
                    }
                    HStack(alignment: .firstTextBaseline, spacing: 2) {
                        Text(noteParts.0)
                            .font(AidaTheme.compactMonoFont(compact ? 36 : 48, weight: .bold))
                            .foregroundStyle(noteColor)
                        if !noteParts.1.isEmpty {
                            Text(noteParts.1)
                                .font(AidaTheme.compactMonoFont(compact ? 16 : 20, weight: .bold))
                                .foregroundStyle(noteColor)
                        }
                    }
                    if inTune {
                        Text("◂")
                            .font(.system(size: compact ? 18 : 24, weight: .black))
                            .foregroundStyle(AidaTheme.tunerInTune)
                    }
                }

                HStack(spacing: 18) {
                    Text(hasNote && tel.tuner_freq_hz > 0
                        ? String(format: "%.1f Hz", tel.tuner_freq_hz)
                        : "---.- Hz")
                        .font(AidaTheme.compactMonoFont(compact ? 11 : 12.5))
                        .foregroundStyle((!hasNote || isHolding) ? AidaTheme.tunerHoldDim : AidaTheme.silkscreenBrass)

                    Text(hasNote && tel.tuner_cents.isFinite
                        ? String(format: "%+.1f ct", abs(tel.tuner_cents) < 0.05 ? 0.0 : tel.tuner_cents)
                        : "--.- ct")
                        .font(AidaTheme.compactMonoFont(compact ? 11 : 12.5))
                        .foregroundStyle(centsColor)
                }
            }
            .frame(maxHeight: .infinity)

            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)

            // 4. Bottom Control Bar (`MUTE/LIVE`, `A4` stepper + 432/440/442, `NEEDLE/STROBE`, `#/b`)
            HStack(spacing: compact ? 4 : 6) {
                Button {
                    viewModel.toggleSwitch(address: AidaExtParamAddr.tunerMute)
                    AidaHaptics.mediumImpact()
                } label: {
                    Text(muted ? "MUTE" : "LIVE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(width: compact ? 44 : 52, height: 26)
                        .background(muted ? AidaTheme.tunerMuteCrimsonBg : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(muted ? AidaTheme.tunerCrimson : AidaTheme.acidLimeFocus, lineWidth: 1.1))
                }
                .buttonStyle(.plain)

                // A4 Stepper
                HStack(spacing: 2) {
                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: max(415.0, refA4 - 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Text("-")
                            .font(AidaTheme.compactMonoFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 22, height: 26)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)

                    Menu {
                        ForEach([432.0, 440.0, 442.0], id: \.self) { hz in
                            Button("\(Int(hz)) Hz") {
                                viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: Float(hz))
                                AidaHaptics.lightTap()
                            }
                        }
                    } label: {
                        Text(String(format: "A4 %.1f", refA4))
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                            .padding(.horizontal, 6)
                            .frame(height: 26)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }

                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: min(465.0, refA4 + 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Text("+")
                            .font(AidaTheme.compactMonoFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 22, height: 26)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                Spacer(minLength: 2)

                // NEEDLE / STROBE
                HStack(spacing: 2) {
                    modeToggleBtn(title: "NEEDLE", active: !isStrobe) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerDisplay, plain: 0.0)
                    }
                    modeToggleBtn(title: "STROBE", active: isStrobe) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerDisplay, plain: 1.0)
                    }
                }

                // # / b
                HStack(spacing: 2) {
                    modeToggleBtn(title: "#", active: !useFlat, width: 24) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerAccidentals, plain: 0.0)
                    }
                    modeToggleBtn(title: "b", active: useFlat, width: 24) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerAccidentals, plain: 1.0)
                    }
                }
            }
        }
        .padding(compact ? 10 : 14)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(inTune ? AidaTheme.tunerInTune : AidaTheme.barBorder, lineWidth: 1.3)
        )
        .onChange(of: inTune) { _, newValue in
            if newValue && !wasInTune {
                AidaHaptics.successLock()
            }
            wasInTune = newValue
        }
    }

    private func modeToggleBtn(
        title: String,
        active: Bool,
        width: CGFloat? = nil,
        action: @escaping () -> Void
    ) -> some View {
        Button {
            action()
            AidaHaptics.lightTap()
        } label: {
            Text(title)
                .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .padding(.horizontal, width == nil ? 7 : 0)
                .frame(width: width, height: 26)
                .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func needleArcCanvas(cents: Double, hasNote: Bool, isHolding: Bool, inTune: Bool) -> some View {
        let clamped = hasNote && cents.isFinite ? min(max(cents, -50.0), 50.0) : 0.0
        return Canvas { context, size in
            let arcCenter = CGPoint(x: size.width * 0.5, y: size.height + size.width * 0.44)
            let radius = size.width * 0.52
            let halfSpan = 32.0 * .pi / 180.0

            if inTune {
                let lockPt = CGPoint(x: arcCenter.x, y: arcCenter.y - radius)
                context.fill(
                    Path(ellipseIn: CGRect(x: lockPt.x - 18, y: lockPt.y - 18, width: 36, height: 36)),
                    with: .color(AidaTheme.tunerInTune.opacity(0.18))
                )
            }

            for i in -12...12 {
                let frac = Double(i) / 12.0
                let segCents = frac * 50.0
                let angle = -Double.pi * 0.5 + frac * halfSpan
                let innerR = radius - (i == 0 ? 15.0 : 11.0)
                let outerR = radius + (i == 0 ? 7.0 : 4.0)
                let p0 = CGPoint(x: arcCenter.x + CGFloat(cos(angle)) * innerR, y: arcCenter.y + CGFloat(sin(angle)) * innerR)
                let p1 = CGPoint(x: arcCenter.x + CGFloat(cos(angle)) * outerR, y: arcCenter.y + CGFloat(sin(angle)) * outerR)

                let lit: Bool = if !hasNote {
                    false
                } else if inTune {
                    abs(i) <= 1
                } else if clamped < 0.0 {
                    segCents <= 0.0 && segCents >= clamped - 2.2
                } else {
                    segCents >= 0.0 && segCents <= clamped + 2.2
                }

                let col: Color = if !lit {
                    AidaTheme.meterUnlit
                } else if isHolding {
                    AidaTheme.tunerHoldDim
                } else if inTune {
                    AidaTheme.tunerInTune
                } else if abs(segCents) <= 15.0 {
                    AidaTheme.tunerAmber
                } else {
                    AidaTheme.tunerCrimson
                }

                var tick = Path()
                tick.move(to: p0)
                tick.addLine(to: p1)
                context.stroke(tick, with: .color(col), lineWidth: i == 0 ? 4.0 : 3.0)
            }

            if hasNote {
                let frac = clamped / 50.0
                let angle = -Double.pi * 0.5 + frac * halfSpan
                let p0 = CGPoint(x: arcCenter.x + CGFloat(cos(angle)) * (radius - 19.0), y: arcCenter.y + CGFloat(sin(angle)) * (radius - 19.0))
                let p1 = CGPoint(x: arcCenter.x + CGFloat(cos(angle)) * (radius + 10.0), y: arcCenter.y + CGFloat(sin(angle)) * (radius + 10.0))
                var needle = Path()
                needle.move(to: p0)
                needle.addLine(to: p1)
                let needleCol = isHolding ? AidaTheme.tunerHoldDim : (inTune ? AidaTheme.tunerInTune : AidaTheme.silkscreenIvory)
                context.stroke(needle, with: .color(needleCol), lineWidth: 2.2)
            }
        }
    }

    private func strobeTrackCanvas(
        date: Date,
        cents: Double,
        hasNote: Bool,
        isLocked: Bool,
        isHolding: Bool,
        inTune: Bool
    ) -> some View {
        let dt = min(max(date.timeIntervalSince(lastFrameDate), 0.0), 0.05)
        let velocity: Double = (isLocked && cents.isFinite && abs(cents) > 0.5)
            ? min(max(cents, -50.0), 50.0) * 0.06
            : 0.0
        let phase = (strobePhase + velocity * dt).truncatingRemainder(dividingBy: 1.0)
        let normPhase = phase < 0 ? phase + 1.0 : phase

        DispatchQueue.main.async {
            lastFrameDate = date
            strobePhase = normPhase
        }

        let bandCol: Color = if !hasNote {
            AidaTheme.meterUnlit
        } else if isHolding {
            AidaTheme.tunerHoldDim
        } else if inTune {
            AidaTheme.tunerInTune
        } else if abs(cents) <= 15.0 {
            AidaTheme.tunerAmber
        } else {
            AidaTheme.tunerCrimson
        }

        return Canvas { context, size in
            let inner = CGRect(x: 8, y: 10, width: max(size.width - 16, 20), height: max(size.height - 20, 20))
            let upperH = inner.height * 0.46
            let lowerH = inner.height * 0.28
            let upperY = inner.minY
            let lowerY = inner.minY + upperH + 5

            let periodU = inner.width / 10.0
            let shiftU = CGFloat(normPhase) * periodU
            for k in -1...11 {
                let x = inner.minX + CGFloat(k) * periodU + shiftU
                let rect = CGRect(x: x, y: upperY, width: periodU * 0.56, height: upperH)
                context.fill(Path(roundedRect: rect, cornerRadius: 3), with: .color(bandCol))
            }

            let periodL = inner.width / 20.0
            let shiftL = CGFloat((normPhase * 2.0).truncatingRemainder(dividingBy: 1.0)) * periodL
            for k in -1...21 {
                let x = inner.minX + CGFloat(k) * periodL + shiftL
                let rect = CGRect(x: x, y: lowerY, width: periodL * 0.52, height: lowerH)
                context.fill(Path(roundedRect: rect, cornerRadius: 2), with: .color(bandCol.opacity(0.62)))
            }

            var refLine = Path()
            refLine.move(to: CGPoint(x: size.width * 0.5, y: 4))
            refLine.addLine(to: CGPoint(x: size.width * 0.5, y: size.height - 4))
            context.stroke(refLine, with: .color(inTune ? AidaTheme.tunerInTune : AidaTheme.barBorder), lineWidth: 1.5)
        }
        .clipped()
    }

    private static func noteNameAndOctave(midi: Int, flat: Bool) -> (String, String) {
        let sharpNames = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
        let flatNames = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]
        let names = flat ? flatNames : sharpNames
        let pitchClass = ((midi % 12) + 12) % 12
        let octave = (midi / 12) - 1
        return (names[pitchClass], "\(octave)")
    }
}

// MARK: - 5. Comp 3 Standalone Audio & I/O Settings Modal (`AidaStandaloneSettingsModal`)

/// Landscape Comp 3 Audio & I/O Settings modal matching `crates/aidadx_ui/src/widgets.rs::AidaStandaloneSettingsModal`.
public struct AidaStandaloneSettingsOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?
    let layout: AidaStageLayout

    public init(
        viewModel: AidaViewModel,
        standaloneAudio: AidaStandaloneAudioManager?,
        layout: AidaStageLayout
    ) {
        self.viewModel = viewModel
        self.standaloneAudio = standaloneAudio
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape

        VStack(alignment: .leading, spacing: compact ? 6 : 10) {
            // Header
            HStack(spacing: 8) {
                Text("AUDIO & I/O SETTINGS")
                    .font(AidaTheme.condensedFont(compact ? 12 : 14, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)

                Spacer()

                if let audio = standaloneAudio {
                    Button {
                        audio.refreshAvailableInputs()
                        AidaHaptics.lightTap()
                    } label: {
                        Text("REFRESH DEVICES")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                            .padding(.horizontal, 8)
                            .frame(height: 24)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 8)
                        .frame(height: 24)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            if let audio = standaloneAudio {
                StandaloneSettingsBody(audio: audio, viewModel: viewModel, compact: compact)
            } else {
                Text("Running in AUv3 host mode. Audio devices and buffer sizes are managed by the host DAW.")
                    .font(AidaTheme.compactSilkscreenFont(11, weight: .regular))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
            }
        }
        .padding(compact ? 10 : 14)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
    }
}

private struct StandaloneSettingsBody: View {
    @ObservedObject var audio: AidaStandaloneAudioManager
    @ObservedObject var viewModel: AidaViewModel
    let compact: Bool

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: compact ? 8 : 10) {
                // 1. Audio Input & Mic Permission Status + Toggle
                HStack(spacing: 8) {
                    Text("AUDIO INPUT")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    let stateLabel = audio.permissionDenied
                        ? "Blocked"
                        : (audio.isInputEnabled ? "Active" : "Muted")
                    let stateCol: Color = audio.permissionDenied
                        ? AidaTheme.meterRed
                        : (audio.isInputEnabled ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                    Text(stateLabel)
                        .font(AidaTheme.compactMonoFont(11))
                        .foregroundStyle(stateCol)

                    Text("·")
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    let permLabel = audio.permissionDenied
                        ? "Permission Denied"
                        : (audio.permissionGranted ? "Permission Granted" : "Prompt on Enable")
                    Text(permLabel)
                        .font(AidaTheme.compactMonoFont(11))
                        .foregroundStyle(audio.permissionDenied ? AidaTheme.meterRed : (audio.permissionGranted ? AidaTheme.meterGreen : AidaTheme.silkscreenBrass))

                    Spacer()

                    Button {
                        audio.toggleAudioInput()
                        AidaHaptics.lightTap()
                    } label: {
                        Text(audio.isInputEnabled ? "MUTE INPUT" : "ENABLE INPUT")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(audio.isInputEnabled ? AidaTheme.silkscreenIvory : AidaTheme.baffleDarkInk)
                            .padding(.horizontal, 10)
                            .frame(height: 26)
                            .background(audio.isInputEnabled ? AidaTheme.pillSurface : AidaTheme.acidLimeFocus, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(audio.isInputEnabled ? AidaTheme.pillBorder : AidaTheme.acidLimeBright, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                // 2. Input Device Picker + Dynamic Input Channel Selector (`CH 1..N`)
                VStack(alignment: .leading, spacing: 4) {
                    Text("INPUT DEVICE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    Menu {
                        ForEach(audio.availableInputs, id: \.uid) { port in
                            Button {
                                audio.selectInputPort(port)
                            } label: {
                                HStack {
                                    Text(port.portName)
                                    if audio.activeInputPortUID == port.uid {
                                        Image(systemName: "checkmark")
                                    }
                                }
                            }
                        }
                    } label: {
                        HStack {
                            let activeName = audio.availableInputs.first(where: { $0.uid == audio.activeInputPortUID })?.portName
                                ?? audio.availableInputs.first?.portName
                                ?? "Default Input"
                            Text(activeName)
                                .font(AidaTheme.compactMonoFont(11.5))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                            Spacer()
                            Image(systemName: "chevron.down")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                        }
                        .padding(.horizontal, 8)
                        .frame(height: 28)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }

                    // Dynamic Channel Buttons (`MIX` + `CH 1..N`)
                    let chCount = max(audio.maxInputChannels, 2)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 4) {
                            Text("INPUT CHANNEL")
                                .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                            channelButton(mode: 0, label: "CH 1+2")
                            ForEach(1...chCount, id: \.self) { ch in
                                channelButton(mode: ch, label: "CH \(ch)")
                            }
                        }
                    }
                }

                // 3. Output Route (`AVRoutePickerView` + readout)
                HStack(spacing: 8) {
                    Text("OUTPUT ROUTE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    Text(audio.outputPortName)
                        .font(AidaTheme.compactMonoFont(11.5))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                    Spacer()
                    AidaRoutePickerView()
                        .frame(width: 34, height: 28)
                }

                // 4. Buffer Size Pills (`64, 128, 256, 512, 1024`)
                VStack(alignment: .leading, spacing: 4) {
                    Text("BUFFER SIZE (SAMPLES)")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    HStack(spacing: 4) {
                        ForEach(AidaStandaloneAudioManager.supportedBufferFrames, id: \.self) { frames in
                            let active = audio.bufferFrames == frames
                            Button {
                                audio.selectBufferFrames(frames)
                            } label: {
                                Text(verbatim: "\(frames)")
                                    .font(AidaTheme.compactMonoFont(11))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                    .frame(maxWidth: .infinity, minHeight: 26)
                                    .background(active ? AidaTheme.pillActiveOlive : AidaTheme.stageObsidian, in: RoundedRectangle(cornerRadius: 4))
                                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                // 5. 220 Hz Test Tone + Stream Status
                HStack(spacing: 8) {
                    Button {
                        audio.toggleTestTone()
                    } label: {
                        Text(audio.isTestToneEnabled ? "Stop 220 Hz Test Tone" : "220 Hz Test Tone")
                            .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                            .foregroundStyle(audio.isTestToneEnabled ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                            .padding(.horizontal, 10)
                            .frame(height: 26)
                            .background(audio.isTestToneEnabled ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(audio.isTestToneEnabled ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)

                    Spacer()

                    Text(audio.routeDescription)
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .lineLimit(1)
                }
            }
        }
    }

    private func channelButton(mode: Int, label: String) -> some View {
        let active = audio.inputChannelMode == mode
        return Button {
            audio.selectInputChannelMode(mode)
        } label: {
            Text(label)
                .font(AidaTheme.compactMonoFont(10.5))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .padding(.horizontal, 8)
                .frame(height: 24)
                .background(active ? AidaTheme.pillActiveOlive : AidaTheme.stageObsidian, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}

// MARK: - 6. AUv3 Info & Rigs Overlay

/// Landscape AUv3 Gear modal providing host audio status, quick Rigs access, and Reset All.
public struct AidaLandscapeRigsInfoOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape

        VStack(alignment: .leading, spacing: compact ? 8 : 12) {
            HStack {
                Text("RIGS & HOST INFO (AUv3)")
                    .font(AidaTheme.condensedFont(compact ? 12 : 14, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                Spacer()
                Button {
                    viewModel.closeAllBays()
                } label: {
                    Text("CLOSE")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 8)
                        .frame(height: 24)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            VStack(alignment: .leading, spacing: 6) {
                infoRow("Host Sample Rate / Block", viewModel.hostAudioStatusText)
                infoRow("Algorithmic PDC Latency", "\(viewModel.telemetrySnapshot.latency_samples) spl")
                infoRow(
                    "Transport",
                    viewModel.isHostTempoActive
                        ? String(format: "HOST · %.1f BPM", viewModel.activeBpm)
                        : String(format: "INTERNAL · %.0f BPM", viewModel.activeBpm)
                )
                infoRow("Active Rig", viewModel.activeRigDisplayName)
            }
            .padding(10)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            HStack(spacing: 8) {
                Button {
                    viewModel.closeAllBays()
                    viewModel.showRigsSheet = true
                } label: {
                    Text("MANAGE RIGS & FOLDERS...")
                        .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                        .frame(maxWidth: .infinity, minHeight: 32)
                        .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Button {
                    viewModel.resetAllParameters()
                    AidaHaptics.mediumImpact()
                } label: {
                    Text("RESET ALL")
                        .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 32)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            Spacer(minLength: 0)
        }
        .padding(compact ? 10 : 14)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
    }

    private func infoRow(_ title: String, _ value: String) -> some View {
        HStack {
            Text(title)
                .font(AidaTheme.compactSilkscreenFont(11, weight: .regular))
                .foregroundStyle(AidaTheme.silkscreenMuted)
            Spacer()
            Text(value)
                .font(AidaTheme.compactMonoFont(11))
                .foregroundStyle(AidaTheme.silkscreenIvory)
        }
    }
}
