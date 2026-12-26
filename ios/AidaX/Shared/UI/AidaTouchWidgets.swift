import SwiftUI
import UIKit

/// Touch-optimized (`>= 64x94pt` standard hit target, or scaled `compactMode` for Landscape
/// faceplate & Comp 3 bays) two-tier cream-ivory Bakelite rotary knob (`knob-cream`) with
/// stationary world-space lighting, 11 radial ticks, `DialScaleStyle` numerals (`0` for
/// `.centerZero`; `0`, `5`, `10` for `.zeroToTen`), optional `warnAbove` amber safety arc
/// (Delay Feedback `> 100%`), optional outer sidechain key ring (Gate Threshold), vertical drag
/// with horizontal fine-adjust (`0.3x` when dragging horizontally `> 28pt`), double-tap reset,
/// and VoiceOver adjustable actions (`TICKET-011`, `TICKET-041`).
public struct AidaTouchRotaryKnob: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    let scaleStyle: AidaDialScaleStyle
    var dialSize: CGFloat = 62.0
    var accentColor: Color = AidaTheme.meterGreen
    var warnAbove: Float? = nil
    var keyRingNormalized: Double? = nil
    var compactMode: Bool = false

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dragStartNormalized: Double?
    @State private var isDragging: Bool = false

    public init(
        viewModel: AidaViewModel,
        addr: AidaParamAddr,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.meterGreen,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil,
        compactMode: Bool = false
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
    }

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.meterGreen,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil,
        compactMode: Bool = false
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
                    .frame(width: dialSize * 0.80, height: dialSize * 0.80)
                    .shadow(color: .black.opacity(locked ? 0.40 : 0.65), radius: compactMode ? 2.5 : 4, x: 0, y: compactMode ? 2 : 3)

                // Rotating delit 3D cream fluted Bakelite hardware plate
                Image(uiImage: AidaTheme.plateUIImage(.knobCream))
                    .resizable()
                    .interpolation(.high)
                    .antialiased(true)
                    .frame(width: dialSize, height: dialSize)
                    .rotationEffect(.degrees(angleDegrees))
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.04), value: angleDegrees)
                    .saturation(locked ? 0.25 : 1.0)
                    .opacity(locked ? 0.45 : 1.0)

                // Stationary world-space studio top-left highlight & bottom-right shadow
                Circle()
                    .strokeBorder(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(locked ? 0.04 : 0.16),
                                Color.clear,
                                Color.black.opacity(0.32)
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        ),
                        lineWidth: 1.5
                    )
                    .frame(width: dialSize * 0.78, height: dialSize * 0.78)
                    .allowsHitTesting(false)
            }
            .frame(
                width: compactMode ? canvasSide : max(canvasSide, 60),
                height: compactMode ? dialSize * 1.18 : max(dialSize * 1.24, 58)
            )

            Text(label)
                .font(compactMode
                    ? AidaTheme.compactSilkscreenFont(labelFontSize, weight: .bold)
                    : AidaTheme.silkscreenFont(labelFontSize, weight: .bold))
                .foregroundStyle(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory)
                .lineLimit(1)
                .minimumScaleFactor(0.8)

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
        .frame(
            minWidth: compactMode ? (dialSize < 30 ? max(dialSize * 0.95, 34) : max(dialSize * 1.05, 42)) : 64,
            minHeight: compactMode ? (dialSize < 30 ? max(dialSize * 1.35, 44) : max(dialSize * 1.45, 58)) : 92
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

/// Comp 3 Landscape 3D chrome hex-nut bat toggle switch (`ON/BYP`, `PRE/POST`, `PEAK/BP`)
/// scaling proportionally inside `AidaStageLayout` (`bat-switch-up` <-> `bat-switch-down`).
public struct AidaComp3BatSwitch: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let topPoleLabel: String
    let bottomPoleLabel: String
    var invertUpPole: Bool = false
    var switchSize: CGFloat = 36.0
    var fontSize: CGFloat = 10.5
    var minHitWidth: CGFloat = 36.0
    var minHitHeight: CGFloat = 56.0

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        topPoleLabel: String,
        bottomPoleLabel: String,
        invertUpPole: Bool = false,
        switchSize: CGFloat = 36.0,
        fontSize: CGFloat = 10.5,
        minHitWidth: CGFloat = 36.0,
        minHitHeight: CGFloat = 56.0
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
    }

    public var body: some View {
        let rawHigh = viewModel.plainValue(address: address) > 0.5
        let isUp = invertUpPole ? rawHigh : !rawHigh

        Button {
            AidaHaptics.lightTap()
            viewModel.toggleSwitch(address: address)
        } label: {
            VStack(spacing: 1.5) {
                Text(topPoleLabel)
                    .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                    .foregroundStyle(isUp ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .lineLimit(1)

                Image(uiImage: AidaTheme.plateUIImage(isUp ? .batSwitchUp : .batSwitchDown))
                    .resizable()
                    .interpolation(.high)
                    .frame(width: switchSize, height: switchSize)
                    .shadow(color: .black.opacity(0.60), radius: 2.5, x: 0, y: 2)

                Text(bottomPoleLabel)
                    .font(AidaTheme.compactSilkscreenFont(fontSize, weight: .bold))
                    .foregroundStyle(!isUp ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
                    .lineLimit(1)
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
                .frame(minWidth: 48, minHeight: 48)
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
        let rawHigh = viewModel.plainValue(addr) > 0.5
        let isUp = invertUpPole ? rawHigh : !rawHigh

        Button {
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
            viewModel.toggleSwitch(addr)
        } label: {
            VStack(spacing: 2) {
                Text(topLabel)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(isUp ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)

                Image(uiImage: AidaTheme.plateUIImage(isUp ? .batSwitchUp : .batSwitchDown))
                    .resizable()
                    .interpolation(.high)
                    .frame(width: plateSize, height: plateSize)

                Text(bottomLabel)
                    .font(AidaTheme.silkscreenFont(11, weight: .bold))
                    .foregroundStyle(!isUp ? AidaTheme.silkscreenIvory : AidaTheme.silkscreenMuted)
            }
            .frame(minWidth: 48, minHeight: 74)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(topLabel) / \(bottomLabel) Switch")
        .accessibilityValue(isUp ? topLabel : bottomLabel)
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
