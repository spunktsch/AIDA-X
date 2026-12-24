import CoreGraphics
import CoreText
import SwiftUI
import UIKit

/// Normative Comp 3 Design System tokens, canonical vector marks, haptics & asset loader
/// (`DESIGN.md` — *"The Acid-Lime Boutique Head"*).
///
/// Enforces:
/// - **The No-Purple-Frame Rule** (obsidian `#121210` stage, charcoal `#222220`/`#171716` bars)
/// - **The 11pt Silkscreen Floor Rule** (no functional label below `11pt`)
/// - **Touch Ergonomics** (`>= 44x44pt` minimum hit target on all interactive controls).
public enum AidaTheme {
    // MARK: - Surfaces & Chrome
    public static let stageObsidian = Color(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0)
    public static let stageCard = Color(red: 0x18 / 255.0, green: 0x17 / 255.0, blue: 0x14 / 255.0)
    public static let chainStripBg = Color(red: 0x18 / 255.0, green: 0x18 / 255.0, blue: 0x16 / 255.0)
    public static let faceplateBronze = Color(red: 0x22 / 255.0, green: 0x1D / 255.0, blue: 0x14 / 255.0)
    public static let faceplateBorder = Color(red: 0x3C / 255.0, green: 0x34 / 255.0, blue: 0x22 / 255.0)
    public static let headerCharcoal = Color(red: 0x22 / 255.0, green: 0x22 / 255.0, blue: 0x20 / 255.0)
    public static let footerCharcoal = Color(red: 0x17 / 255.0, green: 0x17 / 255.0, blue: 0x16 / 255.0)
    public static let barBorder = Color(red: 0x33 / 255.0, green: 0x32 / 255.0, blue: 0x2E / 255.0)
    public static let slotRecess = Color(red: 0x18 / 255.0, green: 0x18 / 255.0, blue: 0x16 / 255.0)
    public static let slotBorder = Color(red: 0x3A / 255.0, green: 0x39 / 255.0, blue: 0x34 / 255.0)
    public static let pillSurface = Color(red: 0x1F / 255.0, green: 0x20 / 255.0, blue: 0x1D / 255.0)
    public static let pillBorder = Color(red: 0x3E / 255.0, green: 0x3F / 255.0, blue: 0x39 / 255.0)
    public static let pillActiveOlive = Color(red: 0x2A / 255.0, green: 0x39 / 255.0, blue: 0x11 / 255.0)
    public static let pillActiveStroke = Color(red: 0x5E / 255.0, green: 0x84 / 255.0, blue: 0x14 / 255.0)
    public static let pillBypassedBg = Color(red: 0x17 / 255.0, green: 0x17 / 255.0, blue: 0x16 / 255.0)
    public static let pillBypassedLed = Color(red: 0x36 / 255.0, green: 0x35 / 255.0, blue: 0x30 / 255.0)

    // MARK: - Acid-Lime Brand & Meter Semantics
    public static let acidLime = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let acidLimeFocus = Color(red: 0x9E / 255.0, green: 0xF9 / 255.0, blue: 0x02 / 255.0)
    public static let acidLimeBright = Color(red: 0xB7 / 255.0, green: 0xFF / 255.0, blue: 0x5E / 255.0)
    public static let baffleDarkInk = Color(red: 0x16 / 255.0, green: 0x24 / 255.0, blue: 0x06 / 255.0)
    public static let baffleSubInk = Color(red: 0x24 / 255.0, green: 0x38 / 255.0, blue: 0x07 / 255.0)
    public static let meterGreen = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let meterYellow = Color(red: 0xF4 / 255.0, green: 0xF1 / 255.0, blue: 0x4D / 255.0)
    public static let meterRed = Color(red: 0xF4 / 255.0, green: 0x4D / 255.0, blue: 0x50 / 255.0)
    public static let meterUnlit = Color(red: 0x26 / 255.0, green: 0x27 / 255.0, blue: 0x22 / 255.0)
    public static let meterWell = Color(red: 0x12 / 255.0, green: 0x13 / 255.0, blue: 0x10 / 255.0)

    // MARK: - FX & Status Semantic Accents (`GATE`, `TUNER`, `DELAY`, `REVERB`)
    public static let freezeCyan = Color(red: 0x7C / 255.0, green: 0xE8 / 255.0, blue: 0xFF / 255.0)
    public static let freezeFill = Color(red: 0x14 / 255.0, green: 0x29 / 255.0, blue: 0x33 / 255.0)
    public static let warnAmber = Color(red: 0xF5 / 255.0, green: 0xA6 / 255.0, blue: 0x23 / 255.0)
    public static let muteRed = Color(red: 0xE8 / 255.0, green: 0x3B / 255.0, blue: 0x45 / 255.0)
    public static let muteFill = Color(red: 0x3B / 255.0, green: 0x16 / 255.0, blue: 0x18 / 255.0)
    public static let era1970sAccent = Color(red: 0xE8 / 255.0, green: 0xB9 / 255.0, blue: 0x6A / 255.0)
    public static let era1970sFill = Color(red: 0x2D / 255.0, green: 0x24 / 255.0, blue: 0x14 / 255.0)
    public static let era1980sAccent = Color(red: 0x6E / 255.0, green: 0xC4 / 255.0, blue: 0xD8 / 255.0)
    public static let era1980sFill = Color(red: 0x16 / 255.0, green: 0x27 / 255.0, blue: 0x2E / 255.0)

    // MARK: - Silkscreen Lettering
    public static let silkscreenIvory = Color(red: 0xDB / 255.0, green: 0xD8 / 255.0, blue: 0xCE / 255.0)
    public static let silkscreenBrass = Color(red: 0xCF / 255.0, green: 0xC7 / 255.0, blue: 0xB2 / 255.0)
    public static let silkscreenMuted = Color(red: 0xA6 / 255.0, green: 0xA5 / 255.0, blue: 0x9C / 255.0)
    public static let silkscreenDim = Color(red: 0x80 / 255.0, green: 0x80 / 255.0, blue: 0x78 / 255.0)
    public static let dialTickMinor = Color(red: 0x8F / 255.0, green: 0x88 / 255.0, blue: 0x75 / 255.0)
    public static let knobLocked = Color(red: 0x7E / 255.0, green: 0x7A / 255.0, blue: 0x70 / 255.0)

    // MARK: - 7 Comp 3 Hardware Plate Identifiers (`PlateAssetId` indices `0..6`)
    public enum HardwarePlate: UInt8, CaseIterable {
        case ampHeadChassis = 0
        case limeTriangleBaffle = 1
        case pilotJewelLamp = 2
        case pilotJewelOff = 3
        case knobCream = 4
        case batSwitchUp = 5
        case batSwitchDown = 6

        public var assetCatalogName: String {
            switch self {
            case .ampHeadChassis: return "amp-head-chassis"
            case .limeTriangleBaffle: return "lime-triangle-baffle"
            case .pilotJewelLamp: return "pilot-jewel-lamp"
            case .pilotJewelOff: return "pilot-jewel-off"
            case .knobCream: return "knob-cream"
            case .batSwitchUp: return "bat-switch-up"
            case .batSwitchDown: return "bat-switch-down"
            }
        }
    }

    private static var cachedPlates: [HardwarePlate: UIImage] = [:]
    private static var fontsRegistered = false

    /// Loads one of the 7 Comp 3 HiDPI hardware plates from `Assets.xcassets` or directly from the
    /// embedded Rust `aidadx_ios_plate_png` slice (works identically in Standalone & AUv3 hosts).
    @MainActor
    public static func plateUIImage(_ plate: HardwarePlate) -> UIImage {
        if let hit = cachedPlates[plate] {
            return hit
        }
        let bundle = Bundle(for: AidaAudioUnit.self)
        if let img = UIImage(named: plate.assetCatalogName, in: bundle, compatibleWith: nil) {
            cachedPlates[plate] = img
            return img
        }
        var ptr: UnsafePointer<UInt8>?
        var len: Int = 0
        if aidadx_ios_plate_png(plate.rawValue, &ptr, &len), let ptr, len > 0 {
            let data = Data(bytes: ptr, count: len)
            if let img = UIImage(data: data, scale: 2.0) {
                cachedPlates[plate] = img
                return img
            }
        }
        return UIImage()
    }

    /// Registers all 5 embedded TrueType fonts (`Lexend`, `Public Sans`, `Barlow Condensed`,
    /// `JetBrains Mono`) into process-scoped CoreText so both Standalone and AUv3 `.appex` can use them.
    @MainActor
    public static func registerBundledFontsIfNeeded() {
        guard !fontsRegistered else { return }
        fontsRegistered = true

        for idx in 0..<UInt8(5) {
            var ptr: UnsafePointer<UInt8>?
            var len: Int = 0
            guard aidadx_ios_font_ttf(idx, &ptr, &len), let ptr, len > 0 else { continue }
            let cfData = CFDataCreate(kCFAllocatorDefault, ptr, len)
            if let cfData {
                let maybeDescriptors: CFArray? = CTFontManagerCreateFontDescriptorsFromData(cfData)
                if let descriptors = maybeDescriptors {
                    CTFontManagerRegisterFontDescriptors(descriptors, .process, true, nil)
                }
            }
        }
    }

    // MARK: - Typography (`>= 11pt` floor + Dynamic Type friendly semantic scaling)
    public static func displayFont(_ size: CGFloat) -> Font {
        Font.system(size: max(size, 11.0), weight: .bold, design: .default)
    }

    public static func silkscreenFont(_ size: CGFloat, weight: Font.Weight = .semibold) -> Font {
        Font.system(size: max(size, 11.0), weight: weight, design: .default)
    }

    public static func monoReadoutFont(_ size: CGFloat, weight: Font.Weight = .medium) -> Font {
        Font.system(size: max(size, 11.0), weight: weight, design: .monospaced)
            .monospacedDigit()
    }
}

/// Safe tactile feedback helper for block selection, bypass toggles, Tap Tempo, and Tuner lock.
@MainActor
public enum AidaHaptics {
    public static func lightTap() {
        let gen = UIImpactFeedbackGenerator(style: .light)
        gen.impactOccurred()
    }

    public static func mediumImpact() {
        let gen = UIImpactFeedbackGenerator(style: .medium)
        gen.impactOccurred()
    }

    public static func successLock() {
        let gen = UINotificationFeedbackGenerator()
        gen.notificationOccurred(.success)
    }
}

/// Canonical AIDA-X `AX` monogram vector shape matching `graphics/ax.svg` (`744.392 x 331.48`).
public struct AidaAxMonogramShape: Shape {
    public init() {}

    public func path(in rect: CGRect) -> Path {
        let vbW: CGFloat = 744.392
        let vbH: CGFloat = 331.48
        let scale = min(rect.width / vbW, rect.height / vbH)
        let ox = rect.minX + (rect.width - vbW * scale) * 0.5
        let oy = rect.minY + (rect.height - vbH * scale) * 0.5

        func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: ox + x * scale, y: oy + y * scale)
        }

        var path = Path()

        // Left leg of "A"
        path.move(to: pt(119.142, 116.218))
        path.addLine(to: pt(163.285, 195.456))
        path.addLine(to: pt(91.765, 324.698))
        path.addLine(to: pt(88.008, 331.48))
        path.addLine(to: pt(0, 331.48))
        path.addLine(to: pt(10.802, 311.952))
        path.closeSubpath()

        // Right leg of "A"
        path.move(to: pt(382.376, 331.48))
        path.addLine(to: pt(294.368, 331.48))
        path.addLine(to: pt(290.612, 324.698))
        path.addLine(to: pt(224.748, 205.658))
        path.addLine(to: pt(192.475, 147.366))
        path.addLine(to: pt(191.189, 145.042))
        path.addLine(to: pt(147.046, 65.804))
        path.addLine(to: pt(147.192, 65.541))
        path.addLine(to: pt(150.715, 59.168))
        path.addLine(to: pt(179.437, 7.293))
        path.addLine(to: pt(182.813, 0))
        path.addLine(to: pt(199.667, 0))
        path.addLine(to: pt(202.927, 7.265))
        path.addLine(to: pt(231.663, 59.169))
        path.addLine(to: pt(371.575, 311.952))
        path.closeSubpath()

        // Lower-left arm of "X"
        path.move(to: pt(501.167, 202.238))
        path.addLine(to: pt(544.784, 261.334))
        path.addLine(to: pt(497.075, 326.131))
        path.addLine(to: pt(493.143, 331.481))
        path.addLine(to: pt(405.997, 331.481))
        path.addLine(to: pt(421.433, 310.520))
        path.closeSubpath()

        // Primary body of "X"
        path.move(to: pt(744.392, 331.48))
        path.addLine(to: pt(657.261, 331.48))
        path.addLine(to: pt(653.314, 326.116))
        path.addLine(to: pt(608.777, 265.646))
        path.addLine(to: pt(575.232, 220.085))
        path.addLine(to: pt(575.187, 220.144))
        path.addLine(to: pt(575.144, 220.099))
        path.addLine(to: pt(531.527, 161.019))
        path.addLine(to: pt(531.631, 160.873))
        path.addLine(to: pt(429.371, 21.969))
        path.addLine(to: pt(413.935, 1.023))
        path.addLine(to: pt(501.052, 1.023))
        path.addLine(to: pt(504.997, 6.373))
        path.addLine(to: pt(575.202, 101.704))
        path.addLine(to: pt(645.391, 6.373))
        path.addLine(to: pt(649.338, 1.023))
        path.addLine(to: pt(736.469, 1.023))
        path.addLine(to: pt(721.033, 21.984))
        path.addLine(to: pt(618.761, 160.873))
        path.addLine(to: pt(728.957, 310.520))
        path.closeSubpath()

        return path
    }
}
