import SwiftUI

// MARK: - Landscape Comp 3 Drum Machine & Sequencer Bay (`AidaDrumBay`)

/// Landscape Comp 3 Rock & Metal Drum Machine & Step Sequencer overlay matching
/// `crates/aidadx_ui/src/widgets.rs::AidaDrumBay`.
public struct AidaDrumBayOverlay: View {
    @ObservedObject var viewModel: AidaViewModel
    let layout: AidaStageLayout

    public init(viewModel: AidaViewModel, layout: AidaStageLayout) {
        self.viewModel = viewModel
        self.layout = layout
    }

    public var body: some View {
        let compact = layout.isCompactLandscape
        let playing = viewModel.isDrumPlaying
        let hostSync = viewModel.isDrumHostSyncEffective
        let topAccent: Color = playing
            ? (hostSync ? AidaTheme.drumHostSyncAccent : AidaTheme.acidLimeFocus)
            : AidaTheme.silkscreenMuted

        VStack(spacing: compact ? 4 : 6) {
            // Header Band (#1C1C1A): Row 1 + Row 2
            VStack(spacing: compact ? 3 : 5) {
                row1TransportHeader(compact: compact)
                row2ContextHeader(compact: compact)
            }
            .padding(compact ? 4 : 6)
            .background(Color(red: 0x1C / 255.0, green: 0x1C / 255.0, blue: 0x1A / 255.0), in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Center Canvas (GRID | MIDI | MIXER)
            Group {
                switch viewModel.drumUi.view {
                case .grid:
                    drumGridCanvas(compact: compact)
                case .midi:
                    drumMidiCanvas(compact: compact)
                case .mixer:
                    drumMixerCanvas(compact: compact)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

            // Slim inline Status Notice (between center canvas and pinned footer so KICK row is never occluded)
            if let notice = viewModel.drumUi.statusNotice {
                statusNoticeBanner(notice: notice)
            }

            // Pinned Footer: KIT + Load Kit / Starter + 5 Drum Bus Knobs (`LEVEL`, `SMASH`, `ROOM`, `SWING`, `HUMANIZE`)
            pinnedFooter(compact: compact)
        }
        .padding(compact ? 6 : 10)
        .background(AidaTheme.headerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(alignment: .top) {
            RoundedRectangle(cornerRadius: 1)
                .fill(topAccent)
                .frame(height: 2)
                .padding(.horizontal, 8)
                .padding(.top, 1)
        }
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1.2))
        .shadow(color: .black.opacity(0.60), radius: 14, x: 0, y: 6)
    }

    // MARK: - Row 1: Transport & View Header

    private func row1TransportHeader(compact: Bool) -> some View {
        let playing = viewModel.isDrumPlaying
        let hostSyncEff = viewModel.isDrumHostSyncEffective
        let isStandalone = (viewModel.standaloneAudio != nil)
        let bpm = viewModel.drumEffectiveBpm
        let rowH: CGFloat = compact ? 22 : 28

        return HStack(spacing: compact ? 3 : 5) {
            // PLAY / STOP
            Button {
                viewModel.toggleDrumPlay()
            } label: {
                Text(playing ? "■ STOP" : "▶ PLAY")
                    .font(AidaTheme.compactSilkscreenFont(compact ? 9.5 : 11, weight: .bold))
                    .foregroundStyle(playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                    .padding(.horizontal, compact ? 6 : 10)
                    .frame(height: rowH)
                    .background(playing ? AidaTheme.pillActiveOlive : Color(red: 0x27 / 255.0, green: 0x27 / 255.0, blue: 0x24 / 255.0), in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(playing ? AidaTheme.acidLimeFocus : AidaTheme.slotBorderHover, lineWidth: 1.2))
            }
            .buttonStyle(.plain)

            // 1B Count-In
            let countInEff = !hostSyncEff && viewModel.drumUi.config.count_in
            let countInLbl = viewModel.drumUi.countInRemaining > 0
                ? "C\(viewModel.drumUi.countInRemaining)"
                : "1B"
            drumPillButton(
                title: countInLbl,
                active: countInEff,
                dimmed: hostSyncEff,
                mono: true,
                height: rowH
            ) {
                if !hostSyncEff {
                    viewModel.toggleDrumCountIn()
                }
            }

            // BPM readout + stepper + LOCK/FREE + TAP
            HStack(spacing: 2) {
                Button {
                    if !hostSyncEff {
                        viewModel.setDrumBpm(Float(bpm) - 1.0)
                    }
                } label: {
                    Text("-")
                        .font(AidaTheme.compactMonoFont(10.5, weight: .bold))
                        .foregroundStyle(hostSyncEff ? AidaTheme.tunerHoldDim : AidaTheme.silkscreenIvory)
                        .frame(width: compact ? 16 : 20, height: rowH)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .disabled(hostSyncEff)

                Text(String(format: "%.1f BPM", bpm))
                    .font(AidaTheme.compactMonoFont(compact ? 9.5 : 10.5, weight: .semibold))
                    .foregroundStyle(hostSyncEff ? AidaTheme.drumHostSyncAccent : AidaTheme.silkscreenIvory)
                    .padding(.horizontal, compact ? 4 : 6)
                    .frame(height: rowH)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(hostSyncEff ? AidaTheme.drumHostSyncAccent : AidaTheme.slotBorder, lineWidth: 1))
                    .onTapGesture(count: 2) {
                        if !hostSyncEff {
                            viewModel.setDrumBpm(135.0)
                        }
                    }

                Button {
                    if !hostSyncEff {
                        viewModel.setDrumBpm(Float(bpm) + 1.0)
                    }
                } label: {
                    Text("+")
                        .font(AidaTheme.compactMonoFont(10.5, weight: .bold))
                        .foregroundStyle(hostSyncEff ? AidaTheme.tunerHoldDim : AidaTheme.silkscreenIvory)
                        .frame(width: compact ? 16 : 20, height: rowH)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .disabled(hostSyncEff)

                drumPillButton(
                    title: viewModel.drumUi.config.bpm_locked ? "LOCK" : "FREE",
                    active: viewModel.drumUi.config.bpm_locked,
                    accent: AidaTheme.drumSoloAmber,
                    fill: Color(red: 0x36 / 255.0, green: 0x28 / 255.0, blue: 0x10 / 255.0),
                    dimmed: hostSyncEff,
                    height: rowH
                ) {
                    if !hostSyncEff {
                        viewModel.toggleDrumBpmLock()
                    }
                }

                drumPillButton(
                    title: "TAP",
                    active: false,
                    dimmed: hostSyncEff,
                    height: rowH
                ) {
                    if !hostSyncEff {
                        viewModel.registerDrumTapTempo()
                    }
                }
            }

            // HOST SYNC (dimmed in Standalone or when !drumHostTempoActive)
            let hostSyncVisual = !isStandalone && viewModel.plainValue(address: AidaExtParamAddr.drumHostSync) > 0.5
            drumPillButton(
                title: compact ? "SYNC" : "HOST SYNC",
                active: hostSyncVisual,
                accent: AidaTheme.drumHostSyncAccent,
                fill: AidaTheme.drumHostSyncFill,
                dimmed: isStandalone,
                height: rowH
            ) {
                if !isStandalone {
                    viewModel.toggleDrumHostSync()
                }
            }

            // Rate Multiplier (`0.5x | 1x | 2x`)
            let curRate = Int(viewModel.plainValue(address: AidaExtParamAddr.drumRateMult).rounded())
            HStack(spacing: 1) {
                ForEach([(0, "0.5x"), (1, "1x"), (2, "2x")], id: \.0) { idx, lbl in
                    let sel = (curRate == idx)
                    Button {
                        viewModel.setDrumRateMult(idx)
                    } label: {
                        Text(lbl)
                            .font(AidaTheme.compactMonoFont(compact ? 9 : 10, weight: .bold))
                            .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                            .padding(.horizontal, compact ? 4 : 6)
                            .frame(height: rowH - 2)
                            .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(1)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            Spacer(minLength: 2)

            // SRC: MIDI / SRC: GRID when MIDI groove loaded
            if viewModel.drumUi.groovePreview != nil {
                let isMidiSrc = viewModel.drumUi.config.playback_source == .midi
                drumPillButton(
                    title: isMidiSrc ? "SRC: MIDI" : "SRC: GRID",
                    active: true,
                    accent: isMidiSrc ? AidaTheme.drumHostSyncAccent : AidaTheme.acidLimeFocus,
                    fill: isMidiSrc ? AidaTheme.drumHostSyncFill : AidaTheme.pillActiveOlive,
                    mono: true,
                    height: rowH
                ) {
                    viewModel.setDrumGrooveSource(isMidiSrc ? .grid : .midi)
                }
            }

            // View Switcher (`GRID | MIDI | MIXER`)
            HStack(spacing: 1) {
                ForEach(DrumViewTab.allCases) { tab in
                    let sel = (viewModel.drumUi.view == tab)
                    Button {
                        viewModel.drumUi.view = tab
                        AidaHaptics.lightTap()
                    } label: {
                        Text(tab.label)
                            .font(AidaTheme.compactSilkscreenFont(compact ? 9.5 : 10.5, weight: .bold))
                            .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                            .padding(.horizontal, compact ? 5 : 8)
                            .frame(height: rowH - 2)
                            .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(1)
            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            // Close (X)
            Button {
                viewModel.closeAllBays()
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: compact ? 10.5 : 12.0, weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .frame(width: rowH, height: rowH)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close")
        }
    }

    // MARK: - Row 2: Groove Presets & View-Scoped Controls

    private func row2ContextHeader(compact: Bool) -> some View {
        let rowH: CGFloat = compact ? 22 : 26
        let presetTitle = viewModel.drumUi.isCustom ? "Custom*" : viewModel.drumPatternTitle
        let hasMidi = (viewModel.drumUi.groovePreview != nil)

        return HStack(spacing: compact ? 4 : 6) {
            // Preset Selector Menu (0..=9)
            Menu {
                ForEach(DrumFactoryPresetInfo.all) { info in
                    Button {
                        viewModel.selectDrumPreset(info.id)
                    } label: {
                        HStack {
                            Text("\(info.name) (\(Int(info.defaultBpm)) BPM)")
                            if !viewModel.drumUi.isCustom && viewModel.drumUi.lastFactoryPresetIdx == info.id {
                                Image(systemName: "checkmark")
                            }
                        }
                    }
                }
            } label: {
                HStack(spacing: 4) {
                    Text(presetTitle)
                        .font(AidaTheme.compactSilkscreenFont(compact ? 9.5 : 10.5, weight: .bold))
                        .foregroundStyle(viewModel.drumUi.isCustom ? AidaTheme.drumSoloAmber : AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                }
                .padding(.horizontal, compact ? 6 : 8)
                .frame(minWidth: compact ? 96 : 140)
                .frame(height: rowH)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(viewModel.drumUi.isCustom ? AidaTheme.drumSoloAmber : AidaTheme.slotBorder, lineWidth: 1))
            }

            if viewModel.drumUi.isCustom {
                drumPillButton(
                    title: "Reset",
                    active: false,
                    accent: AidaTheme.drumSoloAmber,
                    height: rowH
                ) {
                    viewModel.resetDrumPattern()
                }
            }

            drumPillButton(
                title: "Load .MID",
                active: hasMidi,
                height: rowH
            ) {
                viewModel.activeDocumentPicker = .drumMidi
            }

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1, height: rowH - 6)

            // Mode-scoped controls
            switch viewModel.drumUi.view {
            case .grid:
                // Meter Picker (`4/4`, `3/4`, `6/8`, `5/4`, `7/8`)
                Menu {
                    ForEach(DrumTimeSignature.allCases) { sig in
                        Button {
                            viewModel.setDrumMeter(sig)
                        } label: {
                            HStack {
                                Text(sig.label)
                                if viewModel.drumUi.pattern.timeSignature == sig {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                } label: {
                    Text("\(viewModel.drumUi.pattern.timeSignature.label) ▾")
                        .font(AidaTheme.compactMonoFont(compact ? 9.5 : 10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 6)
                        .frame(height: rowH)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }

                // Bar Pager (`B1..B4`)
                let bars = max(min(viewModel.drumUi.pattern.bars, 4), 1)
                HStack(spacing: 1) {
                    ForEach(0..<bars, id: \.self) { bIdx in
                        let sel = (viewModel.drumUi.activeBar == bIdx)
                        Button {
                            viewModel.drumUi.activeBar = bIdx
                            viewModel.drumUi.followPlayhead = false
                            AidaHaptics.lightTap()
                        } label: {
                            Text("B\(bIdx + 1)")
                                .font(AidaTheme.compactMonoFont(compact ? 9 : 10, weight: .bold))
                                .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                                .padding(.horizontal, compact ? 4 : 6)
                                .frame(height: rowH - 2)
                                .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(1)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

                // Cycle Bars (`1/2/4 BAR`)
                drumPillButton(title: "\(bars) BAR", active: false, mono: true, height: rowH) {
                    let next = bars == 1 ? 2 : (bars == 2 ? 4 : 1)
                    viewModel.setDrumBars(next)
                }

                // Follow
                drumPillButton(title: "Follow", active: viewModel.drumUi.followPlayhead, height: rowH) {
                    viewModel.drumUi.followPlayhead.toggle()
                    AidaHaptics.lightTap()
                }

                // Copy ->
                let onBar4 = (viewModel.drumUi.activeBar >= 3 && bars >= 4)
                drumPillButton(title: onBar4 ? "Copy → B1" : "Copy →", active: false, height: rowH) {
                    viewModel.copyBarToNext()
                }

                Spacer(minLength: 2)

                // Core 8 | All 12
                let isAll12 = (viewModel.drumUi.padScope == .all12)
                let hiddenHits = !isAll12 && viewModel.drumUi.hiddenPadsHaveActiveHits
                HStack(spacing: 1) {
                    ForEach(DrumPadScope.allCases) { scope in
                        let sel = (viewModel.drumUi.padScope == scope)
                        Button {
                            viewModel.drumUi.padScope = scope
                            AidaHaptics.lightTap()
                        } label: {
                            HStack(spacing: 2) {
                                Text(scope.label)
                                    .font(AidaTheme.compactSilkscreenFont(compact ? 9 : 10, weight: .bold))
                                    .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                                if scope == .all12 && hiddenHits {
                                    Circle().fill(AidaTheme.drumSoloAmber).frame(width: 5, height: 5)
                                }
                            }
                            .padding(.horizontal, compact ? 5 : 7)
                            .frame(height: rowH - 2)
                            .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(1)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            case .midi:
                drumPillButton(
                    title: "→ To Grid",
                    active: hasMidi,
                    dimmed: !hasMidi,
                    height: rowH
                ) {
                    if hasMidi {
                        viewModel.quantizeMidiToGrid()
                    }
                }

                HStack(spacing: 1) {
                    ForEach(DrumMidiMapPreset.allCases) { map in
                        let sel = (viewModel.drumUi.config.midi_map == map)
                        Button {
                            viewModel.setDrumMidiRemap(map)
                        } label: {
                            Text(map.shortLabel)
                                .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                                .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                                .padding(.horizontal, 7)
                                .frame(height: rowH - 2)
                                .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(1)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

                let midiBpm = viewModel.drumUi.groovePreview?.initial_bpm
                let ubTitle = midiBpm.map { String(format: "Use MIDI BPM (%.0f)", $0) } ?? "Use MIDI BPM"
                drumPillButton(
                    title: ubTitle,
                    active: viewModel.drumUi.config.use_midi_bpm,
                    height: rowH
                ) {
                    viewModel.setDrumUseMidiBpm(!viewModel.drumUi.config.use_midi_bpm)
                }

                Spacer(minLength: 2)

            case .mixer:
                drumPillButton(
                    title: "Trim Silence (< -60 dB)",
                    active: viewModel.drumUi.config.trim_silence,
                    height: rowH
                ) {
                    viewModel.setDrumTrimSilence(!viewModel.drumUi.config.trim_silence)
                }

                Spacer()

                Text(String(format: "KIT RAM: %.1f MB", viewModel.drumUi.status.kitRamMb))
                    .font(AidaTheme.compactMonoFont(10.5))
                    .foregroundStyle(viewModel.drumUi.status.ram_warning ? AidaTheme.drumSoloAmber : AidaTheme.silkscreenMuted)
            }
        }
    }

    // MARK: - Center Canvas: GRID

    private func drumGridCanvas(compact: Bool) -> some View {
        let pads = viewModel.drumUi.visiblePads
        let meter = viewModel.drumUi.pattern.timeSignature
        let stepsPerBar = meter.stepsPerBar
        let activeBar = min(max(viewModel.drumUi.activeBar, 0), max(viewModel.drumUi.pattern.bars - 1, 0))
        let playing = viewModel.isDrumPlaying
        let playheadStep: Int? = (playing && viewModel.drumUi.config.playback_source == .grid && Int(viewModel.drumUi.currentBar) == activeBar)
            ? Int(viewModel.drumUi.currentStep)
            : nil
        let anySolo = viewModel.drumUi.config.anySolo
        let gutterW: CGFloat = compact ? 116 : 154

        return VStack(spacing: 2) {
            // Beat Number Ruler Header
            HStack(spacing: 4) {
                HStack(spacing: 2) {
                    Text("PAD")
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Text("M").frame(width: compact ? 16 : 20)
                    Text("S").frame(width: compact ? 16 : 20)
                    Text("+").frame(width: compact ? 16 : 20)
                }
                .font(AidaTheme.condensedFont(10, extraBold: false))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .frame(width: gutterW)

                HStack(spacing: 2) {
                    ForEach(0..<stepsPerBar, id: \.self) { step in
                        let isPh = (playheadStep == step)
                        let beatNum = meter.beatRulerLabel(stepInBar: step)
                        Text(beatNum.map { "\($0)" } ?? "·")
                            .font(AidaTheme.compactMonoFont(10, weight: isPh ? .bold : .regular))
                            .foregroundStyle(
                                isPh
                                    ? AidaTheme.acidLimeBright
                                    : (beatNum != nil ? AidaTheme.silkscreenBrass : Color(red: 0x52 / 255.0, green: 0x51 / 255.0, blue: 0x4A / 255.0))
                            )
                            .frame(maxWidth: .infinity)
                            .frame(height: 15)
                            .background(
                                isPh ? AidaTheme.pillActiveOlive : Color.clear,
                                in: RoundedRectangle(cornerRadius: 2)
                            )
                    }
                }
            }
            .padding(.horizontal, 6)
            .padding(.top, 4)

            // Pad Step Rows
            ScrollView(.vertical, showsIndicators: pads.count > 8) {
                VStack(spacing: 2) {
                    ForEach(pads) { pad in
                        let cfg = viewModel.drumUi.config.pads[pad.rawValue]
                        let effMuted = cfg.mute || (anySolo && !cfg.solo)
                        let flash = CGFloat(viewModel.drumUi.padFlash[pad.rawValue])

                        HStack(spacing: 4) {
                            // Gutter: Audition Pad Name + M + S + Sample Loader
                            HStack(spacing: 2) {
                                Button {
                                    viewModel.auditionDrumPad(pad, velocity: 115)
                                } label: {
                                    Text(pad.shortName)
                                        .font(AidaTheme.compactSilkscreenFont(compact ? 9.5 : 10.5, weight: .bold))
                                        .foregroundStyle(effMuted ? AidaTheme.tunerHoldDim : (flash > 0.25 ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory))
                                        .lineLimit(1)
                                        .padding(.horizontal, 4)
                                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                                        .background(
                                            flash > 0.25 ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface,
                                            in: RoundedRectangle(cornerRadius: 3)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 3)
                                                .strokeBorder(flash > 0.25 ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
                                        )
                                }
                                .buttonStyle(.plain)

                                gutterTinyButton(
                                    label: "M",
                                    active: cfg.mute,
                                    accent: AidaTheme.drumMuteRed,
                                    fill: AidaTheme.tunerMuteCrimsonBg,
                                    width: compact ? 16 : 20
                                ) {
                                    viewModel.togglePadMute(pad)
                                }

                                gutterTinyButton(
                                    label: "S",
                                    active: cfg.solo,
                                    accent: AidaTheme.drumSoloAmber,
                                    fill: Color(red: 0x36 / 255.0, green: 0x28 / 255.0, blue: 0x10 / 255.0),
                                    width: compact ? 16 : 20
                                ) {
                                    viewModel.togglePadSolo(pad)
                                }

                                gutterTinyButton(
                                    label: "+",
                                    active: cfg.custom_sample_path != nil,
                                    accent: AidaTheme.acidLimeFocus,
                                    fill: AidaTheme.pillActiveOlive,
                                    width: compact ? 16 : 20
                                ) {
                                    viewModel.drumUi.selectedPad = pad.rawValue
                                    viewModel.activeDocumentPicker = .drumSample(pad: pad.rawValue)
                                }
                            }
                            .frame(width: gutterW)

                            // Step Cells
                            HStack(spacing: 2) {
                                ForEach(0..<stepsPerBar, id: \.self) { step in
                                    let cell = viewModel.drumUi.pattern.cell(pad: pad, bar: activeBar, stepInBar: step)
                                    let altGroup = meter.isBeatGroupAlt(stepInBar: step)
                                    let isBeatStart = meter.beatRulerLabel(stepInBar: step) != nil
                                    let isPh = (playheadStep == step)
                                    stepCellView(
                                        pad: pad,
                                        bar: activeBar,
                                        step: step,
                                        cell: cell,
                                        altGroup: altGroup,
                                        isBeatStart: isBeatStart,
                                        isPlayhead: isPh,
                                        isMuted: effMuted
                                    )
                                }
                            }
                        }
                        .frame(height: compact ? 20 : 23)
                    }
                }
                .padding(.horizontal, 6)
            }

            // Legend Strip
            if !compact {
                HStack(spacing: 12) {
                    legendDot(color: AidaTheme.drumStepAccent, label: "Accent")
                    legendDot(color: AidaTheme.drumStepNormal, label: "Normal")
                    legendDot(color: AidaTheme.drumStepGhost, label: "Ghost")
                    Spacer()
                    Text("Tap: Toggle  ·  Hold/Menu: Vel & 2x Ratchet")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .regular))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 3)
            }
        }
    }

    private func stepCellView(
        pad: DrumPadId,
        bar: Int,
        step: Int,
        cell: DrumStepCell,
        altGroup: Bool,
        isBeatStart: Bool,
        isPlayhead: Bool,
        isMuted: Bool
    ) -> some View {
        let wellBg = altGroup
            ? Color(red: 0x21 / 255.0, green: 0x21 / 255.0, blue: 0x1E / 255.0)
            : Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x12 / 255.0)

        let baseColor: Color = if cell.velocity >= 120 {
            AidaTheme.drumStepAccent
        } else if cell.velocity < 70 {
            AidaTheme.drumStepGhost
        } else {
            AidaTheme.drumStepNormal
        }
        let velFrac = cell.isActive ? min(max(CGFloat(cell.velocity) / 127.0, 0.24), 1.0) : 0.0

        return GeometryReader { geo in
            ZStack(alignment: .bottom) {
                RoundedRectangle(cornerRadius: 3)
                    .fill(wellBg)

                if cell.isActive {
                    RoundedRectangle(cornerRadius: 2)
                        .fill(baseColor.opacity(isMuted ? 0.43 : 1.0))
                        .frame(height: max((geo.size.height - 2) * velFrac, 4))
                        .padding(1)
                }

                if cell.isActive && cell.ratchet >= 2 {
                    Rectangle()
                        .fill(AidaTheme.stageObsidian)
                        .frame(width: 1.5)
                        .padding(.vertical, 2)
                    Text("2x")
                        .font(AidaTheme.compactMonoFont(8.5, weight: .bold))
                        .foregroundStyle(AidaTheme.stageObsidian)
                        .padding(.horizontal, 2)
                        .background(AidaTheme.silkscreenIvory, in: RoundedRectangle(cornerRadius: 2))
                        .frame(maxHeight: .infinity, alignment: .top)
                        .padding(.top, 1)
                }
            }
            .overlay(alignment: .leading) {
                if isBeatStart && !isPlayhead {
                    Rectangle()
                        .fill(step == 0 ? AidaTheme.silkscreenBrass : Color(red: 0x45 / 255.0, green: 0x43 / 255.0, blue: 0x3C / 255.0))
                        .frame(width: 2)
                        .padding(.vertical, 2)
                }
            }
            .overlay(
                RoundedRectangle(cornerRadius: 3)
                    .strokeBorder(
                        isPlayhead ? AidaTheme.acidLimeBright : (cell.isActive ? baseColor.opacity(0.75) : AidaTheme.barBorder),
                        lineWidth: isPlayhead ? 1.5 : 1.0
                    )
            )
        }
        .contentShape(Rectangle())
        .onTapGesture {
            viewModel.toggleDrumStep(pad: pad, bar: bar, step: step)
        }
        .contextMenu {
            Button("Toggle Hit") {
                viewModel.toggleDrumStep(pad: pad, bar: bar, step: step)
            }
            Button("Cycle Velocity (Ghost / Normal / Accent)") {
                viewModel.cycleStepVelocity(pad: pad, bar: bar, step: step)
            }
            Button("Toggle 2x Ratchet") {
                viewModel.toggleStepRatchet(pad: pad, bar: bar, step: step)
            }
        }
    }

    // MARK: - Center Canvas: MIDI Piano Roll

    private func drumMidiCanvas(compact: Bool) -> some View {
        Group {
            if let groove = viewModel.drumUi.groovePreview {
                let bars = max(groove.bars, 1)
                let loopBeats = max(groove.loop_beats, 1.0)
                let fname = viewModel.drumUi.status.midi_filename ?? groove.name
                let isMidiSrc = (viewModel.drumUi.config.playback_source == .midi)

                VStack(spacing: 4) {
                    // Metadata header bar
                    HStack {
                        Text("\(fname) | \(groove.time_sig) | \(bars) bar\(bars == 1 ? "" : "s") | \(groove.events.count) hits")
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                        Spacer()
                        Text(isMidiSrc ? "ACTIVE: MIDI" : "ACTIVE: GRID")
                            .font(AidaTheme.compactMonoFont(10.5, weight: .bold))
                            .foregroundStyle(isMidiSrc ? AidaTheme.drumHostSyncAccent : AidaTheme.silkscreenMuted)
                    }
                    .padding(.horizontal, 8)
                    .frame(height: 22)
                    .background(Color(red: 0x1F / 255.0, green: 0x1F / 255.0, blue: 0x1C / 255.0), in: RoundedRectangle(cornerRadius: 4))
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

                    // Piano Roll Grid
                    HStack(spacing: 4) {
                        // Left Pad Gutter
                        VStack(spacing: 0) {
                            Spacer().frame(height: 14)
                            ForEach(DrumPadId.tabOrderAll12) { pad in
                                Button {
                                    viewModel.auditionDrumPad(pad, velocity: 115)
                                } label: {
                                    Text(pad.shortName)
                                        .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                                        .foregroundStyle(viewModel.drumUi.padFlash[pad.rawValue] > 0.25 ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .frame(width: 56)

                        // Right Note Canvas
                        GeometryReader { geo in
                            let rollTop: CGFloat = 14
                            let rollH = max(geo.size.height - rollTop, 12)
                            let rowH = rollH / CGFloat(DrumPadId.tabOrderAll12.count)

                            ZStack(alignment: .topLeading) {
                                // Bar dividers + labels
                                ForEach(0...bars, id: \.self) { b in
                                    let bx = CGFloat(Double(b) / Double(bars)) * geo.size.width
                                    Rectangle()
                                        .fill(AidaTheme.barBorder)
                                        .frame(width: 1, height: geo.size.height)
                                        .offset(x: bx)
                                    if b < bars {
                                        Text("BAR \(b + 1)")
                                            .font(AidaTheme.compactMonoFont(9.5))
                                            .foregroundStyle(AidaTheme.silkscreenMuted)
                                            .offset(x: bx + 4, y: 1)
                                    }
                                }

                                // Row hairlines
                                ForEach(0..<DrumPadId.tabOrderAll12.count, id: \.self) { rowIdx in
                                    Rectangle()
                                        .fill(Color(red: 0x25 / 255.0, green: 0x25 / 255.0, blue: 0x22 / 255.0))
                                        .frame(height: 0.6)
                                        .offset(y: rollTop + CGFloat(rowIdx + 1) * rowH)
                                }

                                // Note markers
                                ForEach(Array(groove.events.enumerated()), id: \.offset) { _, ev in
                                    if let rowIdx = DrumPadId.tabOrderAll12.firstIndex(where: { $0.rawValue == Int(ev.pad) }) {
                                        let frac = min(max(ev.beat_pos / loopBeats, 0.0), 1.0)
                                        let x = min(CGFloat(frac) * geo.size.width, max(geo.size.width - 5, 0))
                                        let y = rollTop + CGFloat(rowIdx) * rowH + 1.5
                                        let col: Color = ev.velocity >= 120
                                            ? AidaTheme.drumStepAccent
                                            : (ev.velocity < 70 ? AidaTheme.drumStepGhost : AidaTheme.drumStepNormal)
                                        RoundedRectangle(cornerRadius: 2)
                                            .fill(col)
                                            .frame(width: 5, height: max(rowH - 3, 3))
                                            .offset(x: x, y: y)
                                    }
                                }

                                // Playhead line when playing & SRC: MIDI
                                if viewModel.isDrumPlaying && isMidiSrc {
                                    let spb = max(viewModel.drumUi.pattern.stepsPerBar, 1)
                                    let totalSteps = Double(bars * spb)
                                    let cur = Double(viewModel.drumUi.currentBar) * Double(spb) + Double(viewModel.drumUi.currentStep)
                                    let frac = min(max(cur / totalSteps, 0.0), 1.0)
                                    Rectangle()
                                        .fill(AidaTheme.acidLimeFocus)
                                        .frame(width: 1.8, height: rollH)
                                        .offset(x: CGFloat(frac) * geo.size.width, y: rollTop)
                                }
                            }
                        }
                    }
                }
                .padding(6)
            } else {
                VStack(spacing: 8) {
                    Spacer()
                    Text("CLICK \"Load .MID\" TO LOAD A DRUM GROOVE")
                        .font(AidaTheme.compactSilkscreenFont(compact ? 10.5 : 12, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                    Text("Supports SMF Type 0 / Type 1 with GM, GGD/Kontakt & Superior/EZD remapping")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .regular))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    Button {
                        viewModel.activeDocumentPicker = .drumMidi
                    } label: {
                        Text("Browse .MID...")
                            .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                            .foregroundStyle(AidaTheme.acidLimeFocus)
                            .padding(.horizontal, 14)
                            .frame(height: 28)
                            .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    Spacer()
                }
                .frame(maxWidth: .infinity)
            }
        }
    }

    // MARK: - Center Canvas: MIXER

    private func drumMixerCanvas(compact: Bool) -> some View {
        let anySolo = viewModel.drumUi.config.anySolo

        return VStack(spacing: 3) {
            // Header row
            HStack(spacing: 6) {
                Text("PAD").frame(width: compact ? 64 : 78, alignment: .leading)
                Text("VOLUME").frame(width: compact ? 92 : 118, alignment: .leading)
                Text("PAN").frame(width: compact ? 74 : 96, alignment: .leading)
                Text("PITCH").frame(width: compact ? 74 : 96, alignment: .leading)
                Text("M / S").frame(width: 48, alignment: .center)
                Text("SAMPLE").frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(AidaTheme.condensedFont(10.5, extraBold: false))
            .foregroundStyle(AidaTheme.silkscreenMuted)
            .padding(.horizontal, 8)
            .padding(.top, 4)

            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)

            ScrollView(.vertical, showsIndicators: true) {
                VStack(spacing: 3) {
                    ForEach(DrumPadId.tabOrderAll12) { pad in
                        let cfg = viewModel.drumUi.config.pads[pad.rawValue]
                        let effMuted = cfg.mute || (anySolo && !cfg.solo)
                        let flash = CGFloat(viewModel.drumUi.padFlash[pad.rawValue])

                        HStack(spacing: 6) {
                            // Audition pad button
                            Button {
                                viewModel.auditionDrumPad(pad, velocity: 115)
                            } label: {
                                Text(pad.shortName)
                                    .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                                    .foregroundStyle(effMuted ? AidaTheme.tunerHoldDim : (flash > 0.25 ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory))
                                    .frame(width: compact ? 64 : 78, height: 22)
                                    .background(flash > 0.25 ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 3))
                                    .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(flash > 0.25 ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                            }
                            .buttonStyle(.plain)

                            // VOL pill (-60..+6 dB)
                            mixerDragPill(
                                label: String(format: "%+.1f dB", cfg.vol_db),
                                norm: Double((cfg.vol_db + 60.0) / 66.0),
                                fill: AidaTheme.acidLimeFocus.opacity(effMuted ? 0.10 : 0.25),
                                width: compact ? 92 : 118,
                                dimmed: effMuted,
                                onDragNorm: { next in
                                    viewModel.setPadVol(pad, volDb: Float(next * 66.0 - 60.0))
                                },
                                onReset: { viewModel.setPadVol(pad, volDb: 0.0) }
                            )

                            // PAN pill (-1..+1)
                            let panTxt: String = abs(cfg.pan) < 0.02
                                ? "C"
                                : (cfg.pan < 0 ? String(format: "L%.0f", -cfg.pan * 100) : String(format: "R%.0f", cfg.pan * 100))
                            mixerDragPill(
                                label: panTxt,
                                norm: Double((cfg.pan + 1.0) * 0.5),
                                fill: AidaTheme.drumSoloAmber.opacity(effMuted ? 0.12 : 0.28),
                                width: compact ? 74 : 96,
                                dimmed: effMuted,
                                centered: true,
                                onDragNorm: { next in
                                    viewModel.setPadPan(pad, pan: Float(next * 2.0 - 1.0))
                                },
                                onReset: { viewModel.setPadPan(pad, pan: pad.defaultPan) }
                            )

                            // PITCH pill (-12..+12 st)
                            mixerDragPill(
                                label: String(format: "%+.1f st", cfg.pitch_st),
                                norm: Double((cfg.pitch_st + 12.0) / 24.0),
                                fill: AidaTheme.silkscreenIvory.opacity(effMuted ? 0.08 : 0.22),
                                width: compact ? 74 : 96,
                                dimmed: effMuted,
                                centered: true,
                                onDragNorm: { next in
                                    viewModel.setPadPitch(pad, pitchSt: Float(next * 24.0 - 12.0))
                                },
                                onReset: { viewModel.setPadPitch(pad, pitchSt: 0.0) }
                            )

                            // M / S
                            HStack(spacing: 3) {
                                gutterTinyButton(
                                    label: "M",
                                    active: cfg.mute,
                                    accent: AidaTheme.drumMuteRed,
                                    fill: AidaTheme.tunerMuteCrimsonBg,
                                    width: 22
                                ) { viewModel.togglePadMute(pad) }
                                gutterTinyButton(
                                    label: "S",
                                    active: cfg.solo,
                                    accent: AidaTheme.drumSoloAmber,
                                    fill: Color(red: 0x36 / 255.0, green: 0x28 / 255.0, blue: 0x10 / 255.0),
                                    width: 22
                                ) { viewModel.togglePadSolo(pad) }
                            }

                            // Sample Load / Filename / Clear
                            HStack(spacing: 4) {
                                Button {
                                    viewModel.drumUi.selectedPad = pad.rawValue
                                    viewModel.activeDocumentPicker = .drumSample(pad: pad.rawValue)
                                } label: {
                                    Text("Load WAV")
                                        .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                                        .foregroundStyle(cfg.custom_sample_path != nil ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                                        .padding(.horizontal, 6)
                                        .frame(height: 22)
                                        .background(cfg.custom_sample_path != nil ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 3))
                                        .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(cfg.custom_sample_path != nil ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                                }
                                .buttonStyle(.plain)

                                if let path = cfg.custom_sample_path {
                                    Text(URL(fileURLWithPath: path).lastPathComponent)
                                        .font(AidaTheme.compactMonoFont(10))
                                        .foregroundStyle(effMuted ? AidaTheme.tunerHoldDim : AidaTheme.silkscreenIvory)
                                        .lineLimit(1)
                                    Button {
                                        viewModel.clearPadSample(pad)
                                    } label: {
                                        Text("×")
                                            .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                                            .foregroundStyle(AidaTheme.drumMuteRed)
                                            .frame(width: 20, height: 22)
                                            .background(AidaTheme.tunerMuteCrimsonBg, in: RoundedRectangle(cornerRadius: 3))
                                    }
                                    .buttonStyle(.plain)
                                } else {
                                    Text("Starter")
                                        .font(AidaTheme.compactMonoFont(10))
                                        .foregroundStyle(AidaTheme.tunerHoldDim)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 0)
                            }
                        }
                        .padding(.horizontal, 8)
                    }
                }
                .padding(.vertical, 4)
            }
        }
    }

    // MARK: - Pinned Footer: Kit + 5 Drum Bus Knobs

    private func pinnedFooter(compact: Bool) -> some View {
        let isStarter = (viewModel.drumUi.status.kit_name == "AVL Tiny Black Pearl"
            || viewModel.drumUi.status.kit_name == "AIDA-X Metal Starter")
            && viewModel.drumUi.config.pads.allSatisfy { $0.custom_sample_path == nil }
        let busKnobSize: CGFloat = compact ? 22 : min(32 * layout.scale, 34)

        return HStack(spacing: compact ? 6 : 10) {
            VStack(alignment: .leading, spacing: 3) {
                if viewModel.drumUi.availableKits.count > 1 {
                    Menu {
                        ForEach(viewModel.drumUi.availableKits) { entry in
                            Button {
                                viewModel.selectBundledDrumKit(entry)
                            } label: {
                                if viewModel.drumUi.status.kit_name == entry.displayName {
                                    Label(entry.displayName, systemImage: "checkmark")
                                } else {
                                    Text(entry.displayName)
                                }
                            }
                        }
                    } label: {
                        Text("KIT: \(viewModel.drumUi.status.kit_name) ▾")
                            .font(AidaTheme.compactMonoFont(compact ? 9.5 : 10.5))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                    }
                } else {
                    Text("KIT: \(viewModel.drumUi.status.kit_name)")
                        .font(AidaTheme.compactMonoFont(compact ? 9.5 : 10.5))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                }
                HStack(spacing: 4) {
                    drumPillButton(title: "Load Kit", active: false, height: compact ? 20 : 24) {
                        viewModel.activeDocumentPicker = .drumKit
                    }
                    drumPillButton(title: "Starter", active: isStarter, height: compact ? 20 : 24) {
                        viewModel.restoreStarterKit()
                    }
                }
            }
            .frame(width: compact ? 136 : 196, alignment: .leading)

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1)

            HStack(spacing: 4) {
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumLevel, label: "LEVEL", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumSmash, label: "SMASH", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumGlue, label: "GLUE", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumRoom, label: "ROOM", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumSwing, label: "SWING", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumHumanize, label: "HUMANIZE", dialSize: busKnobSize, compactMode: true)
                    .frame(maxWidth: .infinity)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, compact ? 3 : 5)
        .frame(height: compact ? 52 : 66)
        .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
    }

    // MARK: - Helpers

    private func statusNoticeBanner(notice: String) -> some View {
        let isErr = viewModel.drumUi.statusIsError
        let isWarn = viewModel.drumUi.statusIsWarning
        let bg: Color = isErr ? AidaTheme.tunerMuteCrimsonBg : (isWarn ? Color(red: 0x36 / 255.0, green: 0x28 / 255.0, blue: 0x10 / 255.0) : AidaTheme.pillActiveOlive)
        let fg: Color = isErr ? AidaTheme.drumMuteRed : (isWarn ? AidaTheme.drumSoloAmber : AidaTheme.silkscreenIvory)

        return HStack {
            Text(notice)
                .font(AidaTheme.compactMonoFont(10.5))
                .foregroundStyle(fg)
                .lineLimit(1)
            Spacer()
            Button {
                viewModel.drumUi.statusNotice = nil
            } label: {
                Text("×")
                    .font(AidaTheme.compactSilkscreenFont(12, weight: .bold))
                    .foregroundStyle(fg)
                    .frame(width: 22, height: 18)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 8)
        .frame(height: 22)
        .background(bg, in: RoundedRectangle(cornerRadius: 4))
    }

    private func drumPillButton(
        title: String,
        active: Bool,
        accent: Color = AidaTheme.acidLimeFocus,
        fill: Color = AidaTheme.pillActiveOlive,
        dimmed: Bool = false,
        mono: Bool = false,
        height: CGFloat = 26,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(title)
                .font(mono ? AidaTheme.compactMonoFont(10, weight: .bold) : AidaTheme.compactSilkscreenFont(10, weight: .bold))
                .foregroundStyle(dimmed ? AidaTheme.tunerHoldDim : (active ? accent : AidaTheme.silkscreenBrass))
                .lineLimit(1)
                .padding(.horizontal, 6)
                .frame(height: height)
                .background((active && !dimmed) ? fill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(dimmed ? AidaTheme.barBorder : (active ? accent : AidaTheme.slotBorder), lineWidth: 1))
        }
        .buttonStyle(.plain)
        .disabled(dimmed)
    }

    private func gutterTinyButton(
        label: String,
        active: Bool,
        accent: Color,
        fill: Color,
        width: CGFloat,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(label)
                .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                .foregroundStyle(active ? accent : AidaTheme.silkscreenBrass)
                .frame(width: width)
                .frame(maxHeight: .infinity)
                .background(active ? fill : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 3))
                .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(active ? accent : AidaTheme.slotBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func legendDot(color: Color, label: String) -> some View {
        HStack(spacing: 4) {
            RoundedRectangle(cornerRadius: 2).fill(color).frame(width: 8, height: 8)
            Text(label)
                .font(AidaTheme.compactSilkscreenFont(10, weight: .regular))
                .foregroundStyle(AidaTheme.silkscreenMuted)
        }
    }

    private func mixerDragPill(
        label: String,
        norm: Double,
        fill: Color,
        width: CGFloat,
        dimmed: Bool,
        centered: Bool = false,
        onDragNorm: @escaping (Double) -> Void,
        onReset: @escaping () -> Void
    ) -> some View {
        let clamped = min(max(norm, 0.0), 1.0)
        return ZStack {
            RoundedRectangle(cornerRadius: 3)
                .fill(AidaTheme.pillSurface)

            GeometryReader { g in
                if centered {
                    let mid = g.size.width * 0.5
                    let dx = (CGFloat(clamped) - 0.5) * (g.size.width - 2)
                    let x = dx >= 0 ? mid : mid + dx
                    RoundedRectangle(cornerRadius: 1.5)
                        .fill(fill)
                        .frame(width: max(abs(dx), 1), height: g.size.height - 2)
                        .offset(x: x, y: 1)
                } else {
                    RoundedRectangle(cornerRadius: 2)
                        .fill(fill)
                        .frame(width: max((g.size.width - 2) * CGFloat(clamped), 1), height: g.size.height - 2)
                        .offset(x: 1, y: 1)
                }
            }

            Text(label)
                .font(AidaTheme.compactMonoFont(10))
                .foregroundStyle(dimmed ? AidaTheme.tunerHoldDim : AidaTheme.silkscreenIvory)
        }
        .frame(width: width, height: 22)
        .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { val in
                    let next = min(max(Double(val.location.x / max(width, 1)), 0.0), 1.0)
                    onDragNorm(next)
                }
        )
        .onTapGesture(count: 2) {
            onReset()
        }
    }
}

// MARK: - Portrait / Compact Drum Stage Sheet (`AidaDrumStageView`)

/// Touch-ergonomic Portrait & Compact Drum Machine & Step Sequencer view exposing
/// Transport, Presets, `GRID`, `MIDI`, `MIXER`, Kit loader, and all 5 Drum Bus knobs cleanly.
public struct AidaDrumStageView: View {
    @ObservedObject var viewModel: AidaViewModel
    let onDismiss: (() -> Void)?
    let embedded: Bool

    @State private var localPicker: AidaFileSlotKind?
    @State private var selectedSection: Int = 0 // 0 = GRID, 1 = MIDI, 2 = MIXER, 3 = BUS & KIT

    public init(viewModel: AidaViewModel, onDismiss: (() -> Void)? = nil, embedded: Bool = false) {
        self.viewModel = viewModel
        self.onDismiss = onDismiss
        self.embedded = embedded
    }

    public var body: some View {
        Group {
            if embedded {
                drumBodyContent()
            } else {
                NavigationStack {
                    drumBodyContent()
                        .navigationTitle("DRUM MACHINE")
                        .navigationBarTitleDisplayMode(.inline)
                        .toolbar {
                            if let onDismiss {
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
                        }
                }
            }
        }
        .sheet(item: $localPicker) { slot in
            AidaDocumentPicker(
                slot: slot,
                onPickedURL: { url in
                    viewModel.handleImportedDocument(url: url, slot: slot)
                    localPicker = nil
                },
                onCancel: {
                    localPicker = nil
                }
            )
        }
    }

    private func drumBodyContent() -> some View {
        let controlH: CGFloat = embedded ? 26 : 40
        let tabH: CGFloat = embedded ? 26 : 36
        let hPad: CGFloat = embedded ? 8 : 12

        return VStack(spacing: embedded ? 3 : 10) {
            // Transport Bar (only in standalone sheet; Portrait Bottom Bar already has Play/Stop/BPM)
            if !embedded {
                portraitTransportBar()
            }

            // Compact Combined Control Cluster (Preset + Reset + Load .MID + Section Tabs)
            VStack(spacing: embedded ? 3 : 8) {
                HStack(spacing: embedded ? 4 : 6) {
                    Menu {
                        ForEach(DrumFactoryPresetInfo.all) { info in
                            Button {
                                viewModel.selectDrumPreset(info.id)
                            } label: {
                                HStack {
                                    Text("\(info.name) (\(Int(info.defaultBpm)) BPM)")
                                    if !viewModel.drumUi.isCustom && viewModel.drumUi.lastFactoryPresetIdx == info.id {
                                        Image(systemName: "checkmark")
                                    }
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(viewModel.drumUi.isCustom ? "Custom*" : viewModel.drumPatternTitle)
                                .font(AidaTheme.silkscreenFont(embedded ? 10 : 11, weight: .bold))
                                .foregroundStyle(viewModel.drumUi.isCustom ? AidaTheme.drumSoloAmber : AidaTheme.silkscreenIvory)
                                .lineLimit(1)
                            Spacer(minLength: 2)
                            Image(systemName: "chevron.up.chevron.down")
                                .font(.system(size: 9))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                        }
                        .padding(.horizontal, 8)
                        .frame(maxWidth: .infinity, minHeight: controlH, maxHeight: embedded ? controlH : nil)
                        .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }

                    if viewModel.drumUi.isCustom {
                        Button("Reset") {
                            viewModel.resetDrumPattern()
                        }
                        .font(AidaTheme.silkscreenFont(embedded ? 9.5 : 11, weight: .bold))
                        .foregroundStyle(AidaTheme.drumSoloAmber)
                        .padding(.horizontal, embedded ? 7 : 8)
                        .frame(minHeight: controlH, maxHeight: embedded ? controlH : nil)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.drumSoloAmber, lineWidth: 1))
                    }

                    Button("Load .MID") {
                        localPicker = .drumMidi
                    }
                    .font(AidaTheme.silkscreenFont(embedded ? 9.5 : 11, weight: .bold))
                    .foregroundStyle(AidaTheme.acidLimeFocus)
                    .padding(.horizontal, embedded ? 7 : 8)
                    .frame(minHeight: controlH, maxHeight: embedded ? controlH : nil)
                    .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 6))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
                }

                // Segmented Sub-Tab (`GRID` | `MIDI` | `MIXER` | `BUS`)
                HStack(spacing: embedded ? 2 : 4) {
                    ForEach([(0, "GRID"), (1, "MIDI"), (2, "MIXER"), (3, embedded ? "BUS" : "BUS & KIT")], id: \.0) { idx, title in
                        let sel = (selectedSection == idx)
                        Button {
                            selectedSection = idx
                            if idx == 0 { viewModel.drumUi.view = .grid }
                            if idx == 1 { viewModel.drumUi.view = .midi }
                            if idx == 2 { viewModel.drumUi.view = .mixer }
                            AidaHaptics.lightTap()
                        } label: {
                            Text(title)
                                .font(AidaTheme.silkscreenFont(embedded ? 9.5 : 11, weight: .bold))
                                .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                                .frame(maxWidth: .infinity, minHeight: tabH, maxHeight: embedded ? tabH : nil)
                                .background(sel ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 5))
                                .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(sel ? AidaTheme.acidLimeFocus : Color.clear, lineWidth: 1))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(embedded ? 1 : 2)
                .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 7))
                .overlay(RoundedRectangle(cornerRadius: 7).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
            }
            .padding(.horizontal, hPad)

            // Content Body
            Group {
                switch selectedSection {
                case 0:
                    portraitGridSection()
                case 1:
                    portraitMidiSection()
                case 2:
                    portraitMixerSection()
                default:
                    portraitBusAndKitSection()
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(.top, embedded ? 3 : 8)
        .background(AidaTheme.stageObsidian)
    }

    private func portraitTransportBar() -> some View {
        let playing = viewModel.isDrumPlaying
        let hostSync = viewModel.isDrumHostSyncEffective
        let bpm = viewModel.drumEffectiveBpm

        return HStack(spacing: 8) {
            Button {
                viewModel.toggleDrumPlay()
            } label: {
                HStack(spacing: 6) {
                    Circle()
                        .fill(playing ? AidaTheme.acidLimeBright : AidaTheme.pillBypassedLed)
                        .frame(width: 8, height: 8)
                    Text(playing ? "STOP" : "PLAY")
                        .font(AidaTheme.silkscreenFont(12, weight: .bold))
                }
                .foregroundStyle(playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background(playing ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(playing ? AidaTheme.acidLimeFocus : AidaTheme.pillBorder, lineWidth: 1.2))
            }
            .buttonStyle(.plain)

            Button {
                if !hostSync { viewModel.setDrumBpm(Float(bpm) - 5.0) }
            } label: {
                Image(systemName: "minus")
                    .frame(width: 34, height: 44)
                    .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .disabled(hostSync)
            .foregroundStyle(AidaTheme.silkscreenIvory)

            Text(String(format: "%.0f BPM", bpm))
                .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                .foregroundStyle(hostSync ? AidaTheme.drumHostSyncAccent : AidaTheme.silkscreenIvory)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            Button {
                if !hostSync { viewModel.setDrumBpm(Float(bpm) + 5.0) }
            } label: {
                Image(systemName: "plus")
                    .frame(width: 34, height: 44)
                    .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .disabled(hostSync)
            .foregroundStyle(AidaTheme.silkscreenIvory)

            Button {
                if !hostSync { viewModel.registerDrumTapTempo() }
            } label: {
                Text("TAP")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.acidLimeFocus)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .disabled(hostSync)
        }
        .padding(.horizontal, 12)
    }

    private func portraitGridSection() -> some View {
        let rawPads = viewModel.drumUi.visiblePads
        // In compact embedded portrait mode, surface KICK / SNARE / HI-HAT at the top so the
        // core groove rows are immediately playable on iPhone without scrolling.
        let pads = embedded ? Array(rawPads.reversed()) : rawPads
        let meter = viewModel.drumUi.pattern.timeSignature
        let stepsPerBar = meter.stepsPerBar
        let activeBar = min(max(viewModel.drumUi.activeBar, 0), max(viewModel.drumUi.pattern.bars - 1, 0))
        let bars = max(min(viewModel.drumUi.pattern.bars, 4), 1)
        let playheadStep: Int? = (viewModel.isDrumPlaying && viewModel.drumUi.config.playback_source == .grid && Int(viewModel.drumUi.currentBar) == activeBar)
            ? Int(viewModel.drumUi.currentStep)
            : nil

        let barCtrlH: CGFloat = embedded ? 26 : 36
        let hPad: CGFloat = embedded ? 8 : 12

        return VStack(spacing: embedded ? 4 : 8) {
            HStack(spacing: embedded ? 4 : 6) {
                Menu {
                    ForEach(DrumTimeSignature.allCases) { sig in
                        Button(sig.label) { viewModel.setDrumMeter(sig) }
                    }
                } label: {
                    Text(meter.label)
                        .font(AidaTheme.monoReadoutFont(embedded ? 10 : 11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, embedded ? 8 : 10)
                        .frame(height: barCtrlH)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }

                ForEach(0..<bars, id: \.self) { bIdx in
                    let sel = (viewModel.drumUi.activeBar == bIdx)
                    Button("B\(bIdx + 1)") {
                        viewModel.drumUi.activeBar = bIdx
                        viewModel.drumUi.followPlayhead = false
                    }
                    .font(AidaTheme.monoReadoutFont(embedded ? 10 : 11, weight: .bold))
                    .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                    .padding(.horizontal, embedded ? 7 : 8)
                    .frame(height: barCtrlH)
                    .background(sel ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(sel ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                }

                Spacer()

                Button(viewModel.drumUi.padScope == .core8 ? "Core 8" : "All 12") {
                    viewModel.drumUi.padScope = (viewModel.drumUi.padScope == .core8) ? .all12 : .core8
                }
                .font(AidaTheme.silkscreenFont(embedded ? 10 : 11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .padding(.horizontal, embedded ? 8 : 10)
                .frame(height: barCtrlH)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
            }
            .padding(.horizontal, hPad)

            ScrollView([.vertical, .horizontal], showsIndicators: true) {
                VStack(spacing: 4) {
                    ForEach(pads) { pad in
                        HStack(spacing: 4) {
                            Button {
                                viewModel.auditionDrumPad(pad, velocity: 115)
                            } label: {
                                Text(pad.shortName)
                                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                    .frame(width: 64, height: 34)
                                    .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 4))
                                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                            }
                            .buttonStyle(.plain)

                            ForEach(0..<stepsPerBar, id: \.self) { step in
                                let cell = viewModel.drumUi.pattern.cell(pad: pad, bar: activeBar, stepInBar: step)
                                let isPh = (playheadStep == step)
                                let activeColor: Color = cell.velocity >= 120
                                    ? AidaTheme.drumStepAccent
                                    : (cell.velocity < 70 ? AidaTheme.drumStepGhost : AidaTheme.drumStepNormal)

                                Button {
                                    viewModel.toggleDrumStep(pad: pad, bar: activeBar, step: step)
                                } label: {
                                    RoundedRectangle(cornerRadius: 4)
                                        .fill(cell.isActive ? activeColor : AidaTheme.slotRecess)
                                        .frame(width: 28, height: 34)
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 4)
                                                .strokeBorder(isPh ? AidaTheme.acidLimeBright : AidaTheme.barBorder, lineWidth: isPh ? 2 : 1)
                                        )
                                }
                                .buttonStyle(.plain)
                                .contextMenu {
                                    Button("Cycle Velocity") { viewModel.cycleStepVelocity(pad: pad, bar: activeBar, step: step) }
                                    Button("Toggle 2x Ratchet") { viewModel.toggleStepRatchet(pad: pad, bar: activeBar, step: step) }
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 12)
                .padding(.bottom, 12)
            }
        }
    }

    private func portraitMidiSection() -> some View {
        ScrollView {
            VStack(spacing: 12) {
                if let groove = viewModel.drumUi.groovePreview {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(viewModel.drumUi.status.midi_filename ?? groove.name)
                            .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                        Text("\(groove.time_sig) · \(groove.bars) bar(s) · \(groove.events.count) hits")
                            .font(AidaTheme.monoReadoutFont(11))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

                    HStack(spacing: 8) {
                        Button("→ Quantize To Grid") {
                            viewModel.quantizeMidiToGrid()
                            selectedSection = 0
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.baffleDarkInk)
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background(AidaTheme.acidLimeFocus, in: RoundedRectangle(cornerRadius: 8))

                        Button(viewModel.drumUi.config.playback_source == .midi ? "SRC: MIDI" : "SRC: GRID") {
                            let next: DrumPlaybackSource = viewModel.drumUi.config.playback_source == .midi ? .grid : .midi
                            viewModel.setDrumGrooveSource(next)
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 44)
                        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                    }
                } else {
                    Text("No MIDI groove loaded. Tap Load .MID to import a drum groove.")
                        .font(AidaTheme.silkscreenFont(12, weight: .regular))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(14)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                }

                // MIDI Remapper (`GM | GGD | EZD`)
                HStack(spacing: 6) {
                    ForEach(DrumMidiMapPreset.allCases) { map in
                        let sel = (viewModel.drumUi.config.midi_map == map)
                        Button(map.label) {
                            viewModel.setDrumMidiRemap(map)
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(sel ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                        .frame(maxWidth: .infinity, minHeight: 40)
                        .background(sel ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(sel ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                    }
                }
            }
            .padding(12)
        }
    }

    private func portraitMixerSection() -> some View {
        ScrollView {
            VStack(spacing: 8) {
                ForEach(DrumPadId.tabOrderAll12) { pad in
                    let cfg = viewModel.drumUi.config.pads[pad.rawValue]
                    VStack(spacing: 6) {
                        HStack {
                            Button(pad.fullName) {
                                viewModel.auditionDrumPad(pad, velocity: 115)
                            }
                            .font(AidaTheme.silkscreenFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)

                            Spacer()

                            Button("M") { viewModel.togglePadMute(pad) }
                                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                .foregroundStyle(cfg.mute ? AidaTheme.drumMuteRed : AidaTheme.silkscreenMuted)
                                .frame(width: 34, height: 34)
                                .background(cfg.mute ? AidaTheme.tunerMuteCrimsonBg : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))

                            Button("S") { viewModel.togglePadSolo(pad) }
                                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                .foregroundStyle(cfg.solo ? AidaTheme.drumSoloAmber : AidaTheme.silkscreenMuted)
                                .frame(width: 34, height: 34)
                                .background(cfg.solo ? Color(red: 0x36 / 255.0, green: 0x28 / 255.0, blue: 0x10 / 255.0) : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))

                            Button("WAV") { localPicker = .drumSample(pad: pad.rawValue) }
                                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                .foregroundStyle(AidaTheme.acidLimeFocus)
                                .padding(.horizontal, 10)
                                .frame(height: 34)
                                .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 6))
                        }

                        HStack {
                            Text("VOL")
                                .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                                .frame(width: 36, alignment: .leading)
                            Slider(
                                value: Binding(
                                    get: { Double(cfg.vol_db) },
                                    set: { viewModel.setPadVol(pad, volDb: Float($0)) }
                                ),
                                in: -60.0...6.0
                            )
                            .tint(AidaTheme.acidLimeFocus)
                            Text(String(format: "%+.1f dB", cfg.vol_db))
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.silkscreenBrass)
                                .frame(width: 58, alignment: .trailing)
                        }
                    }
                    .padding(10)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
                }
            }
            .padding(12)
        }
    }

    private func portraitBusAndKitSection() -> some View {
        ScrollView {
            VStack(spacing: 14) {
                let cols = Array(repeating: GridItem(.flexible(), spacing: 8), count: 3)
                LazyVGrid(columns: cols, spacing: 12) {
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumLevel, label: "LEVEL", dialSize: 58)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumSmash, label: "SMASH", dialSize: 58)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumGlue, label: "GLUE", dialSize: 58)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumRoom, label: "ROOM", dialSize: 58)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumSwing, label: "SWING", dialSize: 58)
                    AidaTouchRotaryKnob(viewModel: viewModel, address: AidaExtParamAddr.drumHumanize, label: "HUMANIZE", dialSize: 58)
                }
                .padding(12)
                .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
                .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))

                VStack(alignment: .leading, spacing: 8) {
                    if viewModel.drumUi.availableKits.count > 1 {
                        Menu {
                            ForEach(viewModel.drumUi.availableKits) { entry in
                                Button {
                                    viewModel.selectBundledDrumKit(entry)
                                } label: {
                                    if viewModel.drumUi.status.kit_name == entry.displayName {
                                        Label(entry.displayName, systemImage: "checkmark")
                                    } else {
                                        Text(entry.displayName)
                                    }
                                }
                            }
                        } label: {
                            Text("KIT: \(viewModel.drumUi.status.kit_name) ▾")
                                .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                        }
                    } else {
                        Text("KIT: \(viewModel.drumUi.status.kit_name)")
                            .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                    }
                    Text(String(format: "Kit RAM: %.1f MB", viewModel.drumUi.status.kitRamMb))
                        .font(AidaTheme.monoReadoutFont(11))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    HStack(spacing: 8) {
                        Button("Load Kit (.json)") {
                            localPicker = .drumKit
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))

                        Button("Restore Starter") {
                            viewModel.restoreStarterKit()
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                }
                .padding(12)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
            }
            .padding(12)
        }
    }
}
