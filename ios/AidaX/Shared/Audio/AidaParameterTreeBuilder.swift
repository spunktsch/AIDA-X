import AudioToolbox
import AVFoundation
import Foundation

/// Metadata bridged 1:1 from Rust `aidadx_core::pipeline` (`0..=23` legacy + `24..=75` extended)
/// via `aidadx_ios_param_descriptor` and `aidadx_ios_extended_param_descriptor`.
public struct AidaBridgedParamSpec: Identifiable, Equatable {
    public let address: AUParameterAddress
    public let symbol: String
    public let name: String
    public let unitString: String
    public let minValue: AUValue
    public let maxValue: AUValue
    public let defaultValue: AUValue
    public let enumLabels: [String]
    public let isOutput: Bool
    public let isBoolean: Bool
    public let isInteger: Bool
    public let isBypass: Bool
    public let isAutomatable: Bool

    public var id: AUParameterAddress { address }
}

/// Builds `AUParameterTree` dynamically from `aidadx_ios_param_descriptor` and
/// `aidadx_ios_extended_param_descriptor` so zero parameter tables, ranges, defaults, or enum
/// strings are duplicated in Swift (`TICKET-011`, `TICKET-039`).
public enum AidaParameterTreeBuilder {
    /// Addresses whose updates can change algorithmic PDC latency (Neural bypass, Gate lookahead, Oversampling).
    public static let netBypassAddress: AUParameterAddress = 2
    public static let gateBypassAddress: AUParameterAddress = 24
    public static let gateLookaheadAddress: AUParameterAddress = 34
    public static let oversamplingAddress: AUParameterAddress = 76

    public static func introspectAllParameters() -> [AidaBridgedParamSpec] {
        var specs: [AidaBridgedParamSpec] = []
        let legacyCount = aidadx_ios_param_count()
        let extendedCount = aidadx_ios_extended_param_count()
        specs.reserveCapacity(Int(legacyCount + extendedCount))

        for idx in 0..<legacyCount {
            var raw = AidaIosParamDescriptor()
            guard aidadx_ios_param_descriptor(idx, &raw) else { continue }
            let labels = readEnumLabels(count: raw.enum_count) { eIdx, buf in
                aidadx_ios_param_enum_label(idx, eIdx, &buf, buf.count)
            }
            specs.append(makeSpec(raw: raw, enumLabels: labels))
        }

        for slot in 0..<extendedCount {
            var raw = AidaIosParamDescriptor()
            guard aidadx_ios_extended_param_descriptor(slot, &raw) else { continue }
            let addr = raw.address
            let labels = readEnumLabels(count: raw.enum_count) { eIdx, buf in
                aidadx_ios_extended_param_enum_label(addr, eIdx, &buf, buf.count)
            }
            specs.append(makeSpec(raw: raw, enumLabels: labels))
        }

        return specs
    }

    public static func buildParameterTree(
        graph: OpaquePointer,
        onLatencyParamChanged: (() -> Void)? = nil
    ) -> (tree: AUParameterTree, specs: [AidaBridgedParamSpec]) {
        let specs = introspectAllParameters()

        var ampGroup: [AUParameter] = []
        var gateGroup: [AUParameter] = []
        var tunerGroup: [AUParameter] = []
        var delayGroup: [AUParameter] = []
        var reverbGroup: [AUParameter] = []
        var reverb2Group: [AUParameter] = []
        var spatialIrGroup: [AUParameter] = []
        var drumGroup: [AUParameter] = []

        for spec in specs {
            let param = createAUParameter(from: spec)
            switch spec.address {
            case 0...23, 76: ampGroup.append(param)
            case 24...34: gateGroup.append(param)
            case 35...39: tunerGroup.append(param)
            case 40...55: delayGroup.append(param)
            case 56...75: reverbGroup.append(param)
            case 77...86: drumGroup.append(param)
            case 87...93: spatialIrGroup.append(param)
            case 98...107: reverb2Group.append(param)
            default: ampGroup.append(param)
            }
        }

        var children: [AUParameterNode] = []
        children.append(contentsOf: ampGroup)
        if !gateGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "gate", name: "Noise Gate", children: gateGroup))
        }
        if !tunerGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "tuner", name: "Tuner", children: tunerGroup))
        }
        if !delayGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "delay", name: "Stereo Delay", children: delayGroup))
        }
        if !reverbGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "reverb", name: "Reverb 1 (Aether)", children: reverbGroup))
        }
        if !reverb2Group.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "reverb2", name: "Reverb 2 (Taj Mahal)", children: reverb2Group))
        }
        if !spatialIrGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "spatial_ir", name: "Spatial Cab IR", children: spatialIrGroup))
        }
        if !drumGroup.isEmpty {
            children.append(AUParameterTree.createGroup(withIdentifier: "drums", name: "Drum Machine", children: drumGroup))
        }

        let tree = AUParameterTree.createTree(withChildren: children)

        tree.implementorValueObserver = { param, value in
            _ = aidadx_ios_graph_set_param(graph, UInt32(param.address), value)
            if param.address == netBypassAddress
                || param.address == gateBypassAddress
                || param.address == gateLookaheadAddress
                || param.address == oversamplingAddress {
                onLatencyParamChanged?()
            }
        }

        tree.implementorValueProvider = { param in
            aidadx_ios_graph_get_param(graph, UInt32(param.address))
        }

        tree.implementorStringFromValueCallback = { param, valuePtr in
            let v = valuePtr?.pointee ?? param.value
            return formatValue(address: UInt32(param.address), plainValue: v)
        }

        return (tree, specs)
    }

    public static func formatValue(address: UInt32, plainValue: Float) -> String {
        var buf = [CChar](repeating: 0, count: 48)
        let len = aidadx_ios_format_param_value(address, plainValue, &buf, buf.count)
        guard len > 0 else {
            return String(format: "%.2f", plainValue)
        }
        return String(cString: buf)
    }

    public static func decodeFixedCString<T>(_ tuple: T) -> String {
        withUnsafePointer(to: tuple) { ptr in
            let byteCount = MemoryLayout<T>.size
            return ptr.withMemoryRebound(to: CChar.self, capacity: byteCount) { cPtr in
                String(cString: cPtr)
            }
        }
    }

    private static func readEnumLabels(
        count: UInt32,
        fetch: (UInt32, inout [CChar]) -> Int
    ) -> [String] {
        guard count > 0 else { return [] }
        var labels: [String] = []
        labels.reserveCapacity(Int(count))
        for eIdx in 0..<count {
            var buf = [CChar](repeating: 0, count: 64)
            let written = fetch(eIdx, &buf)
            if written > 0 {
                labels.append(String(cString: buf))
            }
        }
        return labels
    }

    private static func makeSpec(raw: AidaIosParamDescriptor, enumLabels: [String]) -> AidaBridgedParamSpec {
        AidaBridgedParamSpec(
            address: AUParameterAddress(raw.address),
            symbol: decodeFixedCString(raw.symbol),
            name: decodeFixedCString(raw.name),
            unitString: decodeFixedCString(raw.unit),
            minValue: raw.min_value,
            maxValue: raw.max_value,
            defaultValue: raw.default_value,
            enumLabels: enumLabels,
            isOutput: raw.is_output,
            isBoolean: raw.is_boolean,
            isInteger: raw.is_integer,
            isBypass: raw.is_bypass,
            isAutomatable: raw.is_automatable
        )
    }

    private static func createAUParameter(from spec: AidaBridgedParamSpec) -> AUParameter {
        let unit: AudioUnitParameterUnit
        if spec.isBoolean {
            unit = .boolean
        } else if !spec.enumLabels.isEmpty {
            unit = .indexed
        } else {
            switch spec.unitString {
            case "dB":
                unit = .decibels
            case "Hz":
                unit = .hertz
            case "%":
                unit = .percent
            case "ms":
                unit = .milliseconds
            case "s":
                unit = .seconds
            default:
                unit = .generic
            }
        }

        var flags: AudioUnitParameterOptions = [.flag_IsReadable, .flag_IsHighResolution]
        if !spec.isOutput {
            flags.insert(.flag_IsWritable)
        }

        let valueStrings: [String]? = spec.enumLabels.isEmpty ? nil : spec.enumLabels
        let param = AUParameterTree.createParameter(
            withIdentifier: spec.symbol,
            name: spec.name,
            address: spec.address,
            min: spec.minValue,
            max: spec.maxValue,
            unit: unit,
            unitName: (unit == .generic && !spec.unitString.isEmpty) ? spec.unitString : nil,
            flags: flags,
            valueStrings: valueStrings,
            dependentParameters: nil
        )
        param.value = spec.defaultValue
        return param
    }
}
