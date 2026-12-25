import SwiftUI

/// Comp 3 4-Zone Boutique Amp-Head Landscape Studio UI (`DESIGN.md` — *"The Acid-Lime Boutique Head"*).
///
/// Mirrors `crates/aidadx_ui/src/app.rs` and `crates/aidadx_ui/src/widgets.rs` 1:1 across:
/// - **Zone 1 (`topBar`)**: `AIDA-X` + `NEURAL / GUITAR AMP`, `AMP` & `CAB` recessed slots (with
///   `RECENT FOLDERS`, `★ DEFAULT`, presets, `<`/`>`, folder browse, red `!` error badges), `TUNER`,
///   `DRUMS` split-button (`Play/Stop + Beat LED | DRUMS | BPM`), `RIGS`, host SR/block status,
///   `CPU` meter bar, and Gear button.
/// - **Zone 2 (`signalChainStrip`)**: Standalone `ENABLE AUDIO INPUT` / `AUDIO INPUT ON` pill +
///   acid-lime horizontal rail with 7 flow chevrons connecting `IN` 12-seg meter -> 6 stage pills
///   (`GATE`, `NEURAL AMP` <-> `TONE EQ · PRE`, `CAB IR`, `DELAY`, `REVERB`) -> `OUT` 12-seg meter.
/// - **Zone 3 (`ampHeadUnit`)**: 3-slice `amp-head-chassis`, 3-slice `lime-triangle-baffle`, 5
///   faceplate section headers, `AidaComp3PilotJewel`, 3 `AidaComp3BatSwitch`es, and all 9
///   `AidaTouchRotaryKnob`s positioned at `AidaStageLayout` coordinates.
/// - **Zone 4 (`bottomBar`)**: `FINE-TUNE` header, `DC 35 HZ`, 5 `AidaComp3TrimSlider`s (`BFREQ`,
///   `MFREQ`, `MID Q`, `TFREQ`, `ANTI-ALIAS`), `OS: 1x | 2x | 4x` pill, `RESET`, and `v1.2.0`.
public struct AidaLandscapeAmpHeadView: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        viewModel: AidaViewModel,
        standaloneAudio: AidaStandaloneAudioManager? = nil
    ) {
        self.viewModel = viewModel
        self.standaloneAudio = standaloneAudio
    }

    public var body: some View {
        GeometryReader { geo in
            let layout = AidaStageLayout.compute(viewportSize: geo.size)
            let stage = layout.stage

            ZStack(alignment: .topLeading) {
                AidaTheme.stageObsidian.ignoresSafeArea()

                // Fitted 16:9 Stage Canvas
                ZStack(alignment: .topLeading) {
                    Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x12 / 255.0)
                        .frame(width: stage.width, height: stage.height)

                    // Zone 3: Amp-Head Chassis, Lime Baffle, Faceplate Controls
                    ampHeadCabinet(layout: layout, stageOrigin: stage.origin)

                    // Zone 4: Bottom FINE-TUNE Bar
                    bottomFineTuneBar(layout: layout, stageOrigin: stage.origin)

                    // Zone 2: Signal-Chain Strip
                    signalChainStrip(layout: layout, stageOrigin: stage.origin)

                    // Zone 1: Top Header Bar
                    topHeaderBar(layout: layout, stageOrigin: stage.origin)

                    // Active Landscape Comp 3 Modal Overlay (over Zone 3 + Zone 4, leaving Zone 1 & 2 clickable)
                    if let bay = viewModel.activeBay {
                        activeOverlayView(bay: bay, layout: layout, stageOrigin: stage.origin)
                    }
                }
                .frame(width: stage.width, height: stage.height)
                .clipped()
                .position(x: stage.midX, y: stage.midY)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(AidaTheme.stageObsidian)
        }
    }

    // MARK: - Zone 1: Top Studio Utility Header Bar

    @ViewBuilder
    private func topHeaderBar(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let bar = layout.topBar
        let geom = layout.computeTopBarGeometry(includeRigsButton: true)
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let padX: CGFloat = max(8.0, layout.scale * 12.0)
        let lblFont = AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0074), weight: .bold)
        let gearActive = viewModel.activeBay == .standaloneSettings || viewModel.activeBay == .rigs
        let hostText = geom.showFullHostStatus ? viewModel.hostAudioStatusText : viewModel.hostAudioStatusCompactText

        HStack(spacing: geom.ultraCompact ? 4 : (geom.compactHeader ? 6 : 8)) {
            // Wordmark: AIDA-X + optional NEURAL / GUITAR AMP subtitle (padded cleanly from left edge)
            HStack(spacing: geom.compactHeader ? 4 : 6) {
                Text("AIDA-X")
                    .font(AidaTheme.displayFont(layout.displayFontPx(geom.ultraCompact ? 0.0145 : 0.0185)))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .lineLimit(1)
                    .fixedSize()
                if geom.showSubtitle {
                    VStack(alignment: .leading, spacing: 0) {
                        Text("NEURAL")
                        Text("GUITAR AMP")
                    }
                    .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0068), weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .lineLimit(1)
                    .fixedSize()
                }
            }
            .layoutPriority(2)

            // AMP Label + Recessed File Slot
            HStack(spacing: geom.ultraCompact ? 3 : 5) {
                Text("AMP")
                    .font(lblFont)
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .fixedSize()
                headerFileSlot(
                    kind: .neuralModel,
                    slotHeight: geom.modelSlot.height,
                    layout: layout,
                    showPrevButton: false
                )
                .frame(minWidth: geom.ultraCompact ? 86 : 110, maxWidth: geom.modelSlot.width)
                .frame(height: geom.modelSlot.height)
            }

            // CAB Label + Recessed File Slot
            HStack(spacing: geom.ultraCompact ? 3 : 5) {
                Text("CAB")
                    .font(lblFont)
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .fixedSize()
                headerFileSlot(
                    kind: .cabinetIR,
                    slotHeight: geom.cabSlot.height,
                    layout: layout,
                    showPrevButton: true
                )
                .frame(minWidth: geom.ultraCompact ? 105 : 124, maxWidth: geom.cabSlot.width)
                .frame(height: geom.cabSlot.height)
            }

            // TUNER Button
            topTunerButton(layout: layout, geom: geom)
                .frame(minWidth: geom.ultraCompact ? 50 : geom.tunerRect.width, maxWidth: geom.ultraCompact ? 56 : geom.tunerRect.width)
                .frame(height: geom.tunerRect.height)
                .layoutPriority(1)

            // DRUMS Split-Button
            topDrumsSplitButton(layout: layout, geom: geom)
                .frame(width: geom.drumsRect.width, height: geom.drumsRect.height)
                .layoutPriority(1)

            // RIGS Button (when stage width >= 820 pt)
            if let rigsRect = geom.rigsRect {
                Button {
                    viewModel.showRigsSheet = true
                    AidaHaptics.lightTap()
                } label: {
                    Text("RIGS")
                        .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0072), weight: .bold))
                        .foregroundStyle(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                        .frame(width: rigsRect.width, height: rigsRect.height)
                        .background(
                            viewModel.showRigsSheet ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                            in: RoundedRectangle(cornerRadius: 5)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 5)
                                .strokeBorder(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Rigs and Presets")
                .layoutPriority(1)
            }

            Spacer(minLength: 2)

            // Host Sample Rate / Block Size Status
            Text(hostText)
                .font(AidaTheme.compactMonoFont(layout.uiFontPx(0.0074)))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .lineLimit(1)
                .minimumScaleFactor(0.75)

            // CPU Label + Segmented Meter Bar
            HStack(spacing: geom.ultraCompact ? 3 : 5) {
                Text("CPU")
                    .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0072), weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .fixedSize()
                AidaComp3CpuMeterBar(cpuLoadNorm: viewModel.cpuLoadNorm)
                    .frame(width: geom.cpuBarRect.width, height: geom.cpuBarRect.height)
            }
            .layoutPriority(1)

            // Gear Button (Standalone -> .standaloneSettings, AUv3 -> .rigs/info)
            Button {
                if standaloneAudio != nil {
                    viewModel.toggleBay(.standaloneSettings)
                } else {
                    viewModel.toggleBay(.rigs)
                }
            } label: {
                Image(systemName: "gearshape.fill")
                    .font(.system(size: min(geom.resetRect.height * 0.55, 14), weight: .semibold))
                    .foregroundStyle(gearActive ? AidaTheme.meterGreen : AidaTheme.silkscreenMuted)
                    .frame(width: geom.resetRect.width, height: geom.resetRect.height)
                    .background(
                        gearActive ? Color(red: 0x27 / 255.0, green: 0x27 / 255.0, blue: 0x24 / 255.0) : Color.clear,
                        in: RoundedRectangle(cornerRadius: 4)
                    )
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(standaloneAudio != nil ? "Audio and I/O Settings" : "AUv3 Info and Rigs")
            .layoutPriority(1)
        }
        .padding(.horizontal, padX)
        .frame(width: bar.width, height: bar.height)
        .background(AidaTheme.headerCharcoal)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
        .position(x: bar.midX - ox, y: bar.midY - oy)
    }

    @ViewBuilder
    private func headerFileSlot(
        kind: AidaFileSlotKind,
        slotHeight: CGFloat,
        layout: AidaStageLayout,
        showPrevButton: Bool
    ) -> some View {
        let isModel = (kind == .neuralModel)
        let presets = isModel ? viewModel.modelPresets : viewModel.cabinetPresets
        let selectedIndex = isModel ? viewModel.selectedModelIndex : viewModel.selectedCabinetIndex
        let activeName = presets.indices.contains(selectedIndex)
            ? presets[selectedIndex].displayName
            : kind.defaultDisplayName
        let errorMsg = isModel ? viewModel.modelErrorBanner : viewModel.cabinetErrorBanner
        let recentDirs = isModel ? viewModel.recentModelDirs : viewModel.recentCabinetDirs
        let defaultDir = isModel ? viewModel.defaultModelDir : viewModel.defaultCabinetDir

        let btnW = layout.stage.width < 760.0 ? 16.0 : min(max(layout.stage.width * 0.0205, 18.0), 26.0)
        let fontSz = layout.uiFontPx(0.0080)

        HStack(spacing: 0) {
            Menu {
                // RECENT FOLDERS & DEFAULT FOLDER SECTION
                if !recentDirs.isEmpty || defaultDir != nil {
                    Section("RECENT FOLDERS (\(recentDirs.count))") {
                        ForEach(recentDirs, id: \.self) { dir in
                            let isDef = (defaultDir == dir)
                            let folderName = URL(fileURLWithPath: dir).lastPathComponent
                            Button {
                                if isModel {
                                    viewModel.selectRecentModelFolder(dir)
                                } else {
                                    viewModel.selectRecentCabinetFolder(dir)
                                }
                            } label: {
                                Text(isDef ? "★ \(folderName) [DEFAULT]" : folderName)
                            }
                        }
                        if defaultDir != nil {
                            Button(role: .destructive) {
                                if isModel {
                                    viewModel.clearDefaultModelFolder()
                                } else {
                                    viewModel.clearDefaultCabinetFolder()
                                }
                            } label: {
                                Label("Clear Default Folder", systemImage: "xmark.circle")
                            }
                        }
                    }
                }

                // PRESETS LIST
                Section(isModel ? "Neural Amp Models" : "Cabinet IRs") {
                    ForEach(Array(presets.enumerated()), id: \.element.id) { idx, item in
                        Button {
                            if isModel {
                                viewModel.selectModelPreset(at: idx)
                            } else {
                                viewModel.selectCabinetPreset(at: idx)
                            }
                        } label: {
                            HStack {
                                Text(item.displayName)
                                if idx == selectedIndex {
                                    Image(systemName: "checkmark")
                                }
                            }
                        }
                    }
                }

                // FILE & FOLDER BROWSERS
                Section {
                    Button {
                        viewModel.activeDocumentPicker = isModel ? .neuralModel : .cabinetIR
                    } label: {
                        Label("Browse File...", systemImage: "doc")
                    }
                    Button {
                        viewModel.activeDocumentPicker = isModel ? .modelFolder : .cabinetFolder
                    } label: {
                        Label("Browse Folder (Set Default)...", systemImage: "folder.badge.plus")
                    }
                    if isModel {
                        Button {
                            viewModel.showRigsSheet = true
                        } label: {
                            Label("Saved User Rigs...", systemImage: "star")
                        }
                    }
                }
            } label: {
                HStack(spacing: 3) {
                    Text(activeName)
                        .font(AidaTheme.compactMonoFont(fontSz))
                        .foregroundStyle(errorMsg != nil ? AidaTheme.meterRed : AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer(minLength: 2)
                    if errorMsg != nil {
                        Text("!")
                            .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                            .foregroundStyle(AidaTheme.stageObsidian)
                            .frame(width: 13, height: 13)
                            .background(AidaTheme.meterRed, in: Circle())
                    }
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                }
                .padding(.horizontal, layout.isCompactLandscape ? 4 : 6)
                .frame(minWidth: 48, maxWidth: .infinity, maxHeight: .infinity)
                .contentShape(Rectangle())
            }
            .accessibilityLabel(isModel ? "Amp Model Slot \(activeName)" : "Cabinet IR Slot \(activeName)")

            if showPrevButton {
                Rectangle().fill(AidaTheme.barBorder).frame(width: 1)
                Button {
                    viewModel.stepCabinet(delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 9.5, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: btnW, height: slotHeight)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous Cabinet IR")
            }

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1)
            Button {
                if isModel {
                    viewModel.stepModel(delta: 1)
                } else {
                    viewModel.stepCabinet(delta: 1)
                }
                AidaHaptics.lightTap()
            } label: {
                Image(systemName: "chevron.right")
                    .font(.system(size: 9.5, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: btnW, height: slotHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(isModel ? "Next Amp Model" : "Next Cabinet IR")

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1)
            Button {
                viewModel.activeDocumentPicker = isModel ? .neuralModel : .cabinetIR
                AidaHaptics.lightTap()
            } label: {
                Image(systemName: "folder")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: btnW, height: slotHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(isModel ? "Browse Neural Model" : "Browse Cabinet IR")
        }
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
        .overlay(
            RoundedRectangle(cornerRadius: 4)
                .strokeBorder(errorMsg != nil ? AidaTheme.meterRed : AidaTheme.slotBorder, lineWidth: 1)
        )
    }

    private func topTunerButton(layout: AidaStageLayout, geom: AidaTopBarGeometry) -> some View {
        let active = viewModel.activeBay == .tuner || viewModel.plainValue(address: AidaExtParamAddr.tunerActive) > 0.5
        return Button {
            viewModel.toggleBay(.tuner)
        } label: {
            HStack(spacing: geom.ultraCompact ? 2 : 4) {
                Image(systemName: "tuningfork")
                    .font(.system(size: geom.ultraCompact ? 9 : 11.5, weight: .semibold))
                    .foregroundStyle(active ? AidaTheme.tunerInTune : AidaTheme.silkscreenBrass)
                Text("TUNER")
                    .font(AidaTheme.compactSilkscreenFont(geom.ultraCompact ? 8.5 : layout.uiFontPx(0.0072), weight: .bold))
                    .foregroundStyle(active ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
            }
            .padding(.horizontal, geom.ultraCompact ? 3 : 5)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
            .overlay(
                RoundedRectangle(cornerRadius: 5)
                    .strokeBorder(active ? AidaTheme.tunerInTune : AidaTheme.slotBorder, lineWidth: active ? 1.25 : 1.0)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Chromatic Tuner")
        .accessibilityValue(active ? "Open" : "Closed")
    }

    private func topDrumsSplitButton(layout: AidaStageLayout, geom: AidaTopBarGeometry) -> some View {
        let playing = viewModel.isDrumPlaying
        let bayOpen = viewModel.activeBay == .drums
        let hostSync = viewModel.isDrumHostSyncEffective
        let beatFlash = CGFloat(min(max(viewModel.drumUi.beatLedFlash, 0.0), 1.0))
        let fill: Color = (bayOpen || playing)
            ? (hostSync && playing ? AidaTheme.drumHostSyncFill : AidaTheme.pillActiveOlive)
            : AidaTheme.slotRecess
        let border: Color = (bayOpen || playing)
            ? (hostSync && playing ? AidaTheme.drumHostSyncAccent : AidaTheme.acidLimeFocus)
            : AidaTheme.slotBorder

        return HStack(spacing: 0) {
            // Left half: Play/Stop + pulsing beat LED
            Button {
                viewModel.toggleDrumPlay()
            } label: {
                HStack(spacing: 3) {
                    Circle()
                        .fill(playing ? (beatFlash > 0.35 ? AidaTheme.acidLimeBright : AidaTheme.acidLimeFocus) : AidaTheme.pillBypassedLed)
                        .frame(width: playing ? 5.2 + beatFlash * 1.4 : 4.6, height: playing ? 5.2 + beatFlash * 1.4 : 4.6)
                        .shadow(color: playing && beatFlash > 0.1 ? AidaTheme.acidLimeFocus.opacity(Double(beatFlash) * 0.7) : .clear, radius: 3)
                    Text(playing ? "■" : "▶")
                        .font(.system(size: geom.ultraCompact ? 8.5 : 9.5, weight: .bold))
                        .foregroundStyle(playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                }
                .frame(width: geom.drumsPlayRect.width, height: geom.drumsRect.height)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(playing ? "Stop Drum Machine" : "Start Drum Machine")

            Rectangle()
                .fill(AidaTheme.barBorder)
                .frame(width: 1, height: max(geom.drumsRect.height - 6, 10))

            // Right half: DRUMS + optional BPM readout
            Button {
                viewModel.toggleBay(.drums)
            } label: {
                HStack(spacing: 4) {
                    Text("DRUMS")
                        .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0072), weight: .bold))
                        .foregroundStyle((bayOpen || playing) ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                        .lineLimit(1)

                    if geom.showDrumsBpm {
                        Rectangle()
                            .fill(AidaTheme.barBorder)
                            .frame(width: 1, height: max(geom.drumsRect.height - 10, 8))
                        Text("\(Int(viewModel.drumEffectiveBpm.rounded()))")
                            .font(AidaTheme.compactMonoFont(layout.uiFontPx(0.0074)))
                            .foregroundStyle(
                                hostSync
                                    ? AidaTheme.drumHostSyncAccent
                                    : (playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                            )
                            .lineLimit(1)
                    }
                }
                .padding(.horizontal, geom.showDrumsBpm ? 5 : 3)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Open or Close Drum Sequencer Bay")
        }
        .background(fill, in: RoundedRectangle(cornerRadius: 5))
        .overlay(
            RoundedRectangle(cornerRadius: 5)
                .strokeBorder(border, lineWidth: (bayOpen || playing) ? 1.25 : 1.0)
        )
    }

    // MARK: - Zone 2: Horizontal Acid-Lime Signal-Chain Strip

    @ViewBuilder
    private func signalChainStrip(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let hasStandalone = (standaloneAudio != nil)
        let geom = layout.computeSignalChainGeometry(hasStandaloneArm: hasStandalone)
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let globalOn = !viewModel.isGlobalBypassed
        let eqPre = viewModel.plainValue(.eqPos) > 0.5

        ZStack(alignment: .topLeading) {
            // Connecting wire from Standalone Arm Pill to IN meter
            if let armRect = geom.standaloneArmRect, let audio = standaloneAudio {
                let wireActive = audio.isInputEnabled && !audio.permissionDenied
                Rectangle()
                    .fill(wireActive ? AidaTheme.acidLimeFocus : AidaTheme.barBorder)
                    .frame(width: max(geom.inMeterRect.minX - armRect.maxX, 0), height: 2)
                    .position(
                        x: (armRect.maxX + geom.inMeterRect.minX) * 0.5 - ox,
                        y: geom.wireY - oy
                    )

                standaloneArmPill(audio: audio, rect: armRect, compact: geom.compactMode, layout: layout)
                    .frame(width: armRect.width, height: armRect.height)
                    .position(x: armRect.midX - ox, y: armRect.midY - oy)
            }

            // Main horizontal wire (left half bright lime, right half olive)
            let wireMid = (geom.wireLeft + geom.wireRight) * 0.5
            Rectangle()
                .fill(AidaTheme.acidLimeFocus)
                .frame(width: max(wireMid - geom.wireLeft, 0), height: 2)
                .position(x: (geom.wireLeft + wireMid) * 0.5 - ox, y: geom.wireY - oy)

            Rectangle()
                .fill(AidaTheme.signalWireOlive)
                .frame(width: max(geom.wireRight - wireMid, 0), height: 2)
                .position(x: (wireMid + geom.wireRight) * 0.5 - ox, y: geom.wireY - oy)

            // 7 Flow Chevrons
            let chevColor = viewModel.isGlobalBypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus
            ForEach(Array(geom.chevronXs.enumerated()), id: \.offset) { _, cx in
                Image(systemName: "chevron.right")
                    .font(.system(size: geom.compactMode ? 7.5 : 9, weight: .black))
                    .foregroundStyle(chevColor)
                    .position(x: cx - ox, y: geom.wireY - oy)
            }

            // IN Meter
            AidaComp3SegmentedMeter(
                tag: "IN",
                dbText: viewModel.inMeterDbText,
                normalizedLevel: viewModel.meterSnapshot.in_normalized,
                colorCode: viewModel.meterSnapshot.in_color,
                ledOnLeft: true,
                compact: geom.compactMode,
                showDbText: !geom.compactMode
            )
            .frame(width: geom.inMeterRect.width, height: geom.inMeterRect.height)
            .position(x: geom.inMeterRect.midX - ox, y: geom.inMeterRect.midY - oy)

            // OUT Meter
            AidaComp3SegmentedMeter(
                tag: "OUT",
                dbText: viewModel.outMeterDbText,
                normalizedLevel: viewModel.meterSnapshot.out_normalized,
                colorCode: viewModel.meterSnapshot.out_color,
                ledOnLeft: false,
                compact: geom.compactMode,
                showDbText: !geom.compactMode
            )
            .frame(width: geom.outMeterRect.width, height: geom.outMeterRect.height)
            .position(x: geom.outMeterRect.midX - ox, y: geom.outMeterRect.midY - oy)

            // 6 Interactive Stage Pills (`GATE`, `NEURAL AMP` <-> `TONE EQ`, `CAB IR`, `DELAY`, `REVERB`)
            let gateRect = geom.pillRects[0]
            let neuralRect = eqPre ? geom.pillRects[2] : geom.pillRects[1]
            let eqRect = eqPre ? geom.pillRects[1] : geom.pillRects[2]
            let cabRect = geom.pillRects[3]
            let delayRect = geom.pillRects[4]
            let reverbRect = geom.pillRects[5]

            gateChainPill(rect: gateRect, globalOn: globalOn, compact: geom.compactMode, layout: layout)
                .frame(width: gateRect.width, height: gateRect.height)
                .position(x: gateRect.midX - ox, y: gateRect.midY - oy)

            stageTogglePill(
                title: geom.compactMode ? "AMP" : "NEURAL AMP",
                active: globalOn && !viewModel.isBlockBypassed(.amp),
                address: AidaParamAddr.netBypass.rawValue,
                compact: geom.compactMode,
                layout: layout
            )
            .frame(width: neuralRect.width, height: neuralRect.height)
            .position(x: neuralRect.midX - ox, y: neuralRect.midY - oy)

            stageTogglePill(
                title: eqPre ? (geom.compactMode ? "EQ·PRE" : "TONE EQ · PRE") : (geom.compactMode ? "EQ" : "TONE EQ"),
                active: globalOn && !viewModel.isBlockBypassed(.eq),
                address: AidaParamAddr.eqBypass.rawValue,
                compact: geom.compactMode,
                layout: layout
            )
            .frame(width: eqRect.width, height: eqRect.height)
            .position(x: eqRect.midX - ox, y: eqRect.midY - oy)

            stageTogglePill(
                title: geom.compactMode ? "CAB" : "CAB IR",
                active: globalOn && !viewModel.isBlockBypassed(.cab),
                address: AidaParamAddr.cabBypass.rawValue,
                compact: geom.compactMode,
                layout: layout
            )
            .frame(width: cabRect.width, height: cabRect.height)
            .position(x: cabRect.midX - ox, y: cabRect.midY - oy)

            delayChainPill(rect: delayRect, globalOn: globalOn, compact: geom.compactMode, layout: layout)
                .frame(width: delayRect.width, height: delayRect.height)
                .position(x: delayRect.midX - ox, y: delayRect.midY - oy)

            reverbChainPill(rect: reverbRect, globalOn: globalOn, compact: geom.compactMode, layout: layout)
                .frame(width: reverbRect.width, height: reverbRect.height)
                .position(x: reverbRect.midX - ox, y: reverbRect.midY - oy)
        }
    }

    private func standaloneArmPill(
        audio: AidaStandaloneAudioManager,
        rect: CGRect,
        compact: Bool,
        layout: AidaStageLayout
    ) -> some View {
        let active = audio.isInputEnabled && !audio.permissionDenied
        let denied = audio.permissionDenied
        let ledColor: Color = denied
            ? AidaTheme.meterRed
            : (active ? AidaTheme.acidLimeBright : AidaTheme.silkscreenMuted)
        let label: String = if denied {
            "MIC DENIED"
        } else if active {
            (rect.width < 126 || compact) ? "INPUT ON" : "AUDIO INPUT ON"
        } else {
            (rect.width < 126 || compact) ? "INPUT" : "ENABLE AUDIO INPUT"
        }

        return Button {
            audio.toggleAudioInput()
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: compact ? 4 : 6) {
                Circle()
                    .fill(active || denied ? ledColor : Color.clear)
                    .overlay(Circle().strokeBorder(ledColor, lineWidth: 1.2))
                    .frame(width: 6.5, height: 6.5)
                Text(label)
                    .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0072), weight: .bold))
                    .foregroundStyle(active ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
            }
            .padding(.horizontal, compact ? 5 : 8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(active ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(denied ? AidaTheme.meterRed : (active ? AidaTheme.acidLimeFocus : AidaTheme.pillBorder), lineWidth: 1.2)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(active ? "Mute Audio Input" : "Enable Audio Input")
    }

    private func stageTogglePill(
        title: String,
        active: Bool,
        address: UInt32,
        compact: Bool,
        layout: AidaStageLayout
    ) -> some View {
        Button {
            viewModel.toggleSwitch(address: address)
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: compact ? 2.5 : 5) {
                Circle()
                    .fill(active ? AidaTheme.acidLimeBright : Color.clear)
                    .overlay(
                        Circle()
                            .strokeBorder(active ? AidaTheme.acidLimeBright : AidaTheme.silkscreenMuted, lineWidth: 1.2)
                    )
                    .frame(width: compact ? 4.5 : 6, height: compact ? 4.5 : 6)
                Text(title)
                    .font(AidaTheme.compactSilkscreenFont(compact ? 8.5 : layout.uiFontPx(0.0072), weight: .bold))
                    .foregroundStyle(active ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    .strikethrough(!active, color: AidaTheme.silkscreenBrass)
                    .lineLimit(1)
                    .minimumScaleFactor(0.70)
            }
            .padding(.horizontal, compact ? 3 : 6)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(active ? AidaTheme.pillActiveOlive : AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 6))
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.45), radius: 2, x: 0, y: 1.5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(title), \(active ? "active" : "bypassed")")
    }

    private func gateChainPill(rect: CGRect, globalOn: Bool, compact: Bool, layout: AidaStageLayout) -> some View {
        let engaged = globalOn && !viewModel.isBlockBypassed(.gate)
        let bayOpen = viewModel.activeBay == .gate
        let grNorm = engaged ? CGFloat(viewModel.gateGainReductionNormalized) : 0.0
        let ledColor: Color = {
            if !engaged { return AidaTheme.gateLedOff }
            switch viewModel.telemetrySnapshot.gate_state {
            case 2: return AidaTheme.gateLedOpen
            case 1: return AidaTheme.gateLedHold
            default: return AidaTheme.gateLedClosed
            }
        }()
        let border: Color = bayOpen
            ? AidaTheme.acidLimeBright
            : (engaged ? (viewModel.telemetrySnapshot.gate_state == 1 ? AidaTheme.warnAmber : AidaTheme.acidLimeFocus) : AidaTheme.pillBorder)

        return bayTriggerPill(
            title: "GATE",
            engaged: engaged,
            bayOpen: bayOpen,
            ledColor: ledColor,
            borderColor: border,
            tailProgress: grNorm,
            tailColor: AidaTheme.warnAmber,
            compact: compact,
            layout: layout,
            onToggleBypass: { viewModel.toggleBlockBypass(.gate) },
            onToggleBay: { viewModel.toggleBay(.gate) }
        )
    }

    private func delayChainPill(rect: CGRect, globalOn: Bool, compact: Bool, layout: AidaStageLayout) -> some View {
        let engaged = globalOn && !viewModel.isBlockBypassed(.delay)
        let bayOpen = viewModel.activeBay == .delay
        let tailLevel = viewModel.telemetrySnapshot.delay_tail_level
        let tailGlow = tailLevel > 1e-4 ? CGFloat(min(max((20.0 * log10(Double(tailLevel)) + 60.0) / 60.0, 0.0), 1.0)) : 0.0
        let border: Color = bayOpen
            ? AidaTheme.acidLimeBright
            : (engaged ? AidaTheme.acidLimeFocus : AidaTheme.pillBorder)

        return TimelineView(.animation(minimumInterval: 1.0 / 30.0, paused: !engaged || reduceMotion)) { ctx in
            let pulse: Double = {
                if engaged && !reduceMotion {
                    let bpm = max(min(viewModel.activeBpm, 300.0), 40.0)
                    let phase = (ctx.date.timeIntervalSinceReferenceDate * (bpm / 60.0)).truncatingRemainder(dividingBy: 1.0)
                    return pow(1.0 - phase, 4.0)
                }
                return engaged ? 0.5 : 0.0
            }()

            bayTriggerPill(
                title: "DELAY",
                engaged: engaged,
                bayOpen: bayOpen,
                ledColor: engaged ? AidaTheme.acidLimeFocus.opacity(0.65 + 0.35 * pulse) : AidaTheme.pillBypassedLed,
                borderColor: border,
                tailProgress: tailGlow,
                tailColor: AidaTheme.acidLimeBright,
                compact: compact,
                layout: layout,
                onToggleBypass: { viewModel.toggleBlockBypass(.delay) },
                onToggleBay: { viewModel.toggleBay(.delay) }
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(
                        AidaTheme.acidLimeFocus.opacity(Double(tailGlow) * 0.55),
                        lineWidth: tailGlow > 0.02 ? 1.5 : 0
                    )
            )
        }
    }

    private func reverbChainPill(rect: CGRect, globalOn: Bool, compact: Bool, layout: AidaStageLayout) -> some View {
        let engaged = globalOn && !viewModel.isBlockBypassed(.reverb)
        let bayOpen = viewModel.activeBay == .reverb
        let eraAccent = viewModel.activeReverbEraColor
        let tailLevel = viewModel.telemetrySnapshot.reverb_tail_level
        let tailGlow = tailLevel > 1e-4 ? CGFloat(min(max((20.0 * log10(Double(tailLevel)) + 60.0) / 60.0, 0.0), 1.0)) : 0.0
        let border: Color = bayOpen
            ? eraAccent
            : (engaged ? AidaTheme.acidLimeFocus : AidaTheme.pillBorder)

        return bayTriggerPill(
            title: "REVERB",
            engaged: engaged,
            bayOpen: bayOpen,
            ledColor: engaged ? eraAccent : AidaTheme.pillBypassedLed,
            borderColor: border,
            tailProgress: tailGlow,
            tailColor: AidaTheme.acidLimeBright,
            compact: compact,
            layout: layout,
            onToggleBypass: { viewModel.toggleBlockBypass(.reverb) },
            onToggleBay: { viewModel.toggleBay(.reverb) }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(
                    AidaTheme.acidLimeFocus.opacity(Double(tailGlow) * 0.55),
                    lineWidth: tailGlow > 0.02 ? 1.5 : 0
                )
        )
    }

    private func bayTriggerPill(
        title: String,
        engaged: Bool,
        bayOpen: Bool,
        ledColor: Color,
        borderColor: Color,
        tailProgress: CGFloat,
        tailColor: Color,
        compact: Bool,
        layout: AidaStageLayout,
        onToggleBypass: @escaping () -> Void,
        onToggleBay: @escaping () -> Void
    ) -> some View {
        HStack(spacing: 0) {
            Button {
                onToggleBypass()
            } label: {
                Circle()
                    .fill(ledColor)
                    .overlay(
                        Circle().strokeBorder(
                            engaged ? Color.black.opacity(0.35) : AidaTheme.silkscreenMuted,
                            lineWidth: engaged ? 0.6 : 1.0
                        )
                    )
                    .frame(width: compact ? 5 : 7, height: compact ? 5 : 7)
                    .frame(width: compact ? 13 : 22)
                    .frame(maxHeight: .infinity)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Toggle \(title) bypass")

            Button {
                onToggleBay()
            } label: {
                Text(title)
                    .font(AidaTheme.compactSilkscreenFont(compact ? 8.5 : layout.uiFontPx(0.0072), weight: .bold))
                    .foregroundStyle((engaged || bayOpen) ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .strikethrough(!engaged && tailProgress <= 0.02, color: AidaTheme.silkscreenMuted)
                    .lineLimit(1)
                    .minimumScaleFactor(0.70)
                    .padding(.trailing, compact ? 3 : 6)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .simultaneousGesture(
                LongPressGesture(minimumDuration: 0.35).onEnded { _ in
                    onToggleBypass()
                }
            )
            .accessibilityLabel("\(title), \(engaged ? "active" : "bypassed"), open \(title) panel")
        }
        .background(engaged ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
        .overlay(alignment: .bottomLeading) {
            if tailProgress > 0.01 {
                GeometryReader { g in
                    RoundedRectangle(cornerRadius: 1)
                        .fill(tailColor.opacity(0.85))
                        .frame(width: max((g.size.width - 8) * tailProgress, 2), height: 2)
                        .padding(.horizontal, 4)
                        .padding(.bottom, 1.5)
                        .frame(maxHeight: .infinity, alignment: .bottom)
                }
                .allowsHitTesting(false)
            }
        }
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(borderColor, lineWidth: bayOpen ? 1.5 : 1.1)
        )
        .shadow(color: .black.opacity(0.45), radius: 2, x: 0, y: 1.5)
    }

    // MARK: - Zone 3: Amp-Head Cabinet, Baffle & Faceplate Controls

    @ViewBuilder
    private func ampHeadCabinet(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let cab = layout.ampHeadUnit
        let baffle = layout.baffleStage
        let fp = layout.faceplateBand
        let ox = stageOrigin.x
        let oy = stageOrigin.y

        ZStack(alignment: .topLeading) {
            // 3-slice Amp-Head Chassis Plate (`amp-head-chassis`)
            AidaComp3ThreeSlicePlate(
                plate: .ampHeadChassis,
                topUVEnd: AidaStageLayout.chassisBaffleTopUV,
                bottomUVStart: AidaStageLayout.chassisFaceplateTopUV,
                topSliceHeight: max(baffle.minY - cab.minY, 0),
                bottomSliceHeight: fp.height
            )
            .frame(width: cab.width, height: cab.height)
            .position(x: cab.midX - ox, y: cab.midY - oy)

            // 3-slice Acid-Lime Triangle Baffle Plate (`lime-triangle-baffle`)
            let bevelH = max(baffle.height * 0.06, 6.0)
            ZStack {
                AidaComp3ThreeSlicePlate(
                    plate: .limeTriangleBaffle,
                    topUVStart: AidaStageLayout.baffleTopBevelStartUV,
                    topUVEnd: AidaStageLayout.baffleTopBevelEndUV,
                    midUVStart: AidaStageLayout.baffleInnerTopUV,
                    midUVEnd: AidaStageLayout.baffleInnerBotUV,
                    bottomUVStart: AidaStageLayout.baffleBotBevelStartUV,
                    bottomUVEnd: 1.0,
                    topSliceHeight: bevelH,
                    bottomSliceHeight: bevelH
                )
                .saturation(viewModel.isGlobalBypassed ? 0.45 : 1.0)
                .opacity(viewModel.isGlobalBypassed ? 0.72 : 1.0)

                Text("AIDA DSP")
                    .font(AidaTheme.displayFont(layout.displayFontPx(0.0215)))
                    .foregroundStyle(AidaTheme.baffleDarkInk)
                    .position(x: baffle.width * 0.5, y: baffle.height * 0.725)

                Text("AI CRAFTED TONE")
                    .font(AidaTheme.compactSilkscreenFont(layout.displayFontPx(0.0102), weight: .bold))
                    .foregroundStyle(AidaTheme.baffleSubInk)
                    .position(x: baffle.width * 0.5, y: baffle.height * 0.870)
            }
            .frame(width: baffle.width, height: baffle.height)
            .position(x: baffle.midX - ox, y: baffle.midY - oy)

            // 5 Faceplate Section Headers (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`)
            let hdrY = layout.faceplateY(0.6643) - oy
            let hdrFontSz = layout.isCompactLandscape ? max(7.0, layout.scale * 13.5) : layout.uiFontPx(0.0080)
            let hdrFont = AidaTheme.compactSilkscreenFont(hdrFontSz, weight: .bold)
            ForEach(AidaStageLayout.sectionHeaders) { hdr in
                Text(hdr.title)
                    .font(hdrFont)
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .position(x: cab.minX - ox + cab.width * hdr.xFrac, y: hdrY)
            }

            // Faceted Emerald Pilot Jewel (indicator-only, paired with ON/BYP switch)
            let jewelSize = min(layout.pilotJewel.width, layout.pilotJewel.height)
            AidaComp3PilotJewel(viewModel: viewModel, size: max(jewelSize, 18.0), isInteractive: false)
                .position(x: layout.pilotJewel.midX - ox, y: layout.pilotJewel.midY - oy)

            // 3 Chrome Hex-Nut Bat Switches (`ON/BYP`, `PRE/POST`, `PEAK/BP`)
            let swCenterY = layout.faceplateY(0.698) + layout.faceplateH(0.152) * 0.5 - oy
            let swPlateSize = max(min(layout.stage.width * 0.029, layout.faceplateBand.height * 0.24), 18.0)
            let swFontSize = layout.isCompactLandscape ? 8.5 : 10.5
            ForEach(AidaStageLayout.faceplateSwitches) { sw in
                AidaComp3BatSwitch(
                    viewModel: viewModel,
                    address: sw.address,
                    topPoleLabel: sw.topPoleLabel,
                    bottomPoleLabel: sw.bottomPoleLabel,
                    invertUpPole: sw.invertUpPole,
                    switchSize: swPlateSize,
                    fontSize: swFontSize,
                    minHitWidth: max(swPlateSize, 26),
                    minHitHeight: max(swPlateSize + 20, 42)
                )
                .position(x: cab.minX - ox + cab.width * sw.xFrac, y: swCenterY)
            }

            // 9 Cream Bakelite Rotary Knobs (`INPUT`, `PARAM 1`, `PARAM 2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`)
            let knobTopY = layout.faceplateY(0.688)
            let knobRowCenterY = knobTopY + layout.faceplateH(0.195) * 0.5 - oy
            let knobDialSize = min(layout.stage.width * 0.036, layout.faceplateBand.height * 0.34)
            ForEach(AidaStageLayout.faceplateKnobs) { spec in
                AidaTouchRotaryKnob(
                    viewModel: viewModel,
                    address: spec.address,
                    label: spec.label,
                    scaleStyle: spec.scale,
                    dialSize: max(knobDialSize, 22.0),
                    compactMode: true
                )
                .position(x: cab.minX - ox + cab.width * spec.xFrac, y: knobRowCenterY)
            }
        }
    }

    // MARK: - Zone 4: Bottom `FINE-TUNE` Bar

    @ViewBuilder
    private func bottomFineTuneBar(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let bar = layout.bottomBar
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let compact = layout.isCompactLandscape
        let showRules = layout.stage.width >= 780.0
        let showVersion = layout.stage.width >= 820.0
        let fontSz = compact ? max(layout.scale * 14.5, 8.5) : layout.uiFontPx(0.0070)
        let trimTrackW: CGFloat = compact
            ? max(24.0, layout.scale * 48.0)
            : max(36.0, layout.scale * 48.0)

        VStack(spacing: compact ? 2 : 4) {
            // Top title row: "FINE-TUNE" flanked by hairlines
            HStack(spacing: 8) {
                if showRules {
                    Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                        .frame(maxWidth: layout.stage.width * 0.19)
                }
                Text("FINE-TUNE")
                    .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0084), weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                if showRules {
                    Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                        .frame(maxWidth: layout.stage.width * 0.19)
                }
            }
            .padding(.top, compact ? 2 : 4)

            // Bottom controls row
            HStack(spacing: compact ? max(3.0, layout.scale * 7.0) : max(6.0, layout.scale * 8.0)) {
                // DC 35 HZ LED toggle
                let dcActive = viewModel.plainValue(.dcBlocker) > 0.5
                Button {
                    viewModel.toggleSwitch(.dcBlocker)
                    AidaHaptics.lightTap()
                } label: {
                    HStack(spacing: 4) {
                        Circle()
                            .fill(dcActive ? AidaTheme.acidLimeFocus : Color.clear)
                            .overlay(
                                Circle()
                                    .strokeBorder(dcActive ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted, lineWidth: 1.1)
                            )
                            .frame(width: 6, height: 6)
                        Text(compact ? "DC35" : "DC 35 HZ")
                            .font(AidaTheme.compactSilkscreenFont(fontSz, weight: .bold))
                            .foregroundStyle(dcActive ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                            .lineLimit(1)
                            .fixedSize()
                    }
                    .padding(.horizontal, compact ? 5 : 7)
                    .frame(height: compact ? 20 : 24)
                    .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 4))
                    .overlay(
                        RoundedRectangle(cornerRadius: 4)
                            .strokeBorder(dcActive ? Color(red: 0x6F / 255.0, green: 0x94 / 255.0, blue: 0x1D / 255.0) : AidaTheme.slotBorder, lineWidth: 1)
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("DC 35 Hz High-Pass Blocker")

                Rectangle()
                    .fill(AidaTheme.barBorder)
                    .frame(width: 1, height: compact ? 14 : 18)

                // 5 Trim Sliders (`BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ANTI-ALIAS`)
                ForEach(AidaStageLayout.fineTuneTrims) { trim in
                    let trimLabel: String = if compact {
                        switch trim.address {
                        case 6: "BF"
                        case 8: "MF"
                        case 9: "Q"
                        case 12: "TF"
                        default: "AA"
                        }
                    } else {
                        trim.label
                    }
                    AidaComp3TrimSlider(
                        viewModel: viewModel,
                        address: trim.address,
                        label: trimLabel,
                        trackWidth: trimTrackW,
                        fontSize: fontSz,
                        compact: compact
                    )
                }

                // OS: 1x | 2x | 4x Oversampling Pill
                oversamplingPill(compact: compact, fontSize: fontSz)

                // RESET button
                Button {
                    viewModel.resetAllParameters()
                    AidaHaptics.mediumImpact()
                } label: {
                    Text("RESET")
                        .font(AidaTheme.compactSilkscreenFont(fontSz, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .lineLimit(1)
                        .fixedSize()
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(height: compact ? 20 : 24)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Reset all parameters")

                if showVersion {
                    Text("v1.2.0")
                        .font(AidaTheme.compactMonoFont(fontSz))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .lineLimit(1)
                        .fixedSize()
                }
            }
            .padding(.horizontal, compact ? 6 : 10)
            .padding(.bottom, compact ? 2 : 4)
        }
        .frame(width: bar.width, height: bar.height)
        .background(AidaTheme.footerCharcoal)
        .overlay(alignment: .top) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
        .position(x: bar.midX - ox, y: bar.midY - oy)
    }

    private func oversamplingPill(compact: Bool, fontSize: CGFloat) -> some View {
        let cur = viewModel.oversamplingFactor
        return HStack(spacing: 1) {
            if !compact {
                Text("OS:")
                    .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .padding(.leading, 4)
                    .padding(.trailing, 2)
            }
            ForEach([(0, "1x"), (1, "2x"), (2, "4x")], id: \.0) { factor, title in
                let selected = (cur == factor)
                Button {
                    viewModel.oversamplingFactor = factor
                } label: {
                    Text(title)
                        .font(AidaTheme.compactMonoFont(fontSize, weight: .bold))
                        .foregroundStyle(selected ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                        .padding(.horizontal, compact ? 4 : 6)
                        .frame(height: compact ? 18 : 22)
                        .background(selected ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 3))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Oversampling \(title)")
            }
        }
        .padding(1)
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 4))
        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
    }

    // MARK: - Landscape Comp 3 Overlay Dispatcher

    @ViewBuilder
    private func activeOverlayView(bay: AidaActiveBay, layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let backdropTop = (bay == .tuner) ? layout.topBar.maxY : layout.ampHeadUnit.minY
        let backdropHeight = max(layout.stage.maxY - backdropTop, 100)

        ZStack(alignment: .top) {
            // Dimmed backdrop over Zone 3 + Zone 4 (leaving Zone 1 & Zone 2 clickable)
            Rectangle()
                .fill(Color(red: 8 / 255.0, green: 8 / 255.0, blue: 7 / 255.0).opacity(0.75))
                .frame(width: layout.stage.width, height: backdropHeight)
                .contentShape(Rectangle())
                .onTapGesture {
                    viewModel.closeAllBays()
                }
                .position(
                    x: layout.stage.midX - ox,
                    y: backdropTop - oy + backdropHeight * 0.5
                )

            switch bay {
            case .gate:
                let rect = AidaStageLayout.subRect(of: layout.ampHeadUnit, left: 0.025, top: 0.035, width: 0.950, height: 0.930)
                AidaGateBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: rect.width, height: rect.height)
                    .position(x: rect.midX - ox, y: rect.midY - oy)

            case .delay:
                let rect = AidaStageLayout.subRect(of: layout.ampHeadUnit, left: 0.025, top: 0.035, width: 0.950, height: 0.930)
                AidaDelayBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: rect.width, height: rect.height)
                    .position(x: rect.midX - ox, y: rect.midY - oy)

            case .reverb:
                let rect = AidaStageLayout.subRect(of: layout.ampHeadUnit, left: 0.025, top: 0.035, width: 0.950, height: 0.930)
                AidaReverbBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: rect.width, height: rect.height)
                    .position(x: rect.midX - ox, y: rect.midY - oy)

            case .tuner:
                let modalW = min(max(layout.stage.width * 0.52, 380), min(layout.stage.width - 24, 580))
                let modalH = min(max(layout.stage.height * 0.72, 270), layout.stage.maxY - layout.topBar.maxY - 16)
                let modalY = layout.topBar.maxY + (layout.stage.maxY - layout.topBar.maxY) * 0.5 - oy
                AidaTunerModalOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: modalW, height: modalH)
                    .position(x: layout.stage.midX - ox, y: modalY)

            case .drums:
                let bayLeft = layout.ampHeadUnit.minX + layout.ampHeadUnit.width * 0.025
                let bayW = layout.ampHeadUnit.width * 0.950
                let bayTop = layout.ampHeadUnit.minY + layout.ampHeadUnit.height * 0.020
                let bayBottom = layout.stage.maxY - layout.stage.height * 0.015
                let bayH = max(bayBottom - bayTop, 250)
                AidaDrumBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: bayW, height: bayH)
                    .position(x: bayLeft - ox + bayW * 0.5, y: bayTop - oy + bayH * 0.5)

            case .standaloneSettings:
                let modalW = min(max(layout.stage.width * 0.48, 380), min(layout.stage.width - 24, 620))
                let modalH = min(max(layout.ampHeadUnit.height * 0.96, 260), layout.stage.maxY - layout.ampHeadUnit.minY - 12)
                let modalY = layout.ampHeadUnit.minY - oy + modalH * 0.5 + 6
                AidaStandaloneSettingsOverlay(viewModel: viewModel, standaloneAudio: standaloneAudio, layout: layout)
                    .frame(width: modalW, height: modalH)
                    .position(x: layout.stage.midX - ox, y: modalY)

            case .rigs:
                let modalW = min(max(layout.stage.width * 0.48, 380), min(layout.stage.width - 24, 580))
                let modalH = min(max(layout.ampHeadUnit.height * 0.92, 250), layout.stage.maxY - layout.ampHeadUnit.minY - 12)
                let modalY = layout.ampHeadUnit.minY - oy + modalH * 0.5 + 6
                AidaLandscapeRigsInfoOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: modalW, height: modalH)
                    .position(x: layout.stage.midX - ox, y: modalY)
            }
        }
    }
}
