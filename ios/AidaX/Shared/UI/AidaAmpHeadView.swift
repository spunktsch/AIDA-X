import Combine
import SwiftUI

/// Compact Portrait-First Native SwiftUI Comp 3 Shell shared identically between `AidaXApp`
/// (Standalone) and `AidaXAUv3` (`AUViewController` via `UIHostingController`, `TICKET-011`,
/// `TICKET-040`).
///
/// Mirrors `docs/mockups/aidax_ios_compact_mockup.html`:
/// - **Zone 1:** Safe-Area Top Header Bar (`IN` / `OUT` meters, tappable Rig title, Global Bypass jewel)
/// - **Zone 2:** 6-Pill Signal-Chain Strip (`GATE -> AMP -> EQ -> CAB -> DELAY -> REVERB`)
///   - Tap pill = focus block · Tap LED or long-press = toggle bypass
/// - **Zone 3:** Adaptive Center Stage with **zero vertical scrolling on `AMP`** across:
///   - iPhone Portrait (`390x812` primary)
///   - iPad / Landscape (`920x580` horizontal amp-head elevation)
///   - AUv3 Compact (`height <= 560 pt`)
/// - **Zone 4:** System-material Bottom Thumb Bar (`Rigs`, `Tuner`, `Tap`, `I/O`, all `>= 44x44 pt`)
public struct AidaAmpHeadView: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?

    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let meterTimer = Timer.publish(every: 1.0 / 60.0, on: .main, in: .common).autoconnect()

    public init(
        viewModel: AidaViewModel,
        standaloneAudio: AidaStandaloneAudioManager? = nil
    ) {
        self.viewModel = viewModel
        self.standaloneAudio = standaloneAudio
    }

    public var body: some View {
        GeometryReader { geo in
            let isLandscapeComp3 = geo.size.width > geo.size.height && geo.size.width >= 560
            let isIpadPortrait = !isLandscapeComp3
                && horizontalSizeClass == .regular
                && geo.size.width >= 680
            let isAUv3Compact = !isLandscapeComp3 && !isIpadPortrait && geo.size.height < 640

            Group {
                if isLandscapeComp3 {
                    AidaLandscapeAmpHeadView(viewModel: viewModel, standaloneAudio: standaloneAudio)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(AidaTheme.stageObsidian.ignoresSafeArea())
                } else {
                    VStack(spacing: 0) {
                        compactHeaderBar(isCompact: isAUv3Compact, isIpadPortrait: isIpadPortrait)

                        portraitSignalChainStrip(
                            compact: isAUv3Compact,
                            isIpadPortrait: isIpadPortrait
                        )

                        if let standaloneAudio, standaloneAudio.permissionDenied {
                            AidaStandaloneInputBanner(audio: standaloneAudio, compact: true) {
                                viewModel.showFineTuneSheet = true
                                AidaHaptics.lightTap()
                            }
                        }

                        splitLoaderErrorBanners()

                        // Zone 3: Full Uncramped Boutique Amp-Head + TONEX Top Drop-Down Views (matching Standalone)
                        ZStack(alignment: .top) {
                            portraitFullAmpHead(
                                availableSize: geo.size,
                                isIpadPortrait: isIpadPortrait,
                                isAUv3Compact: isAUv3Compact
                            )
                            .frame(maxWidth: .infinity, maxHeight: .infinity)

                            if let bay = viewModel.activeBay, bay != .drums && bay != .rigs && bay != .tuner {
                                portraitTopDropdownOverlay(
                                    bay: bay,
                                    isIpadPortrait: isIpadPortrait,
                                    maxHeight: max(geo.size.height * (isIpadPortrait ? 0.48 : 0.56), 240)
                                )
                                .transition(.move(edge: .top).combined(with: .opacity))
                                .zIndex(10)
                            }
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(AidaTheme.stageObsidian)
                        .clipped()
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.18), value: viewModel.activeBay)

                        // Zone 4: TONEX-Style Thumb-Zone Bottom Bar (Inline Tuner + 1-Tap Drums + Rigs + Tap)
                        portraitBottomUtilityBar(
                            compact: isAUv3Compact,
                            isIpadPortrait: isIpadPortrait,
                            reduceMotion: reduceMotion
                        )
                    }
                    .background(AidaTheme.stageObsidian.ignoresSafeArea())
                }
            }
            .onChange(of: isLandscapeComp3) { _, toLandscape in
                viewModel.handleOrientationTransition(toLandscape: toLandscape)
            }
        }
        .preferredColorScheme(.dark)
        .onReceive(meterTimer) { _ in
            viewModel.pollMetersTick()
        }
        .sheet(item: $viewModel.activeDocumentPicker) { slot in
            AidaDocumentPicker(
                slot: slot,
                onPickedURL: { url in
                    viewModel.handleImportedDocument(url: url, slot: slot)
                    viewModel.activeDocumentPicker = nil
                },
                onCancel: {
                    viewModel.activeDocumentPicker = nil
                }
            )
        }
        .sheet(isPresented: $viewModel.showRigsSheet, onDismiss: {
            viewModel.presentPendingDocumentPickerIfNeeded()
        }) {
            AidaRigsSheetView(viewModel: viewModel) {
                viewModel.showRigsSheet = false
            }
            .presentationDetents([.medium, .large])
            .preferredColorScheme(.dark)
        }
        .sheet(isPresented: $viewModel.showDrumsSheet, onDismiss: {
            viewModel.presentPendingDocumentPickerIfNeeded()
        }) {
            AidaDrumStageView(viewModel: viewModel) {
                viewModel.showDrumsSheet = false
            }
            .presentationDetents([.large])
            .preferredColorScheme(.dark)
        }
        .fullScreenCover(isPresented: $viewModel.showTunerOverlay) {
            AidaTunerOverlayView(viewModel: viewModel) {
                viewModel.showTunerOverlay = false
            }
            .preferredColorScheme(.dark)
        }
        .sheet(isPresented: $viewModel.showFineTuneSheet) {
            AidaFineTuneIOSheetView(viewModel: viewModel, standaloneAudio: standaloneAudio) {
                viewModel.showFineTuneSheet = false
            }
            .presentationDetents([.medium, .large])
            .preferredColorScheme(.dark)
        }
    }

    // MARK: - Zone 1: Distilled Top Utility Header Bar (Zero Redundancy)

    private func compactHeaderBar(isCompact: Bool, isIpadPortrait: Bool) -> some View {
        let showArmChip = standaloneAudio.map { !$0.isInputEnabled && !$0.permissionDenied } ?? false

        return HStack(spacing: isCompact ? 6 : 8) {
            // Wordmark
            Text("AIDA-X")
                .font(AidaTheme.displayFont(isCompact ? 13 : (isIpadPortrait ? 17 : 15)))
                .tracking(0.8)
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .lineLimit(1)
                .fixedSize()

            // Expanding IN & OUT Live Meters (isolated 60 Hz telemetry — zero faceplate re-renders)
            AidaLiveCompactMeterBox(
                telemetry: viewModel.telemetry,
                label: "IN",
                isInput: true
            )
            .frame(maxWidth: isIpadPortrait ? 140 : .infinity)

            AidaLiveCompactMeterBox(
                telemetry: viewModel.telemetry,
                label: "OUT",
                isInput: false
            )
            .frame(maxWidth: isIpadPortrait ? 140 : .infinity)

            if isIpadPortrait {
                Spacer(minLength: 8)
            }

            // Compact Inline ARM INPUT chip when muted (replaces full-width extra banner row)
            if showArmChip, let audio = standaloneAudio {
                Button {
                    audio.toggleAudioInput()
                    AidaHaptics.lightTap()
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "mic.slash.fill")
                            .font(.system(size: 10, weight: .bold))
                        Text("ARM")
                            .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                    }
                    .foregroundStyle(AidaTheme.baffleDarkInk)
                    .padding(.horizontal, 8)
                    .frame(height: 32)
                    .background(AidaTheme.acidLimeFocus, in: RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Enable audio input")
            }

            // Global Bypass Pilot Jewel
            AidaPilotJewelButton(viewModel: viewModel, size: isCompact ? 32 : 36)
                .frame(width: 38, height: 38)

            // Audio & I/O Settings Gear
            Button {
                viewModel.showFineTuneSheet = true
                AidaHaptics.lightTap()
            } label: {
                Image(systemName: "gearshape.fill")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(viewModel.showFineTuneSheet ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                    .frame(width: 36, height: 36)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Audio and I/O settings")
        }
        .padding(.horizontal, isCompact ? 8 : 10)
        .padding(.vertical, isCompact ? 4 : 5)
        .background(AidaTheme.headerCharcoal.ignoresSafeArea(edges: .top))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    // MARK: - Zone 2: Full-Width 7-Pill Signal-Chain Strip (MOD Dwarf Palette, ZERO Horizontal Scroll)

    private func portraitSignalChainStrip(compact: Bool, isIpadPortrait: Bool) -> some View {
        let eqPre = viewModel.plainValue(.eqPos) > 0.5
        let blocks: [(AidaSignalBlock, String)] = eqPre
            ? [
                (.gate, "GATE"),
                (.eq, "EQ"),
                (.amp, "AMP"),
                (.cab, "CAB"),
                (.delay, "DLY"),
                (.reverb, isIpadPortrait ? "REV 1" : "R1"),
                (.reverb2, isIpadPortrait ? "REV 2" : "R2")
            ]
            : [
                (.gate, "GATE"),
                (.amp, "AMP"),
                (.eq, "EQ"),
                (.cab, "CAB"),
                (.delay, "DLY"),
                (.reverb, isIpadPortrait ? "REV 1" : "R1"),
                (.reverb2, isIpadPortrait ? "REV 2" : "R2")
            ]
        let pillH: CGFloat = compact ? 32 : (isIpadPortrait ? 40 : 36)

        return HStack(spacing: isIpadPortrait ? 6 : 3) {
            ForEach(blocks, id: \.0.id) { block, shortLabel in
                let isBypassed = viewModel.isBlockBypassed(block) || viewModel.isGlobalBypassed
                let isDropdownActive: Bool = {
                    switch block {
                    case .gate: return viewModel.activeBay == .gate
                    case .eq: return viewModel.activeBay == .fineTune
                    case .cab: return viewModel.activeBay == .cabIR
                    case .delay: return viewModel.activeBay == .delay
                    case .reverb: return viewModel.activeBay == .reverb
                    case .reverb2: return viewModel.activeBay == .reverb2
                    case .amp: return viewModel.activeBay == nil
                    }
                }()
                let ledColor: Color = isBypassed ? AidaTheme.pillBypassedLed : block.dwarfAccentColor
                let activeFill: Color = block.dwarfActiveFill
                let activeStroke: Color = block.dwarfAccentColor

                Button {
                    AidaHaptics.lightTap()
                    switch block {
                    case .amp:
                        viewModel.closeAllBays()
                        viewModel.selectBlock(.amp)
                    case .gate:
                        viewModel.toggleBay(.gate)
                    case .eq:
                        viewModel.toggleBay(.fineTune)
                    case .cab:
                        viewModel.toggleBay(.cabIR)
                    case .delay:
                        viewModel.toggleBay(.delay)
                    case .reverb:
                        viewModel.toggleBay(.reverb)
                    case .reverb2:
                        viewModel.toggleBay(.reverb2)
                    }
                } label: {
                    HStack(spacing: isIpadPortrait ? 5 : 3) {
                        Circle()
                            .fill(ledColor)
                            .frame(width: isIpadPortrait ? 8 : 6.5, height: isIpadPortrait ? 8 : 6.5)
                            .overlay(Circle().strokeBorder(Color.black.opacity(0.45), lineWidth: 0.75))
                        Text(shortLabel)
                            .font(AidaTheme.compactSilkscreenFont(isIpadPortrait ? 11.5 : 10, weight: .bold))
                            .tracking(0.4)
                            .foregroundStyle(isBypassed ? AidaTheme.silkscreenDim : AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                    }
                    .frame(maxWidth: .infinity, minHeight: pillH)
                    .background(isBypassed ? AidaTheme.pillBypassedBg : activeFill, in: RoundedRectangle(cornerRadius: 6))
                    .overlay(
                        RoundedRectangle(cornerRadius: 6)
                            .strokeBorder(
                                isDropdownActive ? AidaTheme.acidLimeFocus : (isBypassed ? AidaTheme.barBorder : activeStroke),
                                lineWidth: isDropdownActive ? 1.5 : 1.0
                            )
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .simultaneousGesture(
                    LongPressGesture(minimumDuration: 0.3).onEnded { _ in
                        viewModel.toggleBlockBypass(block)
                        AidaHaptics.mediumImpact()
                    }
                )
                .accessibilityLabel("\(block.shortTitle), \(isBypassed ? "bypassed" : "active")")
                .accessibilityHint("Tap to open controls, long-press to toggle bypass")
            }
        }
        .padding(.horizontal, isIpadPortrait ? 12 : 6)
        .padding(.vertical, compact ? 4 : 5)
        .background(AidaTheme.chainStripBg)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    // MARK: - Zone 3: Full Uncramped Boutique Tolex Amp-Head (Portrait, Standalone Knob Order Wrapped Cleanly)

    private func portraitFullAmpHead(
        availableSize: CGSize,
        isIpadPortrait: Bool,
        isAUv3Compact: Bool
    ) -> some View {
        let modelItem = viewModel.modelPresets.indices.contains(viewModel.selectedModelIndex)
            ? viewModel.modelPresets[viewModel.selectedModelIndex]
            : AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
        let cabItem = viewModel.cabinetPresets.indices.contains(viewModel.selectedCabinetIndex)
            ? viewModel.cabinetPresets[viewModel.selectedCabinetIndex]
            : AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")

        let cabWidth = max(availableSize.width - (isIpadPortrait ? 16 : 6), 280)
        let innerInsetX = cabWidth * 0.060
        let innerW = max(cabWidth - innerInsetX * 2.0, 220)
        // Lock top handle+tolex and bottom tolex+rubber-feet+floor-shadow to exact 1:1 natural height
        // of `amp-head-chassis.png` (`1920x902`) so neither handle nor feet ever stretch in Portrait!
        let chassisInvAspect: CGFloat = 902.0 / 1920.0
        let topTolexH: CGFloat = isAUv3Compact
            ? 14
            : cabWidth * chassisInvAspect * AidaStageLayout.chassisBaffleTopUV
        let botTolexH: CGFloat = isAUv3Compact
            ? 16
            : cabWidth * chassisInvAspect * (1.0 - 0.82759)
        let baffleH: CGFloat = isAUv3Compact
            ? 46
            : (isIpadPortrait
                ? min(cabWidth * chassisInvAspect * (0.58621 - AidaStageLayout.chassisBaffleTopUV), 165)
                : min(max(cabWidth * chassisInvAspect * (0.58621 - AidaStageLayout.chassisBaffleTopUV), 80), 112))
        let knobSize: CGFloat = isAUv3Compact ? 38 : (isIpadPortrait ? 74 : min(max((innerW - 44) / 5.2, 50), 58))
        let switchSize: CGFloat = isAUv3Compact ? 32 : (isIpadPortrait ? 52 : 42)
        let switchFont: CGFloat = isIpadPortrait ? 10.5 : 9.0
        let secHdrFont: CGFloat = isIpadPortrait ? 10.5 : 8.5

        return VStack(spacing: isAUv3Compact ? 4 : (isIpadPortrait ? 10 : 8)) {
            // 1. Dual Recessed AMP + CAB Slot Strip (matches Standalone top bar)
            HStack(spacing: isIpadPortrait ? 8 : 6) {
                portraitRecessedSlot(
                    prefix: "AMP",
                    title: modelItem.displayName,
                    hasError: viewModel.modelErrorBanner != nil,
                    compact: isAUv3Compact,
                    onPrev: { viewModel.stepPreset(slot: .neuralModel, delta: -1); AidaHaptics.lightTap() },
                    onNext: { viewModel.stepPreset(slot: .neuralModel, delta: 1); AidaHaptics.lightTap() },
                    onTapTitle: { viewModel.showRigsSheet = true; AidaHaptics.lightTap() }
                )

                portraitRecessedSlot(
                    prefix: "CAB",
                    title: cabItem.displayName,
                    hasError: viewModel.cabinetErrorBanner != nil,
                    compact: isAUv3Compact,
                    onPrev: { viewModel.stepPreset(slot: .cabinetIR, delta: -1); AidaHaptics.lightTap() },
                    onNext: { viewModel.stepPreset(slot: .cabinetIR, delta: 1); AidaHaptics.lightTap() },
                    onTapTitle: { viewModel.toggleBay(.cabIR); AidaHaptics.lightTap() }
                )
            }
            .padding(.horizontal, isIpadPortrait ? 10 : 6)

            // 2. FULL-STAGE BOUTIQUE TOLEX AMP-HEAD CABINET (generous, uncramped, Standalone order wrapped across 3 rows)
            GeometryReader { cabGeo in
                let totalCabH = max(cabGeo.size.height, 260)
                let faceplateH = max(totalCabH - topTolexH - baffleH - botTolexH, 160)

                ZStack(alignment: .top) {
                    // 4-band Portrait chassis assembly from `amp-head-chassis.png` (`1920x902`):
                    // top handle+tolex (1:1), lime baffle (no double piping), brushed bronze faceplate,
                    // and bottom tolex+rubber feet+floor shadow (1:1 unstretched).
                    portraitFourBandChassis(
                        width: cabWidth,
                        topH: topTolexH,
                        baffleH: baffleH,
                        faceplateH: faceplateH,
                        bottomH: botTolexH
                    )
                    .frame(width: cabWidth, height: totalCabH)

                    VStack(spacing: 0) {
                        // Crisp aspect-locked vector `AX` branding badge directly over the chassis's own acid-lime baffle
                        ZStack {
                            if viewModel.isGlobalBypassed {
                                RoundedRectangle(cornerRadius: 3)
                                    .fill(Color(red: 0x18 / 255.0, green: 0x1A / 255.0, blue: 0x16 / 255.0).opacity(0.42))
                            }
                            AidaAmpBrandingBadge(
                                style: .aidaDefault,
                                containerSize: CGSize(width: innerW, height: baffleH),
                                isBypassed: viewModel.isGlobalBypassed
                            )
                        }
                        .frame(width: innerW, height: baffleH)

                        // Lower Faceplate: Brushed Dark-Bronze 3-Row Wrapped Standalone Order
                        VStack(spacing: isAUv3Compact ? 4 : (isIpadPortrait ? 14 : 8)) {
                            Spacer(minLength: 0)

                            // ROW 1: POWER & INPUT (`ON/BYP`, `INPUT`) | NEURAL (`PARAM 1`, `PARAM 2`)
                            VStack(spacing: isAUv3Compact ? 2 : 5) {
                                if !isAUv3Compact {
                                    HStack(spacing: 8) {
                                        portraitSectionHeader("POWER & INPUT", fontSize: secHdrFont)
                                        portraitSectionHeader("NEURAL", fontSize: secHdrFont)
                                    }
                                    .padding(.horizontal, 8)
                                }
                                HStack(alignment: .center, spacing: isIpadPortrait ? 14 : 4) {
                                    AidaComp3BatSwitch(
                                        viewModel: viewModel,
                                        address: AidaParamAddr.globalBypass.rawValue,
                                        topPoleLabel: "ON",
                                        bottomPoleLabel: "BYP",
                                        invertUpPole: false,
                                        switchSize: switchSize,
                                        fontSize: switchFont,
                                        minHitWidth: isIpadPortrait ? 54 : 42,
                                        minHitHeight: knobSize + 14
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .inLevel,
                                        label: "INPUT",
                                        scaleStyle: .centerZero,
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)

                                    Rectangle()
                                        .fill(AidaTheme.faceplateBorder.opacity(0.65))
                                        .frame(width: 1, height: knobSize * 0.85)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .param1,
                                        label: "PARAM 1",
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .param2,
                                        label: "PARAM 2",
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)
                                }
                            }

                            Rectangle()
                                .fill(AidaTheme.faceplateBorder.opacity(0.55))
                                .frame(height: 1)
                                .padding(.horizontal, 10)

                            // ROW 2: TONE STACK (`PRE/POST`, `PEAK/BP`, `BASS`, `MID`, `TREBLE`)
                            VStack(spacing: isAUv3Compact ? 2 : 5) {
                                if !isAUv3Compact {
                                    portraitSectionHeader("TONE STACK", fontSize: secHdrFont)
                                        .padding(.horizontal, 8)
                                }
                                HStack(alignment: .center, spacing: isIpadPortrait ? 12 : 2) {
                                    AidaComp3BatSwitch(
                                        viewModel: viewModel,
                                        address: AidaParamAddr.eqPos.rawValue,
                                        topPoleLabel: "PRE",
                                        bottomPoleLabel: "POST",
                                        invertUpPole: true,
                                        switchSize: switchSize,
                                        fontSize: switchFont,
                                        minHitWidth: isIpadPortrait ? 48 : 36,
                                        minHitHeight: knobSize + 14
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaComp3BatSwitch(
                                        viewModel: viewModel,
                                        address: AidaParamAddr.mType.rawValue,
                                        topPoleLabel: "PEAK",
                                        bottomPoleLabel: "BP",
                                        invertUpPole: false,
                                        switchSize: switchSize,
                                        fontSize: switchFont,
                                        minHitWidth: isIpadPortrait ? 48 : 36,
                                        minHitHeight: knobSize + 14
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .bass,
                                        label: "BASS",
                                        scaleStyle: .centerZero,
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .mid,
                                        label: "MID",
                                        scaleStyle: .centerZero,
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)

                                    AidaTouchRotaryKnob(
                                        viewModel: viewModel,
                                        addr: .treble,
                                        label: "TREBLE",
                                        scaleStyle: .centerZero,
                                        dialSize: knobSize,
                                        compactMode: !isIpadPortrait,
                                        tooltipOnlyReadout: true,
                                        style: .creamBakelite
                                    )
                                    .frame(maxWidth: .infinity)
                                }
                            }

                            if !isAUv3Compact {
                                Rectangle()
                                    .fill(AidaTheme.faceplateBorder.opacity(0.55))
                                    .frame(height: 1)
                                    .padding(.horizontal, 10)

                                // ROW 3: POWER AMP (`DEPTH`, `PRESENCE`) | MASTER (`OUTPUT`)
                                VStack(spacing: 5) {
                                    HStack(spacing: 8) {
                                        portraitSectionHeader("POWER AMP", fontSize: secHdrFont)
                                            .frame(maxWidth: .infinity)
                                        portraitSectionHeader("MASTER", fontSize: secHdrFont)
                                            .frame(width: innerW * 0.34)
                                    }
                                    .padding(.horizontal, 8)

                                    HStack(alignment: .center, spacing: isIpadPortrait ? 18 : 8) {
                                        AidaTouchRotaryKnob(
                                            viewModel: viewModel,
                                            addr: .depth,
                                            label: "DEPTH",
                                            scaleStyle: .centerZero,
                                            dialSize: knobSize,
                                            compactMode: !isIpadPortrait,
                                            tooltipOnlyReadout: true,
                                            style: .creamBakelite
                                        )
                                        .frame(maxWidth: .infinity)

                                        AidaTouchRotaryKnob(
                                            viewModel: viewModel,
                                            addr: .presence,
                                            label: "PRESENCE",
                                            scaleStyle: .centerZero,
                                            dialSize: knobSize,
                                            compactMode: !isIpadPortrait,
                                            tooltipOnlyReadout: true,
                                            style: .creamBakelite
                                        )
                                        .frame(maxWidth: .infinity)

                                        Rectangle()
                                            .fill(AidaTheme.faceplateBorder.opacity(0.65))
                                            .frame(width: 1, height: knobSize * 0.85)

                                        AidaTouchRotaryKnob(
                                            viewModel: viewModel,
                                            addr: .outLevel,
                                            label: "OUTPUT",
                                            scaleStyle: .centerZero,
                                            dialSize: knobSize,
                                            compactMode: !isIpadPortrait,
                                            tooltipOnlyReadout: true,
                                            style: .creamBakelite
                                        )
                                        .frame(maxWidth: .infinity)
                                    }
                                    .padding(.horizontal, isIpadPortrait ? 20 : 8)
                                }
                            }

                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, isIpadPortrait ? 14 : 6)
                        .padding(.vertical, isAUv3Compact ? 4 : (isIpadPortrait ? 12 : 8))
                        .frame(width: innerW, height: faceplateH)
                    }
                    .padding(.top, topTolexH)
                }
                .frame(width: cabWidth, height: totalCabH)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(.top, isAUv3Compact ? 3 : 6)
        .padding(.bottom, isAUv3Compact ? 2 : 4)
    }

    /// Renders `amp-head-chassis.png` (`1920x902`) as 4 clean vertical bands for Portrait so the
    /// top leather handle, bottom rubber feet, and floor shadow stay 1:1 unstretched while the
    /// brushed dark-bronze faceplate expands cleanly to hold all 3 rows of controls.
    @ViewBuilder
    private func portraitFourBandChassis(
        width: CGFloat,
        topH: CGFloat,
        baffleH: CGFloat,
        faceplateH: CGFloat,
        bottomH: CGFloat
    ) -> some View {
        let baseImg = AidaTheme.plateUIImage(.ampHeadChassis)
        if let cg = baseImg.cgImage {
            let h = CGFloat(cg.height)
            let w = CGFloat(cg.width)
            let cropBand: (CGFloat, CGFloat) -> UIImage? = { v0, v1 in
                let rect = CGRect(x: 0, y: v0 * h, width: w, height: max((v1 - v0) * h, 1)).integral
                guard let sub = cg.cropping(to: rect) else { return nil }
                return UIImage(cgImage: sub, scale: baseImg.scale, orientation: baseImg.imageOrientation)
            }
            VStack(spacing: 0) {
                if let img = cropBand(0.0, AidaStageLayout.chassisBaffleTopUV) {
                    Image(uiImage: img).resizable().interpolation(.high).frame(width: width, height: topH)
                }
                if let img = cropBand(AidaStageLayout.chassisBaffleTopUV, 0.58621) {
                    Image(uiImage: img).resizable().interpolation(.high).frame(width: width, height: baffleH)
                }
                if let img = cropBand(AidaStageLayout.chassisFaceplateTopUV, 0.82759) {
                    Image(uiImage: img).resizable().interpolation(.high).frame(width: width, height: faceplateH)
                }
                if let img = cropBand(0.82759, 1.0) {
                    Image(uiImage: img).resizable().interpolation(.high).frame(width: width, height: bottomH)
                }
            }
            .allowsHitTesting(false)
        }
    }

    private func portraitSectionHeader(_ title: String, fontSize: CGFloat) -> some View {
        HStack(spacing: 5) {
            Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.7)).frame(height: 0.8)
            Text(title)
                .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                .tracking(1.0)
                .foregroundStyle(AidaTheme.silkscreenBrass.opacity(0.75))
                .lineLimit(1)
                .fixedSize()
            Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.7)).frame(height: 0.8)
        }
    }

    @ViewBuilder
    private func portraitTolexBadgeMask() -> some View {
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
                Color(red: 0x16 / 255.0, green: 0x16 / 255.0, blue: 0x14 / 255.0).allowsHitTesting(false)
            }
        } else {
            Color(red: 0x16 / 255.0, green: 0x16 / 255.0, blue: 0x14 / 255.0).allowsHitTesting(false)
        }
    }

    // MARK: - Portrait TONEX Top Drop-Down Overlay (Slides Down From Top Over Upper Amp Head)

    @ViewBuilder
    private func portraitTopDropdownOverlay(bay: AidaActiveBay, isIpadPortrait: Bool, maxHeight: CGFloat) -> some View {
        let (title, block): (String, AidaSignalBlock?) = {
            switch bay {
            case .gate: return ("NOISE GATE", .gate)
            case .cabIR: return ("CAB IR & SPATIAL", .cab)
            case .delay: return ("STEREO DELAY", .delay)
            case .reverb: return ("REVERB 1 · AETHER", .reverb)
            case .reverb2: return ("REVERB 2 · TAJ MAHAL", .reverb2)
            case .fineTune: return ("FINE-TUNE & EQ FREQ", .eq)
            default: return ("SETTINGS", nil)
            }
        }()

        VStack(spacing: 0) {
            HStack(spacing: 8) {
                HStack(spacing: 5) {
                    Circle().fill(AidaTheme.acidLimeFocus).frame(width: 6, height: 6)
                    Text(title)
                        .font(AidaTheme.compactSilkscreenFont(11, weight: .bold))
                        .tracking(0.8)
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                }

                Spacer()

                if let block {
                    let bypassed = viewModel.isBlockBypassed(block)
                    Button {
                        viewModel.toggleBlockBypass(block)
                        AidaHaptics.lightTap()
                    } label: {
                        Text(bypassed ? "BYPASSED" : "ACTIVE")
                            .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                            .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus)
                            .padding(.horizontal, 8)
                            .frame(height: 24)
                            .background(bypassed ? AidaTheme.pillBypassedBg : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 5))
                            .overlay(
                                RoundedRectangle(cornerRadius: 5)
                                    .strokeBorder(bypassed ? AidaTheme.pillBorder : AidaTheme.acidLimeFocus, lineWidth: 1)
                            )
                    }
                    .buttonStyle(.plain)
                }

                Button {
                    viewModel.closeAllBays()
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(width: 28, height: 24)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close \(title)")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(AidaTheme.headerCharcoal)
            .overlay(alignment: .bottom) {
                Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
            }

            ScrollView(.vertical, showsIndicators: false) {
                Group {
                    switch bay {
                    case .gate:
                        AidaGateStageView(viewModel: viewModel, isWide: isIpadPortrait, isCompact: !isIpadPortrait, embedded: true)
                    case .cabIR:
                        AidaCabStageView(viewModel: viewModel, isCompact: !isIpadPortrait, embedded: true)
                    case .delay:
                        AidaDelayStageView(viewModel: viewModel, isWide: isIpadPortrait, isCompact: !isIpadPortrait, embedded: true)
                    case .reverb:
                        AidaReverbStageView(viewModel: viewModel, isWide: isIpadPortrait, isCompact: !isIpadPortrait, embedded: true)
                    case .reverb2:
                        portraitReverb2DropdownBody(isIpadPortrait: isIpadPortrait)
                    case .fineTune:
                        portraitFineTuneDropdownBody()
                    default:
                        EmptyView()
                    }
                }
                .padding(10)
            }
            .frame(maxHeight: maxHeight)
        }
        .background(Color(red: 0x1A / 255.0, green: 0x1A / 255.0, blue: 0x18 / 255.0))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.acidLimeFocus.opacity(0.75)).frame(height: 1.5)
        }
        .shadow(color: .black.opacity(0.78), radius: 18, x: 0, y: 12)
    }

    private func portraitReverb2DropdownBody(isIpadPortrait: Bool) -> some View {
        let active = !viewModel.isBlockBypassed(.reverb2)
        let accent = active ? AidaTheme.blockReverb2 : AidaTheme.silkscreenMuted
        let fill = active ? AidaTheme.blockReverb2Fill : AidaTheme.pillSurface
        let knobSz: CGFloat = isIpadPortrait ? 46 : 38

        return VStack(spacing: 10) {
            HStack(spacing: 8) {
                Menu {
                    ForEach(AidaTajMahalPreset.allCases) { preset in
                        Button(preset.rawValue) {
                            viewModel.applyReverb2Preset(preset)
                        }
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text("PRESETS")
                            .font(AidaTheme.compactMonoFont(10.5))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8.5, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                    }
                    .padding(.horizontal, 9)
                    .frame(height: 26)
                    .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                    .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                Spacer()
                AidaExtTogglePill(viewModel: viewModel, address: AidaExtParamAddr.reverb2Vintage, label: "VINTAGE", activeColor: accent, activeFill: fill)
                AidaExtTogglePill(viewModel: viewModel, address: AidaExtParamAddr.reverb2Trails, label: "TRAILS", activeColor: accent, activeFill: fill)
            }

            HStack(spacing: isIpadPortrait ? 18 : 10) {
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2Mix, label: "MIX", dialSize: knobSz, accentColor: accent)
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2PreDelay, label: "PRE-DELAY", dialSize: knobSz, accentColor: accent)
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2Decay, label: "DECAY", dialSize: knobSz, accentColor: accent)
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2Diffusion, label: "DIFFUSION", dialSize: knobSz, accentColor: accent)
            }

            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)

            HStack(spacing: isIpadPortrait ? 18 : 12) {
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2ChorusSpeed, label: "CH SPEED", dialSize: knobSz - 4, accentColor: accent)
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2ChorusDepth, label: "CH DEPTH", dialSize: knobSz - 4, accentColor: accent)
                AidaTonexArcKnob(viewModel: viewModel, address: AidaExtParamAddr.reverb2ChorusFeedback, label: "CH FDBK", dialSize: knobSz - 4, accentColor: accent)
            }
        }
    }

    private func portraitRecessedSlot(
        prefix: String,
        title: String,
        hasError: Bool,
        compact: Bool,
        onPrev: @escaping () -> Void,
        onNext: @escaping () -> Void,
        onTapTitle: @escaping () -> Void
    ) -> some View {
        let h: CGFloat = compact ? 30 : 36
        return HStack(spacing: 0) {
            Button(action: onPrev) {
                Image(systemName: "chevron.left")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: 28, height: h)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Previous \(prefix)")

            Button(action: onTapTitle) {
                HStack(spacing: 4) {
                    Text(prefix)
                        .font(AidaTheme.compactSilkscreenFont(9, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .fixedSize()
                    Text(title)
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    if hasError {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .font(.system(size: 10))
                            .foregroundStyle(AidaTheme.meterRed)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: h)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button(action: onNext) {
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: 28, height: h)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Next \(prefix)")
        }
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 7))
        .overlay(
            RoundedRectangle(cornerRadius: 7)
                .strokeBorder(hasError ? AidaTheme.meterRed.opacity(0.85) : AidaTheme.slotBorder, lineWidth: 1)
        )
    }

    private func portraitFineTuneDropdownBody() -> some View {
        VStack(spacing: 6) {
            HStack(spacing: 4) {
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .bFreq, label: "BASS HZ", dialSize: 44, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .mFreq, label: "MID HZ", dialSize: 44, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .midQ, label: "MID Q", dialSize: 44, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .tFreq, label: "TREB HZ", dialSize: 44, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLpf, label: "AA %", dialSize: 44, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
            }
            HStack(spacing: 8) {
                AidaComp3BatSwitch(
                    viewModel: viewModel,
                    address: AidaParamAddr.dcBlocker.rawValue,
                    topPoleLabel: "DC ON",
                    bottomPoleLabel: "OFF",
                    invertUpPole: true,
                    switchSize: 30,
                    fontSize: 9,
                    minHitWidth: 44,
                    minHitHeight: 38
                )
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .depth, label: "DEPTH", scaleStyle: .centerZero, dialSize: 42, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .presence, label: "PRESENCE", scaleStyle: .centerZero, dialSize: 42, compactMode: true, tooltipOnlyReadout: true)
                    .frame(maxWidth: .infinity)
                Button {
                    viewModel.closeAllBays()
                    viewModel.showFineTuneSheet = true
                    AidaHaptics.lightTap()
                } label: {
                    Text("ALL I/O ›")
                        .font(AidaTheme.compactSilkscreenFont(10, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .padding(.horizontal, 10)
                        .frame(height: 32)
                        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.vertical, 2)
    }

    // MARK: - Zone 4: Distilled Thumb-Zone Bottom Bar (Single Row on iPad Portrait, Balanced 2-Row on iPhone)

    private func portraitBottomUtilityBar(
        compact: Bool,
        isIpadPortrait: Bool,
        reduceMotion: Bool
    ) -> some View {
        let rowH: CGFloat = compact ? 32 : 36

        return Group {
            if isIpadPortrait {
                // Single unified TONEX-style bar on iPad Portrait (zero wasted vertical height)
                HStack(spacing: 8) {
                    portraitRigsButton(height: rowH, expandedTitle: true)
                        .frame(maxWidth: 170)

                    portraitInlineTunerPill(height: rowH, compact: false)

                    portraitDrumsCluster(height: rowH)

                    portraitTapTempoButton(height: rowH, reduceMotion: reduceMotion)
                }
            } else {
                // Clean, full-width 2-row iPhone Thumb Dock (zero dead gaps, no separate expand icon)
                VStack(spacing: compact ? 4 : 5) {
                    HStack(spacing: 6) {
                        portraitRigsButton(height: rowH, expandedTitle: false)
                            .frame(maxWidth: .infinity)

                        portraitInlineTunerPill(height: rowH, compact: true)
                    }

                    HStack(spacing: 6) {
                        portraitDrumsCluster(height: rowH)

                        portraitTapTempoButton(height: rowH, reduceMotion: reduceMotion)
                    }
                }
            }
        }
        .padding(.horizontal, isIpadPortrait ? 12 : 8)
        .padding(.top, compact ? 4 : 6)
        .padding(.bottom, compact ? 4 : 6)
        .background(.ultraThinMaterial, ignoresSafeAreaEdges: .bottom)
        .background(AidaTheme.footerCharcoal.opacity(0.86).ignoresSafeArea(edges: .bottom))
        .overlay(alignment: .top) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    private func portraitRigsButton(height: CGFloat, expandedTitle: Bool) -> some View {
        Button {
            viewModel.showRigsSheet = true
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "square.stack.3d.up.fill")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                Text(expandedTitle ? "RIGS & PRESETS" : "RIGS")
                    .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                    .foregroundStyle(viewModel.showRigsSheet ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    .lineLimit(1)
            }
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity, minHeight: height)
            .background(viewModel.showRigsSheet ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(viewModel.showRigsSheet ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Rigs and Presets")
    }

    private func portraitInlineTunerPill(height: CGFloat, compact: Bool) -> some View {
        HStack(spacing: 0) {
            AidaInlineTunerStrip(viewModel: viewModel, compact: compact)
                .frame(height: height)
                .onTapGesture {
                    viewModel.setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 1.0)
                    viewModel.showTunerOverlay = true
                    AidaHaptics.lightTap()
                }
        }
        .padding(.horizontal, 4)
        .frame(height: height)
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
        .accessibilityHint("Tap to open full-screen tuner")
    }

    private func portraitDrumsCluster(height: CGFloat) -> some View {
        let playing = viewModel.isDrumPlaying
        let hostSync = viewModel.isDrumHostSyncEffective
        let beatFlash = CGFloat(min(max(viewModel.drumUi.beatLedFlash, 0.0), 1.0))

        return HStack(spacing: 0) {
            Button {
                viewModel.toggleDrumPlay()
                AidaHaptics.lightTap()
            } label: {
                HStack(spacing: 4) {
                    Circle()
                        .fill(playing ? (beatFlash > 0.35 ? AidaTheme.acidLimeBright : AidaTheme.acidLimeFocus) : AidaTheme.pillBypassedLed)
                        .frame(width: 6, height: 6)
                    Image(systemName: playing ? "pause.fill" : "play.fill")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(playing ? AidaTheme.acidLimeBright : AidaTheme.silkscreenIvory)
                }
                .frame(width: 44, height: height)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(playing ? "Pause Drums" : "Play Drums")

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1, height: height - 10)

            Button {
                viewModel.stopDrumPlayback()
                AidaHaptics.lightTap()
            } label: {
                Image(systemName: "stop.fill")
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundStyle(playing ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .frame(width: 38, height: height)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Stop Drums and Rewind")

            Rectangle().fill(AidaTheme.barBorder).frame(width: 1, height: height - 10)

            Button {
                viewModel.showDrumsSheet = true
                AidaHaptics.lightTap()
            } label: {
                HStack(spacing: 5) {
                    Text("DRUMS")
                        .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                        .foregroundStyle((viewModel.showDrumsSheet || playing) ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenBrass)
                    Text("·")
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    Text("\(Int(viewModel.drumEffectiveBpm.rounded())) BPM")
                        .font(AidaTheme.compactMonoFont(10.5))
                        .foregroundStyle(
                            hostSync
                                ? AidaTheme.drumHostSyncAccent
                                : (playing ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenBrass)
                        )
                }
                .frame(maxWidth: .infinity, minHeight: height)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Open Drum Sequencer")
        }
        .background(
            (viewModel.showDrumsSheet || playing)
                ? (hostSync && playing ? AidaTheme.drumHostSyncFill : AidaTheme.pillActiveOlive)
                : AidaTheme.slotRecess,
            in: RoundedRectangle(cornerRadius: 6)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(
                    (viewModel.showDrumsSheet || playing)
                        ? (hostSync && playing ? AidaTheme.drumHostSyncAccent : AidaTheme.acidLimeFocus)
                        : AidaTheme.slotBorder,
                    lineWidth: (viewModel.showDrumsSheet || playing) ? 1.2 : 1.0
                )
        )
    }

    private func portraitTapTempoButton(height: CGFloat, reduceMotion: Bool) -> some View {
        Button {
            viewModel.handleTapTempo()
        } label: {
            HStack(spacing: 4) {
                Circle()
                    .fill(viewModel.isHostTempoActive ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus)
                    .frame(width: 6, height: 6)
                    .opacity(reduceMotion ? 1.0 : (viewModel.isBlockBypassed(.delay) ? 0.35 : 1.0))
                Text("TAP")
                    .font(AidaTheme.compactSilkscreenFont(10.5, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
            }
            .padding(.horizontal, 12)
            .frame(height: height)
            .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Tap tempo, \(Int(viewModel.activeBpm.rounded())) beats per minute")
    }

    // MARK: - Shared Subviews

    private func baffleHeroBanner(height: CGFloat, compactText: Bool) -> some View {
        ZStack {
            Image(uiImage: AidaTheme.plateUIImage(.limeTriangleBaffle))
                .resizable()
                .aspectRatio(contentMode: .fill)
                .saturation(viewModel.isGlobalBypassed ? 0.55 : 1.0)
                .opacity(viewModel.isGlobalBypassed ? 0.72 : 1.0)

            HStack {
                Spacer()
                VStack(alignment: .trailing, spacing: compactText ? 0 : 1) {
                    Text("AIDA DSP")
                        .font(AidaTheme.displayFont(compactText ? 11 : 14))
                        .tracking(1.8)
                        .foregroundStyle(AidaTheme.baffleDarkInk)
                    if !compactText {
                        Text("AI CRAFTED TONE")
                            .font(AidaTheme.silkscreenFont(10, weight: .bold))
                            .tracking(1.0)
                            .foregroundStyle(AidaTheme.baffleSubInk)
                    }
                }
                .padding(.horizontal, compactText ? 8 : 10)
                .padding(.vertical, compactText ? 2 : 5)
                .background(
                    AidaTheme.acidLimeFocus.opacity(0.78),
                    in: RoundedRectangle(cornerRadius: 6)
                )
            }
            .padding(.horizontal, 12)
        }
        .frame(maxWidth: .infinity)
        .frame(height: height)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(AidaTheme.pillActiveStroke.opacity(0.75), lineWidth: 1)
        )
    }

    // MARK: - iPad Multi-Panel Studio Layout

    private func ipadStudioStage(availableSize: CGSize) -> some View {
        let isLandscape = availableSize.width >= 960
        return ScrollViewReader { proxy in
            ScrollView(.vertical, showsIndicators: false) {
                VStack(spacing: 12) {
                    baffleHeroBanner(height: isLandscape ? 78 : 88, compactText: false)

                    if isLandscape {
                        HStack(alignment: .top, spacing: 12) {
                            ipadAmpPanelCard()
                                .frame(maxWidth: .infinity)
                                .id(AidaSignalBlock.amp)
                            ipadStageCard(block: .eq) {
                                AidaEqStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.eq)
                        }

                        HStack(alignment: .top, spacing: 12) {
                            ipadStageCard(block: .cab) {
                                AidaCabStageView(viewModel: viewModel, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.cab)
                            ipadStageCard(block: .gate) {
                                AidaGateStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.gate)
                        }

                        HStack(alignment: .top, spacing: 12) {
                            ipadStageCard(block: .delay) {
                                AidaDelayStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.delay)
                            ipadStageCard(block: .reverb) {
                                AidaReverbStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.reverb)
                        }
                    } else {
                        ipadAmpPanelCard()
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.amp)

                        HStack(alignment: .top, spacing: 12) {
                            ipadStageCard(block: .eq) {
                                AidaEqStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.eq)
                            ipadStageCard(block: .cab) {
                                AidaCabStageView(viewModel: viewModel, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.cab)
                        }

                        ipadStageCard(block: .gate) {
                            AidaGateStageView(viewModel: viewModel, isWide: true, isCompact: false)
                        }
                        .frame(maxWidth: .infinity)
                        .id(AidaSignalBlock.gate)

                        HStack(alignment: .top, spacing: 12) {
                            ipadStageCard(block: .delay) {
                                AidaDelayStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.delay)
                            ipadStageCard(block: .reverb) {
                                AidaReverbStageView(viewModel: viewModel, isWide: false, isCompact: false)
                            }
                            .frame(maxWidth: .infinity)
                            .id(AidaSignalBlock.reverb)
                        }
                    }
                }
                .padding(12)
            }
            .onChange(of: viewModel.focusedBlock) { _, target in
                withAnimation(.easeInOut(duration: 0.22)) {
                    proxy.scrollTo(target, anchor: .top)
                }
            }
        }
    }

    private func ipadAmpPanelCard() -> some View {
        let modelItem = viewModel.modelPresets.indices.contains(viewModel.selectedModelIndex)
            ? viewModel.modelPresets[viewModel.selectedModelIndex]
            : AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
        let isFocused = viewModel.focusedBlock == .amp

        return VStack(spacing: 10) {
            AidaBlockStageHeader(
                viewModel: viewModel,
                block: .amp,
                badgeText: modelInputShortBadge
            )

            // Model Switcher Row
            HStack(spacing: 4) {
                Button {
                    viewModel.stepPreset(slot: .neuralModel, delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 44, height: 40)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous amp model")

                Button {
                    viewModel.showRigsSheet = true
                    AidaHaptics.lightTap()
                } label: {
                    VStack(spacing: 1) {
                        Text(modelItem.displayName)
                            .font(AidaTheme.monoReadoutFont(12, weight: .semibold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                            .truncationMode(.middle)
                        Text(modelInputBadgeText)
                            .font(AidaTheme.monoReadoutFont(11))
                            .foregroundStyle(AidaTheme.acidLimeFocus)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, minHeight: 40)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Button {
                    viewModel.stepPreset(slot: .neuralModel, delta: 1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 44, height: 40)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next amp model")
            }
            .padding(.horizontal, 4)
            .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            HStack(spacing: 14) {
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .centerZero, dialSize: 66, style: .creamBakelite)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: 66, style: .creamBakelite)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: 66, style: .creamBakelite)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .centerZero, dialSize: 66, style: .creamBakelite)
                    .frame(maxWidth: .infinity)
            }
            .padding(.vertical, 4)

            HStack {
                Text("Double-tap = Default")
                    .font(AidaTheme.monoReadoutFont(11))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                Spacer()
                compactOversamplingPill(compact: false)
                fineTuneShortcutButton(compact: false)
            }
            .padding(.top, 4)
            .overlay(alignment: .top) {
                Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.65)).frame(height: 1)
            }
        }
        .padding(14)
        .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
        .overlay(
            RoundedRectangle(cornerRadius: 12)
                .strokeBorder(isFocused ? AidaTheme.acidLimeFocus.opacity(0.85) : AidaTheme.faceplateBorder, lineWidth: isFocused ? 1.5 : 1)
        )
        .padding(8)
        .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        .opacity(viewModel.isGlobalBypassed ? 0.65 : 1.0)
    }

    private func ipadStageCard<Content: View>(block: AidaSignalBlock, @ViewBuilder content: () -> Content) -> some View {
        let isFocused = viewModel.focusedBlock == block
        return content()
            .padding(8)
            .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
            .overlay(
                RoundedRectangle(cornerRadius: 16)
                    .strokeBorder(isFocused ? AidaTheme.acidLimeFocus.opacity(0.85) : AidaTheme.barBorder, lineWidth: isFocused ? 1.5 : 1)
            )
            .opacity(viewModel.isGlobalBypassed ? 0.65 : 1.0)
    }

    @ViewBuilder
    private func splitLoaderErrorBanners() -> some View {
        if let err = viewModel.modelErrorBanner {
            Text("AMP: \(err)")
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.meterRed)
                .padding(.horizontal, 12)
                .padding(.vertical, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(AidaTheme.muteFill)
        }
        if let err = viewModel.cabinetErrorBanner {
            Text("CAB: \(err)")
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.meterRed)
                .padding(.horizontal, 12)
                .padding(.vertical, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(AidaTheme.muteFill)
        }
        if viewModel.modelErrorBanner == nil && viewModel.cabinetErrorBanner == nil,
           let err = viewModel.loaderErrorBanner {
            Text(err)
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.meterRed)
                .padding(.horizontal, 12)
                .padding(.vertical, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(AidaTheme.muteFill)
        }
    }

    private func compactOversamplingPill(compact: Bool = false) -> some View {
        let cur = viewModel.oversamplingFactor
        return HStack(spacing: 2) {
            Text("OS")
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .padding(.leading, 4)
            ForEach([(0, "1x"), (1, "2x"), (2, "4x")], id: \.0) { factor, title in
                let selected = (cur == factor)
                Button {
                    viewModel.oversamplingFactor = factor
                } label: {
                    Text(title)
                        .font(AidaTheme.monoReadoutFont(11, weight: .bold))
                        .foregroundStyle(selected ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                        .padding(.horizontal, compact ? 5 : 7)
                        .frame(minHeight: compact ? 26 : 30)
                        .background(selected ? AidaTheme.pillActiveOlive : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Oversampling \(title)")
            }
        }
        .padding(2)
        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
    }

    private func compactBlockToggleButton(block: AidaSignalBlock) -> some View {
        let bypassed = viewModel.isBlockBypassed(block)
        return Button {
            viewModel.toggleBlockBypass(block)
        } label: {
            Text(bypassed ? "BYPASSED" : "ACTIVE")
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus)
                .padding(.horizontal, 10)
                .frame(minHeight: 36)
                .background(bypassed ? AidaTheme.pillBypassedBg : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                .overlay(
                    RoundedRectangle(cornerRadius: 8)
                        .strokeBorder(bypassed ? AidaTheme.pillBorder : AidaTheme.acidLimeFocus, lineWidth: 1)
                )
        }
        .buttonStyle(.plain)
    }

    private func fineTuneShortcutButton(compact: Bool) -> some View {
        Button {
            viewModel.showFineTuneSheet = true
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: 4) {
                Text(compact ? "I/O" : "FINE-TUNE & I/O")
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .bold))
            }
            .font(AidaTheme.silkscreenFont(11, weight: .bold))
            .foregroundStyle(AidaTheme.silkscreenBrass)
            .padding(.horizontal, compact ? 10 : 12)
            .frame(minHeight: compact ? 26 : 34)
            .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func thumbBarButton(
        title: String,
        systemImage: String,
        active: Bool,
        dotColor: Color?,
        compact: Bool,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            ZStack(alignment: .topTrailing) {
                VStack(spacing: 2) {
                    Image(systemName: systemImage)
                        .font(.system(size: compact ? 16 : 18, weight: .medium))
                    Text(title)
                        .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                }
                .foregroundStyle(active ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Rectangle())

                if let dotColor {
                    Circle()
                        .fill(dotColor)
                        .frame(width: 8, height: 8)
                        .padding(.top, 6)
                        .padding(.trailing, 14)
                }
            }
        }
        .buttonStyle(.plain)
    }

    private var modelInputShortBadge: String {
        switch viewModel.activeModelInputCount {
        case 2: return "2-IN"
        case 3: return "3-IN"
        case 1: return "1-IN"
        default: return "NO MODEL"
        }
    }

    private var modelInputBadgeText: String {
        switch viewModel.activeModelInputCount {
        case 3: return "3-IN (P1+P2)"
        case 2: return "2-IN (P1)"
        case 1: return "1-IN (Snapshot)"
        default: return "No model loaded"
        }
    }

    private func shortMeterDb(_ full: String) -> String {
        full.replacingOccurrences(of: " dB", with: "")
    }
}

/// Compact 12-segment LED meter box for the top header bar (`>= 11 pt` floor).
public struct AidaCompactMeterBox: View {
    let label: String
    let dbText: String
    let normalizedLevel: Float

    public init(label: String, dbText: String, normalizedLevel: Float) {
        self.label = label
        self.dbText = dbText
        self.normalizedLevel = normalizedLevel
    }

    public var body: some View {
        let lit = Int((min(max(normalizedLevel, 0.0), 1.0) * 12.0).rounded())
        VStack(spacing: 3) {
            HStack(spacing: 3) {
                Text(label)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                Spacer(minLength: 2)
                Text(dbText)
                    .font(AidaTheme.monoReadoutFont(11))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .lineLimit(1)
            }
            HStack(spacing: 2) {
                ForEach(0..<12, id: \.self) { idx in
                    let color: Color = idx >= 10
                        ? AidaTheme.meterRed
                        : (idx >= 8 ? AidaTheme.meterYellow : AidaTheme.meterGreen)
                    RoundedRectangle(cornerRadius: 1)
                        .fill(idx < lit ? color : AidaTheme.meterUnlit)
                        .frame(height: 5)
                }
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 5)
        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(label) meter \(dbText) decibels")
    }
}

/// 6-pill scrollable signal-chain strip (`GATE -> AMP -> EQ -> CAB -> DELAY -> REVERB`).
/// Single tap focuses the block; tapping the LED dot or long-pressing toggles bypass.
public struct AidaSignalChainStrip: View {
    @ObservedObject var viewModel: AidaViewModel
    let centered: Bool
    let compact: Bool
    let reduceMotion: Bool

    public init(
        viewModel: AidaViewModel,
        centered: Bool,
        compact: Bool,
        reduceMotion: Bool
    ) {
        self.viewModel = viewModel
        self.centered = centered
        self.compact = compact
        self.reduceMotion = reduceMotion
    }

    public var body: some View {
        let pills = HStack(spacing: 4) {
            ForEach(Array(AidaSignalBlock.allCases.enumerated()), id: \.element.id) { idx, block in
                pillView(for: block)
                if idx < AidaSignalBlock.allCases.count - 1 {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(AidaTheme.pillActiveStroke)
                        .accessibilityHidden(true)
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, compact ? 4 : 6)

        Group {
            if centered {
                pills.frame(maxWidth: .infinity, alignment: .center)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    pills
                }
            }
        }
        .background(AidaTheme.chainStripBg)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    private func pillView(for block: AidaSignalBlock) -> some View {
        let isFocused = viewModel.focusedBlock == block
        let isBypassed = viewModel.isBlockBypassed(block) || viewModel.isGlobalBypassed
        let ledColor: Color = {
            if isBypassed {
                return AidaTheme.pillBypassedLed
            }
            if block == .reverb {
                return viewModel.activeReverbEraColor
            }
            if block == .gate && viewModel.gateGainReductionNormalized > 0.08 {
                return AidaTheme.warnAmber
            }
            return AidaTheme.acidLimeFocus
        }()
        let activeFill: Color = block == .reverb ? viewModel.activeReverbEraFill : AidaTheme.pillActiveOlive
        let activeStroke: Color = block == .reverb ? viewModel.activeReverbEraColor : AidaTheme.pillActiveStroke
        let pillHeight: CGFloat = compact ? 38 : 44

        return HStack(spacing: 2) {
            Button {
                viewModel.toggleBlockBypass(block)
            } label: {
                Circle()
                    .fill(ledColor)
                    .frame(width: 10, height: 10)
                    .overlay(Circle().strokeBorder(Color.black.opacity(0.45), lineWidth: 1))
                    .frame(width: 28, height: pillHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Toggle \(block.shortTitle) bypass")

            Button {
                viewModel.selectBlock(block)
            } label: {
                Text(viewModel.signalBlockTitle(block))
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .tracking(0.6)
                    .foregroundStyle(isBypassed ? AidaTheme.silkscreenDim : AidaTheme.silkscreenIvory)
                    .padding(.trailing, 9)
                    .frame(minHeight: pillHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .simultaneousGesture(
                LongPressGesture(minimumDuration: 0.35).onEnded { _ in
                    viewModel.toggleBlockBypass(block)
                }
            )
            .accessibilityLabel("\(block.shortTitle), \(isBypassed ? "bypassed" : "active")")
            .accessibilityHint("Tap to focus, long-press to toggle bypass")
        }
        .padding(.leading, 2)
        .background(isBypassed ? AidaTheme.pillBypassedBg : activeFill, in: RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(
                    isFocused ? AidaTheme.acidLimeFocus : (isBypassed ? AidaTheme.barBorder : activeStroke),
                    lineWidth: isFocused ? 1.5 : 1
                )
        )
    }
}

/// Compact Standalone-only (`standaloneAudio != nil`) audio-input status & arm strip
/// allowing immediate mic/interface activation right on launch without opening `I/O`.
private struct AidaStandaloneInputBanner: View {
    @ObservedObject var audio: AidaStandaloneAudioManager
    let compact: Bool
    let onOpenIO: () -> Void

    var body: some View {
        let statusColor: Color = audio.isInputEnabled
            ? AidaTheme.acidLimeFocus
            : (audio.permissionDenied ? AidaTheme.muteRed : AidaTheme.warnAmber)
        let statusTitle: String = {
            if audio.isInputEnabled {
                return String(
                    format: "INPUT LIVE · %.0f kHz · %.1f ms",
                    audio.sampleRateHz / 1000.0,
                    audio.estimatedRoundTripLatencyMs
                )
            }
            if audio.permissionDenied {
                return "MIC ACCESS DENIED · CHECK SETTINGS"
            }
            if audio.audioUnit == nil {
                return "INITIALIZING DSP ENGINE..."
            }
            return "AUDIO INPUT MUTED"
        }()

        HStack(spacing: 8) {
            Button {
                audio.toggleAudioInput()
                AidaHaptics.lightTap()
            } label: {
                HStack(spacing: 6) {
                    Circle()
                        .fill(statusColor)
                        .frame(width: 8, height: 8)
                    Image(systemName: audio.isInputEnabled ? "mic.fill" : "mic.slash")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(statusColor)
                    Text(statusTitle)
                        .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: 4)
                    Text(audio.isInputEnabled ? "MUTE" : "ARM INPUT")
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(audio.isInputEnabled ? AidaTheme.silkscreenIvory : AidaTheme.baffleDarkInk)
                        .padding(.horizontal, 10)
                        .frame(minHeight: compact ? 28 : 32)
                        .background(
                            audio.isInputEnabled ? AidaTheme.pillSurface : AidaTheme.acidLimeFocus,
                            in: RoundedRectangle(cornerRadius: 6)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .strokeBorder(
                                    audio.isInputEnabled ? AidaTheme.pillBorder : AidaTheme.acidLimeBright,
                                    lineWidth: 1
                                )
                        )
                }
                .frame(maxWidth: .infinity, minHeight: compact ? 36 : 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(audio.audioUnit == nil)
            .accessibilityLabel(audio.isInputEnabled ? "Mute audio input" : "Enable audio input")
        }
        .padding(.horizontal, 10)
        .background(audio.isInputEnabled ? AidaTheme.pillActiveOlive.opacity(0.45) : AidaTheme.chainStripBg)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }
}

/// Standalone `AVAudioSession` low-latency configuration card (`PlayAndRecord`, `< 10 ms` RT target).
public struct AidaStandaloneSessionCard: View {
    @ObservedObject var audio: AidaStandaloneAudioManager

    public init(audio: AidaStandaloneAudioManager) {
        self.audio = audio
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("AUDIO SESSION (PLAY & RECORD)")
                    .font(AidaTheme.silkscreenFont(12, weight: .heavy))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                Spacer()
                Text(String(format: "%.0f kHz · %.1f ms", audio.sampleRateHz / 1000.0, audio.estimatedRoundTripLatencyMs))
                    .font(AidaTheme.monoReadoutFont(11))
                    .foregroundStyle(AidaTheme.acidLime)
            }

            Button {
                audio.toggleAudioInput()
            } label: {
                HStack {
                    Image(systemName: audio.isInputEnabled ? "mic.fill" : "mic.slash")
                    Text(audio.isInputEnabled ? "Audio Input Enabled (Tap to Mute)" : "Enable Audio Input")
                        .font(AidaTheme.silkscreenFont(12, weight: .bold))
                }
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(
                    audio.isInputEnabled ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                    in: RoundedRectangle(cornerRadius: 6)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 6)
                        .strokeBorder(
                            audio.isInputEnabled ? AidaTheme.acidLime : AidaTheme.slotBorder,
                            lineWidth: 1.2
                        )
                )
            }
            .buttonStyle(.plain)

            HStack(spacing: 8) {
                Text("BUFFER")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                ForEach(AidaStandaloneAudioManager.supportedBufferFrames, id: \.self) { frames in
                    let active = audio.bufferFrames == frames
                    Button {
                        audio.selectBufferFrames(frames)
                    } label: {
                        Text(verbatim: "\(frames)")
                            .font(AidaTheme.monoReadoutFont(11.5))
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .background(
                                active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                                in: RoundedRectangle(cornerRadius: 6)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 6)
                                    .strokeBorder(
                                        active ? AidaTheme.acidLime : AidaTheme.slotBorder,
                                        lineWidth: 1
                                    )
                            )
                    }
                    .buttonStyle(.plain)
                }
            }

            HStack(spacing: 8) {
                Text("INPUT CH")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .fixedSize()
                ScrollView(.horizontal, showsIndicators: false) {
                    let channelCount = max(audio.maxInputChannels, 2)
                    let channelModes: [(Int, String)] = [(0, "CH 1+2")] + (1...channelCount).map { ($0, "CH \($0)") }
                    HStack(spacing: 6) {
                        ForEach(channelModes, id: \.0) { mode, label in
                            let active = audio.inputChannelMode == mode
                            Button {
                                audio.selectInputChannelMode(mode)
                                AidaHaptics.lightTap()
                            } label: {
                                Text(label)
                                    .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                                    .foregroundStyle(active ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory)
                                    .padding(.horizontal, 12)
                                    .frame(minWidth: 56, minHeight: 40)
                                    .background(
                                        active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                                        in: RoundedRectangle(cornerRadius: 6)
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6)
                                            .strokeBorder(
                                                active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder,
                                                lineWidth: 1
                                            )
                                    )
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }

            if !audio.availableInputs.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text("INPUT DEVICE")
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                    ForEach(audio.availableInputs, id: \.uid) { port in
                        let active = audio.activeInputPortUID == port.uid
                        Button {
                            audio.selectInputPort(port)
                        } label: {
                            HStack {
                                Image(systemName: active ? "checkmark.circle.fill" : "circle")
                                    .foregroundStyle(active ? AidaTheme.acidLime : AidaTheme.silkscreenMuted)
                                Text(port.portName)
                                    .font(AidaTheme.monoReadoutFont(12))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                Spacer()
                            }
                            .padding(.horizontal, 10)
                            .frame(minHeight: 40)
                            .background(
                                active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                                in: RoundedRectangle(cornerRadius: 6)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 6)
                                    .strokeBorder(
                                        active ? AidaTheme.acidLime : AidaTheme.slotBorder,
                                        lineWidth: 1
                                    )
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            Button {
                audio.toggleTestTone()
            } label: {
                HStack {
                    Image(systemName: audio.isTestToneEnabled ? "waveform.circle.fill" : "waveform.circle")
                    Text(audio.isTestToneEnabled ? "Stop 220 Hz Test Tone" : "Play 220 Hz Test Tone (Verify DSP/Output)")
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                }
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(
                    audio.isTestToneEnabled ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess,
                    in: RoundedRectangle(cornerRadius: 6)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 6)
                        .strokeBorder(
                            audio.isTestToneEnabled ? AidaTheme.acidLime : AidaTheme.slotBorder,
                            lineWidth: 1
                        )
                )
            }
            .buttonStyle(.plain)

            Text(audio.routeDescription)
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.silkscreenMuted)
        }
        .padding(14)
        .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(AidaTheme.barBorder, lineWidth: 1)
        )
    }
}

// MARK: - SwiftUI Previews (`iPhone Portrait`, `iPad Landscape`, `AUv3 Compact`)

#Preview("iPhone Portrait (390×812)") {
    AidaAmpHeadView(viewModel: AidaViewModel())
        .frame(width: 390, height: 812)
}

#Preview("iPad Landscape (920×580)") {
    AidaAmpHeadView(viewModel: AidaViewModel())
        .frame(width: 920, height: 580)
}

#Preview("AUv3 Compact (390×540)") {
    AidaAmpHeadView(viewModel: AidaViewModel())
        .frame(width: 390, height: 540)
}
