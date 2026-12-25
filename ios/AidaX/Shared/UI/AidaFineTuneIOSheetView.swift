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
/// - DSP utility trims (`INLPF`, `DCBLOCKER`, EQ frequencies & Q, Gate PDC latency summary)
/// - Standalone mode: `AVAudioSession` route picker (`AVRoutePickerView`), buffer size & input arm
/// - AUv3 mode: hides hardware audio-session controls and shows host transport / sample-rate status
public struct AidaFineTuneIOSheetView: View {
    @ObservedObject var viewModel: AidaViewModel
    var standaloneAudio: AidaStandaloneAudioManager?
    let onDismiss: () -> Void

    public init(
        viewModel: AidaViewModel,
        standaloneAudio: AidaStandaloneAudioManager? = nil,
        onDismiss: @escaping () -> Void
    ) {
        self.viewModel = viewModel
        self.standaloneAudio = standaloneAudio
        self.onDismiss = onDismiss
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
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

                    if let standaloneAudio {
                        VStack(spacing: 12) {
                            AidaStandaloneSessionCard(audio: standaloneAudio)

                            if standaloneAudio.maxInputChannels > 2 {
                                VStack(alignment: .leading, spacing: 6) {
                                    Text("EXTENDED INPUT CHANNELS")
                                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                                        .foregroundStyle(AidaTheme.silkscreenMuted)
                                    ScrollView(.horizontal, showsIndicators: false) {
                                        HStack(spacing: 6) {
                                            ForEach(1...standaloneAudio.maxInputChannels, id: \.self) { ch in
                                                let active = standaloneAudio.inputChannelMode == ch
                                                Button {
                                                    standaloneAudio.selectInputChannelMode(ch)
                                                } label: {
                                                    Text(verbatim: "CH \(ch)")
                                                        .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                                                        .foregroundStyle(AidaTheme.silkscreenIvory)
                                                        .padding(.horizontal, 12)
                                                        .frame(minHeight: 40)
                                                        .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
                                                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1))
                                                }
                                                .buttonStyle(.plain)
                                            }
                                        }
                                    }
                                }
                                .padding(12)
                                .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
                                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.barBorder, lineWidth: 1))
                            }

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
                        }
                    } else {
                        // AUv3 Host Status (hides hardware buffer/sample-rate selectors owned by host)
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

                    Button {
                        viewModel.resetAllParameters()
                        AidaHaptics.mediumImpact()
                    } label: {
                        Text("RESET ALL PARAMETERS")
                            .font(AidaTheme.silkscreenFont(12, weight: .bold))
                            .foregroundStyle(AidaTheme.silkscreenBrass)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
            }
            .background(AidaTheme.stageObsidian)
            .navigationTitle("FINE-TUNE & I/O")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { onDismiss() }
                        .foregroundStyle(AidaTheme.acidLimeFocus)
                }
            }
        }
    }
}
