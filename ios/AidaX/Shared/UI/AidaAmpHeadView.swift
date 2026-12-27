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
            let isWideLayout = (horizontalSizeClass == .regular && geo.size.width >= 760)
                || (geo.size.width >= 660 && geo.size.width > geo.size.height * 1.15)
            let isIpadStudio = !isLandscapeComp3
                && horizontalSizeClass == .regular
                && geo.size.width >= 680
                && geo.size.height >= 640
            let isAUv3Compact = !isLandscapeComp3 && !isWideLayout && !isIpadStudio && geo.size.height < 640

            Group {
                if isLandscapeComp3 {
                    AidaLandscapeAmpHeadView(viewModel: viewModel, standaloneAudio: standaloneAudio)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(AidaTheme.stageObsidian.ignoresSafeArea())
                } else {
                    VStack(spacing: 0) {
                        compactHeaderBar(isCompact: isAUv3Compact)
                        AidaSignalChainStrip(
                            viewModel: viewModel,
                            centered: isWideLayout,
                            compact: isAUv3Compact,
                            reduceMotion: reduceMotion
                        )

                        if let standaloneAudio, standaloneAudio.permissionDenied {
                            AidaStandaloneInputBanner(audio: standaloneAudio, compact: isAUv3Compact) {
                                viewModel.showFineTuneSheet = true
                                AidaHaptics.lightTap()
                            }
                        }

                        splitLoaderErrorBanners()

                        // Zone 3: Adaptive Center Stage (iPad Portrait Multi-Panel Studio vs iPhone/AUv3 Single-Block)
                        if isIpadStudio {
                            ipadStudioStage(availableSize: geo.size)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                .background(AidaTheme.stageObsidian)
                        } else {
                            centerStage(isWide: isWideLayout, isAUv3Compact: isAUv3Compact)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                .background(AidaTheme.stageObsidian)
                        }

                        // Zone 4: Native System-Material Bottom Thumb Bar
                        bottomThumbBar(compact: isAUv3Compact, reduceMotion: reduceMotion)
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

    // MARK: - Zone 1: Safe-Area Top Utility Header Bar

    private func compactHeaderBar(isCompact: Bool) -> some View {
        HStack(spacing: isCompact ? 6 : 8) {
            AidaCompactMeterBox(
                label: "IN",
                dbText: shortMeterDb(viewModel.inMeterDbText),
                normalizedLevel: viewModel.meterSnapshot.in_normalized
            )
            .frame(minWidth: isCompact ? 64 : 68, maxWidth: isCompact ? 82 : 120)

            Button {
                viewModel.showRigsSheet = true
                AidaHaptics.lightTap()
            } label: {
                VStack(spacing: 1) {
                    HStack(spacing: 4) {
                        Text("AIDA-X")
                            .font(AidaTheme.displayFont(isCompact ? 13 : 14))
                            .tracking(0.8)
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                        Image(systemName: "star.fill")
                            .font(.system(size: 11))
                            .foregroundStyle(AidaTheme.acidLimeFocus)
                            .accessibilityHidden(true)
                    }
                    Text(viewModel.activeRigDisplayName)
                        .font(AidaTheme.monoReadoutFont(11))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Active rig \(viewModel.activeRigDisplayName). Open rigs sheet.")

            HStack(spacing: isCompact ? 4 : 6) {
                AidaCompactMeterBox(
                    label: "OUT",
                    dbText: shortMeterDb(viewModel.outMeterDbText),
                    normalizedLevel: viewModel.meterSnapshot.out_normalized
                )
                .frame(minWidth: isCompact ? 64 : 68, maxWidth: isCompact ? 82 : 120)

                AidaPilotJewelButton(viewModel: viewModel, size: isCompact ? 38 : 42)
                    .frame(minWidth: 44, minHeight: 44)
            }
        }
        .padding(.horizontal, isCompact ? 8 : 10)
        .padding(.vertical, isCompact ? 4 : 6)
        .background(AidaTheme.headerCharcoal.ignoresSafeArea(edges: .top))
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    // MARK: - Zone 3: Adaptive Center Stage

    @ViewBuilder
    private func centerStage(isWide: Bool, isAUv3Compact: Bool) -> some View {
        switch viewModel.focusedBlock {
        case .amp:
            if isAUv3Compact {
                ScrollView(.vertical, showsIndicators: false) {
                    ampFocusedStage(isWide: isWide, isAUv3Compact: true)
                        .padding(4)
                }
            } else {
                ampFocusedStage(isWide: isWide, isAUv3Compact: false)
                    .padding(10)
            }
        default:
            ScrollView(.vertical, showsIndicators: false) {
                secondaryBlockBridgeStage(block: viewModel.focusedBlock, isWide: isWide, isAUv3Compact: isAUv3Compact)
                    .padding(isAUv3Compact ? 6 : 10)
            }
        }
    }

    /// Zero-scroll primary `AMP` stage across iPhone Portrait, iPad Landscape, and AUv3 Compact.
    private func ampFocusedStage(isWide: Bool, isAUv3Compact: Bool) -> some View {
        let modelItem = viewModel.modelPresets.indices.contains(viewModel.selectedModelIndex)
            ? viewModel.modelPresets[viewModel.selectedModelIndex]
            : AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
        let baffleHeight: CGFloat = isAUv3Compact ? 34 : (isWide ? 84 : 92)
        let knobSize: CGFloat = isAUv3Compact ? 40 : (isWide ? 64 : 68)

        return VStack(spacing: isAUv3Compact ? 4 : 8) {
            baffleHeroBanner(height: baffleHeight, compactText: isAUv3Compact)

            // Compact Model Switcher Bar
            HStack(spacing: 4) {
                Button {
                    viewModel.stepPreset(slot: .neuralModel, delta: -1)
                    AidaHaptics.lightTap()
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .frame(width: 44, height: isAUv3Compact ? 30 : 40)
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
                            .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .lineLimit(1)
                            .truncationMode(.middle)
                        if !isAUv3Compact {
                            Text(modelInputBadgeText)
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.acidLimeFocus)
                                .lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, minHeight: isAUv3Compact ? 30 : 40)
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
                        .frame(width: 44, height: isAUv3Compact ? 30 : 40)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next amp model")
            }
            .padding(.horizontal, 4)
            .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            // Bronze Faceplate (single row on iPad Landscape, 2x2 on iPhone Portrait & AUv3 Compact)
            VStack(spacing: isAUv3Compact ? 4 : 8) {
                if isWide {
                    Spacer(minLength: 0)
                    HStack(spacing: 12) {
                        AidaChromeBatSwitch(
                            viewModel: viewModel,
                            addr: .netBypass,
                            topLabel: "ON",
                            bottomLabel: "BYP",
                            invertUpPole: false,
                            plateSize: 40
                        )
                        Rectangle().fill(AidaTheme.faceplateBorder).frame(width: 1, height: 82)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .centerZero, dialSize: knobSize)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: knobSize)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: knobSize)
                        Rectangle().fill(AidaTheme.faceplateBorder).frame(width: 1, height: 82)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .centerZero, dialSize: knobSize)
                    }
                    .frame(maxWidth: .infinity)
                    Spacer(minLength: 0)

                    HStack {
                        Text("\(modelInputBadgeText) · Double-tap = Default")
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
                } else {
                    HStack(spacing: 8) {
                        HStack(spacing: 6) {
                            Text("NEURAL AMP")
                                .font(AidaTheme.displayFont(isAUv3Compact ? 11 : 14))
                                .tracking(1.1)
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                            Text(modelInputShortBadge)
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.silkscreenBrass)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 4))
                                .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                        }
                        Spacer()
                        if isAUv3Compact {
                            compactBlockToggleButton(block: .amp)
                        } else {
                            AidaChromeBatSwitch(
                                viewModel: viewModel,
                                addr: .netBypass,
                                topLabel: "ON",
                                bottomLabel: "BYP",
                                invertUpPole: false,
                                plateSize: 32
                            )
                        }
                    }
                    .padding(.bottom, isAUv3Compact ? 2 : 6)
                    .overlay(alignment: .bottom) {
                        Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.75)).frame(height: 1)
                    }

                    if !isAUv3Compact {
                        Spacer(minLength: 0)
                    }
                    if viewModel.activeModelInputCount == 0 {
                        VStack(spacing: 10) {
                            Image(systemName: "waveform.badge.exclamationmark")
                                .font(.system(size: 28))
                                .foregroundStyle(AidaTheme.warnAmber)
                            Text("No neural amp model loaded")
                                .font(AidaTheme.silkscreenFont(12, weight: .bold))
                                .foregroundStyle(AidaTheme.silkscreenIvory)
                            Button {
                                viewModel.activeDocumentPicker = .neuralModel
                                AidaHaptics.lightTap()
                            } label: {
                                Label("Import Model (.aidax / .nam / .json)", systemImage: "plus.circle")
                                    .font(AidaTheme.silkscreenFont(12, weight: .bold))
                                    .foregroundStyle(AidaTheme.baffleDarkInk)
                                    .padding(.horizontal, 16)
                                    .frame(minHeight: 44)
                                    .background(AidaTheme.acidLimeFocus, in: RoundedRectangle(cornerRadius: 8))
                            }
                            .buttonStyle(.plain)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, isAUv3Compact ? 6 : 16)
                    } else {
                        VStack(spacing: isAUv3Compact ? 2 : 10) {
                            HStack(spacing: isAUv3Compact ? 8 : 12) {
                                AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .centerZero, dialSize: knobSize, compactMode: isAUv3Compact)
                                    .frame(maxWidth: .infinity)
                                AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .centerZero, dialSize: knobSize, compactMode: isAUv3Compact)
                                    .frame(maxWidth: .infinity)
                            }
                            HStack(spacing: isAUv3Compact ? 8 : 12) {
                                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: knobSize, compactMode: isAUv3Compact)
                                    .frame(maxWidth: .infinity)
                                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: knobSize, compactMode: isAUv3Compact)
                                    .frame(maxWidth: .infinity)
                            }
                        }
                    }
                    if !isAUv3Compact {
                        Spacer(minLength: 0)
                    }

                    HStack(spacing: 6) {
                        compactOversamplingPill(compact: isAUv3Compact)
                        Spacer(minLength: 4)
                        fineTuneShortcutButton(compact: isAUv3Compact)
                    }
                    .padding(.top, isAUv3Compact ? 2 : 4)
                    .overlay(alignment: .top) {
                        Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.65)).frame(height: 1)
                    }
                }
            }
            .padding(isAUv3Compact ? 6 : 12)
            .frame(maxWidth: .infinity)
            .frame(maxHeight: isAUv3Compact ? nil : .infinity)
            .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
        }
        .padding(isAUv3Compact ? 4 : 8)
        .frame(maxWidth: .infinity)
        .frame(maxHeight: isAUv3Compact ? nil : .infinity)
        .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        .opacity(viewModel.isGlobalBypassed ? 0.65 : 1.0)
    }

    /// Dedicated boutique Comp 3 stage views for all secondary signal-chain blocks (`TICKET-041`).
    private func secondaryBlockBridgeStage(block: AidaSignalBlock, isWide: Bool, isAUv3Compact: Bool) -> some View {
        Group {
            switch block {
            case .gate:
                AidaGateStageView(viewModel: viewModel, isWide: isWide, isCompact: isAUv3Compact)
            case .eq:
                AidaEqStageView(viewModel: viewModel, isWide: isWide, isCompact: isAUv3Compact)
            case .cab:
                AidaCabStageView(viewModel: viewModel, isCompact: isAUv3Compact)
            case .delay:
                AidaDelayStageView(viewModel: viewModel, isWide: isWide, isCompact: isAUv3Compact)
            case .reverb:
                AidaReverbStageView(viewModel: viewModel, isWide: isWide, isCompact: isAUv3Compact)
            case .amp:
                EmptyView()
            }
        }
        .padding(isAUv3Compact ? 6 : 8)
        .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
    }

    // MARK: - Zone 4: Native System-Material Bottom Thumb Bar

    private func bottomThumbBar(compact: Bool, reduceMotion: Bool) -> some View {
        HStack(spacing: 5) {
            thumbBarButton(
                title: "Rigs",
                systemImage: "line.3.horizontal",
                active: viewModel.showRigsSheet,
                dotColor: nil,
                compact: compact
            ) {
                viewModel.showRigsSheet = true
                AidaHaptics.lightTap()
            }

            thumbBarButton(
                title: "Drums",
                systemImage: "music.note.list",
                active: viewModel.showDrumsSheet || viewModel.isDrumPlaying,
                dotColor: viewModel.isDrumPlaying ? AidaTheme.acidLimeFocus : nil,
                compact: compact
            ) {
                viewModel.showDrumsSheet = true
                AidaHaptics.lightTap()
            }

            thumbBarButton(
                title: "Tuner",
                systemImage: "tuningfork",
                active: viewModel.showTunerOverlay,
                dotColor: viewModel.isTunerMuted ? AidaTheme.muteRed : nil,
                compact: compact
            ) {
                viewModel.setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 1.0)
                viewModel.showTunerOverlay = true
                AidaHaptics.lightTap()
            }

            // Tap Tempo Pad with live Delay Beat Pulse
            Button {
                viewModel.handleTapTempo()
            } label: {
                VStack(spacing: 2) {
                    HStack(spacing: 4) {
                        Circle()
                            .fill(viewModel.isHostTempoActive ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus)
                            .frame(width: 6, height: 6)
                            .opacity(reduceMotion ? 1.0 : (viewModel.isBlockBypassed(.delay) ? 0.35 : 1.0))
                        Text("\(Int(viewModel.activeBpm.rounded()))")
                            .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                            .foregroundStyle(viewModel.isHostTempoActive ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus)
                    }
                    Text("Tap")
                        .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                }
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Tap tempo, \(Int(viewModel.activeBpm.rounded())) beats per minute")

            thumbBarButton(
                title: "I/O",
                systemImage: "gearshape",
                active: viewModel.showFineTuneSheet,
                dotColor: nil,
                compact: compact
            ) {
                viewModel.showFineTuneSheet = true
                AidaHaptics.lightTap()
            }
        }
        .padding(.horizontal, 8)
        .padding(.top, compact ? 4 : 6)
        .padding(.bottom, compact ? 4 : 6)
        .background(.ultraThinMaterial, ignoresSafeAreaEdges: .bottom)
        .background(AidaTheme.footerCharcoal.opacity(0.72).ignoresSafeArea(edges: .bottom))
        .overlay(alignment: .top) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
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
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .centerZero, dialSize: 66)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: 66)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: 66)
                    .frame(maxWidth: .infinity)
                AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .centerZero, dialSize: 66)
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

            Button(action: onOpenIO) {
                Image(systemName: "slider.horizontal.3")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                    .frame(width: 44, height: compact ? 36 : 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Audio session and I/O settings")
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
                ForEach([(0, "CH 1+2"), (1, "CH 1"), (2, "CH 2")], id: \.0) { mode, label in
                    let active = audio.inputChannelMode == mode
                    Button {
                        audio.selectInputChannelMode(mode)
                    } label: {
                        Text(label)
                            .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(maxWidth: .infinity, minHeight: 40)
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
