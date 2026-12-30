import AudioToolbox
import Combine
import Foundation
import SwiftUI

/// Selectable preset item in the `.aidax`/`.json` Neural Model or `.wav`/`.flac` Cabinet IR slot.
public struct AidaPresetItem: Identifiable, Equatable {
    public let displayName: String
    public let stateValue: String
    public var id: String { stateValue }
}

/// Saved user Rig encapsulating complete parameter state (`0..=86` + drums) and model/cabinet paths.
public struct AidaUserRig: Identifiable, Codable, Equatable {
    public let id: UUID
    public var name: String
    public var stateJson: String
    public var modelName: String
    public var cabinetName: String
    public var updatedAt: Date

    public init(
        id: UUID = UUID(),
        name: String,
        stateJson: String,
        modelName: String,
        cabinetName: String,
        updatedAt: Date = Date()
    ) {
        self.id = id
        self.name = name
        self.stateJson = stateJson
        self.modelName = modelName
        self.cabinetName = cabinetName
        self.updatedAt = updatedAt
    }
}

/// Canonical 7-block compact iOS signal-chain order (`GATE -> AMP -> EQ -> CAB -> DELAY -> REV 1 -> REV 2`).
public enum AidaSignalBlock: String, CaseIterable, Identifiable {
    case gate
    case amp
    case eq
    case cab
    case delay
    case reverb
    case reverb2

    public var id: String { rawValue }

    public var shortTitle: String {
        switch self {
        case .gate: return "GATE"
        case .amp: return "AMP"
        case .eq: return "EQ"
        case .cab: return "CAB"
        case .delay: return "DELAY"
        case .reverb: return "REV 1"
        case .reverb2: return "REV 2"
        }
    }

    public var subtitle: String {
        switch self {
        case .gate: return "Raw-DI Key Sidechain · Hysteresis FSM"
        case .amp: return "Front-Plate Gain & Conditioning"
        case .eq: return "Tone Stack & Mid Filter"
        case .cab: return "Zero-Latency Two-Stage FFT Convolver"
        case .delay: return "Mono-to-Stereo FX Loop"
        case .reverb: return "Aether Algorithmic Reverb"
        case .reverb2: return "NHE Taj Mahal Chorused Hall"
        }
    }

    public var bypassAddress: UInt32 {
        switch self {
        case .gate: return AidaExtParamAddr.gateBypass
        case .amp: return AidaParamAddr.netBypass.rawValue
        case .eq: return AidaParamAddr.eqBypass.rawValue
        case .cab: return AidaParamAddr.cabBypass.rawValue
        case .delay: return AidaExtParamAddr.delayBypass
        case .reverb: return AidaExtParamAddr.reverbBypass
        case .reverb2: return AidaExtParamAddr.reverb2Bypass
        }
    }

    public var dwarfAccentColor: Color {
        switch self {
        case .gate: return AidaTheme.blockGate
        case .amp: return AidaTheme.blockAmp
        case .eq: return AidaTheme.blockEq
        case .cab: return AidaTheme.blockCab
        case .delay: return AidaTheme.blockDelay
        case .reverb: return AidaTheme.blockReverb1
        case .reverb2: return AidaTheme.blockReverb2
        }
    }

    public var dwarfActiveFill: Color {
        switch self {
        case .gate: return AidaTheme.blockGateFill
        case .amp: return AidaTheme.blockAmpFill
        case .eq: return AidaTheme.blockEqFill
        case .cab: return AidaTheme.blockCabFill
        case .delay: return AidaTheme.blockDelayFill
        case .reverb: return AidaTheme.blockReverb1Fill
        case .reverb2: return AidaTheme.blockReverb2Fill
        }
    }
}

/// Mutually exclusive modal overlays / bays in Landscape Comp 3 Studio mode (and Drums/Rigs/Settings).
public enum AidaActiveBay: String, Equatable, Hashable, Identifiable {
    case gate
    case delay
    case reverb
    case reverb2
    case fineTune
    case cabIR
    case presets
    case drums
    case tuner
    case standaloneSettings
    case rigs

    public var id: String { rawValue }
}

/// Canonical legacy parameter address enum matching `aidadx_core::pipeline::ParameterIndex` (`0..=20`).
public enum AidaParamAddr: UInt32, CaseIterable {
    case inLpf = 0
    case inLevel = 1
    case netBypass = 2
    case eqBypass = 3
    case eqPos = 4
    case bass = 5
    case bFreq = 6
    case mid = 7
    case mFreq = 8
    case midQ = 9
    case mType = 10
    case treble = 11
    case tFreq = 12
    case depth = 13
    case presence = 14
    case outLevel = 15
    case cabBypass = 16
    case globalBypass = 17
    case param1 = 18
    case param2 = 19
    case dcBlocker = 20
}

/// Canonical extended parameter address constants (`24..=86`) matching `aidadx_core::pipeline`.
public enum AidaExtParamAddr {
    // Noise Gate (`24..=34`)
    public static let gateBypass: UInt32 = 24
    public static let gateThresh: UInt32 = 25
    public static let gateHyst: UInt32 = 26
    public static let gateAttack: UInt32 = 27
    public static let gateHold: UInt32 = 28
    public static let gateRelease: UInt32 = 29
    public static let gateRange: UInt32 = 30
    public static let gateScHpf: UInt32 = 31
    public static let gatePos: UInt32 = 32
    public static let gateMode: UInt32 = 33
    public static let gateLookahead: UInt32 = 34

    // Chromatic Tuner (`35..=39`)
    public static let tunerActive: UInt32 = 35
    public static let tunerMute: UInt32 = 36
    public static let tunerRefA4: UInt32 = 37
    public static let tunerDisplay: UInt32 = 38
    public static let tunerAccidentals: UInt32 = 39

    // Stereo Delay (`40..=55`)
    public static let delayBypass: UInt32 = 40
    public static let delayMode: UInt32 = 41
    public static let delaySync: UInt32 = 42
    public static let delayTimeMs: UInt32 = 43
    public static let delaySubdiv: UInt32 = 44
    public static let delayRatio: UInt32 = 45
    public static let delayFeedback: UInt32 = 46
    public static let delayMix: UInt32 = 47
    public static let delayLoCut: UInt32 = 48
    public static let delayHiCut: UInt32 = 49
    public static let delayModRate: UInt32 = 50
    public static let delayModDepth: UInt32 = 51
    public static let delayDrive: UInt32 = 52
    public static let delayDuck: UInt32 = 53
    public static let delayWidth: UInt32 = 54
    public static let delayTrails: UInt32 = 55

    // Vintage Reverb (`56..=75`)
    public static let reverbBypass: UInt32 = 56
    public static let reverbMode: UInt32 = 57
    public static let reverbColor: UInt32 = 58
    public static let reverbMix: UInt32 = 59
    public static let reverbPreDelay: UInt32 = 60
    public static let reverbDecay: UInt32 = 61
    public static let reverbSize: UInt32 = 62
    public static let reverbAttack: UInt32 = 63
    public static let reverbDiffEarly: UInt32 = 64
    public static let reverbDiffLate: UInt32 = 65
    public static let reverbDampHf: UInt32 = 66
    public static let reverbDampHs: UInt32 = 67
    public static let reverbDampBf: UInt32 = 68
    public static let reverbDampBm: UInt32 = 69
    public static let reverbModRate: UInt32 = 70
    public static let reverbModDepth: UInt32 = 71
    public static let reverbLoCut: UInt32 = 72
    public static let reverbHiCut: UInt32 = 73
    public static let reverbFreeze: UInt32 = 74
    public static let reverbTrails: UInt32 = 75

    // Neural Model Oversampling (`76`: `0 = 1x, 1 = 2x, 2 = 4x`)
    public static let oversampling: UInt32 = 76

    // Rock & Metal Drum Machine & Step Sequencer (`77..=86`)
    public static let drumPlay: UInt32 = 77
    public static let drumHostSync: UInt32 = 78
    public static let drumBpm: UInt32 = 79
    public static let drumLevel: UInt32 = 80
    public static let drumSmash: UInt32 = 81
    public static let drumGlue: UInt32 = 108
    public static let drumRoom: UInt32 = 82
    public static let drumSwing: UInt32 = 83
    public static let drumHumanize: UInt32 = 84
    public static let drumRateMult: UInt32 = 85
    public static let drumPatternIdx: UInt32 = 86

    // Spatial Cab IR (`87..=93`)
    public static let ir1Dist: UInt32 = 87
    public static let ir1Pos: UInt32 = 88
    public static let ir1Angle: UInt32 = 89
    public static let ir2Dist: UInt32 = 90
    public static let ir2Pos: UInt32 = 91
    public static let ir2Angle: UInt32 = 92
    public static let irBlend: UInt32 = 93

    // Reverb 2 — NHE Taj Mahal Chorused Hall (`98..=107`)
    public static let reverb2Bypass: UInt32 = 98
    public static let reverb2Mix: UInt32 = 99
    public static let reverb2PreDelay: UInt32 = 100
    public static let reverb2Decay: UInt32 = 101
    public static let reverb2Diffusion: UInt32 = 102
    public static let reverb2ChorusSpeed: UInt32 = 103
    public static let reverb2ChorusDepth: UInt32 = 104
    public static let reverb2ChorusFeedback: UInt32 = 105
    public static let reverb2Vintage: UInt32 = 106
    public static let reverb2Trails: UInt32 = 107
}

/// Curated factory presets for Reverb 2 (NHE Taj Mahal), matching `aidadx_core::pipeline::TajMahalPreset`.
public enum AidaTajMahalPreset: String, CaseIterable, Identifiable {
    case taj1988 = "1988"
    case studioHall = "STUDIO HALL"
    case wideChorus = "WIDE CHORUS"
    case ambientWash = "AMBIENT WASH"

    public var id: String { rawValue }

    public var values: (preDelay: Float, decay: Float, diffusion: Float, chorusSpeed: Float, chorusDepth: Float, chorusFeedback: Float, vintage: Bool) {
        switch self {
        case .taj1988:
            return (81.0, 72.0, 9.0, 61.0, 31.0, 20.0, true)
        case .studioHall:
            return (35.0, 58.0, 8.0, 32.0, 18.0, 12.0, true)
        case .wideChorus:
            return (65.0, 68.0, 9.0, 70.0, 68.0, 35.0, true)
        case .ambientWash:
            return (110.0, 92.0, 9.0, 48.0, 52.0, 42.0, false)
        }
    }
}

// MARK: - Tap Tempo Tracker (40..=300 BPM, 8 Taps, 2.5 s Reset)

/// Zero-allocation tap-tempo tracker matching `crates/aidadx_ui/src/model.rs::TapTempoTracker`
/// (`40..=300 BPM`, 8 recent taps, resets after `2.5 s` pause).
public struct AidaTapTempoTracker: Equatable {
    public static let maxTaps: Int = 8
    public static let resetSeconds: TimeInterval = 2.5
    public static let minBpm: Double = 40.0
    public static let maxBpm: Double = 300.0

    public private(set) var timestamps: [TimeInterval] = []
    public private(set) var lastBpm: Double?

    public init() {}

    public mutating func reset() {
        timestamps.removeAll(keepingCapacity: true)
        lastBpm = nil
    }

    @discardableResult
    public mutating func tap(at nowSec: TimeInterval = ProcessInfo.processInfo.systemUptime) -> Double? {
        guard nowSec.isFinite else { return nil }
        if let last = timestamps.last {
            if nowSec <= last || (nowSec - last) > Self.resetSeconds {
                reset()
            }
        }
        if timestamps.count >= Self.maxTaps {
            timestamps.removeFirst(timestamps.count - Self.maxTaps + 1)
        }
        timestamps.append(nowSec)
        guard timestamps.count >= 2 else {
            lastBpm = nil
            return nil
        }
        let span = timestamps[timestamps.count - 1] - timestamps[0]
        let intervals = Double(timestamps.count - 1)
        let avgDt = span / intervals
        guard avgDt.isFinite, avgDt > 0.0 else {
            lastBpm = nil
            return nil
        }
        let bpm = min(max(60.0 / avgDt, Self.minBpm), Self.maxBpm)
        lastBpm = bpm
        return bpm
    }
}

// MARK: - Drum Machine & Step Sequencer Models (Mirroring Rust `aidadx_core::pipeline::drums`)

public enum DrumTimeSignature: String, CaseIterable, Codable, Identifiable, Equatable {
    case fourFour = "4/4"
    case threeFour = "3/4"
    case sixEight = "6/8"
    case fiveFour = "5/4"
    case sevenEight = "7/8"

    public var id: String { rawValue }
    public var label: String { rawValue }

    public var stepsPerBar: Int {
        switch self {
        case .fourFour: return 16
        case .threeFour, .sixEight: return 12
        case .fiveFour: return 20
        case .sevenEight: return 14
        }
    }

    public var beatsPerBar: Double {
        switch self {
        case .fourFour: return 4.0
        case .threeFour, .sixEight: return 3.0
        case .fiveFour: return 5.0
        case .sevenEight: return 3.5
        }
    }

    public func isBeatGroupAlt(stepInBar: Int) -> Bool {
        switch self {
        case .fourFour, .threeFour, .fiveFour:
            return (stepInBar / 4) % 2 == 1
        case .sixEight:
            return (stepInBar / 6) % 2 == 1
        case .sevenEight:
            return stepInBar >= 4 && stepInBar < 8
        }
    }

    public func beatRulerLabel(stepInBar: Int) -> Int? {
        guard stepInBar >= 0 && stepInBar < stepsPerBar else { return nil }
        switch self {
        case .fourFour, .threeFour, .fiveFour:
            return (stepInBar % 4 == 0) ? (stepInBar / 4 + 1) : nil
        case .sixEight:
            return (stepInBar % 6 == 0) ? (stepInBar / 6 + 1) : nil
        case .sevenEight:
            switch stepInBar {
            case 0: return 1
            case 4: return 2
            case 8: return 3
            default: return nil
            }
        }
    }
}

public enum DrumPadId: Int, CaseIterable, Codable, Identifiable, Equatable {
    case kick = 0
    case snare = 1
    case sidestick = 2
    case hiHatClosed = 3
    case hiHatOpen = 4
    case rackTom1 = 5
    case rackTom2 = 6
    case floorTom = 7
    case crashL = 8
    case crashR = 9
    case ride = 10
    case china = 11

    public var id: Int { rawValue }

    public var shortName: String {
        switch self {
        case .kick: return "KICK"
        case .snare: return "SNARE"
        case .sidestick: return "STICK"
        case .hiHatClosed: return "HH CL"
        case .hiHatOpen: return "HH OP"
        case .rackTom1: return "TOM 1"
        case .rackTom2: return "TOM 2"
        case .floorTom: return "FL TOM"
        case .crashL: return "CRSH L"
        case .crashR: return "CRSH R"
        case .ride: return "RIDE"
        case .china: return "CHINA"
        }
    }

    public var fullName: String {
        switch self {
        case .kick: return "Kick"
        case .snare: return "Snare"
        case .sidestick: return "Sidestick"
        case .hiHatClosed: return "Hi-Hat Closed"
        case .hiHatOpen: return "Hi-Hat Open"
        case .rackTom1: return "Rack Tom 1"
        case .rackTom2: return "Rack Tom 2"
        case .floorTom: return "Floor Tom"
        case .crashL: return "Crash L"
        case .crashR: return "Crash R"
        case .ride: return "Ride / Bell"
        case .china: return "China"
        }
    }

    public var defaultPan: Float {
        switch self {
        case .kick, .snare: return 0.0
        case .sidestick: return -0.10
        case .hiHatClosed, .hiHatOpen: return -0.35
        case .rackTom1: return -0.25
        case .rackTom2: return 0.15
        case .floorTom: return 0.40
        case .crashL: return -0.55
        case .crashR: return 0.55
        case .ride: return 0.45
        case .china: return -0.45
        }
    }

    /// Guitar-Tab vertical pad order for `All 12` (Cymbals top -> Shells -> Kick bottom).
    public static let tabOrderAll12: [DrumPadId] = [
        .china, .ride, .crashR, .crashL, .hiHatOpen, .hiHatClosed,
        .rackTom1, .rackTom2, .floorTom, .sidestick, .snare, .kick
    ]

    /// Guitar-Tab vertical pad order for `Core 8`.
    public static let tabOrderCore8: [DrumPadId] = [
        .ride, .crashL, .hiHatOpen, .hiHatClosed, .rackTom1, .floorTom, .snare, .kick
    ]

    /// Four pads hidden in `Core 8` mode.
    public static let hiddenInCore8: [DrumPadId] = [
        .china, .crashR, .rackTom2, .sidestick
    ]
}

public enum DrumViewTab: String, CaseIterable, Identifiable, Equatable {
    case grid
    case midi
    case mixer

    public var id: String { rawValue }
    public var label: String { rawValue.uppercased() }
}

public enum DrumPadScope: String, CaseIterable, Identifiable, Equatable {
    case core8
    case all12

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .core8: return "Core 8"
        case .all12: return "All 12"
        }
    }
}

public enum DrumPlaybackSource: String, Codable, CaseIterable, Equatable {
    case grid
    case midi

    public var label: String {
        switch self {
        case .grid: return "GRID"
        case .midi: return "MIDI"
        }
    }
}

public enum DrumMidiMapPreset: String, Codable, CaseIterable, Identifiable, Equatable {
    case gm = "GM"
    case ggd = "GGD"
    case ezd = "EZD"

    public var id: String { rawValue }

    public var shortLabel: String { rawValue }

    public var label: String {
        switch self {
        case .gm: return "General MIDI"
        case .ggd: return "GGD / Kontakt"
        case .ezd: return "Superior / EZD"
        }
    }
}

public struct DrumStepCell: Codable, Equatable {
    public var velocity: UInt8
    public var ratchet: UInt8
    public var probability: UInt8

    public static let off = DrumStepCell(velocity: 0, ratchet: 1, probability: 100)

    public init(velocity: UInt8, ratchet: UInt8 = 1, probability: UInt8 = 100) {
        self.velocity = min(velocity, 127)
        self.ratchet = ratchet >= 2 ? 2 : 1
        self.probability = min(probability, 100)
    }

    public var isActive: Bool { velocity > 0 }
    public var isAccent: Bool { velocity >= 120 }
    public var isGhost: Bool { velocity > 0 && velocity < 70 }
}

/// Complete 1–4 bar Step Sequencer pattern mirroring Rust `StepPattern` (`to_compact_json` / `from_compact_json`).
public struct DrumStepPattern: Equatable, Codable {
    public static let maxBars = 4
    public static let maxStepsPerBar = 20
    public static let maxTotalSteps = 80
    public static let numPads = 12

    public var name: String
    public var bars: Int
    public var timeSignature: DrumTimeSignature
    public var defaultBpm: Float
    public var defaultSwing: Float
    public var cells: [[DrumStepCell]]

    public init(
        name: String = "Double-Kick Metal",
        bars: Int = 2,
        timeSignature: DrumTimeSignature = .fourFour,
        defaultBpm: Float = 160.0,
        defaultSwing: Float = 0.0
    ) {
        self.name = name
        self.bars = Self.sanitizeBars(bars)
        self.timeSignature = timeSignature
        self.defaultBpm = min(max(defaultBpm.isFinite ? defaultBpm : 135.0, 40.0), 260.0)
        self.defaultSwing = min(max(defaultSwing.isFinite ? defaultSwing : 0.0, 0.0), 50.0)
        self.cells = Array(
            repeating: Array(repeating: .off, count: Self.maxTotalSteps),
            count: Self.numPads
        )
    }

    public static func sanitizeBars(_ bars: Int) -> Int {
        switch bars {
        case ...1: return 1
        case 2: return 2
        default: return 4
        }
    }

    public var stepsPerBar: Int { timeSignature.stepsPerBar }
    public var totalSteps: Int { bars * stepsPerBar }

    public func cell(pad: DrumPadId, bar: Int, stepInBar: Int) -> DrumStepCell {
        guard bar >= 0 && bar < bars && stepInBar >= 0 && stepInBar < stepsPerBar else { return .off }
        let idx = bar * stepsPerBar + stepInBar
        guard idx < Self.maxTotalSteps else { return .off }
        return cells[pad.rawValue][idx]
    }

    public mutating func setCell(pad: DrumPadId, bar: Int, stepInBar: Int, cell: DrumStepCell) {
        guard bar >= 0 && bar < bars && stepInBar >= 0 && stepInBar < stepsPerBar else { return }
        let idx = bar * stepsPerBar + stepInBar
        guard idx < Self.maxTotalSteps else { return }
        cells[pad.rawValue][idx] = cell
    }

    public func cellGlobal(padIndex: Int, globalStep: Int) -> DrumStepCell {
        guard padIndex >= 0 && padIndex < Self.numPads && globalStep >= 0 && globalStep < totalSteps && globalStep < Self.maxTotalSteps else {
            return .off
        }
        return cells[padIndex][globalStep]
    }

    public mutating func copyBar(from srcBar: Int, to dstBar: Int) {
        guard srcBar >= 0 && srcBar < bars && dstBar >= 0 && dstBar < bars && srcBar != dstBar else { return }
        let spb = stepsPerBar
        let srcStart = srcBar * spb
        let dstStart = dstBar * spb
        for p in 0..<Self.numPads {
            for s in 0..<spb where (srcStart + s) < Self.maxTotalSteps && (dstStart + s) < Self.maxTotalSteps {
                cells[p][dstStart + s] = cells[p][srcStart + s]
            }
        }
    }

    // MARK: Compact JSON Codable matching Rust `StepPattern::to_compact_json`

    private struct CompactStep: Codable {
        let pad: UInt8
        let bar: UInt8
        let step: UInt8
        let velocity: UInt8
        var ratchet: UInt8?
        var probability: UInt8?
    }

    private struct CompactWire: Codable {
        var name: String?
        let bars: UInt8
        let time_signature: DrumTimeSignature
        var default_bpm: Float?
        var default_swing: Float?
        var steps: [CompactStep]?
    }

    public init(from decoder: Decoder) throws {
        let wire = try CompactWire(from: decoder)
        self.init(
            name: wire.name ?? "Custom",
            bars: Int(wire.bars),
            timeSignature: wire.time_signature,
            defaultBpm: wire.default_bpm ?? 135.0,
            defaultSwing: wire.default_swing ?? 0.0
        )
        for s in wire.steps ?? [] {
            if let pad = DrumPadId(rawValue: Int(s.pad)) {
                setCell(
                    pad: pad,
                    bar: Int(s.bar),
                    stepInBar: Int(s.step),
                    cell: DrumStepCell(
                        velocity: s.velocity,
                        ratchet: s.ratchet ?? 1,
                        probability: s.probability ?? 100
                    )
                )
            }
        }
    }

    public func encode(to encoder: Encoder) throws {
        let spb = stepsPerBar
        let total = min(totalSteps, Self.maxTotalSteps)
        var compactSteps: [CompactStep] = []
        for padIdx in 0..<Self.numPads {
            for idx in 0..<total {
                let c = cells[padIdx][idx]
                if c.isActive {
                    compactSteps.append(CompactStep(
                        pad: UInt8(padIdx),
                        bar: UInt8(idx / spb),
                        step: UInt8(idx % spb),
                        velocity: c.velocity,
                        ratchet: c.ratchet,
                        probability: c.probability
                    ))
                }
            }
        }
        let wire = CompactWire(
            name: name,
            bars: UInt8(bars),
            time_signature: timeSignature,
            default_bpm: defaultBpm,
            default_swing: defaultSwing,
            steps: compactSteps
        )
        try wire.encode(to: encoder)
    }

    public func toCompactJsonString() -> String? {
        guard let data = try? JSONEncoder().encode(self) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    public static func fromCompactJsonString(_ json: String) -> DrumStepPattern? {
        guard let data = json.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode(DrumStepPattern.self, from: data)
    }

    public static func factoryPreset(_ index: Int) -> DrumStepPattern {
        let presets = DrumFactoryPresetInfo.all
        let idx = min(max(index, 0), presets.count - 1)
        let info = presets[idx]
        var p = DrumStepPattern(
            name: info.name,
            bars: info.bars,
            timeSignature: info.meter,
            defaultBpm: info.defaultBpm,
            defaultSwing: info.defaultSwing
        )
        switch idx {
        case 0:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 2) {
                    p.setCell(pad: .hiHatClosed, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: s % 4 == 0 ? 118 : 90))
                }
                for (s, v) in [(0, 125), (8, 120), (10, 108)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 4, cell: DrumStepCell(velocity: 122))
                p.setCell(pad: .snare, bar: bar, stepInBar: 12, cell: DrumStepCell(velocity: 124))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 122))
            p.setCell(pad: .snare, bar: 1, stepInBar: 14, cell: DrumStepCell(velocity: 105))
            p.setCell(pad: .floorTom, bar: 1, stepInBar: 15, cell: DrumStepCell(velocity: 115))
        case 1:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 2) {
                    let pad: DrumPadId = (s == 14) ? .hiHatOpen : .hiHatClosed
                    p.setCell(pad: pad, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: s % 4 == 0 ? 120 : 98))
                }
                for (s, v) in [(0, 127), (6, 110), (8, 124), (10, 114)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 4, cell: DrumStepCell(velocity: 127))
                p.setCell(pad: .snare, bar: bar, stepInBar: 11, cell: DrumStepCell(velocity: 58))
                p.setCell(pad: .snare, bar: bar, stepInBar: 12, cell: DrumStepCell(velocity: 127))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 125))
            p.setCell(pad: .crashR, bar: 1, stepInBar: 0, cell: DrumStepCell(velocity: 120))
            p.setCell(pad: .rackTom1, bar: 1, stepInBar: 14, cell: DrumStepCell(velocity: 115))
            p.setCell(pad: .floorTom, bar: 1, stepInBar: 15, cell: DrumStepCell(velocity: 120))
        case 2:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 2) {
                    p.setCell(pad: .hiHatOpen, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: 110))
                }
                for (s, v) in [(0, 127), (6, 122), (8, 125), (14, 118)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                for (s, v) in [(4, 127), (10, 118), (12, 127)] {
                    p.setCell(pad: .snare, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .crashR, bar: 1, stepInBar: 0, cell: DrumStepCell(velocity: 124))
        case 3:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 2) {
                    p.setCell(pad: .hiHatClosed, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: 116))
                }
                for (s, v) in [(0, 127), (2, 114), (3, 118), (6, 115), (8, 127), (10, 114), (11, 118), (14, 116)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 4, cell: DrumStepCell(velocity: 127))
                p.setCell(pad: .snare, bar: bar, stepInBar: 12, cell: DrumStepCell(velocity: 127))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .china, bar: 1, stepInBar: 8, cell: DrumStepCell(velocity: 122))
        case 4:
            for bar in 0..<2 {
                for s in 0..<16 {
                    let vel: UInt8 = (s % 4 == 0) ? 126 : (s % 2 == 0 ? 116 : 108)
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: vel))
                }
                for s in stride(from: 0, to: 16, by: 4) {
                    p.setCell(pad: .ride, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: 115))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 4, cell: DrumStepCell(velocity: 127))
                p.setCell(pad: .snare, bar: bar, stepInBar: 12, cell: DrumStepCell(velocity: 127))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .china, bar: 1, stepInBar: 0, cell: DrumStepCell(velocity: 124))
            p.setCell(pad: .kick, bar: 1, stepInBar: 14, cell: DrumStepCell(velocity: 124, ratchet: 2))
            p.setCell(pad: .kick, bar: 1, stepInBar: 15, cell: DrumStepCell(velocity: 126, ratchet: 2))
        case 5:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 4) {
                    p.setCell(pad: .china, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: 124))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 8, cell: DrumStepCell(velocity: 127))
                for (s, v) in [(0, 127), (2, 122), (3, 118), (6, 124), (11, 122), (14, 125)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .crashR, bar: 1, stepInBar: 0, cell: DrumStepCell(velocity: 125))
            p.setCell(pad: .snare, bar: 1, stepInBar: 14, cell: DrumStepCell(velocity: 122, ratchet: 2))
            p.setCell(pad: .floorTom, bar: 1, stepInBar: 15, cell: DrumStepCell(velocity: 126))
        case 6:
            for s in 0..<16 {
                if s % 2 == 0 {
                    p.setCell(pad: .kick, bar: 0, stepInBar: s, cell: DrumStepCell(velocity: 126))
                    p.setCell(pad: .ride, bar: 0, stepInBar: s, cell: DrumStepCell(velocity: 118))
                } else {
                    p.setCell(pad: .snare, bar: 0, stepInBar: s, cell: DrumStepCell(velocity: 125))
                }
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .china, bar: 0, stepInBar: 8, cell: DrumStepCell(velocity: 122))
        case 7:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 16, by: 2) {
                    let pad: DrumPadId = (s % 4 == 0) ? .hiHatOpen : .hiHatClosed
                    p.setCell(pad: pad, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: 112))
                }
                for (s, v) in [(0, 127), (3, 110), (8, 126), (10, 114)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 4, cell: DrumStepCell(velocity: 127))
                p.setCell(pad: .snare, bar: bar, stepInBar: 12, cell: DrumStepCell(velocity: 127))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .floorTom, bar: 1, stepInBar: 14, cell: DrumStepCell(velocity: 120))
            p.setCell(pad: .floorTom, bar: 1, stepInBar: 15, cell: DrumStepCell(velocity: 124))
        case 8:
            for bar in 0..<2 {
                for s in stride(from: 0, to: 14, by: 2) {
                    let vel: UInt8 = (s == 0 || s == 4 || s == 8) ? 122 : 96
                    p.setCell(pad: .ride, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: vel))
                }
                for (s, v) in [(0, 127), (3, 112), (4, 122), (8, 125), (11, 116)] {
                    p.setCell(pad: .kick, bar: bar, stepInBar: s, cell: DrumStepCell(velocity: UInt8(v)))
                }
                p.setCell(pad: .snare, bar: bar, stepInBar: 2, cell: DrumStepCell(velocity: 124))
                p.setCell(pad: .snare, bar: bar, stepInBar: 6, cell: DrumStepCell(velocity: 60))
                p.setCell(pad: .snare, bar: bar, stepInBar: 10, cell: DrumStepCell(velocity: 127))
            }
            p.setCell(pad: .crashL, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 125))
            p.setCell(pad: .rackTom1, bar: 1, stepInBar: 12, cell: DrumStepCell(velocity: 118))
            p.setCell(pad: .rackTom2, bar: 1, stepInBar: 13, cell: DrumStepCell(velocity: 120))
        default:
            p.setCell(pad: .sidestick, bar: 0, stepInBar: 0, cell: DrumStepCell(velocity: 127))
            p.setCell(pad: .sidestick, bar: 0, stepInBar: 4, cell: DrumStepCell(velocity: 88))
            p.setCell(pad: .sidestick, bar: 0, stepInBar: 8, cell: DrumStepCell(velocity: 88))
            p.setCell(pad: .sidestick, bar: 0, stepInBar: 12, cell: DrumStepCell(velocity: 88))
        }
        return p
    }
}

public struct DrumFactoryPresetInfo: Identifiable, Equatable {
    public let id: Int
    public let name: String
    public let defaultBpm: Float
    public let meter: DrumTimeSignature
    public let bars: Int
    public let defaultSwing: Float

    public static let all: [DrumFactoryPresetInfo] = [
        DrumFactoryPresetInfo(id: 0, name: "Classic Rock 4/4", defaultBpm: 120.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 1, name: "Hard Rock Driving", defaultBpm: 135.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 2, name: "Punk / D-Beat", defaultBpm: 178.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 3, name: "Thrash Gallop", defaultBpm: 168.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 4, name: "Double-Kick Metal", defaultBpm: 160.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 5, name: "Metalcore Breakdown", defaultBpm: 115.0, meter: .fourFour, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 6, name: "Blast Beat", defaultBpm: 200.0, meter: .fourFour, bars: 1, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 7, name: "Doom / Stoner", defaultBpm: 74.0, meter: .fourFour, bars: 2, defaultSwing: 15.0),
        DrumFactoryPresetInfo(id: 8, name: "Prog Metal 7/8", defaultBpm: 145.0, meter: .sevenEight, bars: 2, defaultSwing: 0.0),
        DrumFactoryPresetInfo(id: 9, name: "Metronome Click", defaultBpm: 120.0, meter: .fourFour, bars: 1, defaultSwing: 0.0),
    ]
}

public struct DrumPadConfig: Codable, Equatable {
    public var vol_db: Float
    public var pan: Float
    public var pitch_st: Float
    public var mute: Bool
    public var solo: Bool
    public var trim_silence: Bool
    public var custom_sample_path: String?

    public init(
        vol_db: Float = 0.0,
        pan: Float = 0.0,
        pitch_st: Float = 0.0,
        mute: Bool = false,
        solo: Bool = false,
        trim_silence: Bool = true,
        custom_sample_path: String? = nil
    ) {
        self.vol_db = vol_db
        self.pan = pan
        self.pitch_st = pitch_st
        self.mute = mute
        self.solo = solo
        self.trim_silence = trim_silence
        self.custom_sample_path = custom_sample_path
    }
}

public struct DrumRuntimeConfig: Codable, Equatable {
    public var count_in: Bool
    public var bpm_locked: Bool
    public var midi_map: DrumMidiMapPreset
    public var use_midi_bpm: Bool
    public var trim_silence: Bool
    public var playback_source: DrumPlaybackSource
    public var pads: [DrumPadConfig]

    public static let `default` = DrumRuntimeConfig()

    public init(
        count_in: Bool = false,
        bpm_locked: Bool = false,
        midi_map: DrumMidiMapPreset = .gm,
        use_midi_bpm: Bool = false,
        trim_silence: Bool = true,
        playback_source: DrumPlaybackSource = .grid,
        pads: [DrumPadConfig]? = nil
    ) {
        self.count_in = count_in
        self.bpm_locked = bpm_locked
        self.midi_map = midi_map
        self.use_midi_bpm = use_midi_bpm
        self.trim_silence = trim_silence
        self.playback_source = playback_source
        self.pads = pads ?? DrumPadId.allCases.map { DrumPadConfig(pan: $0.defaultPan) }
    }

    public func toJsonString() -> String? {
        guard let data = try? JSONEncoder().encode(self) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    public static func fromJsonString(_ json: String) -> DrumRuntimeConfig? {
        guard let data = json.data(using: .utf8),
              var decoded = try? JSONDecoder().decode(DrumRuntimeConfig.self, from: data)
        else {
            return nil
        }
        while decoded.pads.count < 12 {
            let pan = DrumPadId(rawValue: decoded.pads.count)?.defaultPan ?? 0.0
            decoded.pads.append(DrumPadConfig(pan: pan))
        }
        if decoded.pads.count > 12 {
            decoded.pads = Array(decoded.pads.prefix(12))
        }
        return decoded
    }

    public var anySolo: Bool {
        pads.contains(where: { $0.solo })
    }
}

public struct DrumGrooveEvent: Codable, Equatable {
    public let pad: UInt8
    public let beat_pos: Double
    public let velocity: UInt8
}

public struct DrumGroovePreview: Codable, Equatable {
    public let name: String
    public let time_sig: String
    public let bars: Int
    public let loop_beats: Double
    public let initial_bpm: Double?
    public let events: [DrumGrooveEvent]
}

public struct BundledDrumKitEntry: Identifiable, Equatable {
    public var id: String { stateValue }
    public let displayName: String
    public let stateValue: String

    private struct ManifestHeader: Decodable {
        let name: String?
    }

    public static func discoverBundled() -> [BundledDrumKitEntry] {
        let fallback = [BundledDrumKitEntry(displayName: "AIDA-X Metal Starter", stateValue: "default")]
        guard let drumsDir = AidaAudioUnit.bundledDrumsDirectoryURL(),
              let urls = try? FileManager.default.contentsOfDirectory(
                  at: drumsDir,
                  includingPropertiesForKeys: [.isRegularFileKey],
                  options: [.skipsHiddenFiles]
              )
        else {
            return fallback
        }

        let defaultFilename = "tiny_black_pearl.aidax-kit.json"
        var defaultEntry: BundledDrumKitEntry?
        var others: [BundledDrumKitEntry] = []

        for url in urls {
            let fname = url.lastPathComponent
            guard fname.lowercased().hasSuffix(".aidax-kit.json") else { continue }
            var displayName = fname
                .replacingOccurrences(of: ".aidax-kit.json", with: "", options: .caseInsensitive)
                .replacingOccurrences(of: "_", with: " ")
            if let data = try? Data(contentsOf: url),
               let header = try? JSONDecoder().decode(ManifestHeader.self, from: data),
               let trimmed = header.name?.trimmingCharacters(in: .whitespacesAndNewlines),
               !trimmed.isEmpty {
                displayName = trimmed
            }
            if fname.lowercased() == defaultFilename {
                defaultEntry = BundledDrumKitEntry(displayName: displayName, stateValue: "default")
            } else {
                others.append(BundledDrumKitEntry(displayName: displayName, stateValue: url.path))
            }
        }

        others.sort { $0.displayName.localizedCaseInsensitiveCompare($1.displayName) == .orderedAscending }
        var entries: [BundledDrumKitEntry] = []
        if let def = defaultEntry {
            entries.append(def)
        }
        entries.append(contentsOf: others)
        if entries.isEmpty {
            return fallback
        }
        entries.append(BundledDrumKitEntry(displayName: "AIDA-X Metal Starter", stateValue: "synth"))
        return entries
    }
}

public struct DrumStatusInfo: Codable, Equatable {
    public var kit_name: String
    public var kit_ram_bytes: Int
    public var ram_warning: Bool
    public var midi_filename: String?
    public var last_error: String?

    public static let starter = DrumStatusInfo(
        kit_name: "AIDA-X Metal Starter",
        kit_ram_bytes: 16 * 1024 * 1024,
        ram_warning: false,
        midi_filename: nil,
        last_error: nil
    )

    public var kitRamMb: Double {
        Double(kit_ram_bytes) / (1024.0 * 1024.0)
    }
}

public struct DrumUiState: Equatable {
    public var view: DrumViewTab = .grid
    public var padScope: DrumPadScope = .core8
    public var activeBar: Int = 0
    public var followPlayhead: Bool = true
    public var pattern: DrumStepPattern = DrumStepPattern.factoryPreset(4)
    public var lastFactoryPresetIdx: Int = 4
    public var isCustom: Bool = false
    public var config: DrumRuntimeConfig = .default
    public var groovePreview: DrumGroovePreview?
    public var status: DrumStatusInfo = .starter
    public var availableKits: [BundledDrumKitEntry] = BundledDrumKitEntry.discoverBundled()
    public var lastBeatPulseCounter: UInt32 = 0
    public var beatLedFlash: Float = 0.0
    public var padFlash: [Float] = Array(repeating: 0.0, count: 12)
    public var selectedPad: Int = 0
    public var drumPlaying: Bool = false
    public var drumHostTempoActive: Bool = false
    public var currentStep: UInt32 = 0
    public var currentBar: UInt32 = 0
    public var countInRemaining: UInt32 = 0
    public var drumActiveVoices: UInt32 = 0
    public var statusNotice: String?
    public var statusIsError: Bool = false
    public var statusIsWarning: Bool = false

    public init() {}

    public var visiblePads: [DrumPadId] {
        switch padScope {
        case .core8: return DrumPadId.tabOrderCore8
        case .all12: return DrumPadId.tabOrderAll12
        }
    }

    public var hiddenPadsHaveActiveHits: Bool {
        let total = pattern.totalSteps
        for pad in DrumPadId.hiddenInCore8 {
            for s in 0..<total where pattern.cellGlobal(padIndex: pad.rawValue, globalStep: s).isActive {
                return true
            }
        }
        if let groove = groovePreview {
            for ev in groove.events {
                if DrumPadId.hiddenInCore8.contains(where: { $0.rawValue == Int(ev.pad) }) {
                    return true
                }
            }
        }
        return false
    }
}

// MARK: - Isolated 60 Hz Telemetry State (prevents 60 Hz re-renders of the Amp Faceplate & Knobs)

/// High-frequency 60 Hz display telemetry isolated from [`AidaViewModel`] so live meters,
/// CPU bar, tuner, and gate telemetry re-render ONLY their dedicated subviews without
/// invalidating the Amp Faceplate or any [`AidaTouchRotaryKnob`].
@MainActor
public final class AidaTelemetryState: ObservableObject {
    @Published public var meterSnapshot = AidaIosMeterSnapshot()
    @Published public var telemetrySnapshot = AidaIosTelemetrySnapshot()
    @Published public var cpuLoadNorm: Float = 0.0
    @Published public var inMeterDbText: String = "-∞ dB"
    @Published public var outMeterDbText: String = "-∞ dB"

    public init() {}
}

// MARK: - AidaViewModel

/// Reactive SwiftUI view-model shared identically between `AidaXApp` (Standalone) and
/// `AidaXAUv3` (`AUViewController`), binding `AUParameterTree` (`0..=86`), 60 fps
/// `AidaIosTelemetrySnapshot` (via isolated [`AidaTelemetryState`]), Oversampling (`76`),
/// Rock & Metal Drum Machine (`77..=86`), Tap Tempo (`40..=300 BPM`), Recent/Default Folders,
/// Standalone session persistence, and `UIDocumentPickerViewController` preset slots (`TICKET-011`, `TICKET-040`).
@MainActor
public final class AidaViewModel: ObservableObject {
    /// Isolated 60 Hz meter/tuner/CPU telemetry — observed ONLY by meter/tuner/CPU subviews.
    public let telemetry = AidaTelemetryState()

    @Published public private(set) var plainValues: [UInt32: Float] = [:]
    @Published public private(set) var specsByAddress: [UInt32: AidaBridgedParamSpec] = [:]

    /// Non-publishing read-through accessors for compatibility with tests and non-60Hz callers.
    public var meterSnapshot: AidaIosMeterSnapshot { telemetry.meterSnapshot }
    public var telemetrySnapshot: AidaIosTelemetrySnapshot { telemetry.telemetrySnapshot }
    public var cpuLoadNorm: Float { telemetry.cpuLoadNorm }

    @Published public var focusedBlock: AidaSignalBlock = .amp
    @Published public var activeBay: AidaActiveBay?
    @Published public var manualBpm: Double = 120.0
    @Published public var gateAdvancedOpen: Bool = false
    @Published public var delayAdvancedOpen: Bool = false
    @Published public var reverbAdvancedOpen: Bool = false
    @Published public var reverb2AdvancedOpen: Bool = false

    @Published public private(set) var activeBlockSize: UInt32 = 128

    @Published public private(set) var modelPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "tw40_california_clean.json", stateValue: "default")
    ]
    @Published public private(set) var selectedModelIndex: Int = 0

    @Published public private(set) var cabinetPresets: [AidaPresetItem] = [
        AidaPresetItem(displayName: "V30-P2-audix-i5.wav", stateValue: "default")
    ]
    @Published public private(set) var selectedCabinetIndex: Int = 0

    // Recent Folders & Selectable Default Folder (`AMP` / `CAB`)
    @Published public private(set) var recentModelDirs: [String] = []
    @Published public private(set) var defaultModelDir: String?
    @Published public private(set) var recentCabinetDirs: [String] = []
    @Published public private(set) var defaultCabinetDir: String?

    @Published public var activeDocumentPicker: AidaFileSlotKind?
    @Published public var pendingDocumentPicker: AidaFileSlotKind?
    @Published public var showRigsSheet: Bool = false
    @Published public var showTunerOverlay: Bool = false
    @Published public var showFineTuneSheet: Bool = false
    @Published public var showAudioSettingsSheet: Bool = false
    @Published public var showDrumsSheet: Bool = false
    @Published public private(set) var modelErrorBanner: String?
    @Published public private(set) var cabinetErrorBanner: String?
    @Published public private(set) var loaderErrorBanner: String?
    @Published public private(set) var userRigs: [AidaUserRig] = []
    @Published public var activePresetName: String = "Init"
    @Published public var presetDirty: Bool = false
    @Published public var drumUi = DrumUiState()

    public struct AidaFactoryPreset: Identifiable, Equatable {
        public let id: String
        public let name: String
        public let category: String
        public let inputDb: Float
        public let bassDb: Float
        public let midDb: Float
        public let trebleDb: Float
        public let depthDb: Float
        public let presenceDb: Float
        public let outputDb: Float
        public let gateBypass: Bool
        public let delayBypass: Bool
        public let reverbBypass: Bool

        public var fxBadges: [String] {
            var out: [String] = []
            if !gateBypass { out.append("GATE") }
            if !delayBypass { out.append("DLY") }
            if !reverbBypass { out.append("REV") }
            return out
        }
    }

    public static let factoryPresets: [AidaFactoryPreset] = [
        AidaFactoryPreset(id: "clean", name: "California Clean", category: "CLEAN", inputDb: 0.0, bassDb: 1.0, midDb: -0.5, trebleDb: 1.5, depthDb: 0.5, presenceDb: 1.0, outputDb: 0.0, gateBypass: true, delayBypass: true, reverbBypass: false),
        AidaFactoryPreset(id: "crunch", name: "British Crunch", category: "CRUNCH", inputDb: 3.0, bassDb: 1.5, midDb: 2.5, trebleDb: 2.0, depthDb: 1.0, presenceDb: 2.5, outputDb: -1.5, gateBypass: false, delayBypass: true, reverbBypass: false),
        AidaFactoryPreset(id: "highgain", name: "Modern High-Gain", category: "LEAD", inputDb: 5.5, bassDb: 2.0, midDb: 1.0, trebleDb: 3.0, depthDb: 2.5, presenceDb: 3.0, outputDb: -3.0, gateBypass: false, delayBypass: true, reverbBypass: true),
        AidaFactoryPreset(id: "djent", name: "Tight Djent", category: "METAL", inputDb: 6.5, bassDb: -1.0, midDb: 2.5, trebleDb: 3.5, depthDb: 1.5, presenceDb: 4.0, outputDb: -3.5, gateBypass: false, delayBypass: true, reverbBypass: true),
        AidaFactoryPreset(id: "ambient", name: "Ambient Lead", category: "FX", inputDb: 4.0, bassDb: 0.5, midDb: 2.0, trebleDb: 1.5, depthDb: 1.0, presenceDb: 1.5, outputDb: -2.0, gateBypass: false, delayBypass: false, reverbBypass: false),
    ]

    public weak var standaloneAudio: AidaStandaloneAudioManager?
    private weak var audioUnit: AidaAudioUnit?
    private var parameterTree: AUParameterTree?
    private var observerToken: AUParameterObserverToken?
    private var tapTracker = AidaTapTempoTracker()
    private var pendingSessionSaveWork: DispatchWorkItem?
    private var isApplyingPreset: Bool = false

    private static let userRigsDefaultsKey = "aida_x_user_rigs_v1"
    private static let recentModelDirsKey = "aidadx_recent_model_dirs_v1"
    private static let defaultModelDirKey = "aidadx_default_model_dir_v1"
    private static let recentCabinetDirsKey = "aidadx_recent_cabinet_dirs_v1"
    private static let defaultCabinetDirKey = "aidadx_default_cabinet_dir_v1"
    private static let maxRecentDirs = 10

    public init(
        audioUnit: AidaAudioUnit? = nil,
        standaloneAudio: AidaStandaloneAudioManager? = nil
    ) {
        self.standaloneAudio = standaloneAudio
        AidaTheme.registerBundledFontsIfNeeded()
        for spec in AidaParameterTreeBuilder.introspectAllParameters() {
            specsByAddress[UInt32(spec.address)] = spec
            if !spec.isOutput {
                plainValues[UInt32(spec.address)] = spec.defaultValue
            }
        }
        loadFolderPrefs()
        refreshStoredPresets()
        loadUserRigs()
        if let audioUnit {
            attach(audioUnit: audioUnit, standaloneAudio: standaloneAudio)
        }
    }

    public func attach(
        audioUnit: AidaAudioUnit,
        standaloneAudio: AidaStandaloneAudioManager? = nil
    ) {
        detach()
        self.audioUnit = audioUnit
        if let standaloneAudio {
            self.standaloneAudio = standaloneAudio
            self.manualBpm = standaloneAudio.manualBpm
        }
        self.parameterTree = audioUnit.parameterTree

        if let tree = audioUnit.parameterTree {
            for param in tree.allParameters {
                plainValues[UInt32(param.address)] = param.value
            }
            observerToken = tree.token(byAddingParameterObserver: { [weak self] address, value in
                Task { @MainActor in
                    self?.plainValues[UInt32(address)] = value
                }
            })
        }

        audioUnit.onExternalStateRestored = { [weak self] in
            Task { @MainActor in
                self?.handleExternalStateRestored()
            }
        }

        retainFolderSecurityAccess()
        syncSelectedFilePathsFromAudioUnit()
        syncDrumStateFromAudioUnit()
        syncOversamplingFromUnit()
        syncLoaderErrors()
        pollMetersTick()
    }

    public func detach() {
        pendingSessionSaveWork?.cancel()
        pendingSessionSaveWork = nil
        audioUnit?.onExternalStateRestored = nil
        if let token = observerToken, let tree = parameterTree {
            tree.removeParameterObserver(token)
        }
        observerToken = nil
        parameterTree = nil
        audioUnit = nil
    }

    /// Synchronizes UI state after external `fullState` / `restoreStateJsonString` updates (e.g. AUv3 host preset recall).
    public func handleExternalStateRestored() {
        retainFolderSecurityAccess()
        if let tree = parameterTree {
            for param in tree.allParameters {
                plainValues[UInt32(param.address)] = param.value
            }
        }
        syncOversamplingFromUnit()
        syncDrumStateFromAudioUnit()
        refreshStoredPresets()
        syncSelectedFilePathsFromAudioUnit()
        syncLoaderErrors()
        pollMetersTick()
    }

    public func syncOversamplingFromUnit() {
        guard let tree = parameterTree,
              let param = tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.oversampling))
        else { return }
        plainValues[AidaExtParamAddr.oversampling] = param.value
    }

    public func syncLoaderErrors() {
        guard let au = audioUnit else { return }
        modelErrorBanner = au.lastModelError()
        cabinetErrorBanner = au.lastCabinetError()
        loaderErrorBanner = modelErrorBanner ?? cabinetErrorBanner
    }

    /// Reconciles Landscape modal bays (`activeBay`) and Portrait sheets/blocks cleanly on
    /// orientation changes so active Tuner/Drums/Overlay state is never stranded.
    public func handleOrientationTransition(toLandscape: Bool) {
        if !toLandscape {
            guard let bay = activeBay else { return }
            activeBay = nil
            switch bay {
            case .tuner:
                showTunerOverlay = true
            case .gate:
                focusedBlock = .gate
            case .delay:
                focusedBlock = .delay
            case .reverb:
                focusedBlock = .reverb
            case .reverb2:
                focusedBlock = .reverb2
            case .fineTune:
                showFineTuneSheet = true
            case .cabIR:
                focusedBlock = .cab
            case .drums:
                showDrumsSheet = true
            case .rigs, .presets:
                showRigsSheet = true
            case .standaloneSettings:
                showFineTuneSheet = true
            }
        } else {
            if showTunerOverlay {
                showTunerOverlay = false
                activeBay = .tuner
            } else if showDrumsSheet {
                showDrumsSheet = false
                activeBay = .drums
            } else if showRigsSheet {
                showRigsSheet = false
                activeBay = .rigs
            } else if showFineTuneSheet || showAudioSettingsSheet {
                showFineTuneSheet = false
                showAudioSettingsSheet = false
                activeBay = (standaloneAudio != nil) ? .standaloneSettings : nil
            }
        }
    }

    // MARK: - 60 fps Display-Rate Telemetry Polling (isolated in `telemetry` — zero faceplate re-renders)

    public func pollMetersTick() {
        guard let au = audioUnit else { return }
        let tel = au.pollTelemetry()
        let prevLock1 = telemetry.meterSnapshot.param1_locked
        let prevLock2 = telemetry.meterSnapshot.param2_locked

        // Publish 60 Hz meter/tuner/CPU telemetry strictly to `telemetry` (never triggers `AidaViewModel.objectWillChange`).
        telemetry.telemetrySnapshot = tel
        telemetry.meterSnapshot = tel.meters
        telemetry.cpuLoadNorm = min(max(tel.cpu_load_norm, 0.0), 1.0)
        let inTxt = AidaParameterTreeBuilder.decodeFixedCString(tel.meters.in_db_text)
            .replacingOccurrences(of: "-inf", with: "-∞")
        let outTxt = AidaParameterTreeBuilder.decodeFixedCString(tel.meters.out_db_text)
            .replacingOccurrences(of: "-inf", with: "-∞")
        telemetry.inMeterDbText = inTxt.isEmpty ? "-∞ dB" : inTxt
        telemetry.outMeterDbText = outTxt.isEmpty ? "-∞ dB" : outTxt

        // Only notify `AidaViewModel` observers when structural/low-frequency state actually changes.
        if prevLock1 != tel.meters.param1_locked || prevLock2 != tel.meters.param2_locked {
            objectWillChange.send()
        }
        let nextBlockSize = tel.block_size > 0 ? tel.block_size : au.blockSize
        if activeBlockSize != nextBlockSize {
            activeBlockSize = nextBlockSize
        }

        let nextModelErr = au.lastModelError()
        if modelErrorBanner != nextModelErr {
            modelErrorBanner = nextModelErr
        }
        let nextCabErr = au.lastCabinetError()
        if cabinetErrorBanner != nextCabErr {
            cabinetErrorBanner = nextCabErr
        }
        let nextLoaderErr = nextModelErr ?? nextCabErr
        if loaderErrorBanner != nextLoaderErr {
            loaderErrorBanner = nextLoaderErr
        }

        // Only mutate `@Published var drumUi` when drums are actively playing or decaying flash envelopes.
        let hasActiveFlash = drumUi.beatLedFlash > 0.0 || drumUi.padFlash.contains(where: { $0 > 0.0 })
        let drumStateChanged = tel.drum_playing != drumUi.drumPlaying
            || tel.drum_host_tempo_active != drumUi.drumHostTempoActive
            || tel.drum_current_step != drumUi.currentStep
            || tel.drum_current_bar != drumUi.currentBar
            || tel.drum_count_in_remaining != drumUi.countInRemaining
            || tel.drum_active_voices != drumUi.drumActiveVoices
            || tel.drum_beat_pulse_counter != drumUi.lastBeatPulseCounter
            || tel.drum_pad_hit_mask != 0
            || hasActiveFlash

        if drumStateChanged {
            drumUi.drumPlaying = tel.drum_playing
            drumUi.drumHostTempoActive = tel.drum_host_tempo_active
            drumUi.currentStep = tel.drum_current_step
            drumUi.currentBar = tel.drum_current_bar
            drumUi.countInRemaining = tel.drum_count_in_remaining
            drumUi.drumActiveVoices = tel.drum_active_voices

            if tel.drum_beat_pulse_counter != drumUi.lastBeatPulseCounter {
                drumUi.lastBeatPulseCounter = tel.drum_beat_pulse_counter
                drumUi.beatLedFlash = 1.0
            } else {
                let decayed = drumUi.beatLedFlash * 0.84
                drumUi.beatLedFlash = decayed < 0.01 ? 0.0 : decayed
            }
            for padIdx in 0..<12 {
                if (tel.drum_pad_hit_mask & (1 << UInt32(padIdx))) != 0 {
                    drumUi.padFlash[padIdx] = 1.0
                } else {
                    let decayed = drumUi.padFlash[padIdx] * 0.82
                    drumUi.padFlash[padIdx] = decayed < 0.01 ? 0.0 : decayed
                }
            }
            if tel.drum_playing && drumUi.followPlayhead {
                let maxBar = max(drumUi.pattern.bars - 1, 0)
                drumUi.activeBar = min(Int(tel.drum_current_bar), maxBar)
            }
        }
    }

    // MARK: - Landscape Overlay Bay Management (`AidaActiveBay`)

    public func openBay(_ bay: AidaActiveBay) {
        if activeBay == bay {
            return
        }
        activeBay = bay
        switch bay {
        case .tuner:
            setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 1.0)
        default:
            if plainValue(address: AidaExtParamAddr.tunerActive) > 0.5 {
                setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 0.0)
            }
        }
        if bay == .drums {
            syncDrumStateFromAudioUnit()
        }
        AidaHaptics.lightTap()
    }

    public func toggleBay(_ bay: AidaActiveBay) {
        if activeBay == bay {
            closeAllBays()
        } else {
            openBay(bay)
        }
    }

    public func closeAllBays() {
        let wasTuner = activeBay == .tuner || plainValue(address: AidaExtParamAddr.tunerActive) > 0.5
        activeBay = nil
        showTunerOverlay = false
        showDrumsSheet = false
        showAudioSettingsSheet = false
        showFineTuneSheet = false
        showRigsSheet = false
        if wasTuner {
            setPlainValue(address: AidaExtParamAddr.tunerActive, plain: 0.0)
        }
    }

    // MARK: - Compact 6-Block Navigation & Bypass Helpers

    public func selectBlock(_ block: AidaSignalBlock) {
        guard focusedBlock != block else { return }
        focusedBlock = block
        AidaHaptics.lightTap()
    }

    public func stepFocusedBlock(delta: Int) {
        let all = AidaSignalBlock.allCases
        guard let idx = all.firstIndex(of: focusedBlock) else { return }
        let next = (idx + delta + all.count) % all.count
        selectBlock(all[next])
    }

    public func isBlockBypassed(_ block: AidaSignalBlock) -> Bool {
        plainValue(address: block.bypassAddress) > 0.5
    }

    public func toggleBlockBypass(_ block: AidaSignalBlock) {
        toggleSwitch(address: block.bypassAddress)
        AidaHaptics.mediumImpact()
    }

    public func applyReverb2Preset(_ preset: AidaTajMahalPreset) {
        let v = preset.values
        setPlainValue(address: AidaExtParamAddr.reverb2PreDelay, plain: v.preDelay)
        setPlainValue(address: AidaExtParamAddr.reverb2Decay, plain: v.decay)
        setPlainValue(address: AidaExtParamAddr.reverb2Diffusion, plain: v.diffusion)
        setPlainValue(address: AidaExtParamAddr.reverb2ChorusSpeed, plain: v.chorusSpeed)
        setPlainValue(address: AidaExtParamAddr.reverb2ChorusDepth, plain: v.chorusDepth)
        setPlainValue(address: AidaExtParamAddr.reverb2ChorusFeedback, plain: v.chorusFeedback)
        setPlainValue(address: AidaExtParamAddr.reverb2Vintage, plain: v.vintage ? 1.0 : 0.0)
        AidaHaptics.lightTap()
    }

    public func signalBlockTitle(_ block: AidaSignalBlock) -> String {
        if block == .eq && plainValue(.eqPos) > 0.5 {
            return "PRE EQ"
        }
        return block.shortTitle
    }

    public func handleTapTempo() {
        if let bpm = tapTracker.tap() {
            manualBpm = bpm
            _ = audioUnit?.setManualBpm(bpm)
            standaloneAudio?.updateManualBpm(bpm)
            scheduleStandaloneSessionSave(immediate: true)
        }
        AidaHaptics.lightTap()
    }

    // MARK: - Derived Telemetry & Display Properties

    public var oversamplingFactor: Int {
        get {
            let v = Int(plainValue(address: AidaExtParamAddr.oversampling).rounded())
            return min(max(v, 0), 2)
        }
        set {
            let clamped = min(max(newValue, 0), 2)
            setPlainValue(address: AidaExtParamAddr.oversampling, plain: Float(clamped))
            AidaHaptics.lightTap()
        }
    }

    public var oversamplingLabel: String {
        switch oversamplingFactor {
        case 1: return "2x"
        case 2: return "4x"
        default: return "1x"
        }
    }

    public var activeBpm: Double {
        let telBpm = telemetrySnapshot.active_bpm
        return (telBpm >= 20.0 && telBpm <= 300.0) ? telBpm : manualBpm
    }

    public var isHostTempoActive: Bool {
        telemetrySnapshot.host_playing
    }

    public var isTunerMuted: Bool {
        plainValue(address: AidaExtParamAddr.tunerMute) > 0.5
    }

    public var isReverbFrozen: Bool {
        plainValue(address: AidaExtParamAddr.reverbFreeze) > 0.5
    }

    public var gateLookaheadEnabled: Bool {
        plainValue(address: AidaExtParamAddr.gateLookahead) > 0.5
    }

    public var gateGainReductionNormalized: Double {
        let gr = Double(abs(telemetrySnapshot.gate_gr_db))
        return min(max(gr / 80.0, 0.0), 1.0)
    }

    public var gateKeyLevelNormalized: Double {
        let db = telemetrySnapshot.gate_key_db
        guard db.isFinite else { return 0.0 }
        let clamped = min(max(db, -90.0), 0.0)
        return Double((clamped + 90.0) / 90.0)
    }

    public var activeReverbEraColor: Color {
        if isReverbFrozen {
            return AidaTheme.freezeCyan
        }
        let idx = Int(plainValue(address: AidaExtParamAddr.reverbColor).rounded())
        switch idx {
        case 0: return AidaTheme.era1970sAccent
        case 1: return AidaTheme.era1980sAccent
        default: return AidaTheme.acidLimeFocus
        }
    }

    public var activeReverbEraFill: Color {
        if isReverbFrozen {
            return AidaTheme.freezeFill
        }
        let idx = Int(plainValue(address: AidaExtParamAddr.reverbColor).rounded())
        switch idx {
        case 0: return AidaTheme.era1970sFill
        case 1: return AidaTheme.era1980sFill
        default: return AidaTheme.pillActiveOlive
        }
    }

    public var activeRigDisplayName: String {
        guard modelPresets.indices.contains(selectedModelIndex) else {
            return "California Clean"
        }
        let item = modelPresets[selectedModelIndex]
        if item.stateValue == "default" {
            return "California Clean"
        }
        return URL(fileURLWithPath: item.displayName).deletingPathExtension().lastPathComponent
    }

    public var activeModelInputCount: Int {
        Int(meterSnapshot.model_input_size)
    }

    public var hostAudioStatusText: String {
        let sr = telemetrySnapshot.sample_rate > 0 ? telemetrySnapshot.sample_rate : (standaloneAudio?.sampleRateHz ?? 48_000.0)
        let spl = activeBlockSize
        if Int(sr.rounded()) % 1000 == 0 {
            return "\(Int(sr.rounded()) / 1000) kHz / \(spl) spl"
        }
        return String(format: "%.1f kHz / %u spl", sr / 1000.0, spl)
    }

    public var hostAudioStatusCompactText: String {
        let sr = telemetrySnapshot.sample_rate > 0 ? telemetrySnapshot.sample_rate : (standaloneAudio?.sampleRateHz ?? 48_000.0)
        let spl = activeBlockSize
        if Int(sr.rounded()) % 1000 == 0 {
            return "\(Int(sr.rounded()) / 1000)k/\(spl)"
        }
        return String(format: "%.1fk/%u", sr / 1000.0, spl)
    }

    // MARK: - Parameter Reading, Editing, Double-Tap Reset, & Locking (`0..=86`)

    public func isLocked(_ addr: AidaParamAddr) -> Bool {
        switch addr {
        case .param1:
            return meterSnapshot.param1_locked
        case .param2:
            return meterSnapshot.param2_locked
        default:
            return false
        }
    }

    public func isLocked(address: UInt32) -> Bool {
        if let legacy = AidaParamAddr(rawValue: address) {
            return isLocked(legacy)
        }
        return false
    }

    public func plainValue(_ addr: AidaParamAddr) -> Float {
        plainValue(address: addr.rawValue)
    }

    public func plainValue(address: UInt32) -> Float {
        if let v = plainValues[address] {
            return v
        }
        return specsByAddress[address]?.defaultValue ?? 0.0
    }

    public func normalizedValue(_ addr: AidaParamAddr) -> Double {
        normalizedValue(address: addr.rawValue)
    }

    public func normalizedValue(address: UInt32) -> Double {
        Double(aidadx_ios_plain_to_normalized(address, plainValue(address: address)))
    }

    public func setNormalizedValue(_ addr: AidaParamAddr, normalized: Double) {
        setNormalizedValue(address: addr.rawValue, normalized: normalized)
    }

    public func setNormalizedValue(address: UInt32, normalized: Double) {
        guard !isLocked(address: address) else { return }
        let clamped = Float(min(max(normalized, 0.0), 1.0))
        let plain = aidadx_ios_normalized_to_plain(address, clamped)
        setPlainValue(address: address, plain: plain)
    }

    public func setPlainValue(_ addr: AidaParamAddr, plain: Float) {
        setPlainValue(address: addr.rawValue, plain: plain)
    }

    public func setPlainValue(address: UInt32, plain: Float) {
        guard !isLocked(address: address) else { return }
        plainValues[address] = plain
        if let param = parameterTree?.parameter(withAddress: AUParameterAddress(address)) {
            if let token = observerToken {
                param.setValue(plain, originator: token)
            } else {
                param.value = plain
            }
        }
        if !isApplyingPreset {
            presetDirty = true
        }
        scheduleStandaloneSessionSave(immediate: false)
    }

    public func toggleSwitch(_ addr: AidaParamAddr) {
        toggleSwitch(address: addr.rawValue)
    }

    public func toggleSwitch(address: UInt32) {
        let next: Float = plainValue(address: address) > 0.5 ? 0.0 : 1.0
        setPlainValue(address: address, plain: next)
    }

    public func resetToDefault(_ addr: AidaParamAddr) {
        resetToDefault(address: addr.rawValue)
    }

    public func resetToDefault(address: UInt32) {
        guard !isLocked(address: address), let spec = specsByAddress[address] else { return }
        setPlainValue(address: address, plain: spec.defaultValue)
        AidaHaptics.lightTap()
    }

    public func resetAllParameters() {
        for (addr, spec) in specsByAddress where !spec.isOutput {
            setPlainValue(address: addr, plain: spec.defaultValue)
        }
        tapTracker.reset()
        drumUi.lastFactoryPresetIdx = 4
        drumUi.isCustom = false
        drumUi.activeBar = 0
        drumUi.pattern = DrumStepPattern.factoryPreset(4)
        drumUi.config = .default
        _ = audioUnit?.drumSelectPreset(4, applyPresetBpm: false)
        if let cfgJson = drumUi.config.toJsonString() {
            _ = audioUnit?.drumSetConfigJson(cfgJson)
        }
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func formattedReadout(_ addr: AidaParamAddr) -> String {
        formattedReadout(address: addr.rawValue)
    }

    public func formattedReadout(address: UInt32) -> String {
        if isLocked(address: address) {
            return "LOCKED"
        }
        return AidaParameterTreeBuilder.formatValue(
            address: address,
            plainValue: plainValue(address: address)
        )
    }

    public var isGlobalBypassed: Bool {
        plainValue(.globalBypass) > 0.5
    }

    public var toneEqNodeTitle: String {
        plainValue(.eqPos) > 0.5 ? "TONE EQ · PRE" : "TONE EQ"
    }

    public var inMeterDbText: String {
        let text = AidaParameterTreeBuilder.decodeFixedCString(meterSnapshot.in_db_text)
            .replacingOccurrences(of: "-inf", with: "-∞")
        return text.isEmpty ? "-∞ dB" : text
    }

    public var outMeterDbText: String {
        let text = AidaParameterTreeBuilder.decodeFixedCString(meterSnapshot.out_db_text)
            .replacingOccurrences(of: "-inf", with: "-∞")
        return text.isEmpty ? "-∞ dB" : text
    }

    // MARK: - Rock & Metal Drum Machine & Step Sequencer Actions (`77..=86`)

    public var isDrumPlaying: Bool {
        plainValue(address: AidaExtParamAddr.drumPlay) > 0.5 || drumUi.drumPlaying
    }

    public var isDrumHostSyncEffective: Bool {
        standaloneAudio == nil
            && plainValue(address: AidaExtParamAddr.drumHostSync) > 0.5
            && drumUi.drumHostTempoActive
    }

    public var drumEffectiveBpm: Double {
        let raw = isDrumHostSyncEffective
            ? activeBpm
            : Double(plainValue(address: AidaExtParamAddr.drumBpm))
        let safe = raw.isFinite ? raw : 135.0
        return min(max(safe, 40.0), 260.0)
    }

    public var drumPatternTitle: String {
        if drumUi.isCustom {
            return "Custom*"
        }
        let idx = Int(plainValue(address: AidaExtParamAddr.drumPatternIdx).rounded())
        if idx >= 0 && idx < DrumFactoryPresetInfo.all.count {
            return DrumFactoryPresetInfo.all[idx].name
        }
        return "Custom"
    }

    public func toggleDrumPlay() {
        toggleSwitch(address: AidaExtParamAddr.drumPlay)
        AidaHaptics.mediumImpact()
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func stopDrumPlayback() {
        setPlainValue(address: AidaExtParamAddr.drumPlay, plain: 0.0)
        drumUi.drumPlaying = false
        drumUi.activeBar = 0
        drumUi.currentBar = 0
        drumUi.currentStep = 0
        AidaHaptics.mediumImpact()
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func selectDrumPreset(_ idx: Int) {
        let clamped = min(max(idx, 0), DrumFactoryPresetInfo.all.count - 1)
        let info = DrumFactoryPresetInfo.all[clamped]
        tapTracker.reset()
        drumUi.lastFactoryPresetIdx = clamped
        drumUi.isCustom = false
        drumUi.activeBar = 0
        drumUi.pattern = DrumStepPattern.factoryPreset(clamped)
        drumUi.config.playback_source = .grid
        drumUi.statusNotice = nil

        setPlainValue(address: AidaExtParamAddr.drumPatternIdx, plain: Float(clamped))
        let canUpdateBpm = (standaloneAudio != nil || !isDrumHostSyncEffective) && !drumUi.config.bpm_locked
        if canUpdateBpm {
            setDrumBpm(info.defaultBpm)
        }
        _ = audioUnit?.drumSelectPreset(UInt8(clamped), applyPresetBpm: canUpdateBpm)
        if let patJson = audioUnit?.drumGetPatternJson(),
           let parsed = DrumStepPattern.fromCompactJsonString(patJson) {
            drumUi.pattern = parsed
        }
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func resetDrumPattern() {
        selectDrumPreset(drumUi.lastFactoryPresetIdx)
    }

    public func toggleDrumStep(pad: DrumPadId, bar: Int, step: Int) {
        let cur = drumUi.pattern.cell(pad: pad, bar: bar, stepInBar: step)
        let next = cur.isActive ? DrumStepCell.off : DrumStepCell(velocity: 115)
        drumUi.pattern.setCell(pad: pad, bar: bar, stepInBar: step, cell: next)
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func cycleStepVelocity(pad: DrumPadId, bar: Int, step: Int) {
        var cell = drumUi.pattern.cell(pad: pad, bar: bar, stepInBar: step)
        if cell.velocity == 0 {
            cell.velocity = 115
        } else if cell.velocity >= 120 {
            cell.velocity = 60
        } else if cell.velocity < 70 {
            cell.velocity = 115
        } else {
            cell.velocity = 127
        }
        drumUi.pattern.setCell(pad: pad, bar: bar, stepInBar: step, cell: cell)
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func toggleStepRatchet(pad: DrumPadId, bar: Int, step: Int) {
        var cell = drumUi.pattern.cell(pad: pad, bar: bar, stepInBar: step)
        if !cell.isActive {
            cell.velocity = 115
            cell.ratchet = 2
        } else {
            cell.ratchet = cell.ratchet >= 2 ? 1 : 2
        }
        drumUi.pattern.setCell(pad: pad, bar: bar, stepInBar: step, cell: cell)
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func setDrumMeter(_ meter: DrumTimeSignature) {
        guard drumUi.pattern.timeSignature != meter else { return }
        drumUi.pattern.timeSignature = meter
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func setDrumBars(_ bars: Int) {
        let sanitized = DrumStepPattern.sanitizeBars(bars)
        guard drumUi.pattern.bars != sanitized else { return }
        drumUi.pattern.bars = sanitized
        if drumUi.activeBar >= sanitized {
            drumUi.activeBar = max(sanitized - 1, 0)
        }
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func copyBarToNext() {
        let src = drumUi.activeBar
        var dst = src + 1
        if dst >= drumUi.pattern.bars {
            if drumUi.pattern.bars < 4 {
                drumUi.pattern.bars = drumUi.pattern.bars < 2 ? 2 : 4
            } else {
                dst = 0
            }
        }
        drumUi.pattern.copyBar(from: src, to: dst)
        drumUi.activeBar = dst
        commitDrumPatternEdit()
        AidaHaptics.lightTap()
    }

    public func auditionDrumPad(_ pad: DrumPadId, velocity: UInt8 = 120) {
        drumUi.selectedPad = pad.rawValue
        drumUi.padFlash[pad.rawValue] = 1.0
        _ = audioUnit?.drumAuditionPad(UInt8(pad.rawValue), velocity: max(min(velocity, 127), 1))
        AidaHaptics.lightTap()
    }

    public func setPadVol(_ pad: DrumPadId, volDb: Float) {
        guard volDb.isFinite else { return }
        drumUi.config.pads[pad.rawValue].vol_db = min(max(volDb, -60.0), 6.0)
        syncDrumConfigToEngine()
    }

    public func setPadPan(_ pad: DrumPadId, pan: Float) {
        guard pan.isFinite else { return }
        drumUi.config.pads[pad.rawValue].pan = min(max(pan, -1.0), 1.0)
        syncDrumConfigToEngine()
    }

    public func setPadPitch(_ pad: DrumPadId, pitchSt: Float) {
        guard pitchSt.isFinite else { return }
        drumUi.config.pads[pad.rawValue].pitch_st = min(max(pitchSt, -12.0), 12.0)
        syncDrumConfigToEngine()
    }

    public func togglePadMute(_ pad: DrumPadId) {
        drumUi.config.pads[pad.rawValue].mute.toggle()
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func togglePadSolo(_ pad: DrumPadId) {
        drumUi.config.pads[pad.rawValue].solo.toggle()
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func setDrumGrooveSource(_ source: DrumPlaybackSource) {
        if source == .midi && drumUi.groovePreview == nil {
            return
        }
        guard drumUi.config.playback_source != source else { return }
        drumUi.config.playback_source = source
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func setDrumMidiRemap(_ map: DrumMidiMapPreset) {
        guard drumUi.config.midi_map != map else { return }
        drumUi.config.midi_map = map
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func setDrumUseMidiBpm(_ enabled: Bool) {
        drumUi.config.use_midi_bpm = enabled
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func setDrumTrimSilence(_ enabled: Bool) {
        drumUi.config.trim_silence = enabled
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func quantizeMidiToGrid() {
        if let au = audioUnit {
            if au.drumQuantizeMidiToGrid() {
                setPlainValue(address: AidaExtParamAddr.drumPatternIdx, plain: 10.0)
                drumUi.isCustom = true
                drumUi.view = .grid
                drumUi.config.playback_source = .grid
                drumUi.activeBar = 0
                if let json = au.drumGetPatternJson(),
                   let pat = DrumStepPattern.fromCompactJsonString(json) {
                    drumUi.pattern = pat
                }
                syncDrumStatusFromAudioUnit()
                drumUi.statusNotice = "Quantized MIDI groove to Custom grid"
                drumUi.statusIsError = false
                drumUi.statusIsWarning = false
                scheduleStandaloneSessionSave(immediate: true)
            }
        }
        AidaHaptics.lightTap()
    }

    public func restoreStarterKit() {
        if audioUnit?.drumLoadKit(pathOrDefault: "default") ?? true {
            for i in 0..<drumUi.config.pads.count {
                drumUi.config.pads[i].custom_sample_path = nil
            }
            syncDrumStatusFromAudioUnit()
            drumUi.statusNotice = "Restored \(drumUi.status.kit_name)"
            drumUi.statusIsError = false
            drumUi.statusIsWarning = false
            scheduleStandaloneSessionSave(immediate: true)
        }
        AidaHaptics.lightTap()
    }

    public func selectBundledDrumKit(_ entry: BundledDrumKitEntry) {
        guard let au = audioUnit else { return }
        let ok = au.drumLoadKit(pathOrDefault: entry.stateValue)
        syncDrumStatusFromAudioUnit()
        if ok {
            for i in 0..<drumUi.config.pads.count {
                drumUi.config.pads[i].custom_sample_path = nil
            }
            syncDrumConfigToEngine()
            drumUi.statusNotice = "Loaded kit: \(drumUi.status.kit_name)"
            drumUi.statusIsError = false
            drumUi.statusIsWarning = drumUi.status.ram_warning
            scheduleStandaloneSessionSave(immediate: true)
        }
        AidaHaptics.lightTap()
    }

    public func clearPadSample(_ pad: DrumPadId) {
        if audioUnit?.drumLoadSample(pad: UInt8(pad.rawValue), pathOrDefault: "default") ?? true {
            drumUi.config.pads[pad.rawValue].custom_sample_path = nil
            syncDrumStatusFromAudioUnit()
            drumUi.statusNotice = "Reverted \(pad.shortName) to starter sample"
            drumUi.statusIsError = false
            drumUi.statusIsWarning = false
            scheduleStandaloneSessionSave(immediate: true)
        }
        AidaHaptics.lightTap()
    }

    public func loadDrumMidiFile(url: URL) {
        guard let au = audioUnit else { return }
        let ok = au.drumLoadMidi(path: url.path)
        syncDrumStatusFromAudioUnit()
        if ok {
            if let grooveJson = au.drumGetGrooveJson(),
               let data = grooveJson.data(using: .utf8),
               let preview = try? JSONDecoder().decode(DrumGroovePreview.self, from: data) {
                drumUi.groovePreview = preview
                drumUi.view = .midi
                drumUi.config.playback_source = .midi
                if drumUi.config.use_midi_bpm && !drumUi.config.bpm_locked && !isDrumHostSyncEffective,
                   let midiBpm = preview.initial_bpm {
                    setDrumBpm(Float(midiBpm))
                }
                syncDrumConfigToEngine()
                drumUi.statusNotice = "Loaded MIDI: \(url.lastPathComponent) (\(preview.bars) bar\(preview.bars == 1 ? "" : "s"))"
                drumUi.statusIsError = false
                drumUi.statusIsWarning = false
            }
            scheduleStandaloneSessionSave(immediate: true)
        }
    }

    public func loadDrumSampleFile(pad: DrumPadId, url: URL) {
        guard let au = audioUnit else { return }
        let ok = au.drumLoadSample(pad: UInt8(pad.rawValue), pathOrDefault: url.path)
        syncDrumStatusFromAudioUnit()
        if ok {
            drumUi.config.pads[pad.rawValue].custom_sample_path = url.path
            syncDrumConfigToEngine()
            drumUi.statusNotice = "Loaded \(pad.shortName): \(url.lastPathComponent)"
            drumUi.statusIsError = false
            drumUi.statusIsWarning = false
            scheduleStandaloneSessionSave(immediate: true)
        }
    }

    public func loadDrumKitFile(url: URL) {
        guard let au = audioUnit else { return }
        let ok = au.drumLoadKit(pathOrDefault: url.path)
        syncDrumStatusFromAudioUnit()
        if ok {
            for i in 0..<drumUi.config.pads.count {
                drumUi.config.pads[i].custom_sample_path = nil
            }
            syncDrumConfigToEngine()
            drumUi.statusNotice = "Loaded kit: \(drumUi.status.kit_name)"
            drumUi.statusIsError = false
            drumUi.statusIsWarning = drumUi.status.ram_warning
            scheduleStandaloneSessionSave(immediate: true)
        }
    }

    public func registerDrumTapTempo() {
        if let rawBpm = tapTracker.tap() {
            manualBpm = rawBpm
            _ = audioUnit?.setManualBpm(rawBpm)
            standaloneAudio?.updateManualBpm(rawBpm)
            let clamped = Float(min(max(rawBpm, 40.0), 260.0))
            if !isDrumHostSyncEffective {
                setPlainValue(address: AidaExtParamAddr.drumBpm, plain: clamped)
            }
            scheduleStandaloneSessionSave(immediate: true)
        }
        AidaHaptics.lightTap()
    }

    public func toggleDrumCountIn() {
        drumUi.config.count_in.toggle()
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func toggleDrumBpmLock() {
        drumUi.config.bpm_locked.toggle()
        syncDrumConfigToEngine()
        AidaHaptics.lightTap()
    }

    public func toggleDrumHostSync() {
        toggleSwitch(address: AidaExtParamAddr.drumHostSync)
        AidaHaptics.lightTap()
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func setDrumBpm(_ bpm: Float) {
        guard bpm.isFinite else { return }
        tapTracker.reset()
        let clamped = min(max(bpm, 40.0), 260.0)
        setPlainValue(address: AidaExtParamAddr.drumBpm, plain: clamped)
        if !isHostTempoActive {
            manualBpm = Double(clamped)
            _ = audioUnit?.setManualBpm(Double(clamped))
            standaloneAudio?.updateManualBpm(Double(clamped))
        }
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func setDrumRateMult(_ multIndex: Int) {
        let clamped = min(max(multIndex, 0), 2)
        setPlainValue(address: AidaExtParamAddr.drumRateMult, plain: Float(clamped))
        AidaHaptics.lightTap()
        scheduleStandaloneSessionSave(immediate: true)
    }

    private func commitDrumPatternEdit() {
        if !drumUi.isCustom || Int(plainValue(address: AidaExtParamAddr.drumPatternIdx).rounded()) != 10 {
            let wasCustom = drumUi.isCustom
            let baseName = DrumFactoryPresetInfo.all[min(max(drumUi.lastFactoryPresetIdx, 0), 9)].name
            drumUi.isCustom = true
            drumUi.pattern.name = "Custom"
            setPlainValue(address: AidaExtParamAddr.drumPatternIdx, plain: 10.0)
            if !wasCustom {
                drumUi.statusNotice = "Edited \(baseName) -> Custom (Reset to restore)"
                drumUi.statusIsError = false
                drumUi.statusIsWarning = false
            }
        }
        if drumUi.config.playback_source != .grid {
            drumUi.config.playback_source = .grid
            syncDrumConfigToEngine()
        }
        if let json = drumUi.pattern.toCompactJsonString() {
            _ = audioUnit?.drumSetPatternJson(json)
        }
        scheduleStandaloneSessionSave(immediate: true)
    }

    private func syncDrumConfigToEngine() {
        if let json = drumUi.config.toJsonString() {
            _ = audioUnit?.drumSetConfigJson(json)
        }
        scheduleStandaloneSessionSave(immediate: false)
    }

    public func syncDrumStateFromAudioUnit() {
        guard let au = audioUnit else { return }
        if let patJson = au.drumGetPatternJson(),
           let pat = DrumStepPattern.fromCompactJsonString(patJson) {
            drumUi.pattern = pat
            let idx = Int(plainValue(address: AidaExtParamAddr.drumPatternIdx).rounded())
            drumUi.isCustom = (idx >= 10)
            if idx >= 0 && idx < 10 {
                drumUi.lastFactoryPresetIdx = idx
            }
        }
        if let cfgJson = au.drumGetConfigJson(),
           let cfg = DrumRuntimeConfig.fromJsonString(cfgJson) {
            drumUi.config = cfg
        }
        if let grooveJson = au.drumGetGrooveJson(),
           let data = grooveJson.data(using: .utf8),
           let preview = try? JSONDecoder().decode(DrumGroovePreview.self, from: data) {
            drumUi.groovePreview = preview
        } else {
            drumUi.groovePreview = nil
        }
        syncDrumStatusFromAudioUnit()
    }

    private func syncDrumStatusFromAudioUnit() {
        guard let au = audioUnit,
              let statusJson = au.drumGetStatusJson(),
              let data = statusJson.data(using: .utf8),
              let decoded = try? JSONDecoder().decode(DrumStatusInfo.self, from: data)
        else {
            return
        }
        drumUi.status = decoded
        if let err = decoded.last_error, !err.isEmpty {
            drumUi.statusNotice = err
            drumUi.statusIsError = true
            drumUi.statusIsWarning = false
        } else if decoded.ram_warning {
            drumUi.statusNotice = String(format: "Kit RAM %.0f MB near 128 MB mobile cap", decoded.kitRamMb)
            drumUi.statusIsError = false
            drumUi.statusIsWarning = true
        }
    }

    // MARK: - Model & Cabinet IR Loading + Recent & Default Folders

    public func presentPendingDocumentPickerIfNeeded() {
        guard let pending = pendingDocumentPicker else { return }
        pendingDocumentPicker = nil
        activeDocumentPicker = pending
    }

    public func handleImportedDocument(url: URL, slot: AidaFileSlotKind) {
        switch slot {
        case .neuralModel:
            modelErrorBanner = nil
            loaderErrorBanner = cabinetErrorBanner
            refreshStoredPresets()
            let path = url.path
            if !modelPresets.contains(where: { $0.stateValue == path }) {
                modelPresets.append(
                    AidaPresetItem(displayName: url.lastPathComponent, stateValue: path)
                )
            }
            if let idx = modelPresets.firstIndex(where: { $0.stateValue == path }) {
                selectModelPreset(at: idx)
            }
        case .cabinetIR:
            cabinetErrorBanner = nil
            loaderErrorBanner = modelErrorBanner
            refreshStoredPresets()
            let path = url.path
            if !cabinetPresets.contains(where: { $0.stateValue == path }) {
                cabinetPresets.append(
                    AidaPresetItem(displayName: url.lastPathComponent, stateValue: path)
                )
            }
            if let idx = cabinetPresets.firstIndex(where: { $0.stateValue == path }) {
                selectCabinetPreset(at: idx)
            }
        case .modelFolder:
            setDefaultModelFolder(url: url)
        case .cabinetFolder:
            setDefaultCabinetFolder(url: url)
        case .drumMidi:
            loadDrumMidiFile(url: url)
        case .drumSample(let pad):
            if let drumPad = DrumPadId(rawValue: pad) {
                loadDrumSampleFile(pad: drumPad, url: url)
            }
        case .drumKit:
            loadDrumKitFile(url: url)
        }
    }

    public func setDefaultModelFolder(url: URL) {
        AidaFolderBookmarkStore.saveBookmark(for: url)
        setDefaultModelFolder(url.path)
    }

    public func setDefaultModelFolder(_ path: String) {
        let cleaned = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return }
        _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: cleaned)
        recordRecentDir(&recentModelDirs, dir: cleaned)
        defaultModelDir = cleaned
        persistFolderPrefs()
        refreshStoredPresets()
    }

    public func selectRecentModelFolder(_ path: String) {
        setDefaultModelFolder(path)
    }

    public func clearDefaultModelFolder() {
        let old = defaultModelDir
        defaultModelDir = nil
        persistFolderPrefs()
        refreshStoredPresets()
        if let old, !recentModelDirs.contains(old) {
            let activePath = audioUnit?.activeFilePath(slot: 0) ?? ""
            if activePath.isEmpty || !activePath.hasPrefix(old) {
                AidaFolderBookmarkStore.releaseAccess(forPath: old)
            }
        }
    }

    public func setDefaultCabinetFolder(url: URL) {
        AidaFolderBookmarkStore.saveBookmark(for: url)
        setDefaultCabinetFolder(url.path)
    }

    public func setDefaultCabinetFolder(_ path: String) {
        let cleaned = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return }
        _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: cleaned)
        recordRecentDir(&recentCabinetDirs, dir: cleaned)
        defaultCabinetDir = cleaned
        persistFolderPrefs()
        refreshStoredPresets()
    }

    public func selectRecentCabinetFolder(_ path: String) {
        setDefaultCabinetFolder(path)
    }

    public func clearDefaultCabinetFolder() {
        let old = defaultCabinetDir
        defaultCabinetDir = nil
        persistFolderPrefs()
        refreshStoredPresets()
        if let old, !recentCabinetDirs.contains(old) {
            let activePath = audioUnit?.activeFilePath(slot: 1) ?? ""
            if activePath.isEmpty || !activePath.hasPrefix(old) {
                AidaFolderBookmarkStore.releaseAccess(forPath: old)
            }
        }
    }

    public func selectModelPreset(at index: Int) {
        guard modelPresets.indices.contains(index) else { return }
        modelErrorBanner = nil
        loaderErrorBanner = cabinetErrorBanner
        selectedModelIndex = index
        let target = modelPresets[index].stateValue
        if target != "default" {
            let parentPath = URL(fileURLWithPath: target).deletingLastPathComponent().path
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: parentPath)
        }
        _ = audioUnit?.loadModel(pathOrDefault: target)
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func selectCabinetPreset(at index: Int) {
        guard cabinetPresets.indices.contains(index) else { return }
        cabinetErrorBanner = nil
        loaderErrorBanner = modelErrorBanner
        selectedCabinetIndex = index
        let target = cabinetPresets[index].stateValue
        if target != "default" {
            let parentPath = URL(fileURLWithPath: target).deletingLastPathComponent().path
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: parentPath)
        }
        _ = audioUnit?.loadCabinet(pathOrDefault: target)
        scheduleStandaloneSessionSave(immediate: true)
    }

    public func stepModel(delta: Int) {
        stepPreset(slot: .neuralModel, delta: delta)
    }

    public func stepCabinet(delta: Int) {
        stepPreset(slot: .cabinetIR, delta: delta)
    }

    public func stepPreset(slot: AidaFileSlotKind, delta: Int) {
        switch slot {
        case .neuralModel, .modelFolder:
            guard !modelPresets.isEmpty else { return }
            let next = (selectedModelIndex + delta + modelPresets.count) % modelPresets.count
            selectModelPreset(at: next)
        case .cabinetIR, .cabinetFolder:
            guard !cabinetPresets.isEmpty else { return }
            let next = (selectedCabinetIndex + delta + cabinetPresets.count) % cabinetPresets.count
            selectCabinetPreset(at: next)
        default:
            break
        }
    }

    public func refreshStoredPresets() {
        let prevModelPath = modelPresets.indices.contains(selectedModelIndex) ? modelPresets[selectedModelIndex].stateValue : nil
        let prevCabPath = cabinetPresets.indices.contains(selectedCabinetIndex) ? cabinetPresets[selectedCabinetIndex].stateValue : nil

        modelPresets = Self.scanPresets(for: .neuralModel, defaultFolderPath: defaultModelDir)
        cabinetPresets = Self.scanPresets(for: .cabinetIR, defaultFolderPath: defaultCabinetDir)

        if let prevModelPath, let idx = modelPresets.firstIndex(where: { $0.stateValue == prevModelPath }) {
            selectedModelIndex = idx
        } else {
            selectedModelIndex = min(selectedModelIndex, max(modelPresets.count - 1, 0))
        }
        if let prevCabPath, let idx = cabinetPresets.firstIndex(where: { $0.stateValue == prevCabPath }) {
            selectedCabinetIndex = idx
        } else {
            selectedCabinetIndex = min(selectedCabinetIndex, max(cabinetPresets.count - 1, 0))
        }
    }

    private func retainFolderSecurityAccess() {
        if let dir = defaultModelDir, !dir.isEmpty {
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: dir)
        }
        for dir in recentModelDirs where !dir.isEmpty {
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: dir)
        }
        if let dir = defaultCabinetDir, !dir.isEmpty {
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: dir)
        }
        for dir in recentCabinetDirs where !dir.isEmpty {
            _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: dir)
        }
        if let au = audioUnit {
            for slot: UInt8 in [0, 1] {
                let path = au.activeFilePath(slot: slot)
                if !path.isEmpty && path != "default" {
                    let parent = URL(fileURLWithPath: path).deletingLastPathComponent().path
                    if !parent.isEmpty {
                        _ = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: parent)
                    }
                }
            }
        }
    }

    private func syncSelectedFilePathsFromAudioUnit() {
        guard let au = audioUnit else { return }
        let modelPath = au.activeFilePath(slot: 0)
        if let idx = modelPresets.firstIndex(where: { $0.stateValue == modelPath }) {
            selectedModelIndex = idx
        } else if modelPath != "default" && !modelPath.isEmpty {
            let name = URL(fileURLWithPath: modelPath).lastPathComponent
            modelPresets.append(AidaPresetItem(displayName: name, stateValue: modelPath))
            selectedModelIndex = modelPresets.count - 1
        }

        let cabPath = au.activeFilePath(slot: 1)
        if let idx = cabinetPresets.firstIndex(where: { $0.stateValue == cabPath }) {
            selectedCabinetIndex = idx
        } else if cabPath != "default" && !cabPath.isEmpty {
            let name = URL(fileURLWithPath: cabPath).lastPathComponent
            cabinetPresets.append(AidaPresetItem(displayName: name, stateValue: cabPath))
            selectedCabinetIndex = cabinetPresets.count - 1
        }
    }

    private static func scanPresets(
        for slot: AidaFileSlotKind,
        defaultFolderPath: String?
    ) -> [AidaPresetItem] {
        var items = [AidaPresetItem(displayName: slot.defaultDisplayName, stateValue: "default")]
        var seenPaths: Set<String> = ["default"]
        let fm = FileManager.default

        func appendDirectory(_ dirURL: URL, releaseAccess: Bool) {
            defer {
                if releaseAccess {
                    dirURL.stopAccessingSecurityScopedResource()
                }
            }
            guard let urls = try? fm.contentsOfDirectory(
                at: dirURL,
                includingPropertiesForKeys: nil,
                options: [.skipsHiddenFiles]
            ) else {
                return
            }
            let sorted = urls
                .filter { slot.matchesExtension($0.pathExtension) }
                .sorted {
                    $0.lastPathComponent.localizedCaseInsensitiveCompare($1.lastPathComponent) == .orderedAscending
                }
            for url in sorted where seenPaths.insert(url.path).inserted {
                items.append(AidaPresetItem(displayName: url.lastPathComponent, stateValue: url.path))
            }
        }

        if let folderPath = defaultFolderPath, !folderPath.isEmpty {
            let resolvedURL = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: folderPath)
            appendDirectory(resolvedURL, releaseAccess: false)
        }

        let baseDir = fm.containerURL(
            forSecurityApplicationGroupIdentifier: AidaAudioUnit.appGroupIdentifier
        ) ?? fm.urls(for: .documentDirectory, in: .userDomainMask).first
        if let containerDir = baseDir?.appendingPathComponent(slot.subdirectoryName, isDirectory: true) {
            appendDirectory(containerDir, releaseAccess: false)
        }

        return items
    }

    private func recordRecentDir(_ list: inout [String], dir: String) {
        list.removeAll { $0 == dir }
        list.insert(dir, at: 0)
        if list.count > Self.maxRecentDirs {
            list = Array(list.prefix(Self.maxRecentDirs))
        }
    }

    private func loadFolderPrefs() {
        let defaults = sharedDefaults()
        recentModelDirs = defaults.stringArray(forKey: Self.recentModelDirsKey) ?? []
        defaultModelDir = defaults.string(forKey: Self.defaultModelDirKey)
        recentCabinetDirs = defaults.stringArray(forKey: Self.recentCabinetDirsKey) ?? []
        defaultCabinetDir = defaults.string(forKey: Self.defaultCabinetDirKey)
    }

    private func persistFolderPrefs() {
        let defaults = sharedDefaults()
        defaults.set(recentModelDirs, forKey: Self.recentModelDirsKey)
        defaults.set(defaultModelDir, forKey: Self.defaultModelDirKey)
        defaults.set(recentCabinetDirs, forKey: Self.recentCabinetDirsKey)
        defaults.set(defaultCabinetDir, forKey: Self.defaultCabinetDirKey)
    }

    // MARK: - Standalone Session State Persistence

    private func scheduleStandaloneSessionSave(immediate: Bool) {
        guard let standaloneAudio else { return }
        pendingSessionSaveWork?.cancel()
        if immediate {
            pendingSessionSaveWork = nil
            standaloneAudio.saveSessionState(manualBpm: manualBpm)
            return
        }
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            self.standaloneAudio?.saveSessionState(manualBpm: self.manualBpm)
        }
        pendingSessionSaveWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: work)
    }

    // MARK: - Presets & User Preset Persistence (`0..=86` + model/IR/drum paths)

    public func applyFactoryPreset(_ preset: AidaFactoryPreset) {
        isApplyingPreset = true
        setPlainValue(.inLevel, plain: preset.inputDb)
        setPlainValue(.bass, plain: preset.bassDb)
        setPlainValue(.mid, plain: preset.midDb)
        setPlainValue(.treble, plain: preset.trebleDb)
        setPlainValue(.depth, plain: preset.depthDb)
        setPlainValue(.presence, plain: preset.presenceDb)
        setPlainValue(.outLevel, plain: preset.outputDb)
        setPlainValue(address: AidaExtParamAddr.gateBypass, plain: preset.gateBypass ? 1.0 : 0.0)
        setPlainValue(address: AidaExtParamAddr.delayBypass, plain: preset.delayBypass ? 1.0 : 0.0)
        setPlainValue(address: AidaExtParamAddr.reverbBypass, plain: preset.reverbBypass ? 1.0 : 0.0)
        isApplyingPreset = false
        activePresetName = preset.name
        presetDirty = false
    }

    public func stepPreset(delta: Int) {
        enum Entry {
            case factory(AidaFactoryPreset)
            case user(AidaUserRig)
            var name: String {
                switch self {
                case .factory(let p): return p.name
                case .user(let r): return r.name
                }
            }
        }
        var all: [Entry] = Self.factoryPresets.map { .factory($0) }
        all.append(contentsOf: userRigs.map { .user($0) })
        guard !all.isEmpty else { return }
        let idx: Int
        if let cur = all.firstIndex(where: { $0.name == activePresetName }) {
            idx = ((cur + delta) % all.count + all.count) % all.count
        } else {
            idx = delta >= 0 ? 0 : (all.count - 1)
        }
        switch all[idx] {
        case .factory(let p): applyFactoryPreset(p)
        case .user(let r): loadUserRig(r)
        }
    }

    public func isActiveUserPreset() -> Bool {
        userRigs.contains(where: { $0.name == activePresetName })
    }

    @discardableResult
    public func saveCurrentRig(name: String) -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        let modelName = modelPresets.indices.contains(selectedModelIndex)
            ? modelPresets[selectedModelIndex].displayName
            : "default"
        let cabinetName = cabinetPresets.indices.contains(selectedCabinetIndex)
            ? cabinetPresets[selectedCabinetIndex].displayName
            : "default"
        let stateJson = audioUnit?.exportStateJsonString() ?? "{}"
        if let existingIdx = userRigs.firstIndex(where: { $0.name.caseInsensitiveCompare(trimmed) == .orderedSame }) {
            let existingId = userRigs[existingIdx].id
            userRigs[existingIdx] = AidaUserRig(
                id: existingId,
                name: trimmed,
                stateJson: stateJson,
                modelName: modelName,
                cabinetName: cabinetName,
                updatedAt: Date()
            )
        } else {
            let rig = AidaUserRig(
                name: trimmed,
                stateJson: stateJson,
                modelName: modelName,
                cabinetName: cabinetName,
                updatedAt: Date()
            )
            userRigs.insert(rig, at: 0)
        }
        persistUserRigs()
        activePresetName = trimmed
        presetDirty = false
        return true
    }

    public func loadUserRig(_ rig: AidaUserRig) {
        isApplyingPreset = true
        if let au = audioUnit {
            au.restoreStateJsonString(rig.stateJson)
            if let tree = parameterTree {
                for param in tree.allParameters {
                    plainValues[UInt32(param.address)] = param.value
                }
            }
            syncSelectedFilePathsFromAudioUnit()
            syncDrumStateFromAudioUnit()
            pollMetersTick()
            scheduleStandaloneSessionSave(immediate: true)
        }
        isApplyingPreset = false
        activePresetName = rig.name
        presetDirty = false
    }

    public func renameUserRig(id: UUID, newName: String) {
        guard let idx = userRigs.firstIndex(where: { $0.id == id }) else { return }
        let oldName = userRigs[idx].name
        userRigs[idx].name = newName
        userRigs[idx].updatedAt = Date()
        if activePresetName == oldName {
            activePresetName = newName
        }
        persistUserRigs()
    }

    public func deleteUserRig(id: UUID) {
        if let doomed = userRigs.first(where: { $0.id == id }), doomed.name == activePresetName {
            activePresetName = "Init"
            presetDirty = true
        }
        userRigs.removeAll { $0.id == id }
        persistUserRigs()
    }

    private func sharedDefaults() -> UserDefaults {
        UserDefaults(suiteName: AidaAudioUnit.appGroupIdentifier) ?? .standard
    }

    private func loadUserRigs() {
        guard let data = sharedDefaults().data(forKey: Self.userRigsDefaultsKey),
              let decoded = try? JSONDecoder().decode([AidaUserRig].self, from: data)
        else {
            return
        }
        userRigs = decoded
    }

    private func persistUserRigs() {
        guard let encoded = try? JSONEncoder().encode(userRigs) else { return }
        sharedDefaults().set(encoded, forKey: Self.userRigsDefaultsKey)
    }
}
