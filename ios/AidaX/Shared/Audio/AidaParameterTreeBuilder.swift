import AudioToolbox
import AVFoundation
import Foundation

/// Metadata bridged 1:1 from Rust `aidadx_core::pipeline::PARAMETERS` via `aidadx_ios_param_descriptor`.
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

/// Builds `AUParameterTree` dynamically from `aidadx_ios_param_descriptor` so zero parameter
/// tables, ranges, defaults, or enum strings are duplicated in Swift (`TICKET-011`).
public enum AidaParameterTreeBuilder {
    public static func introspectAllParameters() -> [AidaBridgedParamSpec] {
        let count = aidadx_ios_param_count()
        var specs: [AidaBridgedParamSpec] = []
        specs.reserveCapacity(Int(count))

        for idx in 0..<count {
            var raw = AidaIosParamDescriptor()
            guard aidadx_ios_param_descriptor(idx, &raw) else { continue }

            let symbol = decodeFixedCString(raw.symbol)
            let name = decodeFixedCString(raw.name)
            let unit = decodeFixedCString(raw.unit)

            var labels: [String] = []
            if raw.enum_count > 0 {
                for eIdx in 0..<raw.enum_count {
                    var buf = [CChar](repeating: 0, count: 64)
                    let written = aidadx_ios_param_enum_label(idx, eIdx, &buf, buf.count)
                    if written > 0 {
                        labels.append(String(cString: buf))
                    }
                }
            }

            specs.append(
                AidaBridgedParamSpec(
                    address: AUParameterAddress(raw.address),
                    symbol: symbol,
                    name: name,
                    unitString: unit,
                    minValue: raw.min_value,
                    maxValue: raw.max_value,
                    defaultValue: raw.default_value,
                    enumLabels: labels,
                    isOutput: raw.is_output,
                    isBoolean: raw.is_boolean,
                    isInteger: raw.is_integer,
                    isBypass: raw.is_bypass,
                    isAutomatable: raw.is_automatable
                )
            )
        }
        return specs
    }

    public static func buildParameterTree(
        graph: UnsafeMutablePointer<AidaIosGraph>
    ) -> (tree: AUParameterTree, specs: [AidaBridgedParamSpec]) {
        let specs = introspectAllParameters()
        var auParams: [AUParameter] = []
        auParams.reserveCapacity(specs.count)

        for spec in specs {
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
            auParams.append(param)
        }

        let tree = AUParameterTree.createTree(withChildren: auParams)

        tree.implementorValueObserver = { param, value in
            _ = aidadx_ios_graph_set_param(graph, UInt32(param.address), value)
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
}
