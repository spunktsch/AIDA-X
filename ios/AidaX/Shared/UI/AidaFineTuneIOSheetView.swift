import AVKit
import SwiftUI

/// Native iOS `AVRoutePickerView` wrapper for selecting audio output/interface routes in Standalone.
public struct AidaRoutePickerView: UIViewRepresentable {
    public init() {}

    public func makeUIView(context: Context) -> AVRoutePickerView {
        let picker = AVRoutePickerView()
        picker.tintColor = UIColor(AidaTheme.silkscreenIvory)
        picker.activeTintColor = UIColor(AidaTheme.acidLimeFocus)
        picker.prioritizesVideoDevices = false
        return picker
    }

    public func updateUIView(_ uiView: AVRoutePickerView, context: Context) {}
}

/// Shared `FINE-TUNE & I/O` sheet (`TICKET-042`):
/// - Tab 0 (`AUDIO I/O`): Standalone `AVAudioSession` session card (unified dynamic `CH 1+2, CH 1..N`)
///   + Output Route picker (`AVRoutePickerView`), or AUv3 Host Status in plugin mode
/// - Tab 1 (`DSP FINE-TUNE`): `AidaFineTunePanel`, `NEURAL OVERSAMPLING`, `GATE LOOKAHEAD PDC`,
///   AUv3 Host Status (when AUv3), and confirmation-guarded `RESET ALL PARAMETERS`
public struct AidaFineTuneIOSheetView: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?
    let onDismiss: () -> Void

    @State private var selectedTab: Int
    @State private var showResetConfirm: Bool = false

    public init(
        viewModel: AidaViewModel,
        standaloneAudio: AidaStandaloneAudioManager? = nil,
        onDismiss: @escaping () -> Void
    ) {
        self.viewModel = viewModel
        self.standaloneAudio = standaloneAudio
        self.onDismiss = onDismiss
        self._selectedTab = State(initialValue: standaloneAudio != nil ? 0 : 1)
    }

    public var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                // Segmented 3-Tab Top Bar (`AUDIO I/O` | `FINE-TUNE` | `CAB IR`)
                HStack(spacing: 6) {
                    sheetTabButton(title: "AUDIO I/O", tag: 0)
                    sheetTabButton(title: "FINE-TUNE", tag: 1)
                    sheetTabButton(title: "CAB IR", tag: 2)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .background(AidaTheme.headerCharcoal)
                .overlay(alignment: .bottom) {
                    Rectangle().fill(AidaTheme.barBorder).frame(height: 1)
                }

                ScrollView {
                    VStack(spacing: 14) {
                        if selectedTab == 0 {
                            audioIOTabContent
                        } else if selectedTab == 1 {
                            dspFineTuneTabContent
                        } else {
                            AidaCabStageView(viewModel: viewModel, isCompact: false, embedded: true)
                        }
                    }
                    .padding(16)
                }
            }
            .background(AidaTheme.stageObsidian)
            .navigationTitle("SETTINGS")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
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
            .confirmationDialog(
                "Reset all parameters to default?",
                isPresented: $showResetConfirm,
                titleVisibility: .visible
            ) {
                Button("Reset All Parameters", role: .destructive) {
                    viewModel.resetAllParameters()
                    AidaHaptics.mediumImpact()
                }
                Button("Cancel", role: .cancel) {}
            }
        }
    }

    private func sheetTabButton(title: String, tag: Int) -> some View {
        let active = selectedTab == tag
        return Button {
            selectedTab = tag
            AidaHaptics.lightTap()
        } label: {
            Text(title)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .tracking(0.6)
                .foregroundStyle(active ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                .frame(maxWidth: .infinity, minHeight: 36)
                .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 7))
                .overlay(
                    RoundedRectangle(cornerRadius: 7)
                        .strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private var audioIOTabContent: some View {
        if let standaloneAudio {
            AidaStandaloneSessionCard(audio: standaloneAudio)

            HStack {
                Label(standaloneAudio.outputPortName, systemImage: "hifispeaker")
                    .font(AidaTheme.silkscreenFont(12, weight: .semibold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .lineLimit(1)
                Spacer()
                AidaRoutePickerView()
                    .frame(width: 44, height: 44)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
            .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
        } else {
            auv3HostStatusCard
        }
    }

    @ViewBuilder
    private var dspFineTuneTabContent: some View {
        AidaFineTunePanel(viewModel: viewModel, compactVertical: true)

        // Neural Oversampling (`1x | 2x | 4x`)
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("NEURAL OVERSAMPLING")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenBrass)
                Spacer()
                Text(viewModel.oversamplingLabel)
                    .font(AidaTheme.monoReadoutFont(11, weight: .bold))
                    .foregroundStyle(AidaTheme.acidLimeFocus)
            }
            AidaExtSegmentedControl(
                viewModel: viewModel,
                address: AidaExtParamAddr.oversampling,
                fallbackLabels: ["1x", "2x", "4x"]
            )
        }
        .padding(12)
        .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

        // Gate PDC Latency Summary
        let lookaheadOn = viewModel.gateLookaheadEnabled && !viewModel.isBlockBypassed(.gate)
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("GATE LOOKAHEAD PDC")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(lookaheadOn ? AidaTheme.freezeCyan : AidaTheme.silkscreenBrass)
                Text(lookaheadOn ? "1.5 ms lookahead active" : "Zero-latency path (0 spl)")
                    .font(AidaTheme.monoReadoutFont(11))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
            }
            Spacer()
            Text(verbatim: "\(viewModel.telemetrySnapshot.latency_samples) spl")
                .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                .foregroundStyle(lookaheadOn ? AidaTheme.freezeCyan : AidaTheme.silkscreenIvory)
        }
        .padding(12)
        .background(lookaheadOn ? AidaTheme.freezeFill : AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(lookaheadOn ? AidaTheme.freezeCyan : AidaTheme.barBorder, lineWidth: 1))

        if standaloneAudio == nil {
            auv3HostStatusCard
        }

        Button {
            showResetConfirm = true
            AidaHaptics.lightTap()
        } label: {
            Text("RESET ALL PARAMETERS")
                .font(AidaTheme.silkscreenFont(12, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var auv3HostStatusCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("HOST AUDIO STATUS (AUv3)")
                .font(AidaTheme.silkscreenFont(12, weight: .heavy))
                .foregroundStyle(AidaTheme.silkscreenBrass)
            HStack {
                Text("Sample Rate")
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                Spacer()
                Text(String(format: "%.1f kHz", viewModel.telemetrySnapshot.sample_rate / 1000.0))
                    .font(AidaTheme.monoReadoutFont(12))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
            }
            HStack {
                Text("Transport")
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                Spacer()
                Text(viewModel.isHostTempoActive
                    ? String(format: "HOST · %.1f BPM", viewModel.activeBpm)
                    : String(format: "MANUAL · %.0f BPM", viewModel.activeBpm))
                    .font(AidaTheme.monoReadoutFont(12))
                    .foregroundStyle(viewModel.isHostTempoActive ? AidaTheme.freezeCyan : AidaTheme.acidLimeFocus)
            }
        }
        .font(AidaTheme.silkscreenFont(12, weight: .regular))
        .padding(14)
        .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
    }
}
