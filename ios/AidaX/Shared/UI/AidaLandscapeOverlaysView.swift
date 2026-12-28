import SwiftUI

// MARK: - 1. TONEX Top Drop-Down: Noise Gate (`AidaGateBayOverlay`)

public struct AidaGateBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    @ObservedObject var telemetry: AidaTelemetryState
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.telemetry = viewModel.telemetry
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let knobSz: CGFloat = compact ? 34 : 42
        let active = !viewModel.isBlockBypassed(.gate)
        let grNorm = CGFloat(viewModel.gateGainReductionNormalized)
        let grDb = telemetry.telemetrySnapshot.gate_gr_db

        VStack(spacing: compact ? 6 : 8) {
            // Primary Row
            HStack(spacing: compact ? 8 : 14) {
                AidaTonexPowerButton(active: active) {
                    viewModel.toggleBlockBypass(.gate)
                }

                VStack(alignment: .leading, spacing: 2) {
                    Text("NOISE GATE")
                        .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                    HStack(spacing: 4) {
                        Text(String(format: "GR %.1f dB", grDb))
                            .font(AidaTheme.compactMonoFont(9.5))
                            .foregroundStyle(grNorm > 0.05 ? AidaTheme.warnAmber : AidaTheme.silkscreenMuted)
                        GeometryReader { g in
                            ZStack(alignment: .leading) {
                                RoundedRectangle(cornerRadius: 2).fill(AidaTheme.meterWell)
                                RoundedRectangle(cornerRadius: 2)
                                    .fill(grNorm > 0.6 ? AidaTheme.gateGrFillDeep : AidaTheme.gateGrFillStart)
                                    .frame(width: max(g.size.width * grNorm, 0))
                            }
                        }
                        .frame(width: 48, height: 5)
                    }
                }
                .fixedSize()

                Spacer(minLength: 4)

                HStack(spacing: compact ? 8 : 16) {
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateThresh, label: "THRESH", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHyst, label: "HYST", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateHold, label: "HOLD", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRelease, label: "RELEASE", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateRange, label: "RANGE", dialSize: knobSz)
                }

                Spacer(minLength: 4)

                // Right actions: MORE / RESET / CLOSE
                HStack(spacing: 6) {
                    tonexMoreButton(expanded: viewModel.gateAdvancedOpen) {
                        viewModel.gateAdvancedOpen.toggle()
                    }
                    tonexResetButton {
                        for addr in AidaExtParamAddr.gateThresh...AidaExtParamAddr.gateLookahead {
                            viewModel.resetToDefault(address: addr)
                        }
                    }
                    AidaTonexCloseButton { viewModel.closeAllBays() }
                }
            }

            // Expandable 2nd Row (`MORE ⌄`)
            if viewModel.gateAdvancedOpen {
                Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                HStack(spacing: compact ? 10 : 18) {
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateAttack, label: "ATTACK", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.gateScHpf, label: "SC HPF", dialSize: compact ? 32 : 38)

                    VStack(alignment: .leading, spacing: 3) {
                        Text("POSITION")
                            .font(AidaTheme.compactSilkscreenFont(9, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        AidaExtSegmentedControl(
                            viewModel: viewModel,
                            address: AidaExtParamAddr.gatePos,
                            fallbackLabels: ["PRE", "POST"],
                            activeColor: AidaTheme.acidLimeFocus,
                            activeFill: AidaTheme.pillActiveOlive
                        )
                    }

                    VStack(alignment: .leading, spacing: 3) {
                        Text("MODE")
                            .font(AidaTheme.compactSilkscreenFont(9, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        AidaExtSegmentedControl(
                            viewModel: viewModel,
                            address: AidaExtParamAddr.gateMode,
                            fallbackLabels: ["GATE", "EXP"],
                            activeColor: AidaTheme.acidLimeFocus,
                            activeFill: AidaTheme.pillActiveOlive
                        )
                    }

                    AidaExtTogglePill(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.gateLookahead,
                        label: "LOOKAHEAD",
                        activeColor: AidaTheme.gateLookaheadAccent,
                        activeFill: AidaTheme.gateLookaheadFill
                    )

                    Spacer(minLength: 0)
                }
            }
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.acidLimeFocus.opacity(0.65)).frame(height: 1.5)
        }
    }
}

// MARK: - 2. TONEX Top Drop-Down: Stereo Delay (`AidaDelayBayOverlay`)

public struct AidaDelayBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let knobSz: CGFloat = compact ? 34 : 42
        let active = !viewModel.isBlockBypassed(.delay)
        let synced = viewModel.plainValue(address: AidaExtParamAddr.delaySync) > 0.5
        let modeLabels = viewModel.specsByAddress[AidaExtParamAddr.delayMode]?.enumLabels ?? ["Digital", "Analog", "Tape", "Ping-Pong"]
        let curModeIdx = min(max(Int(viewModel.plainValue(address: AidaExtParamAddr.delayMode).rounded()), 0), max(modeLabels.count - 1, 0))

        VStack(spacing: compact ? 6 : 8) {
            HStack(spacing: compact ? 8 : 14) {
                AidaTonexPowerButton(active: active) {
                    viewModel.toggleBlockBypass(.delay)
                }

                VStack(alignment: .leading, spacing: 3) {
                    Text("STEREO DELAY")
                        .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)

                    Menu {
                        ForEach(Array(modeLabels.enumerated()), id: \.offset) { idx, name in
                            Button {
                                viewModel.setPlainValue(address: AidaExtParamAddr.delayMode, plain: Float(idx))
                                AidaHaptics.lightTap()
                            } label: {
                                HStack {
                                    Text(name)
                                    if idx == curModeIdx { Image(systemName: "checkmark") }
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(modeLabels.indices.contains(curModeIdx) ? modeLabels[curModeIdx] : "Digital")
                                .font(AidaTheme.compactMonoFont(10))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                            Image(systemName: "chevron.down")
                                .font(.system(size: 8, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenBrass)
                        }
                        .padding(.horizontal, 7)
                        .frame(height: 22)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                }
                .fixedSize()

                Spacer(minLength: 4)

                HStack(spacing: compact ? 8 : 16) {
                    AidaTonexArcKnob(
                        viewModel: viewModel,
                        address: synced ? AidaExtParamAddr.delaySubdiv : AidaExtParamAddr.delayTimeMs,
                        label: synced ? "SUBDIV" : "TIME",
                        dialSize: knobSz
                    )
                    AidaTonexArcKnob(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delayFeedback,
                        label: "FEEDBACK",
                        dialSize: knobSz,
                        warnAbove: 100.0
                    )
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayMix, label: "MIX", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayLoCut, label: "LOW CUT", dialSize: knobSz)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayHiCut, label: "HIGH CUT", dialSize: knobSz)
                }

                Spacer(minLength: 4)

                HStack(spacing: 5) {
                    AidaExtTogglePill(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delaySync,
                        label: "SYNC",
                        activeColor: AidaTheme.delayHostSyncAccent,
                        activeFill: AidaTheme.delayHostSyncFill
                    )
                    AidaExtTogglePill(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.delayTrails,
                        label: "TRAILS",
                        activeColor: AidaTheme.acidLimeFocus,
                        activeFill: AidaTheme.pillActiveOlive
                    )
                    tonexMoreButton(expanded: viewModel.delayAdvancedOpen) {
                        viewModel.delayAdvancedOpen.toggle()
                    }
                    tonexResetButton {
                        for addr in AidaExtParamAddr.delayMode...AidaExtParamAddr.delayTrails {
                            viewModel.resetToDefault(address: addr)
                        }
                    }
                    AidaTonexCloseButton { viewModel.closeAllBays() }
                }
            }

            if viewModel.delayAdvancedOpen {
                Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                HStack(spacing: compact ? 10 : 18) {
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayRatio, label: "L/R RATIO", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModRate, label: "MOD RATE", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayModDepth, label: "MOD DEPTH", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDrive, label: "DRIVE", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayDuck, label: "DUCK", dialSize: compact ? 32 : 38)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.delayWidth, label: "WIDTH", dialSize: compact ? 32 : 38)
                    Spacer(minLength: 0)
                }
            }
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.acidLimeFocus.opacity(0.65)).frame(height: 1.5)
        }
    }
}

// MARK: - 3. TONEX Top Drop-Down: Vintage Reverb (`AidaReverbBayOverlay`)

public struct AidaReverbBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let knobSz: CGFloat = compact ? 34 : 42
        let active = !viewModel.isBlockBypassed(.reverb)
        let eraAccent = viewModel.activeReverbEraColor
        let eraFill = viewModel.activeReverbEraFill
        let modeLabels = viewModel.specsByAddress[AidaExtParamAddr.reverbMode]?.enumLabels ?? ["Concert Hall", "Plate", "Room", "Spring"]
        let curModeIdx = min(max(Int(viewModel.plainValue(address: AidaExtParamAddr.reverbMode).rounded()), 0), max(modeLabels.count - 1, 0))

        VStack(spacing: compact ? 6 : 8) {
            HStack(spacing: compact ? 8 : 14) {
                AidaTonexPowerButton(active: active, accent: eraAccent) {
                    viewModel.toggleBlockBypass(.reverb)
                }

                VStack(alignment: .leading, spacing: 3) {
                    Text("VINTAGE REVERB")
                        .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                        .foregroundStyle(AidaTheme.silkscreenIvory)

                    Menu {
                        ForEach(Array(modeLabels.enumerated()), id: \.offset) { idx, name in
                            Button {
                                viewModel.setPlainValue(address: AidaExtParamAddr.reverbMode, plain: Float(idx))
                                AidaHaptics.lightTap()
                            } label: {
                                HStack {
                                    Text(name)
                                    if idx == curModeIdx { Image(systemName: "checkmark") }
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(modeLabels.indices.contains(curModeIdx) ? modeLabels[curModeIdx] : "Hall")
                                .font(AidaTheme.compactMonoFont(10))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                            Image(systemName: "chevron.down")
                                .font(.system(size: 8, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenBrass)
                        }
                        .padding(.horizontal, 7)
                        .frame(height: 22)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                }
                .fixedSize()

                Spacer(minLength: 4)

                HStack(spacing: compact ? 8 : 16) {
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbMix, label: "MIX", dialSize: knobSz, accentColor: eraAccent)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbPreDelay, label: "PRE-DELAY", dialSize: knobSz, accentColor: eraAccent)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDecay, label: "DECAY", dialSize: knobSz, accentColor: eraAccent)
                    AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbSize, label: "SIZE", dialSize: knobSz, accentColor: eraAccent)
                }

                Spacer(minLength: 4)

                HStack(spacing: 5) {
                    AidaExtSegmentedControl(
                        viewModel: viewModel,
                        address: AidaExtParamAddr.reverbColor,
                        fallbackLabels: ["70s", "80s", "NOW"],
                        activeColor: eraAccent,
                        activeFill: eraFill
                    )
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
                    tonexMoreButton(expanded: viewModel.reverbAdvancedOpen) {
                        viewModel.reverbAdvancedOpen.toggle()
                    }
                    tonexResetButton {
                        for addr in AidaExtParamAddr.reverbMode...AidaExtParamAddr.reverbTrails {
                            viewModel.resetToDefault(address: addr)
                        }
                    }
                    AidaTonexCloseButton { viewModel.closeAllBays() }
                }
            }

            if viewModel.reverbAdvancedOpen {
                Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: compact ? 10 : 14) {
                        let subSz: CGFloat = compact ? 30 : 36
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHf, label: "HI FREQ", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampHs, label: "HI SHELF", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBf, label: "BASS FRQ", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDampBm, label: "BASS MLT", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbAttack, label: "ATTACK", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffEarly, label: "EARLY", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbDiffLate, label: "LATE", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModRate, label: "MOD RATE", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbModDepth, label: "MOD DPTH", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbLoCut, label: "LOW CUT", dialSize: subSz, accentColor: eraAccent)
                        AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverbHiCut, label: "HIGH CUT", dialSize: subSz, accentColor: eraAccent)
                    }
                }
            }
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(eraAccent.opacity(0.75)).frame(height: 1.5)
        }
    }
}

// MARK: - 4. TONEX Top Drop-Down: Fine-Tune & Oversampling (`AidaFineTuneDropDownOverlay`)

public struct AidaFineTuneDropDownOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let knobSz: CGFloat = compact ? 34 : 42
        let dcActive = viewModel.plainValue(.dcBlocker) > 0.5
        let curOs = viewModel.oversamplingFactor

        HStack(spacing: compact ? 8 : 14) {
            VStack(alignment: .leading, spacing: 4) {
                Text("FINE-TUNE")
                    .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)

                Button {
                    viewModel.toggleSwitch(.dcBlocker)
                    AidaHaptics.lightTap()
                } label: {
                    HStack(spacing: 4) {
                        Circle()
                            .fill(dcActive ? AidaTheme.acidLimeFocus : Color.clear)
                            .overlay(Circle().strokeBorder(dcActive ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted, lineWidth: 1))
                            .frame(width: 6, height: 6)
                        Text("DC 35 HZ")
                            .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                            .foregroundStyle(dcActive ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    }
                    .padding(.horizontal, 7)
                    .frame(height: 22)
                    .background(dcActive ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(dcActive ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
            .fixedSize()

            Spacer(minLength: 4)

            HStack(spacing: compact ? 8 : 16) {
                ForEach(AidaStageLayout.fineTuneTrims) { trim in
                    AidaTonexArcKnob(viewModel: viewModel, address: trim.address, label: trim.label, dialSize: knobSz)
                }
            }

            Spacer(minLength: 4)

            // Oversampling 1x | 2x | 4x + RESET + CLOSE
            HStack(spacing: 6) {
                HStack(spacing: 1) {
                    Text("OS:")
                        .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .padding(.leading, 5)
                        .padding(.trailing, 2)
                    ForEach([(0, "1x"), (1, "2x"), (2, "4x")], id: \.0) { factor, title in
                        let sel = (curOs == factor)
                        Button {
                            viewModel.oversamplingFactor = factor
                        } label: {
                            Text(title)
                                .font(AidaTheme.compactMonoFont(10, weight: .bold))
                                .foregroundStyle(sel ? AidaTheme.acidLimeBright : AidaTheme.silkscreenMuted)
                                .padding(.horizontal, 6)
                                .frame(height: 22)
                                .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(1)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

                tonexResetButton {
                    for trim in AidaStageLayout.fineTuneTrims {
                        viewModel.resetToDefault(address: trim.address)
                    }
                    viewModel.resetToDefault(.dcBlocker)
                    viewModel.oversamplingFactor = 0
                }
                AidaTonexCloseButton { viewModel.closeAllBays() }
            }
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.acidLimeFocus.opacity(0.65)).frame(height: 1.5)
        }
    }
}

// MARK: - 5. TONEX Top Drop-Down: Cabinet IR (`AidaCabIrDropDownOverlay`)

public struct AidaCabIrDropDownOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let active = !viewModel.isBlockBypassed(.cab)
        let presets = viewModel.cabinetPresets
        let idx = viewModel.selectedCabinetIndex
        let activeName = presets.indices.contains(idx) ? presets[idx].displayName : "Default Cabinet IR"

        HStack(spacing: compact ? 8 : 16) {
            AidaTonexPowerButton(active: active) {
                viewModel.toggleBlockBypass(.cab)
            }

            VStack(alignment: .leading, spacing: 2) {
                Text("CABINET IR CONVOLVER")
                    .font(AidaTheme.condensedFont(compact ? 11.5 : 13, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                Text("Zero-Latency Two-Stage FFT")
                    .font(AidaTheme.compactSilkscreenFont(9.5, weight: .regular))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
            }
            .fixedSize()

            // Active IR Selector Strip
            HStack(spacing: 4) {
                Button {
                    viewModel.stepCabinet(delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 28, height: 28)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Text(activeName)
                    .font(AidaTheme.compactMonoFont(11.5))
                    .foregroundStyle(active ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .padding(.horizontal, 12)
                    .frame(minWidth: 180, maxWidth: 340, minHeight: 28)
                    .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

                Button {
                    viewModel.stepCabinet(delta: 1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 28, height: 28)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }

            Button {
                viewModel.activeDocumentPicker = .cabinetIR
                AidaHaptics.lightTap()
            } label: {
                Label("LOAD IR", systemImage: "folder")
                    .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .padding(.horizontal, 10)
                    .frame(height: 28)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)

            Button {
                viewModel.activeDocumentPicker = .cabinetFolder
                AidaHaptics.lightTap()
            } label: {
                Label("FOLDER", systemImage: "folder.badge.plus")
                    .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .padding(.horizontal, 10)
                    .frame(height: 28)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)

            Spacer(minLength: 4)

            AidaTonexCloseButton { viewModel.closeAllBays() }
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.acidLimeFocus.opacity(0.65)).frame(height: 1.5)
        }
    }
}

// MARK: - 6. TONEX Top Drop-Down: Chromatic Tuner (`AidaTunerModalOverlay`)

public struct AidaTunerModalOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    @ObservedObject var telemetry: AidaTelemetryState
    let layout: AidaStageLayout

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var strobePhase: Double = 0.0
    @State private var lastFrameDate: Date = Date()
    @State private var wasInTune: Bool = false

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.telemetry = viewModel.telemetry
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let tel = telemetry.telemetrySnapshot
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

        HStack(spacing: compact ? 10 : 16) {
            // Left: Note Readout + Freq / Cents
            VStack(spacing: 2) {
                HStack(spacing: 6) {
                    if inTune {
                        Text("▸")
                            .font(.system(size: 16, weight: .black))
                            .foregroundStyle(AidaTheme.tunerInTune)
                    }
                    HStack(alignment: .firstTextBaseline, spacing: 1) {
                        Text(noteParts.0)
                            .font(AidaTheme.compactMonoFont(compact ? 30 : 38, weight: .bold))
                            .foregroundStyle(noteColor)
                        if !noteParts.1.isEmpty {
                            Text(noteParts.1)
                                .font(AidaTheme.compactMonoFont(compact ? 14 : 17, weight: .bold))
                                .foregroundStyle(noteColor)
                        }
                    }
                    if inTune {
                        Text("◂")
                            .font(.system(size: 16, weight: .black))
                            .foregroundStyle(AidaTheme.tunerInTune)
                    }
                }
                HStack(spacing: 10) {
                    Text(hasNote && tel.tuner_freq_hz > 0 ? String(format: "%.1f Hz", tel.tuner_freq_hz) : "---.- Hz")
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                    Text(hasNote && tel.tuner_cents.isFinite ? String(format: "%+.1f ct", abs(tel.tuner_cents) < 0.05 ? 0.0 : tel.tuner_cents) : "--.- ct")
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(centsColor)
                }
            }
            .frame(minWidth: compact ? 110 : 140)

            // Center: Wide Needle or Strobe Meter Canvas
            Group {
                if isStrobe {
                    TimelineView(.animation(minimumInterval: 1.0 / 60.0, paused: reduceMotion)) { ctx in
                        strobeTrackCanvas(date: ctx.date, cents: cents, hasNote: hasNote, isLocked: isLocked, isHolding: isHolding, inTune: inTune)
                    }
                } else {
                    needleArcCanvas(cents: cents, hasNote: hasNote, isHolding: isHolding, inTune: inTune)
                }
            }
            .frame(maxWidth: .infinity)
            .frame(height: compact ? 76 : 98)
            .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(inTune ? AidaTheme.tunerInTune : AidaTheme.barBorder, lineWidth: 1))

            // Right: Controls Stack (MUTE, A4, NEEDLE/STROBE, #/b, CLOSE)
            VStack(alignment: .trailing, spacing: 6) {
                HStack(spacing: 5) {
                    Button {
                        viewModel.toggleSwitch(address: AidaExtParamAddr.tunerMute)
                        AidaHaptics.mediumImpact()
                    } label: {
                        Text(muted ? "MUTE" : "LIVE")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 48, height: 24)
                            .background(muted ? AidaTheme.tunerMuteCrimsonBg : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(muted ? AidaTheme.tunerCrimson : AidaTheme.acidLimeFocus, lineWidth: 1))
                    }
                    .buttonStyle(.plain)

                    modeToggleBtn(title: "NEEDLE", active: !isStrobe) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerDisplay, plain: 0.0)
                    }
                    modeToggleBtn(title: "STROBE", active: isStrobe) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerDisplay, plain: 1.0)
                    }
                    AidaTonexCloseButton { viewModel.closeAllBays() }
                }

                HStack(spacing: 4) {
                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: max(415.0, refA4 - 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Text("-")
                            .font(AidaTheme.compactMonoFont(11, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 22, height: 24)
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
                            .font(AidaTheme.compactMonoFont(10))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                            .padding(.horizontal, 6)
                            .frame(height: 24)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }

                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: min(465.0, refA4 + 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Text("+")
                            .font(AidaTheme.compactMonoFont(11, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(width: 22, height: 24)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)

                    modeToggleBtn(title: "#", active: !useFlat, width: 24) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerAccidentals, plain: 0.0)
                    }
                    modeToggleBtn(title: "b", active: useFlat, width: 24) {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerAccidentals, plain: 1.0)
                    }
                }
            }
            .fixedSize()
        }
        .padding(.horizontal, compact ? 10 : 18)
        .padding(.vertical, compact ? 8 : 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill((inTune ? AidaTheme.tunerInTune : AidaTheme.acidLimeFocus).opacity(0.75)).frame(height: 1.5)
        }
        .onChange(of: inTune) { _, newValue in
            if newValue && !wasInTune { AidaHaptics.successLock() }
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
                .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .padding(.horizontal, width == nil ? 7 : 0)
                .frame(width: width, height: 24)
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
            let halfSpan = 30.0 * .pi / 180.0

            if inTune {
                let lockPt = CGPoint(x: arcCenter.x, y: arcCenter.y - radius)
                context.fill(
                    Path(ellipseIn: CGRect(x: lockPt.x - 16, y: lockPt.y - 16, width: 32, height: 32)),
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

                let lit: Bool = if !hasNote { false }
                    else if inTune { abs(i) <= 1 }
                    else if clamped < 0.0 { segCents <= 0.0 && segCents >= clamped - 2.2 }
                    else { segCents >= 0.0 && segCents <= clamped + 2.2 }

                let col: Color = if !lit { AidaTheme.meterUnlit }
                    else if isHolding { AidaTheme.tunerHoldDim }
                    else if inTune { AidaTheme.tunerInTune }
                    else if abs(segCents) <= 15.0 { AidaTheme.tunerAmber }
                    else { AidaTheme.tunerCrimson }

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

    private func strobeTrackCanvas(date: Date, cents: Double, hasNote: Bool, isLocked: Bool, isHolding: Bool, inTune: Bool) -> some View {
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

        let bandCol: Color = if !hasNote { AidaTheme.meterUnlit }
            else if isHolding { AidaTheme.tunerHoldDim }
            else if inTune { AidaTheme.tunerInTune }
            else if abs(cents) <= 15.0 { AidaTheme.tunerAmber }
            else { AidaTheme.tunerCrimson }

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
                context.fill(Path(roundedRect: CGRect(x: x, y: upperY, width: periodU * 0.56, height: upperH), cornerRadius: 3), with: .color(bandCol))
            }

            let periodL = inner.width / 20.0
            let shiftL = CGFloat((normPhase * 2.0).truncatingRemainder(dividingBy: 1.0)) * periodL
            for k in -1...21 {
                let x = inner.minX + CGFloat(k) * periodL + shiftL
                context.fill(Path(roundedRect: CGRect(x: x, y: lowerY, width: periodL * 0.52, height: lowerH), cornerRadius: 2), with: .color(bandCol.opacity(0.62)))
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

// MARK: - 7. Top-Right Drop-Down: Standalone Audio & I/O Settings (`AidaStandaloneSettingsOverlay`)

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
            HStack(spacing: 8) {
                Text("AUDIO & I/O SETTINGS")
                    .font(AidaTheme.condensedFont(compact ? 12 : 13.5, extraBold: true))
                    .foregroundStyle(AidaTheme.silkscreenIvory)

                Spacer()

                if let audio = standaloneAudio {
                    Button {
                        audio.refreshAvailableInputs()
                        AidaHaptics.lightTap()
                    } label: {
                        Text("REFRESH")
                            .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                            .padding(.horizontal, 8)
                            .frame(height: 24)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                AidaTonexCloseButton { viewModel.closeAllBays() }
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
        .background(Color(red: 0x1D / 255.0, green: 0x1D / 255.0, blue: 0x1B / 255.0), in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.acidLimeFocus.opacity(0.55), lineWidth: 1.2))
    }
}

private struct StandaloneSettingsBody: View {
    @ObservedObject var audio: AidaStandaloneAudioManager
    @ObservedObject var viewModel: AidaViewModel
    let compact: Bool

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: compact ? 8 : 10) {
                // 1. Direct Audio Input Toggle + Permission Status
                HStack(spacing: 8) {
                    Text("AUDIO INPUT")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    let stateLabel = audio.permissionDenied ? "Blocked" : (audio.isInputEnabled ? "Active" : "Muted")
                    let stateCol: Color = audio.permissionDenied ? AidaTheme.meterRed : (audio.isInputEnabled ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                    Text(stateLabel)
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(stateCol)

                    Spacer()

                    Button {
                        audio.toggleAudioInput()
                        AidaHaptics.lightTap()
                    } label: {
                        Text(audio.isInputEnabled ? "MUTE INPUT" : "ENABLE INPUT")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(audio.isInputEnabled ? AidaTheme.silkscreenIvory : AidaTheme.baffleDarkInk)
                            .padding(.horizontal, 10)
                            .frame(height: 24)
                            .background(audio.isInputEnabled ? AidaTheme.pillSurface : AidaTheme.acidLimeFocus, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(audio.isInputEnabled ? AidaTheme.pillBorder : AidaTheme.acidLimeBright, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                // 2. Input Device Picker + Dynamic Input Channel Selector
                VStack(alignment: .leading, spacing: 4) {
                    Text("INPUT DEVICE")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)

                    Menu {
                        ForEach(audio.availableInputs, id: \.uid) { port in
                            Button {
                                audio.selectInputPort(port)
                            } label: {
                                HStack {
                                    Text(port.portName)
                                    if audio.activeInputPortUID == port.uid { Image(systemName: "checkmark") }
                                }
                            }
                        }
                    } label: {
                        HStack {
                            let activeName = audio.availableInputs.first(where: { $0.uid == audio.activeInputPortUID })?.portName
                                ?? audio.availableInputs.first?.portName
                                ?? "Default Input"
                            Text(activeName)
                                .font(AidaTheme.compactMonoFont(11))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                            Spacer()
                            Image(systemName: "chevron.down")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                        }
                        .padding(.horizontal, 8)
                        .frame(height: 26)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }

                    let chCount = max(audio.maxInputChannels, 2)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 4) {
                            Text("CHANNEL")
                                .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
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
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    Text(audio.outputPortName)
                        .font(AidaTheme.compactMonoFont(11))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                    Spacer()
                    AidaRoutePickerView()
                        .frame(width: 32, height: 26)
                }

                // 4. Buffer Size Pills (`64, 128, 256, 512, 1024`)
                VStack(alignment: .leading, spacing: 4) {
                    Text("BUFFER SIZE (SAMPLES)")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    HStack(spacing: 4) {
                        ForEach(AidaStandaloneAudioManager.supportedBufferFrames, id: \.self) { frames in
                            let active = audio.bufferFrames == frames
                            Button {
                                audio.selectBufferFrames(frames)
                            } label: {
                                Text(verbatim: "\(frames)")
                                    .font(AidaTheme.compactMonoFont(10.5))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                    .frame(maxWidth: .infinity, minHeight: 24)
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
                        Text(audio.isTestToneEnabled ? "Stop 220 Hz Tone" : "220 Hz Test Tone")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                            .foregroundStyle(audio.isTestToneEnabled ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                            .padding(.horizontal, 9)
                            .frame(height: 24)
                            .background(audio.isTestToneEnabled ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(audio.isTestToneEnabled ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)

                    Spacer()

                    Text(audio.routeDescription)
                        .font(AidaTheme.compactMonoFont(10))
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
                .font(AidaTheme.compactMonoFont(10))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .padding(.horizontal, 7)
                .frame(height: 22)
                .background(active ? AidaTheme.pillActiveOlive : AidaTheme.stageObsidian, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}

// MARK: - 8. AUv3 Info & Rigs Overlay (`AidaLandscapeRigsInfoOverlay`)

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
                AidaTonexCloseButton { viewModel.closeAllBays() }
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

// MARK: - Private Shared TONEX Drop-Down Action Buttons

private func tonexMoreButton(expanded: Bool, action: @escaping () -> Void) -> some View {
    Button {
        action()
        AidaHaptics.lightTap()
    } label: {
        HStack(spacing: 3) {
            Text(expanded ? "LESS" : "MORE")
                .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                .foregroundStyle(expanded ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
            Image(systemName: expanded ? "chevron.up" : "chevron.down")
                .font(.system(size: 8, weight: .bold))
                .foregroundStyle(expanded ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
        }
        .padding(.horizontal, 8)
        .frame(height: 24)
        .background(expanded ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(expanded ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
    }
    .buttonStyle(.plain)
}

private func tonexResetButton(action: @escaping () -> Void) -> some View {
    Button {
        action()
        AidaHaptics.lightTap()
    } label: {
        Text("RESET")
            .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
            .foregroundStyle(AidaTheme.silkscreenMuted)
            .padding(.horizontal, 8)
            .frame(height: 24)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
    }
    .buttonStyle(.plain)
}
