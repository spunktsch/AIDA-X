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
            let isWideLayout = (horizontalSizeClass == .regular && geo.size.width >= 760)
                || (geo.size.width >= 660 && geo.size.width > geo.size.height * 1.15)
            let isAUv3Compact = !isWideLayout && geo.size.height <= 560

            VStack(spacing: 0) {
                compactHeaderBar(isCompact: isAUv3Compact)
                AidaSignalChainStrip(
                    viewModel: viewModel,
                    centered: isWideLayout,
                    compact: isAUv3Compact,
                    reduceMotion: reduceMotion
                )

                if let err = viewModel.loaderErrorBanner {
                    Text(err)
                        .font(AidaTheme.monoReadoutFont(11))
                        .foregroundStyle(AidaTheme.meterRed)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 4)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(AidaTheme.muteFill)
                }

                // Zone 3: Adaptive Center Stage (AMP fits with zero vertical scroll across all viewports)
                centerStage(isWide: isWideLayout, isAUv3Compact: isAUv3Compact)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(AidaTheme.stageObsidian)

                // Zone 4: Native System-Material Bottom Thumb Bar
                bottomThumbBar(compact: isAUv3Compact, reduceMotion: reduceMotion)
            }
            .background(AidaTheme.stageObsidian.ignoresSafeArea())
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
        .sheet(isPresented: $viewModel.showRigsSheet) {
            rigsSheet()
                .presentationDetents([.medium, .large])
                .preferredColorScheme(.dark)
        }
        .fullScreenCover(isPresented: $viewModel.showTunerOverlay) {
            tunerOverlayCover()
                .preferredColorScheme(.dark)
        }
        .sheet(isPresented: $viewModel.showFineTuneSheet) {
            fineTuneAndIOSheet()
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
        .background(AidaTheme.headerCharcoal)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    // MARK: - Zone 3: Adaptive Center Stage

    @ViewBuilder
    private func centerStage(isWide: Bool, isAUv3Compact: Bool) -> some View {
        switch viewModel.focusedBlock {
        case .amp:
            ampFocusedStage(isWide: isWide, isAUv3Compact: isAUv3Compact)
                .padding(isAUv3Compact ? 6 : 10)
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
        let baffleHeight: CGFloat = isAUv3Compact ? 52 : (isWide ? 84 : 92)
        let knobSize: CGFloat = isAUv3Compact ? 54 : (isWide ? 64 : 68)

        return VStack(spacing: isAUv3Compact ? 6 : 8) {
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
                        .frame(width: 44, height: isAUv3Compact ? 34 : 40)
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
                    .frame(maxWidth: .infinity, minHeight: isAUv3Compact ? 34 : 40)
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
                        .frame(width: 44, height: isAUv3Compact ? 34 : 40)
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
                            invertUpPole: true,
                            plateSize: 40
                        )
                        Rectangle().fill(AidaTheme.faceplateBorder).frame(width: 1, height: 82)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .zeroToTen, dialSize: knobSize)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: knobSize)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: knobSize)
                        Rectangle().fill(AidaTheme.faceplateBorder).frame(width: 1, height: 82)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .zeroToTen, dialSize: knobSize)
                    }
                    .frame(maxWidth: .infinity)
                    Spacer(minLength: 0)

                    HStack {
                        Text("\(modelInputBadgeText) · Double-tap = Default")
                            .font(AidaTheme.monoReadoutFont(11))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        Spacer()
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
                                invertUpPole: true,
                                plateSize: 32
                            )
                        }
                    }
                    .padding(.bottom, isAUv3Compact ? 2 : 6)
                    .overlay(alignment: .bottom) {
                        Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.75)).frame(height: 1)
                    }

                    Spacer(minLength: 0)
                    VStack(spacing: isAUv3Compact ? 4 : 10) {
                        HStack(spacing: 12) {
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .zeroToTen, dialSize: knobSize)
                                .frame(maxWidth: .infinity)
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .zeroToTen, dialSize: knobSize)
                                .frame(maxWidth: .infinity)
                        }
                        HStack(spacing: 12) {
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1", dialSize: knobSize)
                                .frame(maxWidth: .infinity)
                            AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2", dialSize: knobSize)
                                .frame(maxWidth: .infinity)
                        }
                    }
                    Spacer(minLength: 0)

                    if !isAUv3Compact {
                        HStack {
                            Text("Double-tap = Default")
                                .font(AidaTheme.silkscreenFont(11, weight: .regular))
                                .foregroundStyle(AidaTheme.silkscreenMuted)
                            Spacer()
                            fineTuneShortcutButton(compact: false)
                        }
                        .padding(.top, 4)
                        .overlay(alignment: .top) {
                            Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.65)).frame(height: 1)
                        }
                    }
                }
            }
            .padding(isAUv3Compact ? 8 : 12)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
        }
        .padding(isAUv3Compact ? 6 : 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        .opacity(viewModel.isGlobalBypassed ? 0.65 : 1.0)
    }

    /// Clean focused shell view for non-AMP blocks (`TICKET-041` replaces each block with full boutique widgets).
    private func secondaryBlockBridgeStage(block: AidaSignalBlock, isWide: Bool, isAUv3Compact: Bool) -> some View {
        let knobSize: CGFloat = isAUv3Compact ? 54 : (isWide ? 64 : 62)

        return VStack(spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(block.shortTitle)
                        .font(AidaTheme.displayFont(15))
                        .tracking(1.2)
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                    Text(block.subtitle)
                        .font(AidaTheme.silkscreenFont(11, weight: .regular))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                }
                Spacer()
                compactBlockToggleButton(block: block)
            }
            .padding(.bottom, 8)
            .overlay(alignment: .bottom) {
                Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.75)).frame(height: 1)
            }

            switch block {
            case .eq:
                HStack(spacing: 32) {
                    AidaChromeBatSwitch(viewModel: viewModel, addr: .eqPos, topLabel: "PRE", bottomLabel: "POST", invertUpPole: true, plateSize: 40)
                    AidaChromeBatSwitch(viewModel: viewModel, addr: .mType, topLabel: "PEAK", bottomLabel: "BP", invertUpPole: false, plateSize: 40)
                }
                let cols = Array(repeating: GridItem(.flexible(), spacing: 8), count: isWide ? 5 : 3)
                LazyVGrid(columns: cols, spacing: 12) {
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .bass, label: "BASS", scaleStyle: .centerZero, dialSize: knobSize)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .mid, label: "MID", scaleStyle: .centerZero, dialSize: knobSize)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .treble, label: "TREBLE", scaleStyle: .centerZero, dialSize: knobSize)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .depth, label: "DEPTH", dialSize: knobSize)
                    AidaTouchRotaryKnob(viewModel: viewModel, addr: .presence, label: "PRESENCE", dialSize: knobSize)
                }
                fineTuneShortcutButton(compact: false)
                    .frame(maxWidth: .infinity)

            case .cab:
                AidaTouchFileSlot(viewModel: viewModel, slot: .cabinetIR)
                Button {
                    viewModel.activeDocumentPicker = .cabinetIR
                } label: {
                    Text("Import Cabinet IR (.wav / .flac)")
                        .font(AidaTheme.silkscreenFont(12, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.acidLime, lineWidth: 1))
                }
                .buttonStyle(.plain)

            case .gate, .delay, .reverb:
                VStack(spacing: 8) {
                    Text(block == .gate ? "GR: \(String(format: "%.1f dB", viewModel.telemetrySnapshot.gate_gr_db))" :
                            block == .delay ? "\(Int(viewModel.activeBpm.rounded())) BPM · \(viewModel.isHostTempoActive ? "HOST" : "TAP")" :
                            (viewModel.isReverbFrozen ? "FREEZE ACTIVE" : "VINTAGE REVERB"))
                        .font(AidaTheme.monoReadoutFont(13, weight: .bold))
                        .foregroundStyle(block == .reverb ? viewModel.activeReverbEraColor : AidaTheme.acidLime)
                    Text("Full \(block.shortTitle) stage controls land in TICKET-041.")
                        .font(AidaTheme.silkscreenFont(11, weight: .regular))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity, minHeight: 140)
                .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            case .amp:
                EmptyView()
            }
        }
        .padding(14)
        .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.faceplateBorder, lineWidth: 1))
        .padding(8)
        .background(AidaTheme.stageCard, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
    }

    // MARK: - Zone 4: Native System-Material Bottom Thumb Bar

    private func bottomThumbBar(compact: Bool, reduceMotion: Bool) -> some View {
        HStack(spacing: 6) {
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
        .background(.ultraThinMaterial)
        .background(AidaTheme.footerCharcoal.opacity(0.72))
        .overlay(alignment: .top) {
            Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
        }
    }

    // MARK: - Modal Sheets (`Rigs`, `Tuner`, `FINE-TUNE & I/O`)

    private func rigsSheet() -> some View {
        NavigationStack {
            List {
                Section("Neural Amp Model (.aidax / .json)") {
                    ForEach(Array(viewModel.modelPresets.enumerated()), id: \.element.id) { idx, item in
                        Button {
                            viewModel.selectModelPreset(at: idx)
                            AidaHaptics.lightTap()
                            viewModel.showRigsSheet = false
                        } label: {
                            HStack {
                                Text(item.displayName)
                                    .font(AidaTheme.monoReadoutFont(12))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                Spacer()
                                if idx == viewModel.selectedModelIndex {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(AidaTheme.acidLimeFocus)
                                }
                            }
                            .frame(minHeight: 44)
                        }
                    }
                    Button {
                        viewModel.showRigsSheet = false
                        viewModel.activeDocumentPicker = .neuralModel
                    } label: {
                        Label("Import Amp Model (.aidax / .json)", systemImage: "plus.circle")
                            .foregroundStyle(AidaTheme.acidLime)
                            .frame(minHeight: 44)
                    }
                }

                Section("Cabinet IR (.wav / .flac)") {
                    ForEach(Array(viewModel.cabinetPresets.enumerated()), id: \.element.id) { idx, item in
                        Button {
                            viewModel.selectCabinetPreset(at: idx)
                            AidaHaptics.lightTap()
                        } label: {
                            HStack {
                                Text(item.displayName)
                                    .font(AidaTheme.monoReadoutFont(12))
                                    .foregroundStyle(AidaTheme.silkscreenIvory)
                                Spacer()
                                if idx == viewModel.selectedCabinetIndex {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(AidaTheme.acidLimeFocus)
                                }
                            }
                            .frame(minHeight: 44)
                        }
                    }
                    Button {
                        viewModel.showRigsSheet = false
                        viewModel.activeDocumentPicker = .cabinetIR
                    } label: {
                        Label("Import Cabinet IR (.wav / .flac)", systemImage: "plus.circle")
                            .foregroundStyle(AidaTheme.acidLime)
                            .frame(minHeight: 44)
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .background(AidaTheme.stageObsidian)
            .navigationTitle("Rigs & Presets")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") {
                        viewModel.showRigsSheet = false
                    }
                    .foregroundStyle(AidaTheme.acidLime)
                }
            }
        }
    }

    private func tunerOverlayCover() -> some View {
        let tel = viewModel.telemetrySnapshot
        let noteText = tel.tuner_locked && tel.tuner_midi_note >= 0
            ? Self.midiNoteLabel(Int(tel.tuner_midi_note))
            : "--"
        let inTune = tel.tuner_locked && abs(tel.tuner_cents) <= 2.0
        let tint: Color = !tel.tuner_locked
            ? AidaTheme.silkscreenMuted
            : (inTune ? AidaTheme.acidLimeFocus : (abs(tel.tuner_cents) <= 15 ? AidaTheme.warnAmber : AidaTheme.muteRed))

        return VStack(spacing: 24) {
            HStack {
                Text("TUNER")
                    .font(AidaTheme.displayFont(18))
                    .tracking(1.6)
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                Spacer()
                Button("Done") {
                    viewModel.setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 0.0)
                    viewModel.showTunerOverlay = false
                }
                .font(AidaTheme.silkscreenFont(13, weight: .bold))
                .foregroundStyle(AidaTheme.acidLime)
                .frame(minWidth: 64, minHeight: 44)
                .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
            }

            Spacer()

            Text(noteText)
                .font(.system(size: 76, weight: .black))
                .foregroundStyle(tint)
            Text(tel.tuner_locked ? String(format: "%+.1f ct · %.1f Hz", tel.tuner_cents, tel.tuner_freq_hz) : "Play a single note…")
                .font(AidaTheme.monoReadoutFont(16, weight: .semibold))
                .foregroundStyle(tint)

            Spacer()

            Button {
                viewModel.toggleSwitch(address: AidaExtParamAddr.tunerMute)
                AidaHaptics.mediumImpact()
            } label: {
                Text(viewModel.isTunerMuted ? "OUTPUT MUTED" : "MUTE OUTPUT")
                    .font(AidaTheme.silkscreenFont(13, weight: .bold))
                    .tracking(1.2)
                    .foregroundStyle(viewModel.isTunerMuted ? AidaTheme.muteRed : AidaTheme.silkscreenIvory)
                    .frame(maxWidth: .infinity, minHeight: 48)
                    .background(viewModel.isTunerMuted ? AidaTheme.muteFill : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 12))
                    .overlay(
                        RoundedRectangle(cornerRadius: 12)
                            .strokeBorder(viewModel.isTunerMuted ? AidaTheme.muteRed : AidaTheme.pillBorder, lineWidth: 1.2)
                    )
            }
            .buttonStyle(.plain)
        }
        .padding(20)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(AidaTheme.stageObsidian.ignoresSafeArea())
    }

    private func fineTuneAndIOSheet() -> some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    AidaFineTunePanel(viewModel: viewModel, compactVertical: true)
                    if let standaloneAudio {
                        AidaStandaloneSessionCard(audio: standaloneAudio)
                    }
                    if viewModel.gateLookaheadEnabled && !viewModel.isBlockBypassed(.gate) {
                        HStack {
                            Text("GATE LOOKAHEAD PDC")
                                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                .foregroundStyle(AidaTheme.freezeCyan)
                            Spacer()
                            Text("\(viewModel.telemetrySnapshot.latency_samples) spl (1.5 ms)")
                                .font(AidaTheme.monoReadoutFont(11))
                                .foregroundStyle(AidaTheme.freezeCyan)
                        }
                        .padding(12)
                        .background(AidaTheme.freezeFill, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.freezeCyan, lineWidth: 1))
                    }
                }
                .padding(16)
            }
            .background(AidaTheme.stageObsidian)
            .navigationTitle("FINE-TUNE & I/O")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") {
                        viewModel.showFineTuneSheet = false
                    }
                    .foregroundStyle(AidaTheme.acidLime)
                }
            }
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

            HStack(spacing: 12) {
                AidaAxMonogramShape()
                    .fill(AidaTheme.baffleDarkInk)
                    .frame(width: compactText ? 68 : 96, height: compactText ? 30 : 42)
                    .shadow(color: AidaTheme.baffleDarkInk.opacity(0.22), radius: 2, x: 0, y: 1)

                VStack(alignment: .leading, spacing: 1) {
                    Text("AIDA DSP")
                        .font(AidaTheme.displayFont(compactText ? 14 : 16))
                        .tracking(2.0)
                        .foregroundStyle(AidaTheme.baffleDarkInk)
                    Text("AI CRAFTED TONE")
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .tracking(1.2)
                        .foregroundStyle(AidaTheme.baffleSubInk)
                }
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
                Text("FINE-TUNE & I/O")
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .bold))
            }
            .font(AidaTheme.silkscreenFont(11, weight: .bold))
            .foregroundStyle(AidaTheme.silkscreenBrass)
            .padding(.horizontal, 12)
            .frame(minHeight: compact ? 30 : 34)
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

    private static func midiNoteLabel(_ midi: Int) -> String {
        let names = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
        let name = names[((midi % 12) + 12) % 12]
        let octave = (midi / 12) - 1
        return "\(name)\(octave)"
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
                        Text("\(frames)")
                            .font(AidaTheme.monoReadoutFont(12))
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
