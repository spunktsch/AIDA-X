import Combine
import SwiftUI

/// Adaptive Native SwiftUI Comp 3 Amp-Head View shared identically between `AidaXApp`
/// (Standalone) and `AidaXAUv3` (`AUViewController` via `UIHostingController`, `TICKET-011`).
///
/// Adapts topology by `horizontalSizeClass` and viewport aspect ratio (`DESIGN.md`):
/// - **Regular / Landscape (`iPad` & `iPhone Landscape`):** Full 4-zone horizontal Amp-Head elevation.
/// - **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots, `390x844`):** Single-column vertical
///   amp-head stack with zero horizontal scrolling and optional `.presentationDetents([.medium, .large])`
///   `FINE-TUNE` / `AVAudioSession` sheets.
public struct AidaAmpHeadView: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?

    @Environment(\.horizontalSizeClass) private var horizontalSizeClass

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
            let isLandscapeAmpHead = (horizontalSizeClass == .regular && geo.size.width >= 820)
                || (geo.size.width >= 680 && geo.size.width > geo.size.height * 1.18)

            ZStack {
                AidaTheme.stageObsidian
                    .ignoresSafeArea()

                if isLandscapeAmpHead {
                    landscapeAmpHeadLayout(size: geo.size)
                } else {
                    compactPortraitAmpHeadLayout(size: geo.size)
                }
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
        .sheet(isPresented: $viewModel.showFineTuneSheet) {
            NavigationStack {
                ScrollView {
                    VStack(spacing: 16) {
                        AidaFineTunePanel(viewModel: viewModel, compactVertical: true)
                        if let standaloneAudio {
                            AidaStandaloneSessionCard(audio: standaloneAudio)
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
            .presentationDetents([.medium, .large])
            .preferredColorScheme(.dark)
        }
    }

    // MARK: - Regular / Landscape 4-Zone Comp 3 Amp-Head Elevation

    private func landscapeAmpHeadLayout(size: CGSize) -> some View {
        VStack(spacing: 0) {
            // Zone 1: Top Utility Bar
            HStack(spacing: 12) {
                HStack(spacing: 6) {
                    Text("AIDA-X")
                        .font(AidaTheme.displayFont(20))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                    Text("NEURAL\nGUITAR AMP")
                        .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                        .lineLimit(2)
                }

                AidaTouchFileSlot(viewModel: viewModel, slot: .neuralModel)
                    .frame(maxWidth: 320)

                AidaTouchFileSlot(viewModel: viewModel, slot: .cabinetIR)
                    .frame(maxWidth: 320)

                Spacer(minLength: 6)

                if let standaloneAudio {
                    standaloneQuickInputButton(audio: standaloneAudio)
                }

                Button {
                    viewModel.showFineTuneSheet = true
                } label: {
                    Image(systemName: "gearshape")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .frame(width: 44, height: 44)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
            .background(AidaTheme.headerCharcoal)
            .overlay(alignment: .bottom) {
                Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
            }

            // Zone 2: Signal-Chain Node Strip
            HStack(spacing: 10) {
                AidaPeakMeterPill(
                    label: "IN",
                    dbText: viewModel.inMeterDbText,
                    normalizedLevel: viewModel.meterSnapshot.in_normalized
                )
                .frame(maxWidth: 210)

                AidaStageBypassPill(
                    viewModel: viewModel,
                    title: "NEURAL AMP",
                    bypassAddr: .netBypass
                )
                AidaStageBypassPill(
                    viewModel: viewModel,
                    title: viewModel.toneEqNodeTitle,
                    bypassAddr: .eqBypass
                )
                AidaStageBypassPill(
                    viewModel: viewModel,
                    title: "CAB IR",
                    bypassAddr: .cabBypass
                )

                AidaPeakMeterPill(
                    label: "OUT",
                    dbText: viewModel.outMeterDbText,
                    normalizedLevel: viewModel.meterSnapshot.out_normalized
                )
                .frame(maxWidth: 210)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)

            // Zone 3: Black-Tolex Boutique Amp-Head Cabinet + Acid-Lime Triangle Baffle + 5-Section Faceplate
            ZStack {
                Image(uiImage: AidaTheme.plateUIImage(.ampHeadChassis))
                    .resizable()
                    .interpolation(.high)
                    .clipShape(RoundedRectangle(cornerRadius: 14))

                VStack(spacing: 8) {
                    baffleHeroBanner(compact: false)
                        .padding(.horizontal, 26)
                        .padding(.top, 22)

                    landscapeFaceplateRow()
                        .padding(.horizontal, 26)
                        .padding(.bottom, 18)
                }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            // Zone 4: Bottom FINE-TUNE Studio Trim Bar
            AidaFineTunePanel(viewModel: viewModel, compactVertical: false)
        }
    }

    private func landscapeFaceplateRow() -> some View {
        HStack(spacing: 10) {
            // Section 1: POWER & INPUT
            faceplateSection(title: "POWER & INPUT") {
                HStack(spacing: 8) {
                    AidaPilotJewelButton(viewModel: viewModel, size: 48)
                    AidaChromeBatSwitch(
                        viewModel: viewModel,
                        addr: .globalBypass,
                        topLabel: "ON",
                        bottomLabel: "BYP",
                        invertUpPole: false
                    )
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .inLevel,
                        label: "INPUT",
                        scaleStyle: .zeroToTen,
                        dialSize: 56
                    )
                }
            }

            faceplateDivider()

            // Section 2: NEURAL
            faceplateSection(title: "NEURAL") {
                HStack(spacing: 8) {
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .param1,
                        label: "PARAM 1",
                        dialSize: 56
                    )
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .param2,
                        label: "PARAM 2",
                        dialSize: 56
                    )
                    AidaChromeBatSwitch(
                        viewModel: viewModel,
                        addr: .eqPos,
                        topLabel: "PRE",
                        bottomLabel: "POST",
                        invertUpPole: true
                    )
                }
            }

            faceplateDivider()

            // Section 3: TONE STACK
            faceplateSection(title: "TONE STACK") {
                HStack(spacing: 8) {
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .bass,
                        label: "BASS",
                        scaleStyle: .centerZero,
                        dialSize: 56
                    )
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .mid,
                        label: "MID",
                        scaleStyle: .centerZero,
                        dialSize: 56
                    )
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .treble,
                        label: "TREBLE",
                        scaleStyle: .centerZero,
                        dialSize: 56
                    )
                }
            }

            faceplateDivider()

            // Section 4: POWER AMP
            faceplateSection(title: "POWER AMP") {
                HStack(spacing: 8) {
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .depth,
                        label: "DEPTH",
                        dialSize: 56
                    )
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .presence,
                        label: "PRESENCE",
                        dialSize: 56
                    )
                }
            }

            faceplateDivider()

            // Section 5: MASTER
            faceplateSection(title: "MASTER") {
                HStack(spacing: 8) {
                    AidaTouchRotaryKnob(
                        viewModel: viewModel,
                        addr: .outLevel,
                        label: "OUTPUT",
                        scaleStyle: .zeroToTen,
                        dialSize: 56
                    )
                    AidaChromeBatSwitch(
                        viewModel: viewModel,
                        addr: .mType,
                        topLabel: "PEAK",
                        bottomLabel: "BP",
                        invertUpPole: false
                    )
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(AidaTheme.faceplateBronze.opacity(0.92), in: RoundedRectangle(cornerRadius: 8))
    }

    // MARK: - Compact Portrait (`iPhone Portrait` & Narrow AUv3 Slots, `390x844`)

    private func compactPortraitAmpHeadLayout(size: CGSize) -> some View {
        let isHeightConstrainedAUv3 = size.height < 640

        return ScrollView(.vertical, showsIndicators: false) {
            VStack(spacing: 12) {
                // Top Brand & Utility Row
                HStack(spacing: 10) {
                    Text("AIDA-X")
                        .font(AidaTheme.displayFont(20))
                        .foregroundStyle(AidaTheme.silkscreenIvory)

                    if let standaloneAudio {
                        standaloneQuickInputButton(audio: standaloneAudio)
                    }

                    Spacer()

                    Button {
                        viewModel.showFineTuneSheet = true
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "slider.horizontal.3")
                            Text("TRIM")
                        }
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .strokeBorder(AidaTheme.slotBorder, lineWidth: 1)
                        )
                    }
                    .buttonStyle(.plain)
                }

                if let err = viewModel.loaderErrorBanner {
                    Text(err)
                        .font(AidaTheme.monoReadoutFont(11))
                        .foregroundStyle(AidaTheme.meterRed)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }

                // 1. Stacked Full-Width 44pt `.json` Model & `.wav`/`.flac` IR Loader Slots
                VStack(spacing: 8) {
                    AidaTouchFileSlot(viewModel: viewModel, slot: .neuralModel)
                    AidaTouchFileSlot(viewModel: viewModel, slot: .cabinetIR)
                }

                // 2. Responsive Signal-Chain Node & IN/OUT Peak Meter Grid
                VStack(spacing: 8) {
                    HStack(spacing: 8) {
                        AidaPeakMeterPill(
                            label: "IN",
                            dbText: viewModel.inMeterDbText,
                            normalizedLevel: viewModel.meterSnapshot.in_normalized
                        )
                        AidaPeakMeterPill(
                            label: "OUT",
                            dbText: viewModel.outMeterDbText,
                            normalizedLevel: viewModel.meterSnapshot.out_normalized
                        )
                    }
                    HStack(spacing: 8) {
                        AidaStageBypassPill(
                            viewModel: viewModel,
                            title: "NEURAL",
                            bypassAddr: .netBypass
                        )
                        AidaStageBypassPill(
                            viewModel: viewModel,
                            title: viewModel.toneEqNodeTitle,
                            bypassAddr: .eqBypass
                        )
                        AidaStageBypassPill(
                            viewModel: viewModel,
                            title: "CAB IR",
                            bypassAddr: .cabBypass
                        )
                    }
                }

                // 3. Compact Acid-Lime Triangle-Mosaic Baffle Card + 3-Column Touch Faceplate Grid
                VStack(spacing: 12) {
                    baffleHeroBanner(compact: true)
                        .frame(height: 108)

                    // Power Jewel + 3 Chrome Bat Switches Row
                    HStack(spacing: 12) {
                        AidaPilotJewelButton(viewModel: viewModel, size: 50)
                        Spacer()
                        AidaChromeBatSwitch(
                            viewModel: viewModel,
                            addr: .globalBypass,
                            topLabel: "ON",
                            bottomLabel: "BYP",
                            invertUpPole: false
                        )
                        AidaChromeBatSwitch(
                            viewModel: viewModel,
                            addr: .eqPos,
                            topLabel: "PRE",
                            bottomLabel: "POST",
                            invertUpPole: true
                        )
                        AidaChromeBatSwitch(
                            viewModel: viewModel,
                            addr: .mType,
                            topLabel: "PEAK",
                            bottomLabel: "BP",
                            invertUpPole: false
                        )
                    }
                    .padding(.horizontal, 8)

                    // 3x3 Touch Rotary Knob Grid (`62pt` dials, `>= 64x94pt` touch targets)
                    let columns = [
                        GridItem(.flexible(), spacing: 8),
                        GridItem(.flexible(), spacing: 8),
                        GridItem(.flexible(), spacing: 8)
                    ]
                    LazyVGrid(columns: columns, spacing: 12) {
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .inLevel, label: "INPUT", scaleStyle: .zeroToTen)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param1, label: "PARAM 1")
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .param2, label: "PARAM 2")

                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .bass, label: "BASS", scaleStyle: .centerZero)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .mid, label: "MID", scaleStyle: .centerZero)
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .treble, label: "TREBLE", scaleStyle: .centerZero)

                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .depth, label: "DEPTH")
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .presence, label: "PRESENCE")
                        AidaTouchRotaryKnob(viewModel: viewModel, addr: .outLevel, label: "OUTPUT", scaleStyle: .zeroToTen)
                    }
                }
                .padding(14)
                .background(AidaTheme.faceplateBronze, in: RoundedRectangle(cornerRadius: 12))
                .overlay(
                    RoundedRectangle(cornerRadius: 12)
                        .strokeBorder(AidaTheme.barBorder, lineWidth: 1.5)
                )

                // 4. Inline Full-Width FINE-TUNE & Standalone Audio Session Panel (or via TRIM sheet in tight AUv3 hosts)
                if !isHeightConstrainedAUv3 {
                    AidaFineTunePanel(viewModel: viewModel, compactVertical: true)
                    if let standaloneAudio {
                        AidaStandaloneSessionCard(audio: standaloneAudio)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
        }
    }

    // MARK: - Shared Subviews

    private func baffleHeroBanner(compact: Bool) -> some View {
        ZStack {
            Image(uiImage: AidaTheme.plateUIImage(.limeTriangleBaffle))
                .resizable()
                .aspectRatio(contentMode: .fill)
                .saturation(viewModel.isGlobalBypassed ? 0.55 : 1.0)
                .opacity(viewModel.isGlobalBypassed ? 0.72 : 1.0)

            VStack(spacing: compact ? 2 : 4) {
                Text("AX")
                    .font(.system(size: compact ? 34 : 46, weight: .black, design: .default))
                    .tracking(2)
                    .foregroundStyle(Color(red: 0x15 / 255.0, green: 0x1B / 255.0, blue: 0x08 / 255.0))
                Text("AIDA DSP")
                    .font(.system(size: compact ? 15 : 20, weight: .bold))
                    .tracking(2.5)
                    .foregroundStyle(Color(red: 0x15 / 255.0, green: 0x1B / 255.0, blue: 0x08 / 255.0))
                Text("AI CRAFTED TONE")
                    .font(.system(size: 11, weight: .medium))
                    .tracking(1.8)
                    .foregroundStyle(Color(red: 0x22 / 255.0, green: 0x2B / 255.0, blue: 0x0D / 255.0))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: compact ? 108 : .infinity)
        .clipShape(RoundedRectangle(cornerRadius: 8))
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(Color.black.opacity(0.55), lineWidth: 2)
        )
    }

    private func faceplateSection<Content: View>(
        title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(spacing: 4) {
            Text(title)
                .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .lineLimit(1)
            content()
        }
    }

    private func faceplateDivider() -> some View {
        Rectangle()
            .fill(AidaTheme.barBorder)
            .frame(width: 1, height: 84)
    }

    private func standaloneQuickInputButton(audio: AidaStandaloneAudioManager) -> some View {
        Button {
            audio.toggleAudioInput()
        } label: {
            HStack(spacing: 6) {
                Circle()
                    .fill(
                        audio.permissionDenied
                            ? AidaTheme.meterRed
                            : (audio.isInputEnabled ? AidaTheme.acidLimeBright : AidaTheme.meterUnlit)
                    )
                    .frame(width: 7, height: 7)
                Text(audio.isInputEnabled ? "INPUT ON" : "ENABLE INPUT")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 44)
            .background(
                audio.isInputEnabled ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface,
                in: RoundedRectangle(cornerRadius: 6)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(
                        audio.permissionDenied
                            ? AidaTheme.meterRed
                            : (audio.isInputEnabled ? AidaTheme.acidLime : AidaTheme.pillBorder),
                        lineWidth: 1.2
                    )
            )
        }
        .buttonStyle(.plain)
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
