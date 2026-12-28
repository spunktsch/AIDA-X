import SwiftUI
import UIKit

/// Touch-optimized (`>= 64x94pt` standard hit target, or scaled `compactMode` for Landscape
/// faceplate & Comp 3 bays) two-tier cream-ivory Bakelite rotary knob (`knob-cream`) with
/// stationary world-space lighting, 11 radial ticks, `DialScaleStyle` numerals (`0` for
/// `.centerZero`; `0`, `5`, `10` for `.zeroToTen`), optional `warnAbove` amber safety arc
/// (Delay Feedback `> 100%`), optional outer sidechain key ring (Gate Threshold), vertical drag
/// with horizontal fine-adjust (`0.3x` when dragging horizontally `> 28pt`), double-tap reset,
/// and VoiceOver adjustable actions (`TICKET-011`, `TICKET-041`).
/// Zero-Copy GPU `CALayer` 9×9 Sprite Knob View (0.01 ms per frame, locked 120 fps).
/// Holds ONE GPU-resident `CGImage` texture (`knob-cream-strip.png`) and shifts only
/// `layer.contentsRect` inside `CATransaction.setDisableActions(true)` — zero frame re-uploads.
private struct AidaSpriteKnobLayerView: UIViewRepresentable {
    let sheet: CGImage
    let frameIndex: Int
    let cols: Int = 9
    let rows: Int = 9

    func makeUIView(context: Context) -> UIView {
        let view = UIView(frame: .zero)
        view.backgroundColor = .clear
        view.isOpaque = false
        view.isUserInteractionEnabled = false
        view.layer.contents = sheet
        view.layer.contentsGravity = .resizeAspect
        view.layer.magnificationFilter = .trilinear
        view.layer.minificationFilter = .trilinear
        applyFrame(to: view.layer, index: frameIndex)
        return view
    }

    func updateUIView(_ uiView: UIView, context: Context) {
        if (uiView.layer.contents as AnyObject?) !== (sheet as AnyObject) {
            uiView.layer.contents = sheet
        }
        applyFrame(to: uiView.layer, index: frameIndex)
    }

    private func applyFrame(to layer: CALayer, index: Int) {
        let clamped = min(cols * rows - 1, max(0, index))
        let col = clamped % cols
        let row = clamped / cols
        let invC = 1.0 / CGFloat(cols)
        let invR = 1.0 / CGFloat(rows)
        let rect = CGRect(
            x: CGFloat(col) * invC,
            y: CGFloat(row) * invR,
            width: invC,
            height: invR
        )
        if layer.contentsRect != rect {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.contentsRect = rect
            CATransaction.commit()
        }
    }
}

/// Visual hardware style for [`AidaTouchRotaryKnob`]:
/// - `.creamBakelite`: 64-frame 7-fold photometric cream Bakelite filmstrip (Amp Head faceplate ONLY).
/// - `.darkNeon`: Dark machined hardware cap with 270° neon value arc & neon pointer tip (all FX bays, Fine-Tune, Drum Bus).
public enum AidaKnobVisualStyle: Sendable {
    case darkNeon
    case creamBakelite
}

public struct AidaTouchRotaryKnob: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    let scaleStyle: AidaDialScaleStyle
    var dialSize: CGFloat = 62.0
    var accentColor: Color = AidaTheme.acidLime
    var warnAbove: Float? = nil
    var keyRingNormalized: Double? = nil
    var compactMode: Bool = false
    var tooltipOnlyReadout: Bool = false
    var hideBottomLabel: Bool = false
    var style: AidaKnobVisualStyle = .darkNeon

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dragStartNormalized: Double?
    @State private var isDragging: Bool = false

    public init(
        viewModel: AidaViewModel,
        addr: AidaParamAddr,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.acidLime,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil,
        compactMode: Bool = false,
        tooltipOnlyReadout: Bool = false,
        hideBottomLabel: Bool = false,
        style: AidaKnobVisualStyle = .darkNeon
    ) {
        self.viewModel = viewModel
        self.address = addr.rawValue
        self.label = label
        self.scaleStyle = scaleStyle
        self.dialSize = dialSize
        self.accentColor = accentColor
        self.warnAbove = warnAbove
        self.keyRingNormalized = keyRingNormalized
        self.compactMode = compactMode
        self.tooltipOnlyReadout = tooltipOnlyReadout
        self.hideBottomLabel = hideBottomLabel
        self.style = style
    }

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.acidLime,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil,
        compactMode: Bool = false,
        tooltipOnlyReadout: Bool = false,
        hideBottomLabel: Bool = false,
        style: AidaKnobVisualStyle = .darkNeon
    ) {
        self.viewModel = viewModel
        self.address = address
        self.label = label
        self.scaleStyle = scaleStyle
        self.dialSize = dialSize
        self.accentColor = accentColor
        self.warnAbove = warnAbove
        self.keyRingNormalized = keyRingNormalized
        self.compactMode = compactMode
        self.tooltipOnlyReadout = tooltipOnlyReadout
        self.hideBottomLabel = hideBottomLabel
        self.style = style
    }

    public var body: some View {
        let locked = viewModel.isLocked(address: address)
        let bypassed = viewModel.isGlobalBypassed
        let plain = viewModel.plainValue(address: address)
        let isWarning = warnAbove.map { plain > $0 } ?? false
        let effectiveAccent: Color = isWarning ? AidaTheme.warnAmber : accentColor
        let norm = viewModel.normalizedValue(address: address)
        let angleDegrees = -135.0 + norm * 270.0
        let canvasSide = dialSize * 1.32
        let labelFontSize: CGFloat = compactMode
            ? (dialSize < 30 ? max(dialSize * 0.28, 6.5) : max(min(dialSize * 0.19, 11.0), 9.0))
            : 11.0
        let readoutFontSize: CGFloat = compactMode
            ? (dialSize < 30 ? max(dialSize * 0.26, 6.5) : max(min(dialSize * 0.18, 11.0), 9.0))
            : 11.0

        VStack(spacing: compactMode ? 1.5 : 3) {
            ZStack {
                if style == .creamBakelite {
                    // 11 radial silkscreened ticks illuminating up to `norm` + optional key ring / warn arc / scale numerals
                    Canvas { context, size in
                        let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
                        let unit = size.width / 96.0

                        if let keyNorm = keyRingNormalized {
                            let clamped = min(max(keyNorm, 0.0), 1.0)
                            if clamped > 0.01 {
                                var keyPath = Path()
                                keyPath.addArc(
                                    center: center,
                                    radius: 43.0 * unit,
                                    startAngle: .degrees(-225.0),
                                    endAngle: .degrees(-225.0 + clamped * 270.0),
                                    clockwise: false
                                )
                                context.stroke(
                                    keyPath,
                                    with: .color(AidaTheme.acidLimeFocus.opacity(0.85)),
                                    style: StrokeStyle(lineWidth: 2.2, lineCap: .round)
                                )
                            }
                        }

                        if let warnThresh = warnAbove,
                           let spec = viewModel.specsByAddress[address],
                           spec.maxValue > spec.minValue {
                            let warnNorm = min(max(Double((warnThresh - spec.minValue) / (spec.maxValue - spec.minValue)), 0.0), 1.0)
                            if warnNorm < 0.999 {
                                var warnPath = Path()
                                warnPath.addArc(
                                    center: center,
                                    radius: 42.2 * unit,
                                    startAngle: .degrees(-225.0 + warnNorm * 270.0),
                                    endAngle: .degrees(45.0),
                                    clockwise: false
                                )
                                context.stroke(
                                    warnPath,
                                    with: .color(AidaTheme.warnAmber.opacity(isWarning ? 1.0 : 0.45)),
                                    style: StrokeStyle(lineWidth: isWarning ? 2.6 : 1.8, lineCap: .round)
                                )
                            }
                        }

                        for i in 0...10 {
                            let tickNorm = Double(i) / 10.0
                            let deg = -135.0 + tickNorm * 270.0
                            let rad = (deg - 90.0) * .pi / 180.0
                            let isMajor = (i % 5 == 0)
                            let rIn = 33.0 * unit
                            let rOut = (isMajor ? 39.2 : 36.6) * unit
                            let p1 = CGPoint(
                                x: center.x + CGFloat(cos(rad)) * rIn,
                                y: center.y + CGFloat(sin(rad)) * rIn
                            )
                            let p2 = CGPoint(
                                x: center.x + CGFloat(cos(rad)) * rOut,
                                y: center.y + CGFloat(sin(rad)) * rOut
                            )
                            var path = Path()
                            path.move(to: p1)
                            path.addLine(to: p2)

                            let isLit = !locked && !bypassed && (norm + 1e-4 >= tickNorm)
                            let color: Color = isLit
                                ? effectiveAccent
                                : (isMajor ? AidaTheme.silkscreenBrass : AidaTheme.dialTickMinor)
                            context.stroke(
                                path,
                                with: .color(color),
                                lineWidth: isMajor ? max(1.4 * unit, 1.1) : max(1.0 * unit, 0.9)
                            )
                        }

                        // Silkscreened scale numerals matching Rust `draw_knob_silkscreen_scale`
                        let numColor = locked ? AidaTheme.knobLocked : AidaTheme.dialNumeralStroke
                        let numSize = max(7.6 * unit, dialSize < 30 ? 5.5 : 7.0)
                        let numRadius = 45.2 * unit

                        func drawScaleNumeral(_ text: String, deg: Double) {
                            let rad = (deg - 90.0) * .pi / 180.0
                            let pt = CGPoint(
                                x: center.x + CGFloat(cos(rad)) * numRadius,
                                y: center.y + CGFloat(sin(rad)) * numRadius
                            )
                            let resolved = context.resolve(
                                Text(text)
                                    .font(.system(size: numSize, weight: .semibold, design: .monospaced))
                                    .foregroundColor(numColor)
                            )
                            context.draw(resolved, at: pt, anchor: .center)
                        }

                        switch scaleStyle {
                        case .centerZero:
                            drawScaleNumeral("0", deg: 0.0)
                        case .zeroToTen:
                            drawScaleNumeral("0", deg: -135.0)
                            drawScaleNumeral("5", deg: 0.0)
                            drawScaleNumeral("10", deg: 135.0)
                        case .ticksOnly:
                            break
                        }
                    }
                    .frame(width: canvasSide, height: canvasSide)

                    // Stationary dark recessed hardware collar (`#120F0A`)
                    Circle()
                        .fill(Color(red: 0x12 / 255.0, green: 0x0F / 255.0, blue: 0x0A / 255.0))
                        .frame(width: dialSize * 0.76, height: dialSize * 0.76)

                    // 81-frame (9×9, 256×256/frame) GPU-resident CALayer.contentsRect sprite sheet
                    // (0.01 ms/frame, locked 120 fps, stationary studio lighting & 2-stage cast shadow)
                    if let spriteSheet = AidaTheme.knobSpriteSheet() {
                        let frameIndex = min(80, max(0, Int((min(max(norm, 0.0), 1.0) * 80.0).rounded())))
                        AidaSpriteKnobLayerView(sheet: spriteSheet, frameIndex: frameIndex)
                            .frame(width: dialSize, height: dialSize)
                            .saturation(locked ? 0.25 : 1.0)
                            .opacity(locked ? 0.45 : 1.0)
                    } else {
                        Image(uiImage: AidaTheme.plateUIImage(.knobCream))
                            .resizable()
                            .interpolation(.high)
                            .antialiased(true)
                            .frame(width: dialSize, height: dialSize)
                            .rotationEffect(.degrees(angleDegrees))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.04), value: angleDegrees)
                            .saturation(locked ? 0.25 : 1.0)
                            .opacity(locked ? 0.45 : 1.0)
                    }
                } else {
                    // Dark machined TONEX-style knob with 270° neon value arc & neon pointer tip
                    // (matches Desktop `paint_tonex_arc_knob` across Gate, Delay, Reverb, Fine-Tune & Drum Bus)
                    Canvas { context, size in
                        let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
                        let r = min(size.width, size.height) * 0.37
                        let arcR = r + max(dialSize * 0.06, 2.8)
                        let arcW: CGFloat = compactMode ? 2.4 : 3.0
                        let startDeg = -225.0
                        let clampedNorm = min(max(norm, 0.0), 1.0)

                        // Optional outer sidechain key ring (Noise Gate Threshold)
                        if let keyNorm = keyRingNormalized {
                            let clampedKey = min(max(keyNorm, 0.0), 1.0)
                            if clampedKey > 0.01 {
                                var keyPath = Path()
                                keyPath.addArc(
                                    center: center,
                                    radius: arcR + 4.0,
                                    startAngle: .degrees(startDeg),
                                    endAngle: .degrees(startDeg + clampedKey * 270.0),
                                    clockwise: false
                                )
                                context.stroke(
                                    keyPath,
                                    with: .color(AidaTheme.acidLimeFocus.opacity(0.85)),
                                    style: StrokeStyle(lineWidth: 2.0, lineCap: .round)
                                )
                            }
                        }

                        // Recessed dark bezel well (`#111110`)
                        let wellRect = CGRect(
                            x: center.x - (arcR + 1.8),
                            y: center.y - (arcR + 1.8),
                            width: (arcR + 1.8) * 2.0,
                            height: (arcR + 1.8) * 2.0
                        )
                        context.fill(
                            Path(ellipseIn: wellRect),
                            with: .color(Color(red: 0x11 / 255.0, green: 0x11 / 255.0, blue: 0x10 / 255.0))
                        )

                        // 270° background track (`#30302C`)
                        var trackPath = Path()
                        trackPath.addArc(
                            center: center,
                            radius: arcR,
                            startAngle: .degrees(startDeg),
                            endAngle: .degrees(45.0),
                            clockwise: false
                        )
                        context.stroke(
                            trackPath,
                            with: .color(Color(red: 0x30 / 255.0, green: 0x30 / 255.0, blue: 0x2C / 255.0)),
                            style: StrokeStyle(lineWidth: arcW, lineCap: .round)
                        )

                        // Optional amber warning zone (Delay Feedback > 100%)
                        if let warnThresh = warnAbove,
                           let spec = viewModel.specsByAddress[address],
                           spec.maxValue > spec.minValue {
                            let warnNorm = min(max(Double((warnThresh - spec.minValue) / (spec.maxValue - spec.minValue)), 0.0), 1.0)
                            if warnNorm < 0.999 {
                                var warnPath = Path()
                                warnPath.addArc(
                                    center: center,
                                    radius: arcR,
                                    startAngle: .degrees(startDeg + warnNorm * 270.0),
                                    endAngle: .degrees(45.0),
                                    clockwise: false
                                )
                                context.stroke(
                                    warnPath,
                                    with: .color(AidaTheme.warnAmber.opacity(isWarning ? 0.95 : 0.35)),
                                    style: StrokeStyle(lineWidth: arcW, lineCap: .round)
                                )
                            }
                        }

                        // Active neon value arc
                        if !locked && clampedNorm > 0.005 {
                            var valPath = Path()
                            valPath.addArc(
                                center: center,
                                radius: arcR,
                                startAngle: .degrees(startDeg),
                                endAngle: .degrees(startDeg + clampedNorm * 270.0),
                                clockwise: false
                            )
                            context.stroke(
                                valPath,
                                with: .color(bypassed ? AidaTheme.knobLocked : effectiveAccent),
                                style: StrokeStyle(lineWidth: arcW, lineCap: .round)
                            )
                        }

                        // Machined dark hardware cap (`#252522`) + outer bevel stroke (`#3D3D38`)
                        let capR = max(r - 1.2, 6.0)
                        let capRect = CGRect(
                            x: center.x - capR,
                            y: center.y - capR,
                            width: capR * 2.0,
                            height: capR * 2.0
                        )
                        context.fill(
                            Path(ellipseIn: capRect),
                            with: .color(Color(red: 0x25 / 255.0, green: 0x25 / 255.0, blue: 0x22 / 255.0))
                        )
                        context.stroke(
                            Path(ellipseIn: capRect),
                            with: .color(isDragging ? effectiveAccent : Color(red: 0x3D / 255.0, green: 0x3D / 255.0, blue: 0x38 / 255.0)),
                            lineWidth: 1.2
                        )

                        // Inner machined dish (`#1F1F1C`)
                        let innerR = max(capR - 4.0, 4.0)
                        let innerRect = CGRect(
                            x: center.x - innerR,
                            y: center.y - innerR,
                            width: innerR * 2.0,
                            height: innerR * 2.0
                        )
                        context.fill(
                            Path(ellipseIn: innerRect),
                            with: .color(Color(red: 0x1F / 255.0, green: 0x1F / 255.0, blue: 0x1C / 255.0))
                        )

                        // Crisp pointer line + glowing neon tip
                        let ptrRad = (startDeg + clampedNorm * 270.0) * .pi / 180.0
                        let pStart = CGPoint(
                            x: center.x + CGFloat(cos(ptrRad)) * (capR * 0.24),
                            y: center.y + CGFloat(sin(ptrRad)) * (capR * 0.24)
                        )
                        let pMid = CGPoint(
                            x: center.x + CGFloat(cos(ptrRad)) * (capR * 0.56),
                            y: center.y + CGFloat(sin(ptrRad)) * (capR * 0.56)
                        )
                        let pEnd = CGPoint(
                            x: center.x + CGFloat(cos(ptrRad)) * (capR * 0.84),
                            y: center.y + CGFloat(sin(ptrRad)) * (capR * 0.84)
                        )
                        var stemPath = Path()
                        stemPath.move(to: pStart)
                        stemPath.addLine(to: pMid)
                        context.stroke(
                            stemPath,
                            with: .color(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory.opacity(0.85)),
                            style: StrokeStyle(lineWidth: compactMode ? 2.0 : 2.4, lineCap: .round)
                        )

                        var tipPath = Path()
                        tipPath.move(to: pMid)
                        tipPath.addLine(to: pEnd)
                        context.stroke(
                            tipPath,
                            with: .color(locked || bypassed ? AidaTheme.knobLocked : effectiveAccent),
                            style: StrokeStyle(lineWidth: compactMode ? 2.4 : 2.8, lineCap: .round)
                        )
                    }
                    .frame(width: canvasSide, height: canvasSide)
                    .opacity(locked ? 0.55 : 1.0)
                }
            }
            .frame(
                width: compactMode ? canvasSide : max(canvasSide, 60),
                height: compactMode ? dialSize * 1.18 : max(dialSize * 1.24, 58)
            )
            .overlay(alignment: .top) {
                if tooltipOnlyReadout && isDragging && !locked {
                    Text(viewModel.formattedReadout(address: address))
                        .font(AidaTheme.compactMonoFont(10.5, weight: .bold))
                        .foregroundStyle(AidaTheme.acidLimeBright)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(Color(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0), in: Capsule())
                        .overlay(Capsule().strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1.1))
                        .shadow(color: .black.opacity(0.65), radius: 4, x: 0, y: 2)
                        .fixedSize()
                        .offset(y: -22)
                        .allowsHitTesting(false)
                }
            }

            if !hideBottomLabel {
                Text(label)
                    .font(compactMode
                        ? AidaTheme.compactSilkscreenFont(labelFontSize, weight: .bold)
                        : AidaTheme.silkscreenFont(labelFontSize, weight: .bold))
                    .foregroundStyle(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }

            if !tooltipOnlyReadout {
                Text(viewModel.formattedReadout(address: address))
                    .font(compactMode
                        ? AidaTheme.compactMonoFont(readoutFontSize)
                        : AidaTheme.monoReadoutFont(readoutFontSize))
                    .foregroundStyle(
                        locked
                            ? AidaTheme.knobLocked
                            : (isWarning
                                ? AidaTheme.warnAmber
                                : (isDragging ? AidaTheme.acidLimeBright : AidaTheme.silkscreenBrass))
                    )
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
        }
        .frame(
            minWidth: compactMode ? (dialSize < 30 ? max(dialSize * 0.95, 34) : max(dialSize * 1.05, 42)) : 64,
            minHeight: hideBottomLabel
                ? max(dialSize * 1.15, 38)
                : (compactMode ? (dialSize < 30 ? max(dialSize * 1.35, 44) : max(dialSize * 1.45, 58)) : 92)
        )
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 1)
                .onChanged { value in
                    guard !locked else { return }
                    isDragging = true
                    let base = dragStartNormalized ?? viewModel.normalizedValue(address: address)
                    if dragStartNormalized == nil {
                        dragStartNormalized = base
                    }
                    let fineScale = abs(value.translation.width) > 28.0 ? 0.30 : 1.0
                    let delta = Double(-value.translation.height / 140.0) * fineScale
                    viewModel.setNormalizedValue(address: address, normalized: base + delta)
                }
                .onEnded { _ in
                    dragStartNormalized = nil
                    isDragging = false
                }
        )
        .onTapGesture(count: 2) {
            guard !locked else { return }
            AidaHaptics.lightTap()
            viewModel.resetToDefault(address: address)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(label))
        .accessibilityValue(Text(viewModel.formattedReadout(address: address)))
        .accessibilityHint(Text(locked ? "Locked by current model" : "Swipe up or down to adjust, double-tap to reset"))
        .accessibilityAdjustableAction { direction in
            guard !locked else { return }
            let step = 0.05
            switch direction {
            case .increment:
                viewModel.setNormalizedValue(address: address, normalized: norm + step)
            case .decrement:
                viewModel.setNormalizedValue(address: address, normalized: norm - step)
            @unknown default:
                break
            }
        }
    }
}

// MARK: - Reusable Comp 3 Hardware & Studio Chrome Widgets

/// Exact vertical UV 3-slice hardware plate renderer matching `crates/aidadx_ui/src/widgets.rs::paint_textured_rect_uv`.
/// Keeps the handle/tolex, baffle mosaic (`AX`), and bronze faceplate crisp at 1:1 natural
/// ratios across any `AidaStageLayout` viewport aspect.
public struct AidaComp3ThreeSlicePlate: View {
    let plate: AidaTheme.HardwarePlate
    let topUVEnd: CGFloat
    let bottomUVStart: CGFloat
    let topSliceHeight: CGFloat
    let bottomSliceHeight: CGFloat
    var midUVStart: CGFloat? = nil
    var midUVEnd: CGFloat? = nil
    var bottomUVEnd: CGFloat = 1.0
    var topUVStart: CGFloat = 0.0

    public init(
        plate: AidaTheme.HardwarePlate,
        topUVStart: CGFloat = 0.0,
        topUVEnd: CGFloat,
        midUVStart: CGFloat? = nil,
        midUVEnd: CGFloat? = nil,
        bottomUVStart: CGFloat,
        bottomUVEnd: CGFloat = 1.0,
        topSliceHeight: CGFloat,
        bottomSliceHeight: CGFloat
    ) {
        self.plate = plate
        self.topUVStart = topUVStart
        self.topUVEnd = topUVEnd
        self.midUVStart = midUVStart
        self.midUVEnd = midUVEnd
        self.bottomUVStart = bottomUVStart
        self.bottomUVEnd = bottomUVEnd
        self.topSliceHeight = topSliceHeight
        self.bottomSliceHeight = bottomSliceHeight
    }

    public var body: some View {
        let baseImg = AidaTheme.plateUIImage(plate)
        let mStart = midUVStart ?? topUVEnd
        let mEnd = midUVEnd ?? bottomUVStart

        GeometryReader { geo in
            let w = max(geo.size.width, 1)
            let h = max(geo.size.height, 1)
            let topH = min(max(topSliceHeight, 0), h)
            let botH = min(max(bottomSliceHeight, 0), max(h - topH, 0))
            let midH = max(h - topH - botH, 0)

            VStack(spacing: 0) {
                if topH > 0, let slice = Self.croppedSlice(from: baseImg, uvTop: topUVStart, uvBottom: topUVEnd) {
                    Image(uiImage: slice)
                        .resizable()
                        .interpolation(.high)
                        .frame(width: w, height: topH)
                }
                if midH > 0, let slice = Self.croppedSlice(from: baseImg, uvTop: mStart, uvBottom: mEnd) {
                    Image(uiImage: slice)
                        .resizable()
                        .interpolation(.high)
                        .frame(width: w, height: midH)
                }
                if botH > 0, let slice = Self.croppedSlice(from: baseImg, uvTop: bottomUVStart, uvBottom: bottomUVEnd) {
                    Image(uiImage: slice)
                        .resizable()
                        .interpolation(.high)
                        .frame(width: w, height: botH)
                }
            }
        }
        .allowsHitTesting(false)
    }

    private static let cacheLock = NSLock()
    nonisolated(unsafe) private static var sliceCache: [String: UIImage] = [:]

    private static func croppedSlice(from image: UIImage, uvTop: CGFloat, uvBottom: CGFloat) -> UIImage? {
        guard let cg = image.cgImage else { return image }
        let key = "\(cg.hashValue)_\(String(format: "%.5f_%.5f", uvTop, uvBottom))"
        cacheLock.lock()
        if let hit = sliceCache[key] {
            cacheLock.unlock()
            return hit
        }
        cacheLock.unlock()

        let imgW = CGFloat(cg.width)
        let imgH = CGFloat(cg.height)
        let y0 = max(min(uvTop, 1.0), 0.0) * imgH
        let y1 = max(min(uvBottom, 1.0), 0.0) * imgH
        let sliceH = max(y1 - y0, 1.0)
        let cropRect = CGRect(x: 0, y: y0, width: imgW, height: sliceH).integral
        guard let sub = cg.cropping(to: cropRect) else { return image }
        let result = UIImage(cgImage: sub, scale: image.scale, orientation: image.imageOrientation)

        cacheLock.lock()
        sliceCache[key] = result
        cacheLock.unlock()
        return result
    }
}

/// Comp 3 Landscape 3D Acid-Lime vertical pill toggle switch (`ON/BYP`, `PRE/POST`, `PEAK/BP`)
/// matching the Desktop sculpted 3D green rocker pill (recessed dark bezel, glossy Acid-Lime
/// track, 3D dark-emerald dome thumb cap; dimmed olive when bypassed).
public struct AidaComp3BatSwitch: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let topPoleLabel: String
    let bottomPoleLabel: String
    var invertUpPole: Bool = false
    var switchSize: CGFloat = 46.0
    var fontSize: CGFloat = 10.5
    var minHitWidth: CGFloat = 36.0
    var minHitHeight: CGFloat = 56.0
    var showPoleLabels: Bool = true

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        topPoleLabel: String,
        bottomPoleLabel: String,
        invertUpPole: Bool = false,
        switchSize: CGFloat = 46.0,
        fontSize: CGFloat = 10.5,
        minHitWidth: CGFloat = 36.0,
        minHitHeight: CGFloat = 56.0,
        showPoleLabels: Bool = true
    ) {
        self.viewModel = viewModel
        self.address = address
        self.topPoleLabel = topPoleLabel
        self.bottomPoleLabel = bottomPoleLabel
        self.invertUpPole = invertUpPole
        self.switchSize = switchSize
        self.fontSize = fontSize
        self.minHitWidth = minHitWidth
        self.minHitHeight = minHitHeight
        self.showPoleLabels = showPoleLabels
    }

    public var body: some View {
        let rawHigh = viewModel.plainValue(address: address) > 0.5
        let isUp = invertUpPole ? rawHigh : !rawHigh
        let isBypassSwitch = (address == AidaParamAddr.globalBypass.rawValue
            || address == AidaParamAddr.netBypass.rawValue)
        let isOnOffSwitch = isBypassSwitch || (address == AidaParamAddr.dcBlocker.rawValue)
        let isEqSwitch = (address == AidaParamAddr.eqPos.rawValue
            || address == AidaParamAddr.mType.rawValue)
        let trackLit = !viewModel.isGlobalBypassed
            && !(isOnOffSwitch && !isUp)
            && !(isEqSwitch && viewModel.isBlockBypassed(.eq))

        let pillH = max(switchSize, 28.0)
        let pillW = max(pillH * 0.46, 15.0)
        let innerW = max(pillW - 5.0, 10.0)
        let innerH = max(pillH - 5.0, 20.0)
        let thumbD = max(innerW - 2.0, 8.0)
        let travelY = (innerH - thumbD) * 0.5 - 1.5

        Button {
            AidaHaptics.lightTap()
            viewModel.toggleSwitch(address: address)
        } label: {
            VStack(spacing: 3) {
                if showPoleLabels {
                    Text(topPoleLabel)
                        .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                        .foregroundStyle(isUp ? (isBypassSwitch && !viewModel.isGlobalBypassed ? AidaTheme.acidLimeFocus : AidaTheme.silkscreenIvory) : AidaTheme.silkscreenMuted)
                        .lineLimit(1)
                }

                // 3D Recessed Bezel + Glossy Acid-Lime Track + Sculpted Dark-Emerald Dome Thumb
                ZStack {
                    // Outer recessed dark metallic housing
                    Capsule()
                        .fill(
                            LinearGradient(
                                colors: [
                                    Color(red: 0x0A / 255.0, green: 0x0B / 255.0, blue: 0x09 / 255.0),
                                    Color(red: 0x1D / 255.0, green: 0x1F / 255.0, blue: 0x1A / 255.0)
                                ],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                        .overlay(
                            Capsule()
                                .strokeBorder(
                                    LinearGradient(
                                        colors: [Color.black.opacity(0.85), Color.white.opacity(0.18)],
                                        startPoint: .top,
                                        endPoint: .bottom
                                    ),
                                    lineWidth: 1.2
                                )
                        )
                        .frame(width: pillW, height: pillH)
                        .shadow(color: .black.opacity(0.75), radius: 3, x: 0, y: 2)

                    // Glossy Acid-Lime vertical track (or dimmed olive when BYP)
                    Capsule()
                        .fill(
                            LinearGradient(
                                colors: trackLit
                                    ? [
                                        Color(red: 0xB8 / 255.0, green: 0xFF / 255.0, blue: 0x14 / 255.0),
                                        Color(red: 0x7A / 255.0, green: 0xC8 / 255.0, blue: 0x02 / 255.0),
                                        Color(red: 0x4E / 255.0, green: 0x86 / 255.0, blue: 0x00 / 255.0)
                                    ]
                                    : [
                                        Color(red: 0x3D / 255.0, green: 0x4E / 255.0, blue: 0x1B / 255.0),
                                        Color(red: 0x26 / 255.0, green: 0x31 / 255.0, blue: 0x10 / 255.0)
                                    ],
                                startPoint: .leading,
                                endPoint: .trailing
                            )
                        )
                        .overlay(
                            Capsule()
                                .strokeBorder(
                                    trackLit ? Color.white.opacity(0.32) : Color.black.opacity(0.45),
                                    lineWidth: 0.8
                                )
                        )
                        .frame(width: innerW, height: innerH)
                        .shadow(color: trackLit ? AidaTheme.acidLimeFocus.opacity(0.28) : .clear, radius: 4, x: 0, y: 0)

                    // Sculpted 3D Dark-Emerald Dome Thumb Cap
                    Circle()
                        .fill(
                            RadialGradient(
                                colors: [
                                    Color(red: 0x3F / 255.0, green: 0x5E / 255.0, blue: 0x1D / 255.0),
                                    Color(red: 0x16 / 255.0, green: 0x23 / 255.0, blue: 0x0B / 255.0),
                                    Color(red: 0x0A / 255.0, green: 0x10 / 255.0, blue: 0x05 / 255.0)
                                ],
                                center: .init(x: 0.35, y: 0.28),
                                startRadius: 0.5,
                                endRadius: thumbD * 0.65
                            )
                        )
                        .overlay(
                            Circle()
                                .strokeBorder(
                                    LinearGradient(
                                        colors: [Color.white.opacity(0.42), Color.black.opacity(0.65)],
                                        startPoint: .topLeading,
                                        endPoint: .bottomTrailing
                                    ),
                                    lineWidth: 1.0
                                )
                        )
                        .frame(width: thumbD, height: thumbD)
                        .shadow(color: .black.opacity(0.65), radius: 2, x: 0, y: 1.5)
                        .offset(y: isUp ? -travelY : travelY)
                }

                if showPoleLabels {
                    Text(bottomPoleLabel)
                        .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                        .foregroundStyle(!isUp ? (isBypassSwitch ? AidaTheme.meterRed : AidaTheme.silkscreenIvory) : AidaTheme.silkscreenMuted)
                        .lineLimit(1)
                }
            }
            .frame(minWidth: minHitWidth, minHeight: minHitHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(topPoleLabel) / \(bottomPoleLabel) Switch")
        .accessibilityValue(isUp ? topPoleLabel : bottomPoleLabel)
    }
}

/// Comp 3 faceted emerald crystal pilot jewel (`pilot-jewel-lamp` <-> `pilot-jewel-off`).
/// Defaults to indicator-only (`isInteractive: false`, matching Rust F2 where `ON/BYP` toggles bypass).
public struct AidaComp3PilotJewel: View {
    @ObservedObject var viewModel: AidaViewModel
    var size: CGFloat = 44.0
    var isInteractive: Bool = false

    public init(viewModel: AidaViewModel, size: CGFloat = 44.0, isInteractive: Bool = false) {
        self.viewModel = viewModel
        self.size = size
        self.isInteractive = isInteractive
    }

    public var body: some View {
        let active = !viewModel.isGlobalBypassed
        let jewel = Image(uiImage: AidaTheme.plateUIImage(active ? .pilotJewelLamp : .pilotJewelOff))
            .resizable()
            .interpolation(.high)
            .frame(width: size, height: size)
            .clipShape(Circle())
            .shadow(color: .black.opacity(0.65), radius: 3, x: 0, y: 2)

        if isInteractive {
            Button {
                AidaHaptics.mediumImpact()
                viewModel.toggleSwitch(.globalBypass)
            } label: {
                jewel.frame(minWidth: max(size, 44), minHeight: max(size, 44))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Amp Power Pilot Lamp")
            .accessibilityValue(active ? "Active" : "Bypassed")
        } else {
            jewel
                .accessibilityLabel("Amp Power Indicator")
                .accessibilityValue(active ? "On" : "Bypassed")
        }
    }
}

/// Comp 3 Zone 4 `FINE-TUNE` continuous horizontal trim slider (`BFREQ`, `MFREQ`, `MID Q`,
/// `TFREQ`, `ANTI-ALIAS`) with `#10100E` well, `#9EF902` active fill, `#DBD8CE` thumb,
/// double-tap reset, horizontal drag, and tabular monospace readout.
public struct AidaComp3TrimSlider: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    var trackWidth: CGFloat = 58.0
    var fontSize: CGFloat = 10.5
    var compact: Bool = false

    @State private var dragStartNorm: Double?

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        trackWidth: CGFloat = 58.0,
        fontSize: CGFloat = 10.5,
        compact: Bool = false
    ) {
        self.viewModel = viewModel
        self.address = address
        self.label = label
        self.trackWidth = trackWidth
        self.fontSize = fontSize
        self.compact = compact
    }

    public init(
        viewModel: AidaViewModel,
        addr: AidaParamAddr,
        label: String,
        trackWidth: CGFloat = 58.0,
        fontSize: CGFloat = 10.5,
        compact: Bool = false
    ) {
        self.init(
            viewModel: viewModel,
            address: addr.rawValue,
            label: label,
            trackWidth: trackWidth,
            fontSize: fontSize,
            compact: compact
        )
    }

    public var body: some View {
        let norm = min(max(viewModel.normalizedValue(address: address), 0.0), 1.0)
        let readout = viewModel.formattedReadout(address: address)

        HStack(spacing: compact ? 2.5 : 5) {
            Text(label)
                .font(compact
                    ? AidaTheme.compactSilkscreenFont(fontSize, weight: .bold)
                    : AidaTheme.silkscreenFont(fontSize, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
                .fixedSize(horizontal: true, vertical: false)
                .layoutPriority(1)

            GeometryReader { geo in
                let w = max(geo.size.width, 1)
                let thumbW: CGFloat = compact ? 6 : 8
                let trackH: CGFloat = compact ? 5 : 6
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(AidaTheme.meterWell)
                        .frame(width: w, height: trackH)
                        .overlay(Capsule().strokeBorder(AidaTheme.barBorder, lineWidth: 0.8))

                    Capsule()
                        .fill(AidaTheme.acidLimeFocus)
                        .frame(width: max(CGFloat(norm) * w, 2), height: trackH)

                    RoundedRectangle(cornerRadius: 2)
                        .fill(AidaTheme.silkscreenIvory)
                        .frame(width: thumbW, height: compact ? 12 : 14)
                        .offset(x: CGFloat(norm) * max(w - thumbW, 1))
                        .shadow(color: .black.opacity(0.45), radius: 1.5, x: 0, y: 1)
                }
                .frame(width: w, height: geo.size.height)
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { val in
                            let localX = min(max(val.location.x / max(w, 1), 0.0), 1.0)
                            if dragStartNorm == nil {
                                dragStartNorm = localX
                            }
                            viewModel.setNormalizedValue(address: address, normalized: Double(localX))
                        }
                        .onEnded { _ in
                            dragStartNorm = nil
                        }
                )
            }
            .frame(minWidth: compact ? 24 : 36, idealWidth: trackWidth, maxWidth: trackWidth)
            .frame(height: compact ? 24 : 28)
            .onTapGesture(count: 2) {
                viewModel.resetToDefault(address: address)
            }

            Text(readout)
                .font(compact
                    ? AidaTheme.compactMonoFont(fontSize)
                    : AidaTheme.monoReadoutFont(fontSize))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
                .fixedSize(horizontal: true, vertical: false)
                .frame(minWidth: compact ? 30 : 42, alignment: .leading)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(label))
        .accessibilityValue(Text(readout))
        .accessibilityAdjustableAction { dir in
            switch dir {
            case .increment:
                viewModel.setNormalizedValue(address: address, normalized: norm + 0.05)
            case .decrement:
                viewModel.setNormalizedValue(address: address, normalized: norm - 0.05)
            @unknown default:
                break
            }
        }
    }
}

/// Comp 3 Zone 2 dual-channel L/R 12-segment peak meter pill (`IN` / `OUT`) matching
/// `crates/aidadx_ui/src/widgets.rs::AidaMeter`.
public struct AidaComp3SegmentedMeter: View {
    public let tag: String
    public let dbText: String
    public let normalizedLevel: Float
    public let colorCode: UInt8
    public let ledOnLeft: Bool
    public var compact: Bool = false
    public var showDbText: Bool = true

    public init(
        tag: String,
        dbText: String,
        normalizedLevel: Float,
        colorCode: UInt8 = 0,
        ledOnLeft: Bool = true,
        compact: Bool = false,
        showDbText: Bool = true
    ) {
        self.tag = tag
        self.dbText = dbText
        self.normalizedLevel = normalizedLevel
        self.colorCode = colorCode
        self.ledOnLeft = ledOnLeft
        self.compact = compact
        self.showDbText = showDbText
    }

    private var ledDotColor: Color {
        switch colorCode {
        case 2: return AidaTheme.meterRed
        case 1: return AidaTheme.meterYellow
        default: return normalizedLevel > 0.01 ? AidaTheme.meterGreen : AidaTheme.meterUnlit
        }
    }

    public var body: some View {
        let clamped = min(max(normalizedLevel, 0.0), 1.0)
        let litL = min(Int((clamped * 12.0).rounded()), 12)
        let litR = min(max(Int((clamped * 12.0 - (clamped > 0.15 ? 0.35 : 0.0)).rounded()), 0), 12)
        let segW: CGFloat = compact ? 1.3 : 2.3
        let segGap: CGFloat = compact ? 0.8 : 1.2
        let segH: CGFloat = compact ? 3.0 : 4.0
        let dotSize: CGFloat = compact ? 4.0 : 6.0

        HStack(spacing: compact ? 2.5 : 5) {
            if ledOnLeft {
                Circle()
                    .fill(ledDotColor)
                    .frame(width: dotSize, height: dotSize)
            }

            Text(tag)
                .font(compact
                    ? AidaTheme.compactSilkscreenFont(9.0, weight: .bold)
                    : AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .layoutPriority(1)

            Spacer(minLength: 1)

            if !compact && showDbText {
                Text(dbText)
                    .font(AidaTheme.monoReadoutFont(11))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
            }

            VStack(spacing: compact ? 1.2 : 1.5) {
                ForEach(0..<2, id: \.self) { ch in
                    let threshold = (ch == 0) ? litL : litR
                    HStack(spacing: segGap) {
                        ForEach(0..<12, id: \.self) { idx in
                            RoundedRectangle(cornerRadius: 0.6)
                                .fill(segmentColor(index: idx, litCount: threshold))
                                .frame(width: segW, height: segH)
                        }
                    }
                }
            }
            .padding(.horizontal, compact ? 2 : 3)
            .padding(.vertical, compact ? 2 : 2.5)
            .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 3))
            .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(AidaTheme.barBorder, lineWidth: 0.8))

            if !ledOnLeft {
                Circle()
                    .fill(ledDotColor)
                    .frame(width: dotSize, height: dotSize)
            }
        }
        .padding(.horizontal, compact ? 3.5 : 8)
        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
        .shadow(color: .black.opacity(0.45), radius: 2, x: 0, y: 1.5)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(tag) meter \(dbText)")
    }

    private func segmentColor(index: Int, litCount: Int) -> Color {
        guard index < litCount else { return AidaTheme.meterUnlit }
        if index >= 11 {
            return AidaTheme.meterRed
        } else if index >= 9 {
            return AidaTheme.meterYellow
        } else {
            return AidaTheme.meterGreen
        }
    }
}

/// Comp 3 Zone 1 `CPU` horizontal utilization bar (`#10100E` well + `#A4F44D` / `#F4F14D` / `#F44D50` fill).
/// Isolated 60 Hz CPU load meter bar — observes ONLY `AidaTelemetryState`.
public struct AidaLiveCpuMeterBar: View {
    @ObservedObject public var telemetry: AidaTelemetryState

    public init(telemetry: AidaTelemetryState) {
        self.telemetry = telemetry
    }

    public var body: some View {
        AidaComp3CpuMeterBar(cpuLoadNorm: telemetry.cpuLoadNorm)
    }
}

/// Isolated 60 Hz Portrait compact meter box — observes ONLY `AidaTelemetryState`.
public struct AidaLiveCompactMeterBox: View {
    @ObservedObject public var telemetry: AidaTelemetryState
    public let label: String
    public let isInput: Bool

    public init(telemetry: AidaTelemetryState, label: String, isInput: Bool) {
        self.telemetry = telemetry
        self.label = label
        self.isInput = isInput
    }

    public var body: some View {
        let rawDb = isInput ? telemetry.inMeterDbText : telemetry.outMeterDbText
        let shortDb = rawDb
            .replacingOccurrences(of: " dB", with: "")
            .replacingOccurrences(of: "-inf", with: "-∞")
        let norm = isInput ? telemetry.meterSnapshot.in_normalized : telemetry.meterSnapshot.out_normalized
        AidaCompactMeterBox(label: label, dbText: shortDb, normalizedLevel: norm)
    }
}

/// Isolated 60 Hz Landscape bottom-bar horizontal LED meter — observes ONLY `AidaTelemetryState`.
public struct AidaLiveBottomBarHorizontalMeter: View {
    @ObservedObject public var telemetry: AidaTelemetryState
    public let label: String
    public let isInput: Bool
    public let compact: Bool

    public init(telemetry: AidaTelemetryState, label: String, isInput: Bool, compact: Bool) {
        self.telemetry = telemetry
        self.label = label
        self.isInput = isInput
        self.compact = compact
    }

    public var body: some View {
        let norm = isInput ? telemetry.meterSnapshot.in_normalized : telemetry.meterSnapshot.out_normalized
        let color = isInput ? telemetry.meterSnapshot.in_color : telemetry.meterSnapshot.out_color
        AidaBottomBarHorizontalMeter(
            label: label,
            normalizedLevel: norm,
            colorCode: color,
            compact: compact
        )
    }
}

public struct AidaComp3CpuMeterBar: View {
    public let cpuLoadNorm: Float

    public init(cpuLoadNorm: Float) {
        self.cpuLoadNorm = cpuLoadNorm
    }

    public var body: some View {
        let clamped = CGFloat(min(max(cpuLoadNorm, 0.0), 1.0))
        let fillColor: Color = cpuLoadNorm > 0.85
            ? AidaTheme.meterRed
            : (cpuLoadNorm > 0.65 ? AidaTheme.meterYellow : AidaTheme.meterGreen)

        GeometryReader { geo in
            let innerW = max(geo.size.width - 2.0, 0)
            ZStack(alignment: .leading) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(AidaTheme.stageObsidian)
                    .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(AidaTheme.barBorder, lineWidth: 1))

                if clamped > 0.01 {
                    RoundedRectangle(cornerRadius: 1)
                        .fill(fillColor)
                        .frame(width: max(innerW * clamped, 1.5), height: max(geo.size.height - 2.0, 1.5))
                        .padding(1)
                }
            }
        }
        .accessibilityLabel("CPU load \(Int((cpuLoadNorm * 100).rounded())) percent")
    }
}

// MARK: - Existing Shared Compact Stage & Sheet Widgets

/// Consistent Comp 3 header inside each focused block stage (`GATE`, `EQ`, `CAB`, `DELAY`, `REVERB`).
public struct AidaBlockStageHeader: View {
    @ObservedObject var viewModel: AidaViewModel
    let block: AidaSignalBlock
    var badgeText: String? = nil
    var badgeColor: Color = AidaTheme.acidLimeFocus
    var badgeFill: Color = AidaTheme.pillActiveOlive

    public init(
        viewModel: AidaViewModel,
        block: AidaSignalBlock,
        badgeText: String? = nil,
        badgeColor: Color = AidaTheme.acidLimeFocus,
        badgeFill: Color = AidaTheme.pillActiveOlive
    ) {
        self.viewModel = viewModel
        self.block = block
        self.badgeText = badgeText
        self.badgeColor = badgeColor
        self.badgeFill = badgeFill
    }

    public var body: some View {
        let bypassed = viewModel.isBlockBypassed(block)
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(block.shortTitle)
                        .font(AidaTheme.displayFont(15))
                        .tracking(1.1)
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                    if let badgeText {
                        Text(badgeText)
                            .font(AidaTheme.monoReadoutFont(11, weight: .bold))
                            .foregroundStyle(badgeColor)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(badgeFill, in: RoundedRectangle(cornerRadius: 4))
                            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(badgeColor, lineWidth: 1))
                    }
                }
                Text(block.subtitle)
                    .font(AidaTheme.silkscreenFont(11, weight: .regular))
                    .foregroundStyle(AidaTheme.silkscreenMuted)
                    .lineLimit(1)
            }
            Spacer(minLength: 4)
            Button {
                viewModel.toggleBlockBypass(block)
            } label: {
                Text(bypassed ? "BYPASSED" : "ACTIVE")
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(bypassed ? AidaTheme.silkscreenMuted : AidaTheme.acidLimeFocus)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 40)
                    .background(bypassed ? AidaTheme.pillBypassedBg : AidaTheme.pillActiveOlive, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8)
                            .strokeBorder(bypassed ? AidaTheme.pillBorder : AidaTheme.acidLimeFocus, lineWidth: 1)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("\(block.shortTitle) \(bypassed ? "bypassed" : "active")")
        }
        .padding(.bottom, 8)
        .overlay(alignment: .bottom) {
            Rectangle().fill(AidaTheme.faceplateBorder.opacity(0.75)).frame(height: 1)
        }
    }
}

/// Compact enum selector driven directly from Rust `specsByAddress[address].enumLabels`.
public struct AidaExtSegmentedControl: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let fallbackLabels: [String]
    var activeColor: Color = AidaTheme.acidLimeFocus
    var activeFill: Color = AidaTheme.pillActiveOlive

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        fallbackLabels: [String],
        activeColor: Color = AidaTheme.acidLimeFocus,
        activeFill: Color = AidaTheme.pillActiveOlive
    ) {
        self.viewModel = viewModel
        self.address = address
        self.fallbackLabels = fallbackLabels
        self.activeColor = activeColor
        self.activeFill = activeFill
    }

    public var body: some View {
        let labels = (viewModel.specsByAddress[address]?.enumLabels.isEmpty == false)
            ? (viewModel.specsByAddress[address]?.enumLabels ?? fallbackLabels)
            : fallbackLabels
        let current = Int(viewModel.plainValue(address: address).rounded())

        HStack(spacing: 4) {
            ForEach(Array(labels.enumerated()), id: \.offset) { idx, lbl in
                let isSelected = idx == current
                Button {
                    viewModel.setPlainValue(address: address, plain: Float(idx))
                    AidaHaptics.lightTap()
                } label: {
                    Text(lbl)
                        .font(AidaTheme.silkscreenFont(11, weight: .bold))
                        .foregroundStyle(isSelected ? activeColor : AidaTheme.silkscreenMuted)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 38)
                        .background(isSelected ? activeFill : Color.clear, in: RoundedRectangle(cornerRadius: 6))
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .strokeBorder(isSelected ? activeColor : Color.clear, lineWidth: 1)
                        )
                }
                .buttonStyle(.plain)
            }
        }
        .padding(3)
        .background(Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x11 / 255.0), in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(AidaTheme.pillBorder, lineWidth: 1))
    }
}

/// Latching tactile pill switch for extended boolean parameters (`LOOKAHEAD`, `SYNC`, `TRAILS`, `FREEZE`).
public struct AidaExtTogglePill: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    var activeColor: Color = AidaTheme.acidLimeFocus
    var activeFill: Color = AidaTheme.pillActiveOlive

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        activeColor: Color = AidaTheme.acidLimeFocus,
        activeFill: Color = AidaTheme.pillActiveOlive
    ) {
        self.viewModel = viewModel
        self.address = address
        self.label = label
        self.activeColor = activeColor
        self.activeFill = activeFill
    }

    public var body: some View {
        let on = viewModel.plainValue(address: address) > 0.5
        Button {
            viewModel.toggleSwitch(address: address)
            AidaHaptics.lightTap()
        } label: {
            HStack(spacing: 6) {
                Circle()
                    .fill(on ? activeColor : AidaTheme.pillBorder)
                    .frame(width: 8, height: 8)
                Text(label)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(on ? activeColor : AidaTheme.silkscreenMuted)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 40)
            .background(on ? activeFill : AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 8))
            .overlay(
                RoundedRectangle(cornerRadius: 8)
                    .strokeBorder(on ? activeColor : AidaTheme.pillBorder, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityValue(on ? "On" : "Off")
    }
}

/// Faceted emerald crystal pilot jewel (`pilot-jewel-lamp` <-> `pilot-jewel-off`) with `>= 48x48pt` hit target.
public struct AidaPilotJewelButton: View {
    @ObservedObject var viewModel: AidaViewModel
    var size: CGFloat = 52.0

    public init(viewModel: AidaViewModel, size: CGFloat = 52.0) {
        self.viewModel = viewModel
        self.size = size
    }

    public var body: some View {
        let active = !viewModel.isGlobalBypassed
        Button {
            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
            viewModel.toggleSwitch(.globalBypass)
        } label: {
            Image(uiImage: AidaTheme.plateUIImage(active ? .pilotJewelLamp : .pilotJewelOff))
                .resizable()
                .interpolation(.high)
                .frame(width: size, height: size)
                .clipShape(Circle())
                .shadow(color: .black.opacity(0.65), radius: 3, x: 0, y: 2)
                .frame(minWidth: 44, minHeight: 44)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Amp Power Pilot Lamp")
        .accessibilityValue(active ? "Active" : "Bypassed")
    }
}

/// 3D machined 6-sided hex-nut chrome bat toggle switch (`bat-switch-up` <-> `bat-switch-down`)
/// with `>= 48x74pt` touch target (`ON/BYP`, `PRE/POST`, `PEAK/BP`).
public struct AidaChromeBatSwitch: View {
    @ObservedObject var viewModel: AidaViewModel
    let addr: AidaParamAddr
    let topLabel: String
    let bottomLabel: String
    let invertUpPole: Bool
    var plateSize: CGFloat = 48.0

    public init(
        viewModel: AidaViewModel,
        addr: AidaParamAddr,
        topLabel: String,
        bottomLabel: String,
        invertUpPole: Bool = false,
        plateSize: CGFloat = 48.0
    ) {
        self.viewModel = viewModel
        self.addr = addr
        self.topLabel = topLabel
        self.bottomLabel = bottomLabel
        self.invertUpPole = invertUpPole
        self.plateSize = plateSize
    }

    public var body: some View {
        AidaComp3BatSwitch(
            viewModel: viewModel,
            address: addr.rawValue,
            topPoleLabel: topLabel,
            bottomPoleLabel: bottomLabel,
            invertUpPole: invertUpPole,
            switchSize: max(plateSize, 44.0),
            fontSize: 11.0,
            minHitWidth: 48.0,
            minHitHeight: 74.0,
            showPoleLabels: true
        )
    }
}

/// Dual-channel 12-segment 60 fps peak meter pill (`IN` / `OUT`) driven by `AidaIosMeterSnapshot`.
public struct AidaPeakMeterPill: View {
    let label: String
    let dbText: String
    let normalizedLevel: Float

    public init(label: String, dbText: String, normalizedLevel: Float) {
        self.label = label
        self.dbText = dbText
        self.normalizedLevel = normalizedLevel
    }

    public var body: some View {
        let litSegments = Int((min(max(normalizedLevel, 0.0), 1.0) * 12.0).rounded())

        HStack(spacing: 6) {
            Circle()
                .fill(litSegments > 0 ? AidaTheme.meterGreen : AidaTheme.meterUnlit)
                .frame(width: 6, height: 6)

            Text(label)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenMuted)

            Spacer(minLength: 2)

            Text(dbText)
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .lineLimit(1)

            VStack(spacing: 2) {
                ForEach(0..<2, id: \.self) { _ in
                    HStack(spacing: 1.5) {
                        ForEach(0..<12, id: \.self) { seg in
                            RoundedRectangle(cornerRadius: 0.8)
                                .fill(segmentColor(index: seg, litCount: litSegments))
                                .frame(width: 3.4, height: 4.5)
                        }
                    }
                }
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 3)
            .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 3))
        }
        .padding(.horizontal, 10)
        .frame(minHeight: 38)
        .background(AidaTheme.pillSurface, in: RoundedRectangle(cornerRadius: 6))
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(AidaTheme.pillBorder, lineWidth: 1)
        )
    }

    private func segmentColor(index: Int, litCount: Int) -> Color {
        guard index < litCount else { return AidaTheme.meterUnlit }
        if index >= 11 {
            return AidaTheme.meterRed
        } else if index >= 9 {
            return AidaTheme.meterYellow
        } else {
            return AidaTheme.meterGreen
        }
    }
}

/// Touch-friendly (`>= 44pt` tall) illuminated signal-chain stage toggle pill (`NEURAL AMP`, `TONE EQ`, `CAB IR`).
public struct AidaStageBypassPill: View {
    @ObservedObject var viewModel: AidaViewModel
    let title: String
    let bypassAddr: AidaParamAddr
    let invertActive: Bool

    public init(
        viewModel: AidaViewModel,
        title: String,
        bypassAddr: AidaParamAddr,
        invertActive: Bool = true
    ) {
        self.viewModel = viewModel
        self.title = title
        self.bypassAddr = bypassAddr
        self.invertActive = invertActive
    }

    public var body: some View {
        let rawOn = viewModel.plainValue(bypassAddr) > 0.5
        let stageEngaged = invertActive ? !rawOn : rawOn
        let illuminated = !viewModel.isGlobalBypassed && stageEngaged

        Button {
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
            viewModel.toggleSwitch(bypassAddr)
        } label: {
            HStack(spacing: 6) {
                Circle()
                    .fill(illuminated ? AidaTheme.acidLimeBright : AidaTheme.meterUnlit)
                    .frame(width: 6.5, height: 6.5)
                Text(title)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(illuminated ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .lineLimit(1)
            }
            .padding(.horizontal, 12)
            .frame(minWidth: 96, minHeight: 44)
            .background(
                illuminated ? AidaTheme.pillActiveOlive : AidaTheme.pillSurface,
                in: RoundedRectangle(cornerRadius: 6)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .strokeBorder(illuminated ? AidaTheme.acidLime : AidaTheme.pillBorder, lineWidth: 1.2)
            )
        }
        .buttonStyle(.plain)
    }
}

/// Recessed `#181816` `.json` Model / `.wav`/`.flac` Cabinet IR touch loader slot (`44pt` tall,
/// `44x44pt` `<`, `>`, and `UIDocumentPickerViewController` folder `LOAD` buttons).
public struct AidaTouchFileSlot: View {
    @ObservedObject var viewModel: AidaViewModel
    let slot: AidaFileSlotKind

    public init(viewModel: AidaViewModel, slot: AidaFileSlotKind) {
        self.viewModel = viewModel
        self.slot = slot
    }

    private var presets: [AidaPresetItem] {
        switch slot {
        case .neuralModel, .modelFolder: return viewModel.modelPresets
        case .cabinetIR, .cabinetFolder: return viewModel.cabinetPresets
        default: return []
        }
    }

    private var selectedIndex: Int {
        switch slot {
        case .neuralModel, .modelFolder: return viewModel.selectedModelIndex
        case .cabinetIR, .cabinetFolder: return viewModel.selectedCabinetIndex
        default: return 0
        }
    }

    private var currentTitle: String {
        guard presets.indices.contains(selectedIndex) else {
            return slot.defaultDisplayName
        }
        return presets[selectedIndex].displayName
    }

    public var body: some View {
        HStack(spacing: 0) {
            Menu {
                ForEach(Array(presets.enumerated()), id: \.element.id) { idx, item in
                    Button {
                        switch slot {
                        case .neuralModel, .modelFolder: viewModel.selectModelPreset(at: idx)
                        case .cabinetIR, .cabinetFolder: viewModel.selectCabinetPreset(at: idx)
                        default: break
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
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: slot == .neuralModel || slot == .modelFolder ? "cpu" : "speaker.wave.2")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(AidaTheme.acidLime)
                    Text(currentTitle)
                        .font(AidaTheme.monoReadoutFont(12))
                        .foregroundStyle(AidaTheme.silkscreenIvory)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(AidaTheme.silkscreenMuted)
                }
                .padding(.horizontal, 10)
                .frame(maxWidth: .infinity, minHeight: 44)
                .contentShape(Rectangle())
            }

            Divider()
                .frame(height: 28)
                .overlay(AidaTheme.slotBorder)

            Button {
                viewModel.stepPreset(slot: slot, delta: -1)
            } label: {
                Image(systemName: "chevron.left")
                    .font(.system(size: 12, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Previous \(slot == .neuralModel ? "Model" : "Cabinet IR")")

            Divider()
                .frame(height: 28)
                .overlay(AidaTheme.slotBorder)

            Button {
                viewModel.stepPreset(slot: slot, delta: 1)
            } label: {
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .bold))
                    .foregroundStyle(AidaTheme.silkscreenIvory)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Next \(slot == .neuralModel ? "Model" : "Cabinet IR")")

            Divider()
                .frame(height: 28)
                .overlay(AidaTheme.slotBorder)

            Button {
                viewModel.activeDocumentPicker = slot
            } label: {
                Image(systemName: "folder")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(AidaTheme.acidLime)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Load \(slot == .neuralModel ? "Neural Model JSON" : "Cabinet IR WAV or FLAC")")
        }
        .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 6))
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .strokeBorder(AidaTheme.slotBorder, lineWidth: 1)
        )
    }
}

/// Comp 3 `FINE-TUNE` panel exposing all 7 secondary DSP parameters (`EQ STAGE`, `DC 35 HZ`,
/// `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS` = `"Off"` at `0.0`).
public struct AidaFineTunePanel: View {
    @ObservedObject var viewModel: AidaViewModel
    let compactVertical: Bool

    private let trims: [(addr: AidaParamAddr, label: String)] = [
        (.bFreq, "BFREQ"),
        (.mFreq, "MFREQ"),
        (.midQ, "MID Q"),
        (.tFreq, "TFREQ"),
        (.inLpf, "ALIAS")
    ]

    public init(viewModel: AidaViewModel, compactVertical: Bool) {
        self.viewModel = viewModel
        self.compactVertical = compactVertical
    }

    public var body: some View {
        if compactVertical {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    Text("FINE-TUNE")
                        .font(AidaTheme.silkscreenFont(12, weight: .heavy))
                        .foregroundStyle(AidaTheme.silkscreenBrass)
                    Spacer()
                    AidaStageBypassPill(
                        viewModel: viewModel,
                        title: "EQ STAGE",
                        bypassAddr: .eqBypass,
                        invertActive: true
                    )
                    AidaStageBypassPill(
                        viewModel: viewModel,
                        title: "DC 35 HZ",
                        bypassAddr: .dcBlocker,
                        invertActive: false
                    )
                }

                ForEach(trims, id: \.addr) { item in
                    trimSliderRow(addr: item.addr, label: item.label)
                }
            }
            .padding(14)
            .background(AidaTheme.footerCharcoal, in: RoundedRectangle(cornerRadius: 8))
            .overlay(
                RoundedRectangle(cornerRadius: 8)
                    .strokeBorder(AidaTheme.barBorder, lineWidth: 1)
            )
        } else {
            HStack(spacing: 12) {
                AidaStageBypassPill(
                    viewModel: viewModel,
                    title: "EQ STAGE",
                    bypassAddr: .eqBypass,
                    invertActive: true
                )
                AidaStageBypassPill(
                    viewModel: viewModel,
                    title: "DC 35 HZ",
                    bypassAddr: .dcBlocker,
                    invertActive: false
                )

                ForEach(trims, id: \.addr) { item in
                    HStack(spacing: 6) {
                        Text(item.label)
                            .font(AidaTheme.silkscreenFont(11, weight: .semibold))
                            .foregroundStyle(AidaTheme.silkscreenMuted)
                        Slider(
                            value: Binding(
                                get: { viewModel.normalizedValue(item.addr) },
                                set: { viewModel.setNormalizedValue(item.addr, normalized: $0) }
                            ),
                            in: 0.0...1.0
                        )
                        .tint(AidaTheme.acidLime)
                        .frame(minWidth: 56)
                        .onTapGesture(count: 2) {
                            viewModel.resetToDefault(item.addr)
                        }
                        Text(viewModel.formattedReadout(item.addr))
                            .font(AidaTheme.monoReadoutFont(11))
                            .foregroundStyle(AidaTheme.silkscreenIvory)
                            .frame(minWidth: 54, alignment: .trailing)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
            .background(AidaTheme.footerCharcoal)
            .overlay(alignment: .top) {
                Rectangle()
                    .fill(AidaTheme.barBorder)
                    .frame(height: 1)
            }
        }
    }

    private func trimSliderRow(addr: AidaParamAddr, label: String) -> some View {
        HStack(spacing: 10) {
            Text(label)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenMuted)
                .frame(width: 54, alignment: .leading)

            Slider(
                value: Binding(
                    get: { viewModel.normalizedValue(addr) },
                    set: { viewModel.setNormalizedValue(addr, normalized: $0) }
                ),
                in: 0.0...1.0
            )
            .tint(AidaTheme.acidLime)
            .frame(minHeight: 44)
            .onTapGesture(count: 2) {
                viewModel.resetToDefault(addr)
            }

            Text(viewModel.formattedReadout(addr))
                .font(AidaTheme.monoReadoutFont(12))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .frame(width: 66, alignment: .trailing)
        }
    }
}

// MARK: - TONEX-Style Drop-Down & Bottom Utility Bar Widgets

/// Unified TONEX-style hardware arc knob for top drop-down panels (`Gate`, `Delay`, `Reverb`,
/// `Fine-Tune`, `Cab IR`) with label and value cleanly below the dial.
public struct AidaTonexArcKnob: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    var dialSize: CGFloat = 42.0
    var accentColor: Color = AidaTheme.acidLimeFocus
    var warnAbove: Float? = nil

    @State private var dragStartNorm: Double?
    @State private var isDragging: Bool = false

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        dialSize: CGFloat = 42.0,
        accentColor: Color = AidaTheme.acidLimeFocus,
        warnAbove: Float? = nil
    ) {
        self.viewModel = viewModel
        self.address = address
        self.label = label
        self.dialSize = dialSize
        self.accentColor = accentColor
        self.warnAbove = warnAbove
    }

    public var body: some View {
        let locked = viewModel.isLocked(address: address)
        let norm = min(max(viewModel.normalizedValue(address: address), 0.0), 1.0)
        let plain = viewModel.plainValue(address: address)
        let isWarn = warnAbove.map { plain > $0 } ?? false
        let ringColor = isWarn ? AidaTheme.warnAmber : accentColor
        let angleDeg = -135.0 + norm * 270.0

        VStack(spacing: 3) {
            ZStack {
                Canvas { ctx, size in
                    let c = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
                    let r = min(size.width, size.height) * 0.44

                    var bgArc = Path()
                    bgArc.addArc(center: c, radius: r, startAngle: .degrees(135), endAngle: .degrees(405), clockwise: false)
                    ctx.stroke(bgArc, with: .color(Color.white.opacity(0.10)), style: StrokeStyle(lineWidth: 3.0, lineCap: .round))

                    if norm > 0.005 {
                        var fgArc = Path()
                        fgArc.addArc(center: c, radius: r, startAngle: .degrees(135), endAngle: .degrees(135 + norm * 270.0), clockwise: false)
                        ctx.stroke(fgArc, with: .color(ringColor), style: StrokeStyle(lineWidth: 3.2, lineCap: .round))
                    }
                }
                .frame(width: dialSize, height: dialSize)

                Circle()
                    .fill(
                        RadialGradient(
                            colors: [
                                Color(red: 0x2F / 255.0, green: 0x30 / 255.0, blue: 0x2C / 255.0),
                                Color(red: 0x16 / 255.0, green: 0x17 / 255.0, blue: 0x14 / 255.0)
                            ],
                            center: .init(x: 0.35, y: 0.3),
                            startRadius: 1,
                            endRadius: dialSize * 0.45
                        )
                    )
                    .overlay(Circle().strokeBorder(Color.white.opacity(0.12), lineWidth: 1))
                    .frame(width: dialSize * 0.72, height: dialSize * 0.72)

                Rectangle()
                    .fill(isDragging ? AidaTheme.acidLimeBright : ringColor)
                    .frame(width: 2.2, height: dialSize * 0.24)
                    .offset(y: -dialSize * 0.16)
                    .rotationEffect(.degrees(angleDeg))
            }
            .frame(width: dialSize, height: dialSize)

            Text(label)
                .font(AidaTheme.compactSilkscreenFont(9.5, weight: .bold))
                .foregroundStyle(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory)
                .lineLimit(1)
                .minimumScaleFactor(0.8)

            Text(viewModel.formattedReadout(address: address))
                .font(AidaTheme.compactMonoFont(9.5))
                .foregroundStyle(isDragging ? AidaTheme.acidLimeBright : (isWarn ? AidaTheme.warnAmber : AidaTheme.silkscreenBrass))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .frame(minWidth: max(dialSize + 10, 50))
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 1)
                .onChanged { value in
                    guard !locked else { return }
                    isDragging = true
                    let base = dragStartNorm ?? viewModel.normalizedValue(address: address)
                    if dragStartNorm == nil { dragStartNorm = base }
                    let fine = abs(value.translation.width) > 28.0 ? 0.30 : 1.0
                    viewModel.setNormalizedValue(address: address, normalized: base + Double(-value.translation.height / 140.0) * fine)
                }
                .onEnded { _ in
                    dragStartNorm = nil
                    isDragging = false
                }
        )
        .onTapGesture(count: 2) {
            guard !locked else { return }
            viewModel.resetToDefault(address: address)
        }
    }
}

/// Compact TONEX-style bottom-bar rotary knob (`INPUT` / `OUTPUT`) synced 1:1 with the amp faceplate.
public struct AidaBottomBarRotaryKnob: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    var size: CGFloat = 30.0

    @State private var dragStartNorm: Double?
    @State private var isDragging: Bool = false

    public init(viewModel: AidaViewModel, address: UInt32, size: CGFloat = 30.0) {
        self.viewModel = viewModel
        self.address = address
        self.size = size
    }

    public var body: some View {
        let norm = min(max(viewModel.normalizedValue(address: address), 0.0), 1.0)
        let angleDeg = -135.0 + norm * 270.0

        ZStack {
            Circle()
                .fill(
                    RadialGradient(
                        colors: [
                            Color(red: 0x35 / 255.0, green: 0x36 / 255.0, blue: 0x32 / 255.0),
                            Color(red: 0x1A / 255.0, green: 0x1B / 255.0, blue: 0x18 / 255.0)
                        ],
                        center: .init(x: 0.35, y: 0.28),
                        startRadius: 1,
                        endRadius: size * 0.6
                    )
                )
                .overlay(
                    Circle()
                        .strokeBorder(isDragging ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1.2)
                )
                .frame(width: size, height: size)

            Rectangle()
                .fill(isDragging ? AidaTheme.acidLimeBright : AidaTheme.silkscreenIvory)
                .frame(width: 2.0, height: size * 0.34)
                .offset(y: -size * 0.24)
                .rotationEffect(.degrees(angleDeg))
        }
        .overlay(alignment: .top) {
            if isDragging {
                Text(viewModel.formattedReadout(address: address))
                    .font(AidaTheme.compactMonoFont(10.0, weight: .bold))
                    .foregroundStyle(AidaTheme.acidLimeBright)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(AidaTheme.stageObsidian, in: Capsule())
                    .overlay(Capsule().strokeBorder(AidaTheme.acidLimeFocus, lineWidth: 1))
                    .fixedSize()
                    .offset(y: -24)
                    .allowsHitTesting(false)
            }
        }
        .frame(width: max(size, 32), height: max(size, 32))
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 1)
                .onChanged { value in
                    isDragging = true
                    let base = dragStartNorm ?? viewModel.normalizedValue(address: address)
                    if dragStartNorm == nil { dragStartNorm = base }
                    viewModel.setNormalizedValue(address: address, normalized: base + Double(-value.translation.height / 130.0))
                }
                .onEnded { _ in
                    dragStartNorm = nil
                    isDragging = false
                }
        )
        .onTapGesture(count: 2) {
            viewModel.resetToDefault(address: address)
        }
    }
}

/// Compact TONEX-style horizontal LED meter strip for Zone 4 (`INPUT` / `OUTPUT`).
public struct AidaBottomBarHorizontalMeter: View {
    let label: String
    let normalizedLevel: Float
    let colorCode: UInt8
    var compact: Bool = false

    public init(label: String, normalizedLevel: Float, colorCode: UInt8 = 0, compact: Bool = false) {
        self.label = label
        self.normalizedLevel = normalizedLevel
        self.colorCode = colorCode
        self.compact = compact
    }

    public var body: some View {
        let clamped = min(max(normalizedLevel, 0.0), 1.0)
        let segCount = 14
        let lit = Int((clamped * Float(segCount)).rounded())

        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(AidaTheme.compactSilkscreenFont(compact ? 8.5 : 9.5, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenBrass)
                .lineLimit(1)

            HStack(spacing: 1.5) {
                ForEach(0..<segCount, id: \.self) { idx in
                    let isLit = idx < lit
                    let col: Color = if !isLit {
                        AidaTheme.meterUnlit
                    } else if idx >= segCount - 2 || colorCode == 2 {
                        AidaTheme.meterRed
                    } else if idx >= segCount - 5 {
                        AidaTheme.meterYellow
                    } else {
                        AidaTheme.meterGreen
                    }
                    RoundedRectangle(cornerRadius: 1)
                        .fill(col)
                        .frame(width: compact ? 3.5 : 5.0, height: compact ? 5 : 6)
                }
            }
            .padding(2)
            .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 3))
            .overlay(RoundedRectangle(cornerRadius: 3).strokeBorder(AidaTheme.barBorder, lineWidth: 0.8))
        }
    }
}

/// Always-visible TONEX-style inline chromatic tuner display for Zone 4 (`||||||||  E2  ||||||||`).
public struct AidaInlineTunerStrip: View {
    @ObservedObject var viewModel: AidaViewModel
    @ObservedObject var telemetry: AidaTelemetryState
    var compact: Bool = false

    public init(viewModel: AidaViewModel, compact: Bool = false) {
        self.viewModel = viewModel
        self.telemetry = viewModel.telemetry
        self.compact = compact
    }

    public var body: some View {
        let tel = telemetry.telemetrySnapshot
        let hasNote = tel.tuner_midi_note >= 0 && tel.tuner_midi_note <= 127
        let isLocked = tel.tuner_locked && hasNote
        let cents = Double(tel.tuner_cents)
        let inTune = isLocked && cents.isFinite && abs(cents) <= 2.5
        let useFlat = viewModel.plainValue(address: AidaExtParamAddr.tunerAccidentals) > 0.5
        let noteText = hasNote ? Self.noteLabel(midi: Int(tel.tuner_midi_note), flat: useFlat) : "—"
        let bayOpen = viewModel.activeBay == .tuner

        HStack(spacing: compact ? 4 : 6) {
            // Left tuning-fork trigger button
            Button {
                viewModel.toggleBay(.tuner)
            } label: {
                Image(systemName: "tuningfork")
                    .font(.system(size: compact ? 11 : 13, weight: .semibold))
                    .foregroundStyle((bayOpen || inTune) ? AidaTheme.tunerInTune : AidaTheme.silkscreenBrass)
                    .frame(width: compact ? 26 : 32, height: compact ? 26 : 30)
                    .background(bayOpen ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                    .overlay(
                        RoundedRectangle(cornerRadius: 5)
                            .strokeBorder(bayOpen ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder, lineWidth: 1)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Toggle Chromatic Tuner Panel")

            // Inline LED tuning bar + center note readout
            Button {
                viewModel.toggleBay(.tuner)
            } label: {
                HStack(spacing: compact ? 4 : 7) {
                    tunerBarHalf(isRight: false, hasNote: hasNote, cents: cents, inTune: inTune, compact: compact)

                    Text(noteText)
                        .font(AidaTheme.compactMonoFont(compact ? 11.5 : 13.5, weight: .bold))
                        .foregroundStyle(inTune ? AidaTheme.tunerInTune : (hasNote ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted))
                        .frame(minWidth: compact ? 22 : 28)

                    tunerBarHalf(isRight: true, hasNote: hasNote, cents: cents, inTune: inTune, compact: compact)
                }
                .padding(.horizontal, compact ? 6 : 10)
                .frame(height: compact ? 26 : 30)
                .background(AidaTheme.meterWell, in: RoundedRectangle(cornerRadius: 5))
                .overlay(
                    RoundedRectangle(cornerRadius: 5)
                        .strokeBorder(inTune ? AidaTheme.tunerInTune : (bayOpen ? AidaTheme.acidLimeFocus : AidaTheme.slotBorder), lineWidth: 1)
                )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Inline Chromatic Tuner \(noteText)")
        }
    }

    private func tunerBarHalf(isRight: Bool, hasNote: Bool, cents: Double, inTune: Bool, compact: Bool) -> some View {
        let count = 7
        return HStack(spacing: compact ? 1.5 : 2.2) {
            ForEach(0..<count, id: \.self) { idx in
                let distFromCenter = isRight ? (idx + 1) : (count - idx)
                let thresh = Double(distFromCenter) * (50.0 / Double(count))
                let lit: Bool = if !hasNote {
                    false
                } else if inTune {
                    distFromCenter == 1
                } else if isRight {
                    cents > 2.0 && cents >= thresh - 6.0
                } else {
                    cents < -2.0 && (-cents) >= thresh - 6.0
                }
                let col: Color = if !lit {
                    AidaTheme.meterUnlit
                } else if inTune {
                    AidaTheme.tunerInTune
                } else if distFromCenter <= 3 {
                    AidaTheme.tunerAmber
                } else {
                    AidaTheme.tunerCrimson
                }
                RoundedRectangle(cornerRadius: 1)
                    .fill(col)
                    .frame(width: compact ? 2.0 : 2.5, height: compact ? 11 : 14)
            }
        }
    }

    private static func noteLabel(midi: Int, flat: Bool) -> String {
        let sharp = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
        let fl = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]
        let names = flat ? fl : sharp
        let pc = ((midi % 12) + 12) % 12
        let oct = (midi / 12) - 1
        return "\(names[pc])\(oct)"
    }
}

/// Shared compact TONEX drop-down header power button (`⏻`) and close button (`×`).
public struct AidaTonexPowerButton: View {
    let active: Bool
    var accent: Color = AidaTheme.acidLimeFocus
    let action: () -> Void

    public init(active: Bool, accent: Color = AidaTheme.acidLimeFocus, action: @escaping () -> Void) {
        self.active = active
        self.accent = accent
        self.action = action
    }

    public var body: some View {
        Button {
            action()
            AidaHaptics.mediumImpact()
        } label: {
            Image(systemName: "power")
                .font(.system(size: 12.5, weight: .bold))
                .foregroundStyle(active ? accent : AidaTheme.silkscreenMuted)
                .frame(width: 28, height: 24)
                .background(active ? AidaTheme.pillActiveOlive : AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                .overlay(
                    RoundedRectangle(cornerRadius: 5)
                        .strokeBorder(active ? accent : AidaTheme.slotBorder, lineWidth: 1.1)
                )
        }
        .buttonStyle(.plain)
    }
}

public struct AidaTonexCloseButton: View {
    let action: () -> Void

    public init(action: @escaping () -> Void) {
        self.action = action
    }

    public var body: some View {
        Button {
            action()
            AidaHaptics.lightTap()
        } label: {
            Image(systemName: "xmark")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(AidaTheme.silkscreenIvory)
                .frame(width: 26, height: 24)
                .background(AidaTheme.slotRecess, in: RoundedRectangle(cornerRadius: 5))
                .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(AidaTheme.slotBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Close panel")
    }
}

// MARK: - Modular Amp Head Baffle & Dynamic Branding (`PRD-MODULAR-AMP-BAFFLE.md`)

/// Decoupled grill-cloth / baffle style (extensible for future dynamic amp skins & themes).
public enum AidaBaffleStyle: Equatable {
    case acidLimeTriangles
}

/// Decoupled amp-head branding badge style (extensible for future dynamic model-driven badges).
public enum AidaBrandingStyle: Equatable {
    case aidaDefault
    case modelBadge(title: String, subtitle: String)
}

/// Layer 2: Standalone procedural Amp Head Baffle / Grill Cloth (`AidaAmpBaffleView`).
///
/// Renders an aspect-independent, seamless equilateral Acid-Lime geometric triangle mesh with
/// subtle woven speaker-grille micro-texture, studio lighting falloff, 4-sided recessed cabinet
/// overhang shadows, and inner metallic piping trim so it seats physically *inside* the black
/// tolex amp cabinet shell with zero distortion and zero seams.
public struct AidaAmpBaffleView: View {
    public let style: AidaBaffleStyle
    public var isBypassed: Bool = false

    public init(style: AidaBaffleStyle = .acidLimeTriangles, isBypassed: Bool = false) {
        self.style = style
        self.isBypassed = isBypassed
    }

    public var body: some View {
        GeometryReader { geo in
            let w = max(geo.size.width, 1)
            let h = max(geo.size.height, 1)
            let shape = RoundedRectangle(cornerRadius: 4)

            ZStack {
                // 1. Verbatim `graphics/background.svg` base vertical gradient (`#8BF700` -> `#CDFF05`)
                //    + exact 69-polygon `1080x900` seamless pattern tile (zero distortion, zero seams!)
                Canvas { ctx, size in
                    let gradRect = CGRect(origin: .zero, size: size)
                    ctx.fill(
                        Path(gradRect),
                        with: .linearGradient(
                            Gradient(colors: [
                                Color(red: 0x8B / 255.0, green: 0xF7 / 255.0, blue: 0x00 / 255.0),
                                Color(red: 0xCD / 255.0, green: 0xFF / 255.0, blue: 0x05 / 255.0)
                            ]),
                            startPoint: CGPoint(x: 0, y: 0),
                            endPoint: CGPoint(x: 0, y: size.height)
                        )
                    )

                    // Canonical SVG tile (`width="300" height="250" viewBox="0 0 1080 900"`),
                    // sized to ~4 vertical triangle rows (matching Desktop & original repo 1:1).
                    let tileH: CGFloat = max(size.height * 1.48, 220.0)
                    let tileW: CGFloat = tileH * (300.0 / 250.0)
                    let sx = tileW / 1080.0
                    let sy = tileH / 900.0
                    let cols = Int(ceil(size.width / tileW)) + 1
                    let rows = Int(ceil(size.height / tileH)) + 1

                    for ty in 0..<rows {
                        let oy = CGFloat(ty) * tileH
                        for tx in 0..<cols {
                            let ox = CGFloat(tx) * tileW
                            for poly in Self.backgroundSvgPolygons {
                                var p = Path()
                                p.move(to: CGPoint(x: ox + poly.x1 * sx, y: oy + poly.y1 * sy))
                                p.addLine(to: CGPoint(x: ox + poly.x2 * sx, y: oy + poly.y2 * sy))
                                p.addLine(to: CGPoint(x: ox + poly.x3 * sx, y: oy + poly.y3 * sy))
                                p.closeSubpath()
                                ctx.fill(p, with: .color(Color(white: poly.gray).opacity(0.055)))
                            }
                        }
                    }
                }
                .saturation(isBypassed ? 0.42 : 1.0)
                .brightness(isBypassed ? -0.14 : 0.0)

                // 2. Realistic 4-sided recessed cabinet overhang shadows (seats baffle INSIDE tolex!)
                // Top deep tolex overhang shadow
                VStack(spacing: 0) {
                    LinearGradient(
                        colors: [Color.black.opacity(0.72), Color.black.opacity(0.28), Color.clear],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: min(max(h * 0.13, 14), 26))
                    Spacer(minLength: 0)
                    // Bottom lip recess shadow
                    LinearGradient(
                        colors: [Color.clear, Color.black.opacity(0.22), Color.black.opacity(0.62)],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: min(max(h * 0.09, 10), 18))
                }

                // Left & Right side tolex cavity shadows
                HStack(spacing: 0) {
                    LinearGradient(
                        colors: [Color.black.opacity(0.65), Color.black.opacity(0.18), Color.clear],
                        startPoint: .leading,
                        endPoint: .trailing
                    )
                    .frame(width: min(max(w * 0.024, 10), 22))
                    Spacer(minLength: 0)
                    LinearGradient(
                        colors: [Color.clear, Color.black.opacity(0.18), Color.black.opacity(0.65)],
                        startPoint: .leading,
                        endPoint: .trailing
                    )
                    .frame(width: min(max(w * 0.024, 10), 22))
                }

                // 3. Recessed inner cabinet bevel & dark metallic piping trim
                shape
                    .strokeBorder(
                        LinearGradient(
                            colors: [
                                Color.black.opacity(0.92),
                                Color(red: 0x2A / 255.0, green: 0x2B / 255.0, blue: 0x25 / 255.0).opacity(0.85),
                                Color.white.opacity(0.14)
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        ),
                        lineWidth: 2.0
                    )
            }
            .clipShape(shape)
            // Outer fine piping seat line against the black tolex cutout
            .overlay(
                shape.strokeBorder(Color(red: 0x56 / 255.0, green: 0x58 / 255.0, blue: 0x4E / 255.0).opacity(0.35), lineWidth: 0.8)
            )
        }
        .allowsHitTesting(false)
    }

    private struct SvgTri {
        let gray: Double
        let x1: CGFloat, y1: CGFloat
        let x2: CGFloat, y2: CGFloat
        let x3: CGFloat, y3: CGFloat
    }

    /// Exact 69-polygon pattern verbatim from `graphics/background.svg` (`viewBox="0 0 1080 900"`).
    private static let backgroundSvgPolygons: [SvgTri] = {
        let g0 = 0.0, g2 = 0x22 / 255.0, g4 = 0x44 / 255.0, g6 = 0x66 / 255.0
        let g9 = 0x99 / 255.0, gA = 0xAA / 255.0, gD = 0xDD / 255.0, gF = 1.0
        return [
            SvgTri(gray: g4, x1: 90, y1: 150, x2: 0, y2: 300, x3: 180, y3: 300),
            SvgTri(gray: g0, x1: 90, y1: 150, x2: 180, y2: 0, x3: 0, y3: 0),
            SvgTri(gray: gA, x1: 270, y1: 150, x2: 360, y2: 0, x3: 180, y3: 0),
            SvgTri(gray: gD, x1: 450, y1: 150, x2: 360, y2: 300, x3: 540, y3: 300),
            SvgTri(gray: g9, x1: 450, y1: 150, x2: 540, y2: 0, x3: 360, y3: 0),
            SvgTri(gray: g0, x1: 630, y1: 150, x2: 540, y2: 300, x3: 720, y3: 300),
            SvgTri(gray: gD, x1: 630, y1: 150, x2: 720, y2: 0, x3: 540, y3: 0),
            SvgTri(gray: g4, x1: 810, y1: 150, x2: 720, y2: 300, x3: 900, y3: 300),
            SvgTri(gray: gF, x1: 810, y1: 150, x2: 900, y2: 0, x3: 720, y3: 0),
            SvgTri(gray: gD, x1: 990, y1: 150, x2: 900, y2: 300, x3: 1080, y3: 300),
            SvgTri(gray: g4, x1: 990, y1: 150, x2: 1080, y2: 0, x3: 900, y3: 0),
            SvgTri(gray: gD, x1: 90, y1: 450, x2: 0, y2: 600, x3: 180, y3: 600),
            SvgTri(gray: g0, x1: 90, y1: 450, x2: 180, y2: 300, x3: 0, y3: 300),
            SvgTri(gray: g6, x1: 270, y1: 450, x2: 180, y2: 600, x3: 360, y3: 600),
            SvgTri(gray: gA, x1: 270, y1: 450, x2: 360, y2: 300, x3: 180, y3: 300),
            SvgTri(gray: gD, x1: 450, y1: 450, x2: 360, y2: 600, x3: 540, y3: 600),
            SvgTri(gray: g9, x1: 450, y1: 450, x2: 540, y2: 300, x3: 360, y3: 300),
            SvgTri(gray: g9, x1: 630, y1: 450, x2: 540, y2: 600, x3: 720, y3: 600),
            SvgTri(gray: gF, x1: 630, y1: 450, x2: 720, y2: 300, x3: 540, y3: 300),
            SvgTri(gray: g0, x1: 810, y1: 450, x2: 720, y2: 600, x3: 900, y3: 600),
            SvgTri(gray: gD, x1: 810, y1: 450, x2: 900, y2: 300, x3: 720, y3: 300),
            SvgTri(gray: gA, x1: 990, y1: 450, x2: 900, y2: 600, x3: 1080, y3: 600),
            SvgTri(gray: g4, x1: 990, y1: 450, x2: 1080, y2: 300, x3: 900, y3: 300),
            SvgTri(gray: g2, x1: 90, y1: 750, x2: 0, y2: 900, x3: 180, y3: 900),
            SvgTri(gray: g0, x1: 270, y1: 750, x2: 180, y2: 900, x3: 360, y3: 900),
            SvgTri(gray: gD, x1: 270, y1: 750, x2: 360, y2: 600, x3: 180, y3: 600),
            SvgTri(gray: g0, x1: 450, y1: 750, x2: 540, y2: 600, x3: 360, y3: 600),
            SvgTri(gray: g0, x1: 630, y1: 750, x2: 540, y2: 900, x3: 720, y3: 900),
            SvgTri(gray: g4, x1: 630, y1: 750, x2: 720, y2: 600, x3: 540, y3: 600),
            SvgTri(gray: gA, x1: 810, y1: 750, x2: 720, y2: 900, x3: 900, y3: 900),
            SvgTri(gray: g6, x1: 810, y1: 750, x2: 900, y2: 600, x3: 720, y3: 600),
            SvgTri(gray: g9, x1: 990, y1: 750, x2: 900, y2: 900, x3: 1080, y3: 900),
            SvgTri(gray: g9, x1: 180, y1: 0, x2: 90, y2: 150, x3: 270, y3: 150),
            SvgTri(gray: g4, x1: 360, y1: 0, x2: 270, y2: 150, x3: 450, y3: 150),
            SvgTri(gray: gF, x1: 540, y1: 0, x2: 450, y2: 150, x3: 630, y3: 150),
            SvgTri(gray: g0, x1: 900, y1: 0, x2: 810, y2: 150, x3: 990, y3: 150),
            SvgTri(gray: g2, x1: 0, y1: 300, x2: -90, y2: 450, x3: 90, y3: 450),
            SvgTri(gray: gF, x1: 0, y1: 300, x2: 90, y2: 150, x3: -90, y3: 150),
            SvgTri(gray: gF, x1: 180, y1: 300, x2: 90, y2: 450, x3: 270, y3: 450),
            SvgTri(gray: g6, x1: 180, y1: 300, x2: 270, y2: 150, x3: 90, y3: 150),
            SvgTri(gray: g2, x1: 360, y1: 300, x2: 270, y2: 450, x3: 450, y3: 450),
            SvgTri(gray: gF, x1: 360, y1: 300, x2: 450, y2: 150, x3: 270, y3: 150),
            SvgTri(gray: g4, x1: 540, y1: 300, x2: 450, y2: 450, x3: 630, y3: 450),
            SvgTri(gray: g2, x1: 540, y1: 300, x2: 630, y2: 150, x3: 450, y3: 150),
            SvgTri(gray: gA, x1: 720, y1: 300, x2: 630, y2: 450, x3: 810, y3: 450),
            SvgTri(gray: g6, x1: 720, y1: 300, x2: 810, y2: 150, x3: 630, y3: 150),
            SvgTri(gray: gF, x1: 900, y1: 300, x2: 810, y2: 450, x3: 990, y3: 450),
            SvgTri(gray: g9, x1: 900, y1: 300, x2: 990, y2: 150, x3: 810, y3: 150),
            SvgTri(gray: g0, x1: 0, y1: 600, x2: -90, y2: 750, x3: 90, y3: 750),
            SvgTri(gray: g6, x1: 0, y1: 600, x2: 90, y2: 450, x3: -90, y3: 450),
            SvgTri(gray: gA, x1: 180, y1: 600, x2: 90, y2: 750, x3: 270, y3: 750),
            SvgTri(gray: g4, x1: 180, y1: 600, x2: 270, y2: 450, x3: 90, y3: 450),
            SvgTri(gray: g4, x1: 360, y1: 600, x2: 270, y2: 750, x3: 450, y3: 750),
            SvgTri(gray: g9, x1: 360, y1: 600, x2: 450, y2: 450, x3: 270, y3: 450),
            SvgTri(gray: g6, x1: 540, y1: 600, x2: 630, y2: 450, x3: 450, y3: 450),
            SvgTri(gray: g2, x1: 720, y1: 600, x2: 630, y2: 750, x3: 810, y3: 750),
            SvgTri(gray: gF, x1: 900, y1: 600, x2: 810, y2: 750, x3: 990, y3: 750),
            SvgTri(gray: g2, x1: 900, y1: 600, x2: 990, y2: 450, x3: 810, y3: 450),
            SvgTri(gray: gD, x1: 0, y1: 900, x2: 90, y2: 750, x3: -90, y3: 750),
            SvgTri(gray: g4, x1: 180, y1: 900, x2: 270, y2: 750, x3: 90, y3: 750),
            SvgTri(gray: gF, x1: 360, y1: 900, x2: 450, y2: 750, x3: 270, y3: 750),
            SvgTri(gray: gA, x1: 540, y1: 900, x2: 630, y2: 750, x3: 450, y3: 750),
            SvgTri(gray: gF, x1: 720, y1: 900, x2: 810, y2: 750, x3: 630, y3: 750),
            SvgTri(gray: g2, x1: 900, y1: 900, x2: 990, y2: 750, x3: 810, y3: 750),
            SvgTri(gray: g2, x1: 1080, y1: 300, x2: 990, y2: 450, x3: 1170, y3: 450),
            SvgTri(gray: gF, x1: 1080, y1: 300, x2: 1170, y2: 150, x3: 990, y3: 150),
            SvgTri(gray: g0, x1: 1080, y1: 600, x2: 990, y2: 750, x3: 1170, y3: 750),
            SvgTri(gray: g6, x1: 1080, y1: 600, x2: 1170, y2: 450, x3: 990, y3: 450),
            SvgTri(gray: gD, x1: 1080, y1: 900, x2: 1170, y2: 750, x3: 990, y3: 750),
        ]
    }()
}

/// Layer 3: Standalone Amp Branding Badge (`AidaAmpBrandingBadge`).
///
/// Aspect-locked vector `AX` monogram + `AIDA DSP` / subtitle mounted independently on top of
/// `AidaAmpBaffleView`, ready for future dynamic model/rig badges.
public struct AidaAmpBrandingBadge: View {
    public let style: AidaBrandingStyle
    public let containerSize: CGSize
    public var isBypassed: Bool = false

    public init(style: AidaBrandingStyle = .aidaDefault, containerSize: CGSize, isBypassed: Bool = false) {
        self.style = style
        self.containerSize = containerSize
        self.isBypassed = isBypassed
    }

    public var body: some View {
        let h = max(containerSize.height, 32)
        let w = max(containerSize.width, 120)

        Group {
            if case .aidaDefault = style, let patchImg = AidaTheme.axBafflePatchImage() {
                let patchAspect: CGFloat = 768.0 / 600.0
                let patchH = min(h * 0.78, (w * 0.42) / patchAspect)
                let patchW = patchH * patchAspect
                Image(uiImage: patchImg)
                    .resizable()
                    .interpolation(.high)
                    .frame(width: patchW, height: patchH)
            } else {
                let ultraCompact = h < 56
                let axH = ultraCompact
                    ? max(min(h * 0.42, w * 0.12), 14.0)
                    : max(min(h * 0.34, w * 0.12), 20.0)
                let axW = axH * (744.392 / 331.48)
                let titleSz = ultraCompact
                    ? max(min(h * 0.22, w * 0.024), 9.0)
                    : max(min(h * 0.12, w * 0.024), 11.0)
                let subSz = max(min(h * 0.056, w * 0.0115), 8.5)

                VStack(spacing: ultraCompact ? 2.0 : max(h * 0.042, 3.0)) {
                    AidaAxMonogramShape()
                        .fill(AidaTheme.baffleDarkInk)
                        .frame(width: axW, height: axH)
                        .shadow(color: Color.white.opacity(0.22), radius: 0.5, x: 0, y: 1)

                    switch style {
                    case .aidaDefault:
                        VStack(spacing: max(h * 0.014, 1.0)) {
                            Text("AIDA DSP")
                                .font(AidaTheme.displayFont(titleSz))
                                .tracking(1.6)
                                .foregroundStyle(AidaTheme.baffleDarkInk)
                            if !ultraCompact {
                                Text("AI CRAFTED TONE")
                                    .font(AidaTheme.compactSilkscreenFont(subSz, weight: .bold))
                                    .tracking(1.2)
                                    .foregroundStyle(AidaTheme.baffleSubInk)
                            }
                        }
                    case .modelBadge(let title, let subtitle):
                        VStack(spacing: max(h * 0.014, 1.0)) {
                            Text(title)
                                .font(AidaTheme.displayFont(titleSz))
                                .tracking(1.4)
                                .foregroundStyle(AidaTheme.baffleDarkInk)
                                .lineLimit(1)
                            if !ultraCompact {
                                Text(subtitle)
                                    .font(AidaTheme.compactSilkscreenFont(subSz, weight: .bold))
                                    .tracking(1.1)
                                    .foregroundStyle(AidaTheme.baffleSubInk)
                                    .lineLimit(1)
                            }
                        }
                    }
                }
            }
        }
        .opacity(isBypassed ? 0.72 : 1.0)
        .allowsHitTesting(false)
    }
}
