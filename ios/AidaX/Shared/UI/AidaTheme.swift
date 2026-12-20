import CoreGraphics
import CoreText
import SwiftUI
import UIKit

/// Normative Comp 3 Design System tokens & asset loader (`DESIGN.md` — *"The Acid-Lime Boutique Head"*).
///
/// Enforces:
/// - **The No-Purple-Frame Rule** (obsidian `#121210` stage, charcoal `#222220`/`#171716` bars)
/// - **The 11pt Silkscreen Floor Rule** (no functional label below `11pt`)
/// - **Touch Ergonomics** (`>= 44x44pt` minimum hit target on all interactive controls).
public enum AidaTheme {
    // MARK: - Surfaces & Chrome
    public static let stageObsidian = Color(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0)
    public static let stageCard = Color(red: 0x18 / 255.0, green: 0x17 / 255.0, blue: 0x14 / 255.0)
    public static let faceplateBronze = Color(red: 0x22 / 255.0, green: 0x1D / 255.0, blue: 0x14 / 255.0)
    public static let headerCharcoal = Color(red: 0x22 / 255.0, green: 0x22 / 255.0, blue: 0x20 / 255.0)
    public static let footerCharcoal = Color(red: 0x17 / 255.0, green: 0x17 / 255.0, blue: 0x16 / 255.0)
    public static let barBorder = Color(red: 0x33 / 255.0, green: 0x32 / 255.0, blue: 0x2E / 255.0)
    public static let slotRecess = Color(red: 0x18 / 255.0, green: 0x18 / 255.0, blue: 0x16 / 255.0)
    public static let slotBorder = Color(red: 0x3A / 255.0, green: 0x39 / 255.0, blue: 0x34 / 255.0)
    public static let pillSurface = Color(red: 0x1F / 255.0, green: 0x20 / 255.0, blue: 0x1D / 255.0)
    public static let pillBorder = Color(red: 0x3E / 255.0, green: 0x3F / 255.0, blue: 0x39 / 255.0)
    public static let pillActiveOlive = Color(red: 0x2A / 255.0, green: 0x39 / 255.0, blue: 0x11 / 255.0)

    // MARK: - Acid-Lime Brand & Meter Semantics
    public static let acidLime = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let acidLimeBright = Color(red: 0xB7 / 255.0, green: 0xFF / 255.0, blue: 0x5E / 255.0)
    public static let meterGreen = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let meterYellow = Color(red: 0xF4 / 255.0, green: 0xF1 / 255.0, blue: 0x4D / 255.0)
    public static let meterRed = Color(red: 0xF4 / 255.0, green: 0x4D / 255.0, blue: 0x50 / 255.0)
    public static let meterUnlit = Color(red: 0x26 / 255.0, green: 0x27 / 255.0, blue: 0x22 / 255.0)
    public static let meterWell = Color(red: 0x12 / 255.0, green: 0x13 / 255.0, blue: 0x10 / 255.0)

    // MARK: - Silkscreen Lettering
    public static let silkscreenIvory = Color(red: 0xDB / 255.0, green: 0xD8 / 255.0, blue: 0xCE / 255.0)
    public static let silkscreenBrass = Color(red: 0xCF / 255.0, green: 0xC7 / 255.0, blue: 0xB2 / 255.0)
    public static let silkscreenMuted = Color(red: 0xA6 / 255.0, green: 0xA5 / 255.0, blue: 0x9C / 255.0)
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

    // MARK: - Typography (`>= 11pt` floor + SF Pro / SF Mono tabular fallback)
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
