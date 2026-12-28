import CoreGraphics
import CoreText
import SwiftUI
import UIKit

/// Normative Comp 3 Design System tokens, `16:9` proportional `AidaStageLayout`,
/// canonical vector marks, haptics & asset loader (`DESIGN.md` — *"The Acid-Lime Boutique Head"*).
///
/// Enforces:
/// - **The No-Purple-Frame Rule** (obsidian `#121210` stage, charcoal `#222220`/`#171716` bars)
/// - **The 11pt Silkscreen Floor Rule** (no functional label below `11pt` on standard viewports)
/// - **Touch Ergonomics** (`>= 44x44pt` minimum hit target on interactive touch controls).
public enum AidaTheme {
    // MARK: - Surfaces & Chrome
    public static let stageObsidian = Color(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0)
    public static let stageRadialCenter = Color(red: 0x1F / 255.0, green: 0x1F / 255.0, blue: 0x1C / 255.0)
    public static let stageCard = Color(red: 0x18 / 255.0, green: 0x17 / 255.0, blue: 0x14 / 255.0)
    public static let chainStripBg = Color(red: 0x18 / 255.0, green: 0x18 / 255.0, blue: 0x16 / 255.0)
    public static let faceplateBronze = Color(red: 0x22 / 255.0, green: 0x1D / 255.0, blue: 0x14 / 255.0)
    public static let faceplateBronzeDark = Color(red: 0x1C / 255.0, green: 0x17 / 255.0, blue: 0x0C / 255.0)
    public static let faceplateBronzeWarm = Color(red: 0x2A / 255.0, green: 0x22 / 255.0, blue: 0x0F / 255.0)
    public static let faceplateBorder = Color(red: 0x3C / 255.0, green: 0x34 / 255.0, blue: 0x22 / 255.0)
    public static let headerCharcoal = Color(red: 0x22 / 255.0, green: 0x22 / 255.0, blue: 0x20 / 255.0)
    public static let footerCharcoal = Color(red: 0x17 / 255.0, green: 0x17 / 255.0, blue: 0x16 / 255.0)
    public static let barBorder = Color(red: 0x33 / 255.0, green: 0x32 / 255.0, blue: 0x2E / 255.0)
    public static let slotRecess = Color(red: 0x18 / 255.0, green: 0x18 / 255.0, blue: 0x16 / 255.0)
    public static let slotBorder = Color(red: 0x3A / 255.0, green: 0x39 / 255.0, blue: 0x34 / 255.0)
    public static let slotBorderHover = Color(red: 0x57 / 255.0, green: 0x56 / 255.0, blue: 0x4E / 255.0)
    public static let pillSurface = Color(red: 0x1F / 255.0, green: 0x20 / 255.0, blue: 0x1D / 255.0)
    public static let pillBorder = Color(red: 0x3E / 255.0, green: 0x3F / 255.0, blue: 0x39 / 255.0)
    public static let pillActiveOlive = Color(red: 0x2A / 255.0, green: 0x39 / 255.0, blue: 0x11 / 255.0)
    public static let pillActiveStroke = Color(red: 0x5E / 255.0, green: 0x84 / 255.0, blue: 0x14 / 255.0)
    public static let pillBypassedBg = Color(red: 0x17 / 255.0, green: 0x17 / 255.0, blue: 0x16 / 255.0)
    public static let pillBypassedLed = Color(red: 0x36 / 255.0, green: 0x35 / 255.0, blue: 0x30 / 255.0)

    // MARK: - Acid-Lime Brand & Meter Semantics
    public static let acidLime = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let acidLimeFocus = Color(red: 0x9E / 255.0, green: 0xF9 / 255.0, blue: 0x02 / 255.0)
    public static let acidLimeBright = Color(red: 0xCD / 255.0, green: 0xFF / 255.0, blue: 0x05 / 255.0)
    public static let acidLimeDeep = Color(red: 0x8B / 255.0, green: 0xF7 / 255.0, blue: 0x00 / 255.0)
    public static let signalWireOlive = Color(red: 0x5E / 255.0, green: 0x84 / 255.0, blue: 0x14 / 255.0)
    public static let baffleDarkInk = Color(red: 0x16 / 255.0, green: 0x24 / 255.0, blue: 0x06 / 255.0)
    public static let baffleSubInk = Color(red: 0x24 / 255.0, green: 0x38 / 255.0, blue: 0x07 / 255.0)
    public static let meterGreen = Color(red: 0xA4 / 255.0, green: 0xF4 / 255.0, blue: 0x4D / 255.0)
    public static let meterYellow = Color(red: 0xF4 / 255.0, green: 0xF1 / 255.0, blue: 0x4D / 255.0)
    public static let meterRed = Color(red: 0xF4 / 255.0, green: 0x4D / 255.0, blue: 0x50 / 255.0)
    public static let meterUnlit = Color(red: 0x38 / 255.0, green: 0x3A / 255.0, blue: 0x33 / 255.0)
    public static let meterWell = Color(red: 0x10 / 255.0, green: 0x10 / 255.0, blue: 0x0E / 255.0)

    // MARK: - Unified Signal-Chain Block Colors (1:1 with DESIGN.md & MOD Dwarf RGB LEDs)
    public static let blockGate = Color(red: 0xF5 / 255.0, green: 0xA6 / 255.0, blue: 0x23 / 255.0)
    public static let blockGateFill = Color(red: 0x30 / 255.0, green: 0x23 / 255.0, blue: 0x0D / 255.0)
    public static let blockAmp = Color(red: 0x9E / 255.0, green: 0xF9 / 255.0, blue: 0x02 / 255.0)
    public static let blockAmpFill = Color(red: 0x2A / 255.0, green: 0x39 / 255.0, blue: 0x11 / 255.0)
    public static let blockEq = Color(red: 0xF0 / 255.0, green: 0x4E / 255.0, blue: 0x4E / 255.0)
    public static let blockEqFill = Color(red: 0x35 / 255.0, green: 0x17 / 255.0, blue: 0x17 / 255.0)
    public static let blockCab = Color(red: 0xE8 / 255.0, green: 0xDF / 255.0, blue: 0xC8 / 255.0)
    public static let blockCabFill = Color(red: 0x2C / 255.0, green: 0x2A / 255.0, blue: 0x24 / 255.0)
    public static let blockDelay = Color(red: 0x7C / 255.0, green: 0xE8 / 255.0, blue: 0xFF / 255.0)
    public static let blockDelayFill = Color(red: 0x14 / 255.0, green: 0x29 / 255.0, blue: 0x33 / 255.0)
    public static let blockReverb = Color(red: 0xC7 / 255.0, green: 0x7D / 255.0, blue: 0xFF / 255.0)
    public static let blockReverbFill = Color(red: 0x2B / 255.0, green: 0x19 / 255.0, blue: 0x38 / 255.0)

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

    public static let tunerInTune = Color(red: 0x53 / 255.0, green: 0xF7 / 255.0, blue: 0x00 / 255.0)
    public static let tunerAmber = warnAmber
    public static let tunerCrimson = muteRed
    public static let tunerHoldDim = Color(red: 0x6E / 255.0, green: 0x6D / 255.0, blue: 0x66 / 255.0)
    public static let tunerMuteCrimsonBg = muteFill

    public static let gateLedOpen = acidLimeFocus
    public static let gateLedHold = warnAmber
    public static let gateLedClosed = Color(red: 0x50 / 255.0, green: 0x56 / 255.0, blue: 0x5E / 255.0)
    public static let gateLedOff = pillBypassedLed
    public static let gateGrFillStart = warnAmber
    public static let gateGrFillDeep = muteRed
    public static let gateKeyRing = acidLimeDeep
    public static let gateThreshMarker = acidLimeBright
    public static let gateLookaheadAccent = freezeCyan
    public static let gateLookaheadFill = freezeFill

    public static let delayPulseCore = acidLimeBright
    public static let delayLedOn = acidLimeFocus
    public static let delayLedOff = pillBypassedLed
    public static let delaySelfOscWarn = warnAmber
    public static let delayHostSyncAccent = freezeCyan
    public static let delayHostSyncFill = freezeFill
    public static let delayActiveFill = pillActiveOlive

    // MARK: - Drum Sequencer Comp 3 Tokens (`TICKET-031`)
    public static let drumStepAccent = Color(red: 0x9E / 255.0, green: 0xF9 / 255.0, blue: 0x02 / 255.0)
    public static let drumStepNormal = Color(red: 0xF5 / 255.0, green: 0xA6 / 255.0, blue: 0x23 / 255.0)
    public static let drumStepGhost = Color(red: 0x4D / 255.0, green: 0x60 / 255.0, blue: 0x01 / 255.0)
    public static let drumStepGhostBg = Color(red: 0x2A / 255.0, green: 0x39 / 255.0, blue: 0x11 / 255.0)
    public static let drumMuteRed = Color(red: 0xE8 / 255.0, green: 0x3B / 255.0, blue: 0x45 / 255.0)
    public static let drumSoloAmber = Color(red: 0xF5 / 255.0, green: 0xA6 / 255.0, blue: 0x23 / 255.0)
    public static let drumHostSyncAccent = Color(red: 0x7C / 255.0, green: 0xE8 / 255.0, blue: 0xFF / 255.0)
    public static let drumHostSyncFill = Color(red: 0x14 / 255.0, green: 0x29 / 255.0, blue: 0x33 / 255.0)

    // MARK: - Silkscreen Lettering
    public static let silkscreenIvory = Color(red: 0xDB / 255.0, green: 0xD8 / 255.0, blue: 0xCE / 255.0)
    public static let silkscreenBrass = Color(red: 0xCF / 255.0, green: 0xC7 / 255.0, blue: 0xB2 / 255.0)
    public static let silkscreenMuted = Color(red: 0xA6 / 255.0, green: 0xA5 / 255.0, blue: 0x9C / 255.0)
    public static let silkscreenDim = Color(red: 0x80 / 255.0, green: 0x80 / 255.0, blue: 0x78 / 255.0)
    public static let dialTickMinor = Color(red: 0x8F / 255.0, green: 0x88 / 255.0, blue: 0x75 / 255.0)
    public static let dialNumeralStroke = Color(red: 0xB5 / 255.0, green: 0xAD / 255.0, blue: 0x98 / 255.0)
    public static let cabinetBadgeInk = Color(red: 0xA7 / 255.0, green: 0xA2 / 255.0, blue: 0x95 / 255.0)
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

    public enum BundledFont: UInt8, CaseIterable {
        case lexendDisplay = 0
        case publicSansUi = 1
        case barlowCondensedBold = 2
        case barlowCondensedExtraBold = 3
        case jetBrainsMonoMedium = 4
    }

    private static let fontLock = NSLock()
    nonisolated(unsafe) private static var cachedPlates: [HardwarePlate: UIImage] = [:]
    nonisolated(unsafe) private static var cachedKnobSpriteSheet: CGImage?
    nonisolated(unsafe) private static var fontsRegistered = false
    nonisolated(unsafe) private static var registeredFontPostScriptNames: [UInt8: String] = [:]

    /// Returns the bundled Asset Catalog image name for a Comp 3 hardware plate.
    public static func bundledAssetName(for plate: HardwarePlate) -> String {
        plate.assetCatalogName
    }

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
        if let mainImg = UIImage(named: plate.assetCatalogName, in: .main, compatibleWith: nil) {
            cachedPlates[plate] = mainImg
            return mainImg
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

    /// Returns the single GPU-resident `CGImage` for `knob-cream-strip.png` (9×9 = 81 frames,
    /// native 256×256 px/frame -> 2304×2304) from `Assets.xcassets`.
    /// Consumed by `AidaSpriteKnobLayerView` via `CALayer.contentsRect` for locked 120 fps playback.
    @MainActor
    public static func knobSpriteSheet() -> CGImage? {
        if let hit = cachedKnobSpriteSheet {
            return hit
        }
        let bundle = Bundle(for: AidaAudioUnit.self)
        let sheet: UIImage? = UIImage(named: "knob-cream-strip", in: bundle, compatibleWith: nil)
            ?? UIImage(named: "knob-cream-strip", in: .main, compatibleWith: nil)
        if let cg = sheet?.cgImage {
            cachedKnobSpriteSheet = cg
            return cg
        }
        return nil
    }

    @MainActor
    private static var cachedAxBafflePatch: UIImage?

    /// Returns the cached embroidered `AX` baffle cloth patch (`768x600` RGBA) from `Assets.xcassets`.
    @MainActor
    public static func axBafflePatchImage() -> UIImage? {
        if let hit = cachedAxBafflePatch {
            return hit
        }
        let bundle = Bundle(for: AidaAudioUnit.self)
        let img = UIImage(named: "ax-baffle-patch", in: bundle, compatibleWith: nil)
            ?? UIImage(named: "ax-baffle-patch", in: .main, compatibleWith: nil)
        cachedAxBafflePatch = img
        return img
    }

    /// Registers all 5 embedded TrueType fonts (`Lexend`, `Public Sans`, `Barlow Condensed`
    /// Bold & ExtraBold, `JetBrains Mono`) into process-scoped CoreText and captures their exact
    /// PostScript names (`kCTFontNameAttribute` / `CTFontCopyPostScriptName`) so `Font.custom(...)`
    /// works identically in Standalone, AUv3 `.appex`, and XCTest hosts.
    @MainActor
    public static func registerBundledFontsIfNeeded() {
        fontLock.lock()
        let already = fontsRegistered
        fontLock.unlock()
        guard !already else { return }

        var captured: [UInt8: String] = [:]

        for idx in 0..<UInt8(5) {
            var ptr: UnsafePointer<UInt8>?
            var len: Int = 0
            guard aidadx_ios_font_ttf(idx, &ptr, &len), let ptr, len > 0 else { continue }
            guard let cfData = CFDataCreate(kCFAllocatorDefault, ptr, len),
                  let descriptors = CTFontManagerCreateFontDescriptorsFromData(cfData) as? [CTFontDescriptor],
                  let first = descriptors.first
            else {
                continue
            }

            if let psName = extractPostScriptName(from: first), !psName.isEmpty {
                captured[idx] = psName
            }
            CTFontManagerRegisterFontDescriptors(descriptors as CFArray, .process, true, nil)
        }

        fontLock.lock()
        if !fontsRegistered {
            registeredFontPostScriptNames = captured
            fontsRegistered = true
        }
        fontLock.unlock()
    }

    private static func extractPostScriptName(from descriptor: CTFontDescriptor) -> String? {
        if let attr = CTFontDescriptorCopyAttribute(descriptor, kCTFontNameAttribute) as? String,
           !attr.isEmpty {
            return attr
        }
        let ctFont = CTFontCreateWithFontDescriptor(descriptor, 0.0, nil)
        let ps = CTFontCopyPostScriptName(ctFont) as String
        return ps.isEmpty ? nil : ps
    }

    /// Returns the captured CoreText PostScript name for a bundled font face, if registered.
    public static func postScriptName(for font: BundledFont) -> String? {
        fontLock.lock()
        defer { fontLock.unlock() }
        return registeredFontPostScriptNames[font.rawValue]
    }

    // MARK: - Typography (`>= 11pt` floor + registered TTF PostScript faces with `.system` fallback)

    public static func displayFont(_ size: CGFloat) -> Font {
        let clamped = max(size, 11.0)
        if let psName = postScriptName(for: .lexendDisplay) {
            return Font.custom(psName, size: clamped)
        }
        return Font.system(size: clamped, weight: .bold, design: .default)
    }

    public static func silkscreenFont(_ size: CGFloat, weight: Font.Weight = .semibold) -> Font {
        let clamped = max(size, 11.0)
        if let psName = postScriptName(for: .publicSansUi) {
            return Font.custom(psName, size: clamped).weight(weight)
        }
        return Font.system(size: clamped, weight: weight, design: .default)
    }

    public static func condensedFont(_ size: CGFloat, extraBold: Bool = false) -> Font {
        let clamped = max(size, 11.0)
        let target: BundledFont = extraBold ? .barlowCondensedExtraBold : .barlowCondensedBold
        if let psName = postScriptName(for: target) {
            return Font.custom(psName, size: clamped)
        }
        return Font.system(size: clamped, weight: extraBold ? .heavy : .bold, design: .default)
    }

    public static func monoReadoutFont(_ size: CGFloat, weight: Font.Weight = .medium) -> Font {
        let clamped = max(size, 11.0)
        if let psName = postScriptName(for: .jetBrainsMonoMedium) {
            return Font.custom(psName, size: clamped).monospacedDigit()
        }
        return Font.system(size: clamped, weight: weight, design: .monospaced)
            .monospacedDigit()
    }

    /// Compact-landscape helper allowing proportional scaling below `11pt` only for ultra-dense
    /// sub-960pt iPhone Landscape controls when explicitly requested, while keeping registered TTF faces.
    public static func compactSilkscreenFont(_ size: CGFloat, weight: Font.Weight = .semibold) -> Font {
        let clamped = max(size, 6.5)
        if let psName = postScriptName(for: .publicSansUi) {
            return Font.custom(psName, size: clamped).weight(weight)
        }
        return Font.system(size: clamped, weight: weight, design: .default)
    }

    public static func compactMonoFont(_ size: CGFloat, weight: Font.Weight = .medium) -> Font {
        let clamped = max(size, 6.5)
        if let psName = postScriptName(for: .jetBrainsMonoMedium) {
            return Font.custom(psName, size: clamped).monospacedDigit()
        }
        return Font.system(size: clamped, weight: weight, design: .monospaced)
            .monospacedDigit()
    }
}

// MARK: - Comp 3 4-Zone Proportional Stage Geometry (`crates/aidadx_ui/src/theme.rs::StageLayout`)

/// Dial scale style matching `aidadx_ui::model::DialScaleStyle`.
public enum AidaDialScaleStyle: Equatable, Hashable {
    case zeroToTen
    case centerZero
    case ticksOnly
}

/// Faceplate rotary knob layout specification matching `FACEPLATE_KNOBS`.
public struct AidaFaceplateKnobSpec: Identifiable, Equatable {
    public let address: UInt32
    public let label: String
    public let xFrac: CGFloat
    public let scale: AidaDialScaleStyle
    public let minModelInputDim: Int?

    public var id: UInt32 { address }
}

/// Faceplate chrome bat switch specification matching `FACEPLATE_SWITCHES`.
public struct AidaFaceplateSwitchSpec: Identifiable, Equatable {
    public let address: UInt32
    public let topPoleLabel: String
    public let bottomPoleLabel: String
    public let xFrac: CGFloat
    /// Matches `AidaChromeBatSwitch` polarity (`true` when `plain > 0.5` points UP).
    public let invertUpPole: Bool

    public var id: UInt32 { address }
}

/// Faceplate section header specification matching `FACEPLATE_HEADERS`.
public struct AidaFaceplateHeaderSpec: Identifiable, Equatable {
    public let title: String
    public let xFrac: CGFloat
    public var id: String { title }
}

/// Faceplate dynamic bronze bay specification matching Desktop `FACEPLATE_BAYS`.
public struct AidaFaceplateBaySpec: Identifiable, Equatable {
    public let title: String
    public let leftFrac: CGFloat
    public let rightFrac: CGFloat
    public var id: String { title }
    public var centerFrac: CGFloat { (leftFrac + rightFrac) * 0.5 }
}

/// Zone 4 `FINE-TUNE` trim slider specification matching `FINETUNE_TRIMS`.
public struct AidaFineTuneTrimSpec: Identifiable, Equatable {
    public let address: UInt32
    public let label: String
    public var id: UInt32 { address }
}

/// Zone 1 `topBar` computed non-overlapping geometry with `FINE-TUNE ⌄` and `CAB IR ⌄` dropdowns.
public struct AidaTopBarGeometry: Equatable {
    public let compactHeader: Bool
    public let ultraCompact: Bool
    public let showSubtitle: Bool
    public let showRigsButton: Bool
    public let showFullHostStatus: Bool
    public let modelSlot: CGRect
    public let cabSlot: CGRect
    public let fineTuneRect: CGRect
    public let cabIrRect: CGRect
    public let rigsRect: CGRect?
    public let hostRight: CGFloat
    public let cpuLabelLeft: CGFloat
    public let cpuBarRect: CGRect
    public let resetRect: CGRect
}

/// Zone 2 `signalChainStrip` computed geometry — 6 dead-centered signal-chain pills.
public struct AidaSignalChainGeometry: Equatable {
    public let compactMode: Bool
    public let pillRects: [CGRect]
    public let chevronXs: [CGFloat]
    public let wireLeft: CGFloat
    public let wireRight: CGFloat
    public let wireY: CGFloat
}

/// Computed `16:9` 4-zone Comp 3 stage geometry fitted inside an arbitrary iOS viewport,
/// matching `crates/aidadx_ui/src/theme.rs::StageLayout` with responsive scaling down to
/// `560 pt` compact landscape (`~656x369 pt` iPhone Landscape).
public struct AidaStageLayout: Equatable {
    public static let defaultStageWidth: CGFloat = 1280.0
    public static let defaultStageHeight: CGFloat = 720.0
    public static let compactDesktopWidth: CGFloat = 1120.0
    public static let standardMinWidth: CGFloat = 960.0
    public static let compactLandscapeFloorWidth: CGFloat = 560.0
    public static let stageAspectRatio: CGFloat = 16.0 / 9.0
    public static let minUiFontPt: CGFloat = 11.0

    // UV splits matching `crates/aidadx_ui/src/theme.rs` for mastered dark-studio `amp-head-chassis.png` (`1920x902`)
    public static let chassisBaffleTopUV: CGFloat = 0.15948
    public static let chassisFaceplateTopUV: CGFloat = 0.59483
    public static let baffleTopBevelStartUV: CGFloat = 0.048
    public static let baffleTopBevelEndUV: CGFloat = 0.108
    public static let baffleInnerTopUV: CGFloat = 0.180
    public static let baffleInnerBotUV: CGFloat = 0.820
    public static let baffleBotBevelStartUV: CGFloat = 0.950

    public static let faceplateBays: [AidaFaceplateBaySpec] = [
        AidaFaceplateBaySpec(title: "POWER & INPUT", leftFrac: 0.064, rightFrac: 0.254),
        AidaFaceplateBaySpec(title: "NEURAL", leftFrac: 0.254, rightFrac: 0.406),
        AidaFaceplateBaySpec(title: "TONE STACK", leftFrac: 0.406, rightFrac: 0.703),
        AidaFaceplateBaySpec(title: "POWER AMP", leftFrac: 0.703, rightFrac: 0.855),
        AidaFaceplateBaySpec(title: "MASTER", leftFrac: 0.855, rightFrac: 0.936),
    ]

    public static let faceplateDividers: [CGFloat] = [0.254, 0.406, 0.703, 0.855]

    public static let sectionHeaders: [AidaFaceplateHeaderSpec] = [
        AidaFaceplateHeaderSpec(title: "POWER & INPUT", xFrac: 0.1590),
        AidaFaceplateHeaderSpec(title: "NEURAL", xFrac: 0.3300),
        AidaFaceplateHeaderSpec(title: "TONE STACK", xFrac: 0.5545),
        AidaFaceplateHeaderSpec(title: "POWER AMP", xFrac: 0.7790),
        AidaFaceplateHeaderSpec(title: "MASTER", xFrac: 0.8955),
    ]

    public static let faceplateKnobs: [AidaFaceplateKnobSpec] = [
        AidaFaceplateKnobSpec(address: 1, label: "INPUT", xFrac: 0.2140, scale: .centerZero, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 18, label: "PARAM 1", xFrac: 0.2980, scale: .ticksOnly, minModelInputDim: 2),
        AidaFaceplateKnobSpec(address: 19, label: "PARAM 2", xFrac: 0.3640, scale: .ticksOnly, minModelInputDim: 3),
        AidaFaceplateKnobSpec(address: 5, label: "BASS", xFrac: 0.5370, scale: .centerZero, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 7, label: "MID", xFrac: 0.6020, scale: .centerZero, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 11, label: "TREBLE", xFrac: 0.6680, scale: .centerZero, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 13, label: "DEPTH", xFrac: 0.7460, scale: .ticksOnly, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 14, label: "PRESENCE", xFrac: 0.8120, scale: .ticksOnly, minModelInputDim: nil),
        AidaFaceplateKnobSpec(address: 15, label: "OUTPUT", xFrac: 0.8960, scale: .centerZero, minModelInputDim: nil),
    ]

    public static let faceplateSwitches: [AidaFaceplateSwitchSpec] = [
        AidaFaceplateSwitchSpec(address: 17, topPoleLabel: "ON", bottomPoleLabel: "BYP", xFrac: 0.1580, invertUpPole: false),
        AidaFaceplateSwitchSpec(address: 4, topPoleLabel: "PRE", bottomPoleLabel: "POST", xFrac: 0.4380, invertUpPole: true),
        AidaFaceplateSwitchSpec(address: 10, topPoleLabel: "PEAK", bottomPoleLabel: "BP", xFrac: 0.4820, invertUpPole: false),
    ]

    public static let fineTuneTrims: [AidaFineTuneTrimSpec] = [
        AidaFineTuneTrimSpec(address: 6, label: "BFREQ"),
        AidaFineTuneTrimSpec(address: 8, label: "MFREQ"),
        AidaFineTuneTrimSpec(address: 9, label: "MID Q"),
        AidaFineTuneTrimSpec(address: 12, label: "TFREQ"),
        AidaFineTuneTrimSpec(address: 0, label: "ANTI-ALIAS"),
    ]

    public let viewport: CGRect
    public let stage: CGRect
    public let scale: CGFloat
    public let isCompactLandscape: Bool
    public let topBar: CGRect
    public let signalChainStrip: CGRect
    public let ampHeadUnit: CGRect
    public let baffleStage: CGRect
    public let faceplateBand: CGRect
    public let pilotJewel: CGRect
    public let bottomBar: CGRect

    /// Computes a full-bleed fluid 4-zone stage filling `100%` of `viewportSize` (ZERO black
    /// letterbox or pillarbox bars across iPad `4:3`/`1.44:1`, Desktop `16:9`, and iPhone `2.16:1`).
    public static func compute(viewportSize: CGSize) -> AidaStageLayout {
        let vw = max(viewportSize.width, compactLandscapeFloorWidth)
        let vh = max(viewportSize.height, compactLandscapeFloorWidth / stageAspectRatio)
        let viewport = CGRect(x: 0, y: 0, width: vw, height: vh)
        let stage = viewport
        let scale = min(stage.width / defaultStageWidth, stage.height / defaultStageHeight)
        let isCompactLandscape = stage.width < standardMinWidth || stage.height < 480.0

        // Zone 1: Top bar — full width, flush top
        let topH = clampCG(stage.height * 0.068, min: isCompactLandscape ? 32.0 : 44.0, max: 54.0)
        let topBar = CGRect(x: stage.minX, y: stage.minY, width: stage.width, height: topH)

        // Zone 4: TONEX-style Bottom Utility Bar — full width, flush bottom
        let botH = clampCG(stage.height * 0.084, min: isCompactLandscape ? 40.0 : 50.0, max: 60.0)
        let bottomBar = CGRect(
            x: stage.minX,
            y: stage.maxY - botH,
            width: stage.width,
            height: botH
        )

        // Zone 2: Signal chain strip — full width, right under topBar
        let stripGap = clampCG(stage.height * 0.012, min: 4.0, max: 12.0)
        let stripH = clampCG(stage.height * 0.062, min: isCompactLandscape ? 26.0 : 34.0, max: 44.0)
        let signalChainStrip = CGRect(
            x: stage.minX,
            y: topBar.maxY + stripGap,
            width: stage.width,
            height: stripH
        )

        // Zone 3: Amp-Head Cabinet — lock to exact 1:1 natural aspect ratio of `amp-head-chassis.png`
        // (`1920x902` = 2.128603) centered between Zone 2 and Zone 4 so zero stretching ever occurs.
        let ampGapTop = clampCG(stage.height * 0.010, min: 4.0, max: 10.0)
        let ampGapBot = clampCG(stage.height * 0.010, min: 4.0, max: 10.0)
        let ampTopBound = signalChainStrip.maxY + ampGapTop
        let ampBottomBound = bottomBar.minY - ampGapBot
        let availH = max(ampBottomBound - ampTopBound, 160.0)
        let sideMargin = clampCG(stage.width * 0.016, min: 6.0, max: 24.0)
        let availW = max(stage.width - sideMargin * 2.0, 320.0)
        let chassisAspect: CGFloat = 1920.0 / 902.0
        let ampW: CGFloat
        let ampH: CGFloat
        if availH * chassisAspect <= availW {
            ampH = availH
            ampW = availH * chassisAspect
        } else {
            ampW = availW
            ampH = availW / chassisAspect
        }
        let ampHeadUnit = CGRect(
            x: stage.minX + (stage.width - ampW) * 0.5,
            y: ampTopBound + (availH - ampH) * 0.5,
            width: ampW,
            height: ampH
        )

        // Exact natural UV bounds of `amp-head-chassis.png` (`1920x902`) — 1:1 unstretched:
        let faceplateBand = CGRect(
            x: ampHeadUnit.minX,
            y: ampHeadUnit.minY + ampHeadUnit.height * chassisFaceplateTopUV,
            width: ampHeadUnit.width,
            height: ampHeadUnit.height * (1.0 - chassisFaceplateTopUV)
        )
        let baffleStage = CGRect(
            x: ampHeadUnit.minX + ampHeadUnit.width * 0.0597,
            y: ampHeadUnit.minY + ampHeadUnit.height * chassisBaffleTopUV,
            width: ampHeadUnit.width * 0.8806,
            height: ampHeadUnit.height * (0.58621 - chassisBaffleTopUV)
        )

        let origSpan: CGFloat = 1.0 - chassisFaceplateTopUV
        let controlCy = faceplateBand.minY + ((0.7140 - chassisFaceplateTopUV) / origSpan) * faceplateBand.height
        let jewelD = min(ampHeadUnit.width * 0.043, faceplateBand.height * 0.23)
        let pilotJewel = CGRect(
            x: ampHeadUnit.minX + ampHeadUnit.width * 0.1040 - jewelD * 0.5,
            y: controlCy - jewelD * 0.5,
            width: jewelD,
            height: jewelD
        )

        return AidaStageLayout(
            viewport: viewport,
            stage: stage,
            scale: scale,
            isCompactLandscape: isCompactLandscape,
            topBar: topBar,
            signalChainStrip: signalChainStrip,
            ampHeadUnit: ampHeadUnit,
            baffleStage: baffleStage,
            faceplateBand: faceplateBand,
            pilotJewel: pilotJewel,
            bottomBar: bottomBar
        )
    }

    public static func fit16_9(in bounds: CGRect) -> CGRect {
        let vw = max(bounds.width, 1.0)
        let vh = max(bounds.height, 1.0)
        let (stageW, stageH): (CGFloat, CGFloat) = if vw / vh > stageAspectRatio {
            (vh * stageAspectRatio, vh)
        } else {
            (vw, vw / stageAspectRatio)
        }
        return CGRect(
            x: bounds.minX + (vw - stageW) * 0.5,
            y: bounds.minY + (vh - stageH) * 0.5,
            width: stageW,
            height: stageH
        )
    }

    public static func subRect(
        of parent: CGRect,
        left: CGFloat,
        top: CGFloat,
        width: CGFloat,
        height: CGFloat
    ) -> CGRect {
        CGRect(
            x: parent.minX + parent.width * left,
            y: parent.minY + parent.height * top,
            width: parent.width * width,
            height: parent.height * height
        )
    }

    public func faceplateY(_ origChassisYFrac: CGFloat) -> CGFloat {
        let origSpan = 1.0 - Self.chassisFaceplateTopUV
        return faceplateBand.minY + ((origChassisYFrac - Self.chassisFaceplateTopUV) / origSpan) * faceplateBand.height
    }

    public func faceplateH(_ origChassisHFrac: CGFloat) -> CGFloat {
        let origSpan = 1.0 - Self.chassisFaceplateTopUV
        return (origChassisHFrac / origSpan) * faceplateBand.height
    }

    public func uiFontPx(_ cqwFraction: CGFloat) -> CGFloat {
        if isCompactLandscape {
            return max(stage.width * cqwFraction, 9.5)
        }
        return max(stage.width * cqwFraction, Self.minUiFontPt)
    }

    public func displayFontPx(_ cqwFraction: CGFloat) -> CGFloat {
        if isCompactLandscape {
            return max(stage.width * cqwFraction, 10.0)
        }
        return max(stage.width * cqwFraction, Self.minUiFontPt)
    }

    /// Computes non-overlapping Zone 1 `topBar` geometry across standard desktop (`>= 960 pt`)
    /// and compact iPhone Landscape (`560 <= stage.w < 960 pt`), with `FINE-TUNE ⌄` and `CAB IR ⌄`.
    public func computeTopBarGeometry(includeRigsButton: Bool = true) -> AidaTopBarGeometry {
        let w = topBar.width
        let h = topBar.height
        let cy = topBar.midY
        let compactHeader = w < 1080.0
        let ultraCompact = w < 760.0
        let showSubtitle = w >= 760.0
        let showRigsBtn = includeRigsButton && w >= 900.0

        let padX: CGFloat = ultraCompact ? 6.0 : (compactHeader ? 8.0 : w * 0.011)
        let slotH = min(max(h * 0.72, 22.0), h - 4.0)
        let slotY = cy - slotH * 0.5
        let btnH = min(max(slotH * 0.90, 22.0), h - 4.0)
        let btnY = cy - btnH * 0.5

        let rightEdge = topBar.maxX - padX
        let gearW: CGFloat = ultraCompact ? 22.0 : max(w * 0.020, 24.0)
        let gearH = min(slotH * 0.88, btnH)
        let resetRect = CGRect(x: rightEdge - gearW, y: cy - gearH * 0.5, width: gearW, height: gearH)

        let cpuBarW: CGFloat = ultraCompact ? 16.0 : (compactHeader ? 22.0 : max(w * 0.024, 26.0))
        let cpuBarH: CGFloat = max(h * 0.16, 6.0)
        let cpuGap: CGFloat = ultraCompact ? 4.0 : (compactHeader ? 5.0 : w * 0.008)
        let cpuBarRect = CGRect(
            x: resetRect.minX - cpuGap - cpuBarW,
            y: cy - cpuBarH * 0.5,
            width: cpuBarW,
            height: cpuBarH
        )

        let cpuLabelW: CGFloat = ultraCompact ? 20.0 : 24.0
        let cpuLabelGap: CGFloat = ultraCompact ? 3.0 : (compactHeader ? 4.0 : 6.0)
        let cpuLabelLeft = cpuBarRect.minX - cpuLabelGap - cpuLabelW

        let hostGap: CGFloat = ultraCompact ? 4.0 : (compactHeader ? 6.0 : w * 0.010)
        let hostRight = cpuLabelLeft - hostGap
        let hostReserve: CGFloat = ultraCompact ? 44.0 : (compactHeader ? 54.0 : 88.0)

        let rigsW: CGFloat = showRigsBtn ? (w < 1080.0 ? 44.0 : 52.0) : 0.0
        let rigsGap: CGFloat = showRigsBtn ? 4.0 : 0.0
        let rigsRect: CGRect? = showRigsBtn
            ? CGRect(x: hostRight - hostReserve - rigsW, y: btnY, width: rigsW, height: btnH)
            : nil

        let brandEndX = topBar.minX + (ultraCompact ? w * 0.115 : (showSubtitle ? w * 0.188 : w * 0.145))
        let modelLabelW: CGFloat = ultraCompact ? 24.0 : 30.0
        let cabLabelW: CGFloat = ultraCompact ? 24.0 : 30.0
        let innerGap: CGFloat = ultraCompact ? 4.0 : 6.0

        let fineTuneW: CGFloat = ultraCompact ? 64.0 : (compactHeader ? 80.0 : Self.clampCG(w * 0.078, min: 88.0, max: 104.0))
        let cabIrW: CGFloat = ultraCompact ? 54.0 : (compactHeader ? 68.0 : Self.clampCG(w * 0.064, min: 72.0, max: 86.0))

        let controlsLeftLimit = (rigsRect?.minX ?? (hostRight - hostReserve)) - rigsGap
        let fixedButtonsW = fineTuneW + innerGap + cabIrW
        let slotsAvail = max(controlsLeftLimit - brandEndX - modelLabelW - cabLabelW - innerGap * 3.0 - fixedButtonsW, 120.0)
        let slotW = min(slotsAvail * 0.5, w * 0.218)

        let modelSlot = CGRect(x: brandEndX + modelLabelW, y: slotY, width: slotW, height: slotH)
        let cabSlot = CGRect(x: modelSlot.maxX + innerGap + cabLabelW, y: slotY, width: slotW, height: slotH)
        let fineTuneRect = CGRect(x: cabSlot.maxX + innerGap, y: btnY, width: fineTuneW, height: btnH)
        let cabIrRect = CGRect(x: fineTuneRect.maxX + innerGap, y: btnY, width: cabIrW, height: btnH)

        let showFullHostStatus = !compactHeader && (hostRight - (rigsRect?.maxX ?? cabIrRect.maxX) >= 92.0)

        return AidaTopBarGeometry(
            compactHeader: compactHeader,
            ultraCompact: ultraCompact,
            showSubtitle: showSubtitle,
            showRigsButton: showRigsBtn,
            showFullHostStatus: showFullHostStatus,
            modelSlot: modelSlot,
            cabSlot: cabSlot,
            fineTuneRect: fineTuneRect,
            cabIrRect: cabIrRect,
            rigsRect: rigsRect,
            hostRight: hostRight,
            cpuLabelLeft: cpuLabelLeft,
            cpuBarRect: cpuBarRect,
            resetRect: resetRect
        )
    }

    /// Computes dead-centered Zone 2 `signalChainStrip` geometry (6 pills + 5 flow chevrons,
    /// no IN/OUT meters or Audio Input pill).
    public func computeSignalChainGeometry() -> AidaSignalChainGeometry {
        let wireY = signalChainStrip.midY
        let pillH = min(max(signalChainStrip.height * 0.82, 22.0), signalChainStrip.height)
        let pillY = wireY - pillH * 0.5
        let compactMode = stage.width < 960.0
        let outerPad: CGFloat = compactMode ? 8.0 : max(stage.width * 0.015, 12.0)
        var pillW: CGFloat = compactMode
            ? Self.clampCG(stage.width * 0.112, min: 64.0, max: 112.0)
            : Self.clampCG(stage.width * 0.098, min: 108.0, max: 132.0)
        var gap: CGFloat = compactMode ? 8.0 : max(stage.width * 0.014, 12.0)

        let avail = max(stage.width - outerPad * 2.0, 0.0)
        var total = pillW * 6.0 + gap * 5.0
        if total > avail {
            let minGap: CGFloat = compactMode ? 4.0 : 8.0
            let maxGap = (avail - pillW * 6.0) / 5.0
            if maxGap >= minGap {
                gap = maxGap
            } else {
                gap = minGap
                pillW = max((avail - gap * 5.0) / 6.0, 48.0)
            }
            total = pillW * 6.0 + gap * 5.0
        }

        let startX = stage.midX - total * 0.5
        var pills: [CGRect] = []
        pills.reserveCapacity(6)
        var x = startX
        for _ in 0..<6 {
            let rect = CGRect(x: x, y: pillY, width: pillW, height: pillH)
            pills.append(rect)
            x += pillW + gap
        }

        let chevronXs: [CGFloat] = [
            pills[0].maxX + gap * 0.5,
            pills[1].maxX + gap * 0.5,
            pills[2].maxX + gap * 0.5,
            pills[3].maxX + gap * 0.5,
            pills[4].maxX + gap * 0.5,
        ]

        return AidaSignalChainGeometry(
            compactMode: compactMode,
            pillRects: pills,
            chevronXs: chevronXs,
            wireLeft: pills[0].midX,
            wireRight: pills[5].midX,
            wireY: wireY
        )
    }

    private static func clampCG(_ v: CGFloat, min minV: CGFloat, max maxV: CGFloat) -> CGFloat {
        Swift.min(Swift.max(v, minV), maxV)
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
