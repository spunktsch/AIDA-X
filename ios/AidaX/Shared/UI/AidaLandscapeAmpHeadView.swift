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
            let stageFill = Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x12 / 255.0)

            ZStack(alignment: .topLeading) {
                // Full-bleed edge-to-edge stage & safe-area chrome (ZERO black bars on any iPad/iPhone)
                stageFill.ignoresSafeArea()

                // Bleed Zone 1 Header charcoal into top safe area & horizontal edges
                VStack(spacing: 0) {
                    AidaTheme.headerCharcoal
                        .frame(height: layout.topBar.height)
                        .ignoresSafeArea(edges: [.top, .horizontal])
                    Spacer(minLength: 0)
                    AidaTheme.footerCharcoal
                        .frame(height: layout.bottomBar.height)
                        .ignoresSafeArea(edges: [.bottom, .horizontal])
                }
                .allowsHitTesting(false)

                // Full-Viewport Stage Canvas (100% width x 100% height)
                ZStack(alignment: .topLeading) {
                    // Zone 3: Amp-Head Chassis, Lime Baffle, Faceplate Controls
                    ampHeadCabinet(layout: layout, stageOrigin: stage.origin)

                    // Zone 4: TONEX-Style Bottom Utility Bar (INPUT, RIGS, INLINE TUNER, DRUMS, OUTPUT)
                    bottomUtilityBar(layout: layout, stageOrigin: stage.origin)

                    // Zone 2: Dead-Centered Signal-Chain Strip
                    signalChainStrip(layout: layout, stageOrigin: stage.origin)

                    // Zone 1: Top Header Bar
                    topHeaderBar(layout: layout, stageOrigin: stage.origin)

                    // Active Landscape Overlay (TONEX top drop-downs leave Amp Head visible & touchable)
                    if let bay = viewModel.activeBay {
                        activeOverlayView(bay: bay, layout: layout, stageOrigin: stage.origin)
                    }
                }
                .frame(width: stage.width, height: stage.height)
                .position(x: geo.size.width * 0.5, y: geo.size.height * 0.5)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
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
                    showPrevButton: !geom.ultraCompact
                )
                .frame(minWidth: geom.ultraCompact ? 96 : 124, maxWidth: geom.modelSlot.width)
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
                    showPrevButton: !geom.ultraCompact
                )
                .frame(minWidth: geom.ultraCompact ? 105 : 124, maxWidth: geom.cabSlot.width)
                .frame(height: geom.cabSlot.height)
            }

            // Segmented PRESETS Slot: [ <Active Name>* ⌄ | < | > ]
            headerPresetSlot(layout: layout, geom: geom)
                .frame(width: geom.presetManagerRect.width, height: geom.presetManagerRect.height)
                .layoutPriority(1)

            Spacer(minLength: 2)

            // Host Sample Rate / Block Size Status
            Text(hostText)
                .font(AidaTheme.compactMonoFont(layout.uiFontPx(0.0074)))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .lineLimit(1)
                .minimumScaleFactor(0.75)

            // CPU Label + Segmented Meter Bar + Live %
            HStack(spacing: geom.ultraCompact ? 3 : 5) {
                Text("CPU")
                    .font(AidaTheme.compactSilkscreenFont(layout.uiFontPx(0.0072), weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .fixedSize()
                AidaLiveCpuMeterBar(
                    telemetry: viewModel.telemetry,
                    barWidth: geom.cpuBarRect.width,
                    showPercent: !geom.ultraCompact
                )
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

    private func headerPresetSlot(
        layout: AidaStageLayout,
        geom: AidaTopBarGeometry
    ) -> some View {
        let open = viewModel.activeBay == .presets
        let stepW: CGFloat = geom.ultraCompact ? 18 : 22
        let slotH = geom.presetManagerRect.height
        let displayTitle = viewModel.presetDirty
            ? "\(viewModel.activePresetName)*"
            : viewModel.activePresetName

        return HStack(spacing: 0) {
            Button {
                viewModel.toggleBay(.presets)
                AidaHaptics.lightTap()
            } label: {
                HStack(spacing: 4) {
                    if viewModel.presetDirty {
                        Circle()
                            .fill(AidaTheme.meterYellow)
                            .frame(width: 5, height: 5)
                    }
                    Text(displayTitle)
                        .font(AidaTheme.compactSilkscreenFont(geom.ultraCompact ? 8.5 : layout.uiFontPx(0.0076), weight: .bold))
                        .foregroundStyle(open ? AidaTheme.acidLimeBright : AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: 2)
                    Image(systemName: open ? "chevron.up" : "chevron.down")
                        .font(.system(size: geom.ultraCompact ? 7.5 : 8.5, weight: .bold))
                        .foregroundStyle(open ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                }
                .padding(.horizontal, geom.ultraCompact ? 5 : 7)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Preset Manager, active preset \(viewModel.activePresetName)\(viewModel.presetDirty ? ", modified" : "")")
            .accessibilityValue(open ? "Open" : "Closed")

            if !geom.ultraCompact {
                Rectangle().fill(AidaTheme.barBorder).frame(width: 1)
                Button {
                    viewModel.stepPreset(delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 9.0, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: stepW, height: slotH)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous Preset")
            }

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1)
            Button {
                viewModel.stepPreset(delta: 1)
                AidaHaptics.lightTap()
            } label: {
                Image(systemName: "chevron.right")
                    .font(.system(size: 9.0, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: stepW, height: slotH)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Next Preset")
        }
        .background(open ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
        .overlay(
            RoundedRectangle(cornerRadius: 5)
                .strokeBorder(open ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: open ? 1.25 : 1.0)
        )
    }

    // MARK: - Zone 2: Dead-Centered Horizontal Acid-Lime Signal-Chain Strip

    @ViewBuilder
    private func signalChainStrip(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let geom = layout.computeSignalChainGeometry()
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let globalOn = !viewModel.isGlobalBypassed
        let eqPre = viewModel.plainValue(.eqPos) > 0.5

        ZStack(alignment: .topLeading) {
            // Main horizontal wire (left half bright lime, right half olive; muted when globally bypassed)
            let wireMid = (geom.wireLeft + geom.wireRight) * 0.5
            let wireLeftColor = viewModel.isGlobalBypassed ? AidaTheme.barBorder : AidaTheme.acidLimeFocus
            let wireRightColor = viewModel.isGlobalBypassed ? AidaTheme.barBorder : AidaTheme.signalWireOlive
            Rectangle()
                .fill(wireLeftColor)
                .frame(width: max(wireMid - geom.wireLeft, 0), height: 2)
                .position(x: (geom.wireLeft + wireMid) * 0.5 - ox, y: geom.wireY - oy)

            Rectangle()
                .fill(wireRightColor)
                .frame(width: max(geom.wireRight - wireMid, 0), height: 2)
                .position(x: (wireMid + geom.wireRight) * 0.5 - ox, y: geom.wireY - oy)

            // 5 Flow Chevrons between the 6 pills
            let chevColor = viewModel.isGlobalBypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus
            ForEach(Array(geom.chevronXs.enumerated()), id: \.offset) { _, cx in
                Image(systemName: "chevron.right")
                    .font(.system(size: geom.compactMode ? 7.5 : 9, weight: .black))
                    .foregroundStyle(chevColor)
                    .position(x: cx - ox, y: geom.wireY - oy)
            }

            // 7 Interactive Stage Pills (`GATE`, `NEURAL AMP` <-> `TONE EQ`, `CAB IR`, `DELAY`, `REV 1`, `REV 2`)
            let gateRect = geom.pillRects[0]
            let neuralRect = eqPre ? geom.pillRects[2] : geom.pillRects[1]
            let eqRect = eqPre ? geom.pillRects[1] : geom.pillRects[2]
            let cabRect = geom.pillRects[3]
            let delayRect = geom.pillRects[4]
            let reverbRect = geom.pillRects[5]
            let reverb2Rect = geom.pillRects[6]

            gateChainPill(rect: gateRect, globalOn: globalOn, compact: geom.compactMode, layout: layout)
                .frame(width: gateRect.width, height: gateRect.height)
                .position(x: gateRect.midX - ox, y: gateRect.midY - oy)

            stageTogglePill(
                title: geom.compactMode ? "AMP" : "NEURAL AMP",
                active: globalOn && !viewModel.isBlockBypassed(.amp),
                address: AidaParamAddr.netBypass.rawValue,
                accentColor: AidaTheme.blockAmp,
                activeFill: AidaTheme.blockAmpFill,
                compact: geom.compactMode,
                layout: layout
            )
            .frame(width: neuralRect.width, height: neuralRect.height)
            .position(x: neuralRect.midX - ox, y: neuralRect.midY - oy)

            stageTogglePill(
                title: eqPre ? (geom.compactMode ? "EQ·PRE" : "TONE EQ · PRE") : (geom.compactMode ? "EQ" : "TONE EQ"),
                active: globalOn && !viewModel.isBlockBypassed(.eq),
                address: AidaParamAddr.eqBypass.rawValue,
                accentColor: AidaTheme.blockEq,
                activeFill: AidaTheme.blockEqFill,
                compact: geom.compactMode,
                layout: layout
            )
            .frame(width: eqRect.width, height: eqRect.height)
            .position(x: eqRect.midX - ox, y: eqRect.midY - oy)

            stageTogglePill(
                title: geom.compactMode ? "CAB" : "CAB IR",
                active: globalOn && !viewModel.isBlockBypassed(.cab),
                address: AidaParamAddr.cabBypass.rawValue,
                accentColor: AidaTheme.blockCab,
                activeFill: AidaTheme.blockCabFill,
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

            reverb2ChainPill(rect: reverb2Rect, globalOn: globalOn, compact: geom.compactMode, layout: layout)
                .frame(width: reverb2Rect.width, height: reverb2Rect.height)
                .position(x: reverb2Rect.midX - ox, y: reverb2Rect.midY - oy)
        }
    }

    private func stageTogglePill(
        title: String,
        active: Bool,
        address: UInt32,
        accentColor: Color,
        activeFill: Color,
        compact: Bool,
        layout: AidaStageLayout
    ) -> some View {
        Button {
            viewModel.toggleSwitch(address: address)
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: compact ? 2.5 : 5) {
                Circle()
                    .fill(active ? accentColor : Color.clear)
                    .overlay(
                        Circle()
                            .strokeBorder(active ? accentColor : AidaTheme.silkscreenMuted, lineWidth: 1.2)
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
            .background(active ? activeFill : AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 6))
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(active ? accentColor : AidaTheme.slotBorder, lineWidth: 1)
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
        let accent = AidaTheme.blockReverb1
        let tailLevel = viewModel.telemetrySnapshot.reverb_tail_level
        let tailGlow = tailLevel > 1e-4 ? CGFloat(min(max((20.0 * log10(Double(tailLevel)) + 60.0) / 60.0, 0.0), 1.0)) : 0.0
        let border: Color = bayOpen
            ? accent
            : (engaged ? accent : AidaTheme.pillBorder)

        return bayTriggerPill(
            title: compact ? "REV 1" : "REVERB 1",
            engaged: engaged,
            bayOpen: bayOpen,
            ledColor: engaged ? accent : AidaTheme.pillBypassedLed,
            borderColor: border,
            tailProgress: tailGlow,
            tailColor: accent,
            compact: compact,
            layout: layout,
            onToggleBypass: { viewModel.toggleBlockBypass(.reverb) },
            onToggleBay: { viewModel.toggleBay(.reverb) }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(
                    accent.opacity(Double(tailGlow) * 0.55),
                    lineWidth: tailGlow > 0.02 ? 1.5 : 0
                )
        )
    }

    private func reverb2ChainPill(rect: CGRect, globalOn: Bool, compact: Bool, layout: AidaStageLayout) -> some View {
        let engaged = globalOn && !viewModel.isBlockBypassed(.reverb2)
        let bayOpen = viewModel.activeBay == .reverb2
        let accent = AidaTheme.blockReverb2
        let tailLevel = viewModel.telemetrySnapshot.reverb2_tail_level
        let tailGlow = tailLevel > 1e-4 ? CGFloat(min(max((20.0 * log10(Double(tailLevel)) + 60.0) / 60.0, 0.0), 1.0)) : 0.0
        let border: Color = bayOpen
            ? accent
            : (engaged ? accent : AidaTheme.pillBorder)

        return bayTriggerPill(
            title: compact ? "REV 2" : "REVERB 2",
            engaged: engaged,
            bayOpen: bayOpen,
            ledColor: engaged ? accent : AidaTheme.pillBypassedLed,
            borderColor: border,
            tailProgress: tailGlow,
            tailColor: accent,
            compact: compact,
            layout: layout,
            onToggleBypass: { viewModel.toggleBlockBypass(.reverb2) },
            onToggleBay: { viewModel.toggleBay(.reverb2) }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(
                    accent.opacity(Double(tailGlow) * 0.55),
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
        .overlay(alignment: .bottom) {
            if bayOpen {
                RoundedRectangle(cornerRadius: 1)
                    .fill(borderColor)
                    .frame(height: 2.5)
                    .padding(.horizontal, 4)
            }
        }
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(borderColor, lineWidth: bayOpen ? 1.5 : 1.1)
        )
        .shadow(color: .black.opacity(0.45), radius: 2, x: 0, y: 1.5)
    }

    // MARK: - Zone 3: Amp-Head Cabinet, Baffle & Dynamic 5-Bay Faceplate Controls

    @ViewBuilder
    private func ampHeadCabinet(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let cab = layout.ampHeadUnit
        let baffle = layout.baffleStage
        let fp = layout.faceplateBand
        let ox = stageOrigin.x
        let oy = stageOrigin.y

        // Inner brushed bronze faceplate bounds of the mastered dark-studio `amp-head-chassis.png`
        let innerLeft = cab.minX - ox + cab.width * 0.060
        let innerRight = cab.minX - ox + cab.width * 0.940
        let innerTop = layout.faceplateY(0.5980) - oy
        let innerBot = layout.faceplateY(0.8260) - oy
        let innerW = max(innerRight - innerLeft, 10)
        let innerH = max(innerBot - innerTop, 10)

        // Unified horizontal center axis (`0.7150`) and bottom label baseline (`0.8060`)
        let controlCy = layout.faceplateY(0.7150) - oy
        let topLabelY = layout.faceplateY(0.6520) - oy
        let bottomLabelY = layout.faceplateY(0.8060) - oy
        let hdrY = layout.faceplateY(0.6200) - oy

        ZStack(alignment: .topLeading) {
            // Single 1:1 aspect-locked `amp-head-chassis.png` (`1920x902`) — zero 3-slice stretch,
            // zero double piping; its own recessed acid-lime triangle baffle & blank brushed bronze shine directly.
            Image(uiImage: AidaTheme.plateUIImage(.ampHeadChassis))
                .resizable()
                .interpolation(.high)
                .frame(width: cab.width, height: cab.height)
                .position(x: cab.midX - ox, y: cab.midY - oy)
                .allowsHitTesting(false)

            if viewModel.isGlobalBypassed {
                RoundedRectangle(cornerRadius: 3)
                    .fill(Color(red: 0x18 / 255.0, green: 0x1A / 255.0, blue: 0x16 / 255.0).opacity(0.42))
                    .frame(width: baffle.width, height: baffle.height)
                    .position(x: baffle.midX - ox, y: baffle.midY - oy)
                    .allowsHitTesting(false)
            }

            // Crisp aspect-locked vector `AX` branding badge directly over the chassis's own acid-lime baffle
            AidaAmpBrandingBadge(
                style: .aidaDefault,
                containerSize: baffle.size,
                isBypassed: viewModel.isGlobalBypassed
            )
            .frame(width: baffle.width, height: baffle.height)
            .position(x: baffle.midX - ox, y: baffle.midY - oy)

            // 4 Dynamic Vertical Bay Dividers over the photographed brushed dark-bronze faceplate
            ForEach(AidaStageLayout.faceplateDividers, id: \.self) { divFrac in
                Rectangle()
                    .fill(
                        LinearGradient(
                            colors: [
                                Color.clear,
                                Color(red: 0x7A / 255.0, green: 0x6C / 255.0, blue: 0x48 / 255.0).opacity(0.55),
                                Color.clear
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )
                    .frame(width: 1.2, height: innerH * 0.84)
                    .position(x: cab.minX - ox + cab.width * divFrac, y: innerTop + innerH * 0.5)
                    .allowsHitTesting(false)
            }

            // 5 Dynamic Section Headers with Flanking Hairline Brass Rules (omit cramped stubs on narrow MASTER bay)
            let hdrFontSz = layout.isCompactLandscape ? max(7.0, layout.scale * 13.0) : layout.uiFontPx(0.0076)
            let hdrFont = AidaTheme.compactSilkscreenFont(hdrFontSz, weight: .bold)
            ForEach(AidaStageLayout.faceplateBays) { bay in
                let bayLeft = cab.minX - ox + cab.width * bay.leftFrac + 8
                let bayRight = cab.minX - ox + cab.width * bay.rightFrac - 8
                let bayW = max(bayRight - bayLeft, 24)
                let showHairlines = bay.title != "MASTER" && bayW >= 96
                HStack(spacing: 5) {
                    if showHairlines {
                        Rectangle()
                            .fill(Color(red: 0x6E / 255.0, green: 0x62 / 255.0, blue: 0x42 / 255.0).opacity(0.55))
                            .frame(height: 1)
                    }
                    Text(bay.title)
                        .font(hdrFont)
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .lineLimit(1)
                        .fixedSize()
                    if showHairlines {
                        Rectangle()
                            .fill(Color(red: 0x6E / 255.0, green: 0x62 / 255.0, blue: 0x42 / 255.0).opacity(0.55))
                            .frame(height: 1)
                    }
                }
                .frame(width: bayW)
                .position(x: bayLeft + bayW * 0.5, y: hdrY)
                .allowsHitTesting(false)
            }

            // Faceted Emerald Pilot Jewel (centered dead-on `controlCy` at `0.1040`)
            let jewelSize = min(layout.pilotJewel.width, layout.pilotJewel.height)
            AidaComp3PilotJewel(viewModel: viewModel, size: max(jewelSize, 20.0), isInteractive: false)
                .position(x: cab.minX - ox + cab.width * 0.1040, y: controlCy)

            // 3 Sculpted 3D Acid-Lime Vertical Pill Switches (`ON/BYP`, `PRE/POST`, `PEAK/BP`)
            let swHeight = max(min(cab.width * 0.038, innerH * 0.38), 24.0)
            let lblFontSz = layout.isCompactLandscape ? max(7.5, layout.scale * 13.5) : layout.uiFontPx(0.0076)
            ForEach(AidaStageLayout.faceplateSwitches) { sw in
                let swX = cab.minX - ox + cab.width * sw.xFrac
                let rawHigh = viewModel.plainValue(address: sw.address) > 0.5
                let isUp = sw.invertUpPole ? rawHigh : !rawHigh
                let isPowerSw = (sw.address == AidaParamAddr.globalBypass.rawValue)

                // Top pole label
                Text(sw.topPoleLabel)
                    .font(AidaTheme.compactSilkscreenFont(lblFontSz, weight: .bold))
                    .foregroundStyle(isUp ? (isPowerSw ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory) : AidaTheme.silkscreenMuted)
                    .lineLimit(1)
                    .position(x: swX, y: topLabelY)
                    .allowsHitTesting(false)

                // 3D Green Pill Switch centered dead-on `controlCy`
                AidaComp3BatSwitch(
                    viewModel: viewModel,
                    address: sw.address,
                    topPoleLabel: sw.topPoleLabel,
                    bottomPoleLabel: sw.bottomPoleLabel,
                    invertUpPole: sw.invertUpPole,
                    switchSize: swHeight,
                    fontSize: lblFontSz,
                    minHitWidth: max(swHeight * 0.7, 30),
                    minHitHeight: max(swHeight + 8, 40),
                    showPoleLabels: false
                )
                .position(x: swX, y: controlCy)

                // Bottom pole label aligned with all 9 knob labels on `bottomLabelY`
                Text(sw.bottomPoleLabel)
                    .font(AidaTheme.compactSilkscreenFont(lblFontSz, weight: .bold))
                    .foregroundStyle(!isUp ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .lineLimit(1)
                    .position(x: swX, y: bottomLabelY)
                    .allowsHitTesting(false)
            }

            // 9 Cream Bakelite Rotary Knobs scaled directly to the 1:1 amp head width (matches Desktop)
            let knobDialSize = max(min(cab.width * 0.049, innerH * 0.48), 24.0)
            ForEach(AidaStageLayout.faceplateKnobs) { spec in
                let kx = cab.minX - ox + cab.width * spec.xFrac
                let locked = viewModel.isLocked(address: spec.address)

                AidaTouchRotaryKnob(
                    viewModel: viewModel,
                    address: spec.address,
                    label: spec.label,
                    scaleStyle: spec.scale,
                    dialSize: knobDialSize,
                    compactMode: true,
                    tooltipOnlyReadout: true,
                    hideBottomLabel: true,
                    style: .creamBakelite
                )
                .position(x: kx, y: controlCy)

                Text(spec.label)
                    .font(AidaTheme.compactSilkscreenFont(lblFontSz, weight: .bold))
                    .foregroundStyle(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .position(x: kx, y: bottomLabelY)
                    .allowsHitTesting(false)
            }
        }
    }

    /// Samples clean black tolex from `amp-head-chassis` (`u = 0.450..0.566`, `v = 0.898..0.974`)
    /// to seamlessly cover the blank metal badge plate under `MASTER`.
    @ViewBuilder
    private func tolexBadgeMaskPatch(width: CGFloat, height: CGFloat) -> some View {
        let baseImg = AidaTheme.plateUIImage(.ampHeadChassis)
        if let cg = baseImg.cgImage {
            let cropRect = CGRect(
                x: CGFloat(cg.width) * 0.450,
                y: CGFloat(cg.height) * 0.898,
                width: max(CGFloat(cg.width) * 0.116, 1),
                height: max(CGFloat(cg.height) * 0.076, 1)
            ).integral
            if let sub = cg.cropping(to: cropRect) {
                Image(uiImage: UIImage(cgImage: sub, scale: baseImg.scale, orientation: baseImg.imageOrientation))
                    .resizable()
                    .interpolation(.high)
                    .allowsHitTesting(false)
            } else {
                Color(red: 0x16 / 255.0, green: 0x16 / 255.0, blue: 0x14 / 255.0)
                    .allowsHitTesting(false)
            }
        } else {
            Color(red: 0x16 / 255.0, green: 0x16 / 255.0, blue: 0x14 / 255.0)
                .allowsHitTesting(false)
        }
    }

    // MARK: - Zone 4: TONEX-Style Bottom Utility Bar

    @ViewBuilder
    private func bottomUtilityBar(layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let bar = layout.bottomBar
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let compact = layout.isCompactLandscape
        let knobSz: CGFloat = compact ? 26.0 : 32.0
        let btnH: CGFloat = compact ? 30.0 : 32.0
        let fontSz: CGFloat = compact ? 9.0 : 10.5
        let playing = viewModel.isDrumPlaying
        let drumsOpen = viewModel.activeBay == .drums
        let hostSync = viewModel.isDrumHostSyncEffective
        let beatFlash = CGFloat(min(max(viewModel.drumUi.beatLedFlash, 0.0), 1.0))

        HStack(spacing: compact ? 6 : 10) {
            // LEFT: INPUT Rotary Knob + Horizontal IN LED Meter
            HStack(spacing: compact ? 4 : 7) {
                AidaBottomBarRotaryKnob(viewModel: viewModel, address: AidaParamAddr.inLevel.rawValue, size: knobSz)
                AidaLiveBottomBarHorizontalMeter(
                    telemetry: viewModel.telemetry,
                    label: "INPUT",
                    isInput: true,
                    compact: compact
                )
            }
            .fixedSize()

            // EXPANDING LEFT UTILITY BUTTON: RIGS & PRESETS
            Button {
                viewModel.showRigsSheet = true
                AidaHaptics.lightTap()
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "square.stack.3d.up.fill")
                        .font(.system(size: compact ? 10 : 11.5, weight: .semibold))
                        .foregroundStyle(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                    Text(compact ? "RIGS" : "RIGS & PRESETS")
                        .font(AidaTheme.compactSilkscreenFont(fontSz, weight: .bold))
                        .foregroundStyle(viewModel.showRigsSheet ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity)
                .frame(minHeight: btnH)
                .background(viewModel.showRigsSheet ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                .overlay(
                    RoundedRectangle(cornerRadius: 5)
                        .strokeBorder(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
                )
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Rigs and Presets")

            // CENTER: Always-Visible Inline Chromatic Tuner (`[⑂]  ||||||||  E2  ||||||||`)
            AidaInlineTunerStrip(viewModel: viewModel, compact: compact)
                .fixedSize()

            // EXPANDING RIGHT DRUMS CLUSTER (Start/Pause + Stop + Expanding DRUMS · BPM button)
            HStack(spacing: 0) {
                // Dedicated Start / Pause (`▶` / `❚❚`)
                Button {
                    viewModel.toggleDrumPlay()
                } label: {
                    HStack(spacing: 3) {
                        Circle()
                            .fill(playing ? (beatFlash > 0.35 ? AidaTheme.acidLimeBright : AidaTheme.acidLimeFocus) : AidaTheme.pillBypassedLed)
                            .frame(width: 5, height: 5)
                        Image(systemName: playing ? "pause.fill" : "play.fill")
                            .font(.system(size: compact ? 9 : 10.5, weight: .bold))
                            .foregroundStyle(playing ? AidaTheme.acidLimeBright : AidaTheme.silkscreenIvory)
                    }
                    .frame(width: compact ? 30 : 34, height: btnH)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(playing ? "Pause Drums" : "Play Drums")

                Rectangle()
                    .fill(AidaTheme.barBorder)
                    .frame(width: 1, height: btnH - 8)

                // Dedicated Stop (`■` — rewinds to bar 1)
                Button {
                    viewModel.stopDrumPlayback()
                } label: {
                    Image(systemName: "stop.fill")
                        .font(.system(size: compact ? 8.5 : 10, weight: .bold))
                        .foregroundStyle(playing ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                        .frame(width: compact ? 28 : 30, height: btnH)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Stop Drums and Rewind")

                Rectangle()
                    .fill(AidaTheme.barBorder)
                    .frame(width: 1, height: btnH - 8)

                // Expanding DRUMS · BPM Bay Trigger
                Button {
                    viewModel.toggleBay(.drums)
                } label: {
                    HStack(spacing: 5) {
                        Text("DRUMS")
                            .font(AidaTheme.compactSilkscreenFont(fontSz, weight: .bold))
                            .foregroundStyle((drumsOpen || playing) ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                            .lineLimit(1)
                        Text("·")
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        Text("\(Int(viewModel.drumEffectiveBpm.rounded())) BPM")
                            .font(AidaTheme.compactMonoFont(fontSz))
                            .foregroundStyle(
                                hostSync
                                    ? AidaTheme.drumHostSyncAccent
                                    : (playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                            )
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 6)
                    .frame(maxWidth: .infinity)
                    .frame(height: btnH)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Open Drum Sequencer")
            }
            .background(
                (drumsOpen || playing)
                    ? (hostSync && playing ? AidaTheme.drumHostSyncFill : AidaTheme.pillActiveOlive)
                    : AidaTheme.slotRecess,
                in: RoundedRectangle(cornerRadius: 5)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 5)
                    .strokeBorder(
                        (drumsOpen || playing)
                            ? (hostSync && playing ? AidaTheme.drumHostSyncAccent : AidaTheme.acidLimeFocus)
                            : AidaTheme.slotBorder,
                        lineWidth: (drumsOpen || playing) ? 1.2 : 1.0
                    )
            )

            // RESET Button
            Button {
                viewModel.resetAllParameters()
                AidaHaptics.mediumImpact()
            } label: {
                Text("RESET")
                    .font(AidaTheme.compactSilkscreenFont(fontSz, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .lineLimit(1)
                    .padding(.horizontal, compact ? 6 : 9)
                    .frame(minHeight: btnH)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                    .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Reset all parameters")
            .fixedSize()

            // RIGHT: OUTPUT Rotary Knob + Horizontal OUT LED Meter
            HStack(spacing: compact ? 4 : 7) {
                AidaBottomBarRotaryKnob(viewModel: viewModel, address: AidaParamAddr.outLevel.rawValue, size: knobSz)
                AidaLiveBottomBarHorizontalMeter(
                    telemetry: viewModel.telemetry,
                    label: "OUTPUT",
                    isInput: false,
                    compact: compact
                )
            }
            .fixedSize()
        }
        .padding(.horizontal, compact ? 8 : 14)
        .frame(width: bar.width, height: bar.height)
        .background(AidaTheme.footerCharcoal)
        .overlay(alignment: .top) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
        .position(x: bar.midX - ox, y: bar.midY - oy)
    }

    // MARK: - Landscape TONEX Drop-Down & Modal Overlay Dispatcher

    @ViewBuilder
    private func activeOverlayView(bay: AidaActiveBay, layout: AidaStageLayout, stageOrigin: CGPoint) -> some View {
        let ox = stageOrigin.x
        let oy = stageOrigin.y
        let dropTop = layout.signalChainStrip.maxY - oy
        let isFullModal = (bay == .drums || bay == .rigs)

        ZStack(alignment: .topLeading) {
            // Only full-stage modals (Drums, Rigs) dim the background; TONEX top drop-downs
            // leave the Amp Head 100% visible and directly touch-operable underneath!
            if isFullModal {
                let backdropTop = layout.ampHeadUnit.minY
                let backdropHeight = max(layout.stage.maxY - backdropTop, 100)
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
            }

            switch bay {
            case .gate:
                let dropH: CGFloat = viewModel.gateAdvancedOpen
                    ? min(214, layout.ampHeadUnit.height * 0.56)
                    : min(126, layout.ampHeadUnit.height * 0.34)
                AidaGateBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .delay:
                let dropH: CGFloat = viewModel.delayAdvancedOpen
                    ? min(224, layout.ampHeadUnit.height * 0.58)
                    : min(132, layout.ampHeadUnit.height * 0.36)
                AidaDelayBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .reverb:
                let dropH: CGFloat = viewModel.reverbAdvancedOpen
                    ? min(232, layout.ampHeadUnit.height * 0.60)
                    : min(132, layout.ampHeadUnit.height * 0.36)
                AidaReverbBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .reverb2:
                let dropH: CGFloat = viewModel.reverb2AdvancedOpen
                    ? min(224, layout.ampHeadUnit.height * 0.58)
                    : min(132, layout.ampHeadUnit.height * 0.36)
                AidaReverb2BayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .presets:
                let geom = layout.computeTopBarGeometry()
                let dropW = min(max(layout.stage.width * 0.56, 440), layout.stage.width - 24)
                let dropH = min(340, layout.stage.maxY - layout.topBar.maxY - 16)
                let topY = layout.topBar.maxY - oy + 4
                let minCenterX = layout.stage.minX - ox + dropW * 0.5 + 12
                let maxCenterX = layout.stage.maxX - ox - dropW * 0.5 - 12
                let anchorCenterX = geom.presetManagerRect.minX - ox + dropW * 0.5
                let clampedX = min(max(anchorCenterX, minCenterX), max(minCenterX, maxCenterX))
                AidaPresetManagerDropDownOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: dropW, height: dropH)
                    .shadow(color: .black.opacity(0.68), radius: 14, x: 0, y: 8)
                    .position(x: clampedX, y: topY + dropH * 0.5)

            case .fineTune:
                let dropH: CGFloat = min(132, layout.ampHeadUnit.height * 0.36)
                AidaFineTuneDropDownOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .cabIR:
                let dropH: CGFloat = min(124, layout.ampHeadUnit.height * 0.34)
                AidaCabIrDropDownOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .tuner:
                let dropH: CGFloat = min(158, layout.ampHeadUnit.height * 0.42)
                AidaTunerModalOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: layout.stage.width, height: dropH)
                    .shadow(color: .black.opacity(0.65), radius: 14, x: 0, y: 8)
                    .position(x: layout.stage.midX - ox, y: dropTop + dropH * 0.5)

            case .standaloneSettings:
                let modalW = min(max(layout.stage.width * 0.44, 420), min(layout.stage.width - 24, 540))
                let modalH = min(310, layout.stage.maxY - layout.topBar.maxY - 20)
                let topY = layout.topBar.maxY - oy + 6
                let rightX = layout.stage.maxX - ox - 10
                AidaStandaloneSettingsOverlay(viewModel: viewModel, standaloneAudio: standaloneAudio, layout: layout)
                    .frame(width: modalW, height: modalH)
                    .shadow(color: .black.opacity(0.70), radius: 16, x: 0, y: 10)
                    .position(x: rightX - modalW * 0.5, y: topY + modalH * 0.5)

            case .drums:
                let bayLeft = layout.ampHeadUnit.minX + layout.ampHeadUnit.width * 0.025
                let bayW = layout.ampHeadUnit.width * 0.950
                let bayTop = layout.ampHeadUnit.minY + layout.ampHeadUnit.height * 0.020
                let bayBottom = layout.stage.maxY - layout.stage.height * 0.015
                let bayH = max(bayBottom - bayTop, 250)
                AidaDrumBayOverlay(viewModel: viewModel, layout: layout)
                    .frame(width: bayW, height: bayH)
                    .position(x: bayLeft - ox + bayW * 0.5, y: bayTop - oy + bayH * 0.5)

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
