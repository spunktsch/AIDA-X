import SwiftUI
import UIKit

/// Silkscreen dial numeral variants matching desktop `DialScaleStyle`.
public enum AidaDialScaleStyle {
    case zeroToTen
    case centerZero
    case ticksOnly
}

/// Touch-optimized (`>= 64x94pt` hit target, `62pt` default dial) Comp 3 two-tier cream-ivory
/// Bakelite rotary knob (`knob-cream`) with stationary world-space lighting, 11 radial ticks,
/// optional `warnAbove` amber safety arc (Delay Feedback `> 100%`), optional outer sidechain
/// key ring (Gate Threshold), vertical drag with horizontal fine-adjust (`0.3x` when dragging
/// sideways `> 40pt`), double-tap reset, and VoiceOver adjustable actions (`TICKET-011`, `TICKET-041`).
public struct AidaTouchRotaryKnob: View {
    @ObservedObject var viewModel: AidaViewModel
    let address: UInt32
    let label: String
    let scaleStyle: AidaDialScaleStyle
    var dialSize: CGFloat = 62.0
    var accentColor: Color = AidaTheme.meterGreen
    var warnAbove: Float? = nil
    var keyRingNormalized: Double? = nil

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dragStartNormalized: Double?

    public init(
        viewModel: AidaViewModel,
        addr: AidaParamAddr,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.meterGreen,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil
    ) {
        self.viewModel = viewModel
        self.address = addr.rawValue
        self.label = label
        self.scaleStyle = scaleStyle
        self.dialSize = dialSize
        self.accentColor = accentColor
        self.warnAbove = warnAbove
        self.keyRingNormalized = keyRingNormalized
    }

    public init(
        viewModel: AidaViewModel,
        address: UInt32,
        label: String,
        scaleStyle: AidaDialScaleStyle = .ticksOnly,
        dialSize: CGFloat = 62.0,
        accentColor: Color = AidaTheme.meterGreen,
        warnAbove: Float? = nil,
        keyRingNormalized: Double? = nil
    ) {
        self.viewModel = viewModel
        self.address = address
        self.label = label
        self.scaleStyle = scaleStyle
        self.dialSize = dialSize
        self.accentColor = accentColor
        self.warnAbove = warnAbove
        self.keyRingNormalized = keyRingNormalized
    }

    public var body: some View {
        let locked = viewModel.isLocked(address: address)
        let bypassed = viewModel.isGlobalBypassed
        let plain = viewModel.plainValue(address: address)
        let isWarning = warnAbove.map { plain > $0 } ?? false
        let effectiveAccent: Color = isWarning ? AidaTheme.warnAmber : accentColor
        let norm = viewModel.normalizedValue(address: address)
        let angleDegrees = -135.0 + norm * 270.0

        VStack(spacing: 3) {
            ZStack {
                // 11 radial silkscreened ticks illuminating up to `norm` + optional key ring / warn arc
                Canvas { context, size in
                    let center = CGPoint(x: size.width * 0.5, y: size.height * 0.5)
                    let unit = size.width / 92.0

                    if let keyNorm = keyRingNormalized {
                        let clamped = min(max(keyNorm, 0.0), 1.0)
                        if clamped > 0.01 {
                            var keyPath = Path()
                            keyPath.addArc(
                                center: center,
                                radius: 42.5 * unit,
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
                                radius: 41.8 * unit,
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
                        let rOut = (isMajor ? 39.0 : 36.6) * unit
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
                            lineWidth: isMajor ? 1.6 : 1.15
                        )
                    }
                }
                .frame(width: dialSize * 1.28, height: dialSize * 1.28)

                // Stationary dark recessed hardware collar (`#120F0A`)
                Circle()
                    .fill(Color(red: 0x12 / 255.0, green: 0x0F / 255.0, blue: 0x0A / 255.0))
                    .frame(width: dialSize * 0.80, height: dialSize * 0.80)
                    .shadow(color: .black.opacity(0.65), radius: 4, x: 0, y: 3)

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
            .frame(width: max(dialSize * 1.28, 60), height: max(dialSize * 1.24, 58))

            Text(label)
                .font(AidaTheme.silkscreenFont(11, weight: .bold))
                .foregroundStyle(locked ? AidaTheme.knobLocked : AidaTheme.silkscreenIvory)
                .lineLimit(1)
                .minimumScaleFactor(0.85)

            Text(viewModel.formattedReadout(address: address))
                .font(AidaTheme.monoReadoutFont(11))
                .foregroundStyle(locked ? AidaTheme.knobLocked : (isWarning ? AidaTheme.warnAmber : AidaTheme.silkscreenBrass))
                .lineLimit(1)
        }
        .frame(minWidth: 64, minHeight: 92)
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 1)
                .onChanged { value in
                    guard !locked else { return }
                    let base = dragStartNormalized ?? viewModel.normalizedValue(address: address)
                    if dragStartNormalized == nil {
                        dragStartNormalized = base
                    }
                    let fineScale = abs(value.translation.width) > 40.0 ? 0.30 : 1.0
                    let delta = Double(-value.translation.height / 140.0) * fineScale
                    viewModel.setNormalizedValue(address: address, normalized: base + delta)
                }
                .onEnded { _ in
                    dragStartNormalized = nil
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
        case .neuralModel: return viewModel.modelPresets
        case .cabinetIR: return viewModel.cabinetPresets
        }
    }

    private var selectedIndex: Int {
        switch slot {
        case .neuralModel: return viewModel.selectedModelIndex
        case .cabinetIR: return viewModel.selectedCabinetIndex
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
                        case .neuralModel: viewModel.selectModelPreset(at: idx)
                        case .cabinetIR: viewModel.selectCabinetPreset(at: idx)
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
                    Image(systemName: slot == .neuralModel ? "cpu" : "speaker.wave.2")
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
