import SwiftUI

/// Full-screen live Chromatic Tuner overlay (`TUNER_ACTIVE_ID = 35` .. `TUNER_ACCIDENTALS_ID = 39`,
/// `TICKET-042`). Features Needle/Strobe modes, `±2 ct` in-tune lock with CoreHaptics,
/// `MUTE`, `REF A4` (`432`/`440`/`442 Hz` + fine trim), `#`/`b` accidentals, and Reduce Motion.
public struct AidaTunerOverlayView: View {
    @ObservedObject var viewModel: AidaViewModel
    let onDismiss: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var wasInTuneLock: Bool = false
    @State private var strobePhase: Double = 0.0
    @State private var lastStrobeDate: Date = Date()

    public init(viewModel: AidaViewModel, onDismiss: @escaping () -> Void) {
        self.viewModel = viewModel
        self.onDismiss = onDismiss
    }

    public var body: some View {
        let tel = viewModel.telemetrySnapshot
        let hasNote = tel.tuner_midi_note >= 0 && tel.tuner_midi_note <= 127
        let isLocked = tel.tuner_locked && hasNote
        let isHolding = hasNote && !tel.tuner_locked
        let cents = Double(tel.tuner_cents)
        let absCents = abs(cents)
        let inTune = isLocked && absCents <= 2.0
        let useFlat = viewModel.plainValue(address: AidaExtParamAddr.tunerAccidentals) > 0.5
        let isStrobe = viewModel.plainValue(address: AidaExtParamAddr.tunerDisplay) > 0.5
        let refA4 = viewModel.plainValue(address: AidaExtParamAddr.tunerRefA4)

        let tint: Color = !hasNote
            ? AidaTheme.silkscreenMuted
            : (isHolding
                ? AidaTheme.tunerHoldDim
                : (inTune ? AidaTheme.acidLimeFocus : (absCents <= 15.0 ? AidaTheme.warnAmber : AidaTheme.muteRed)))

        let noteParts = hasNote ? Self.noteNameAndOctave(midi: Int(tel.tuner_midi_note), flat: useFlat) : ("--", "")

        VStack(spacing: 18) {
            // Header
            HStack {
                HStack(spacing: 8) {
                    Text("TUNER")
                        .font(AidaTheme.displayFont(18))
                        .tracking(1.6)
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                    Text(String(format: "A4 = %.1f Hz", refA4))
                        .font(AidaTheme.monoReadoutFont(11, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
                }
                Spacer()
                Button("Done") {
                    viewModel.setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 0.0)
                    onDismiss()
                }
                .font(AidaTheme.silkscreenFont(13, weight: .bold))
                .foregroundStyle(AidaTheme.acidLimeFocus)
                .frame(minWidth: 68, minHeight: 44)
                .background(AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
            }

            // Needle / Strobe Mode & Accidentals (# / b)
            HStack(spacing: 10) {
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.tunerDisplay,
                    fallbackLabels: ["NEEDLE", "STROBE"]
                )
                AidaExtSegmentedControl(
                    viewModel: viewModel,
                    address: AidaExtParamAddr.tunerAccidentals,
                    fallbackLabels: ["#", "b"]
                )
            }

            Spacer(minLength: 4)

            // Display Arc (Needle) or Strobe Bar
            Group {
                if isStrobe {
                    strobeBarView(cents: cents, hasNote: hasNote, isLocked: isLocked, tint: tint, reduceMotion: reduceMotion)
                } else {
                    needleArcView(cents: cents, isLocked: hasNote, tint: tint, reduceMotion: reduceMotion)
                }
            }
            .frame(maxWidth: 340)
            .frame(height: 150)

            // High-Contrast Note Name + Readout
            VStack(spacing: 6) {
                HStack(alignment: .firstTextBaseline, spacing: 2) {
                    Text(noteParts.0)
                        .font(.system(size: 76, weight: .black))
                        .foregroundStyle(tint)
                    Text(noteParts.1)
                        .font(.system(size: 34, weight: .bold))
                        .foregroundStyle(tint.opacity(0.8))
                }
                .shadow(color: inTune ? AidaTheme.acidLimeFocus.opacity(0.45) : .clear, radius: 12)

                Text(
                    hasNote
                        ? String(format: "%+.1f ct · %.2f Hz%@", tel.tuner_cents, tel.tuner_freq_hz, inTune ? " · IN TUNE" : (isHolding ? " · HOLD" : ""))
                        : "Play a single string…"
                )
                .font(AidaTheme.monoReadoutFont(14, weight: .semibold))
                .foregroundStyle(tint)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(hasNote ? "Detected note \(noteParts.0)\(noteParts.1)" : "No note detected")
            .accessibilityValue(hasNote ? String(format: "%+.1f cents, %.1f Hertz%@", tel.tuner_cents, tel.tuner_freq_hz, inTune ? ", in tune" : "") : "Listening")

            Spacer(minLength: 4)

            // Reference A4 Quick Presets (432 / 440 / 442 Hz) & Fine Adjust
            HStack(spacing: 8) {
                ForEach([432.0, 440.0, 442.0], id: \.self) { hz in
                    let active = abs(Double(refA4) - hz) < 0.25
                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: Float(hz))
                        AidaHaptics.lightTap()
                    } label: {
                        Text("\(Int(hz)) Hz")
                            .font(AidaTheme.monoReadoutFont(12, weight: .bold))
                            .foregroundStyle(active ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenMuted)
                            .frame(maxWidth: .infinity, minHeight: 42)
                            .background(active ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(active ? AidaTheme.acidLimeFocus : AidaTheme.pillBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }

                HStack(spacing: 4) {
                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: max(415.0, refA4 - 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Image(systemName: "minus")
                            .frame(width: 38, height: 42)
                            .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Decrease reference pitch by 0.5 Hertz")

                    Button {
                        viewModel.setPlainValue(address: AidaExtParamAddr.tunerRefA4, plain: min(465.0, refA4 + 0.5))
                        AidaHaptics.lightTap()
                    } label: {
                        Image(systemName: "plus")
                            .frame(width: 38, height: 42)
                            .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Increase reference pitch by 0.5 Hertz")
                }
                .foregroundStyle(AidaTheme.silkscreenIvory)
            }

            // Mute Output Toggle
            Button {
                viewModel.toggleSwitch(address: AidaExtParamAddr.tunerMute)
                AidaHaptics.mediumImpact()
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: viewModel.isTunerMuted ? "speaker.slash.fill" : "speaker.wave.2.fill")
                    Text(viewModel.isTunerMuted ? "OUTPUT MUTED" : "MUTE OUTPUT")
                        .font(AidaTheme.silkscreenFont(13, weight: .bold))
                        .tracking(1.2)
                }
                .foregroundStyle(viewModel.isTunerMuted ? AidaTheme.muteRed : AidaTheme.silkscreenIvory)
                .frame(maxWidth: .infinity, minHeight: 50)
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
        .onChange(of: inTune) { _, newValue in
            if newValue && !wasInTuneLock {
                AidaHaptics.successLock()
            }
            wasInTuneLock = newValue
        }
    }

    private func needleArcView(cents: Double, isLocked: Bool, tint: Color, reduceMotion: Bool) -> some View {
        let clamped = min(max(cents, -50.0), 50.0)
        let angleDeg = isLocked ? clamped * 1.2 : 0.0

        return Canvas { context, size in
            let pivot = CGPoint(x: size.width * 0.5, y: size.height - 20)
            let radius = min(size.width * 0.42, size.height - 32)

            var track = Path()
            track.addArc(center: pivot, radius: radius, startAngle: .degrees(-155), endAngle: .degrees(-25), clockwise: false)
            context.stroke(track, with: .color(AidaTheme.barBorder), style: StrokeStyle(lineWidth: 10, lineCap: .round))

            var sweetSpot = Path()
            sweetSpot.addArc(center: pivot, radius: radius, startAngle: .degrees(-93), endAngle: .degrees(-87), clockwise: false)
            context.stroke(sweetSpot, with: .color(AidaTheme.acidLimeFocus.opacity(0.65)), style: StrokeStyle(lineWidth: 10, lineCap: .round))

            let rad = (angleDeg - 90.0) * .pi / 180.0
            let tip = CGPoint(x: pivot.x + CGFloat(cos(rad)) * (radius - 6), y: pivot.y + CGFloat(sin(rad)) * (radius - 6))
            var needle = Path()
            needle.move(to: pivot)
            needle.addLine(to: tip)
            context.stroke(needle, with: .color(tint), style: StrokeStyle(lineWidth: 4, lineCap: .round))

            let cap = CGRect(x: pivot.x - 8, y: pivot.y - 8, width: 16, height: 16)
            context.fill(Path(ellipseIn: cap), with: .color(AidaTheme.chainStripBg))
            context.stroke(Path(ellipseIn: cap), with: .color(tint), lineWidth: 2.5)
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.08), value: angleDeg)
    }

    private func strobeBarView(cents: Double, hasNote: Bool, isLocked: Bool, tint: Color, reduceMotion: Bool) -> some View {
        let clamped = min(max(cents, -50.0), 50.0)
        return VStack(spacing: 12) {
            TimelineView(.animation(minimumInterval: 1.0 / 60.0, paused: reduceMotion)) { ctx in
                let dt = min(max(ctx.date.timeIntervalSince(lastStrobeDate), 0.0), 0.05)
                let velocity = (isLocked && clamped.isFinite && abs(clamped) > 0.5) ? clamped * 0.06 : 0.0
                let raw = (strobePhase + velocity * dt).truncatingRemainder(dividingBy: 1.0)
                let phase = raw < 0 ? raw + 1.0 : raw
                let _ = DispatchQueue.main.async {
                    lastStrobeDate = ctx.date
                    strobePhase = phase
                }
                let bandColor = hasNote ? tint : AidaTheme.meterUnlit
                Canvas { context, size in
                    let inner = CGRect(x: 8, y: 8, width: max(size.width - 16, 20), height: max(size.height - 16, 20))
                    let upperH = inner.height * 0.48
                    let lowerH = inner.height * 0.30
                    let upperY = inner.minY
                    let lowerY = inner.minY + upperH + 6

                    let periodU = inner.width / 10.0
                    let shiftU = CGFloat(phase) * periodU
                    for k in -1...11 {
                        let x = inner.minX + CGFloat(k) * periodU + shiftU
                        let rect = CGRect(x: x, y: upperY, width: periodU * 0.56, height: upperH)
                        context.fill(Path(roundedRect: rect, cornerRadius: 3), with: .color(bandColor))
                    }

                    let periodL = inner.width / 20.0
                    let shiftL = CGFloat((phase * 2.0).truncatingRemainder(dividingBy: 1.0)) * periodL
                    for k in -1...21 {
                        let x = inner.minX + CGFloat(k) * periodL + shiftL
                        let rect = CGRect(x: x, y: lowerY, width: periodL * 0.52, height: lowerH)
                        context.fill(Path(roundedRect: rect, cornerRadius: 2), with: .color(bandColor.opacity(0.62)))
                    }
                }
                .clipped()
            }
            .frame(height: 92)
            .background(AidaTheme.chainStripBg, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))

            HStack {
                Text("-50 ct")
                Spacer()
                Text("0 ct")
                    .foregroundStyle(AidaTheme.acidLimeFocus)
                Spacer()
                Text("+50 ct")
            }
            .font(AidaTheme.monoReadoutFont(11))
            .foregroundStyle(AidaTheme.silkscreenMuted)
        }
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
