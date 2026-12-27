import AudioToolbox
import AVFoundation
import CoreGraphics
import SwiftUI
import UIKit
import XCTest
@testable import AIDA_X

@MainActor
final class AidaXParityTests: XCTestCase {
    private static let savedDefaultsKeys: [String] = [
        "aida_x_user_rigs_v1",
        "aidadx_recent_model_dirs_v1",
        "aidadx_default_model_dir_v1",
        "aidadx_recent_cabinet_dirs_v1",
        "aidadx_default_cabinet_dir_v1",
        AidaStandaloneAudioManager.sessionStateDefaultsKey,
        AidaStandaloneAudioManager.manualBpmDefaultsKey,
        "aidadx_standalone_buffer_frames_v1",
        "aidadx_standalone_input_channel_mode_v1",
        "aidadx_standalone_preferred_input_uid_v1",
    ]

    private var savedDefaultsBackup: [String: Any?] = [:]

    override func setUpWithError() throws {
        try super.setUpWithError()
        let defaults = sharedDefaults()
        for key in Self.savedDefaultsKeys {
            savedDefaultsBackup[key] = defaults.object(forKey: key)
            defaults.removeObject(forKey: key)
        }
    }

    override func tearDownWithError() throws {
        let defaults = sharedDefaults()
        for (key, value) in savedDefaultsBackup {
            if let value {
                defaults.set(value, forKey: key)
            } else {
                defaults.removeObject(forKey: key)
            }
        }
        savedDefaultsBackup.removeAll()
        try super.tearDownWithError()
    }

    private func sharedDefaults() -> UserDefaults {
        UserDefaults(suiteName: AidaAudioUnit.appGroupIdentifier) ?? .standard
    }

    // MARK: - 1. Parameter Tree & C-ABI Introspection Contracts

    func testParameterTreeBuilderCoversLegacyAndExtendedIncludingOversamplingAndDrums() throws {
        let specs = AidaParameterTreeBuilder.introspectAllParameters()
        let byAddr = Dictionary(uniqueKeysWithValues: specs.map { ($0.address, $0) })

        // Legacy 0..=23 (24) + Extended 24..=86 (63) = 87 parameters
        XCTAssertEqual(specs.count, 87, "Expected 24 legacy + 63 extended parameters")
        for addr in UInt32(0)...UInt32(86) {
            XCTAssertNotNil(byAddr[AUParameterAddress(addr)], "Missing parameter address \(addr)")
        }

        // Oversampling (76): 1x / 2x / 4x
        let osSpec = try XCTUnwrap(byAddr[76])
        XCTAssertEqual(osSpec.symbol, "OVERSAMPLING")
        XCTAssertEqual(osSpec.minValue, 0.0, accuracy: 1e-5)
        XCTAssertEqual(osSpec.maxValue, 2.0, accuracy: 1e-5)
        XCTAssertEqual(osSpec.defaultValue, 0.0, accuracy: 1e-5)
        XCTAssertEqual(osSpec.enumLabels, ["1x", "2x", "4x"])
        XCTAssertEqual(AidaParameterTreeBuilder.formatValue(address: 76, plainValue: 0.0), "1x")
        XCTAssertEqual(AidaParameterTreeBuilder.formatValue(address: 76, plainValue: 1.0), "2x")
        XCTAssertEqual(AidaParameterTreeBuilder.formatValue(address: 76, plainValue: 2.0), "4x")

        // Drum Machine (77..=86)
        let drumBpm = try XCTUnwrap(byAddr[79])
        XCTAssertEqual(drumBpm.minValue, 40.0, accuracy: 1e-4)
        XCTAssertEqual(drumBpm.maxValue, 260.0, accuracy: 1e-4)
        XCTAssertEqual(AidaParameterTreeBuilder.formatValue(address: 79, plainValue: 160.0), "160.0 BPM")

        let drumRate = try XCTUnwrap(byAddr[85])
        XCTAssertEqual(drumRate.enumLabels, ["0.5x", "1x", "2x"])

        let drumPat = try XCTUnwrap(byAddr[86])
        XCTAssertEqual(drumPat.enumLabels.count, 11, "10 factory presets (0..=9) + Custom (10)")
        XCTAssertEqual(drumPat.enumLabels.last, "Custom")
    }

    // MARK: - 2. AidaAudioUnit Instantiation, DSP Render, Oversampling, Drums, State & Errors

    func testAudioUnitContractOversamplingDrumsStateAndSplitErrors() throws {
        let au = try AidaAudioUnit(
            componentDescription: AidaAudioUnit.componentDescription,
            options: []
        )
        let tree = try XCTUnwrap(au.parameterTree)

        // Verify "drums" AUParameterGroup and parameters 76..=86
        let groupIds = tree.children.compactMap { ($0 as? AUParameterGroup)?.identifier }
        XCTAssertTrue(groupIds.contains("gate"))
        XCTAssertTrue(groupIds.contains("tuner"))
        XCTAssertTrue(groupIds.contains("delay"))
        XCTAssertTrue(groupIds.contains("reverb"))
        XCTAssertTrue(groupIds.contains("drums"))

        let drumsGroup = try XCTUnwrap(
            tree.children.compactMap { $0 as? AUParameterGroup }.first(where: { $0.identifier == "drums" })
        )
        let drumAddrs = Set(drumsGroup.allParameters.map { UInt32($0.address) })
        XCTAssertEqual(drumAddrs, Set(UInt32(77)...UInt32(86)))

        // Prepare render resources & run stereo render block via AidaRealtimeKernel.m
        au.maximumFramesToRender = 512
        try au.allocateRenderResources()
        defer { au.deallocateRenderResources() }

        let renderBlock = au.internalRenderBlock
        try renderStereoBlock(au: au, renderBlock: renderBlock, frames: 128)
        let telAfterRender = au.pollTelemetry()
        XCTAssertEqual(telAfterRender.block_size, 128)
        XCTAssertEqual(au.blockSize, 128)

        // Oversampling (76) updates PDC latency (0 -> 2 -> 3 samples with NETBYPASS = 0)
        let netBypass = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaParamAddr.netBypass.rawValue)))
        let oversampling = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.oversampling)))
        netBypass.value = 0.0

        oversampling.value = 0.0
        try renderStereoBlock(au: au, renderBlock: renderBlock, frames: 128)
        XCTAssertEqual(au.latencySamples(), 0)

        oversampling.value = 1.0
        try renderStereoBlock(au: au, renderBlock: renderBlock, frames: 128)
        XCTAssertEqual(au.latencySamples(), 2)

        oversampling.value = 2.0
        try renderStereoBlock(au: au, renderBlock: renderBlock, frames: 128)
        XCTAssertEqual(au.latencySamples(), 3)

        // Update Drum params (77..=86)
        let drumLevel = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumLevel)))
        let drumSmash = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumSmash)))
        drumLevel.value = -2.5
        drumSmash.value = 38.0
        XCTAssertEqual(drumLevel.value, -2.5, accuracy: 1e-4)
        XCTAssertEqual(drumSmash.value, 38.0, accuracy: 1e-4)

        // Drum audition, preset select, pattern JSON, config JSON, status JSON
        XCTAssertTrue(au.drumAuditionPad(0, velocity: 120))
        XCTAssertTrue(au.drumSelectPreset(2, applyPresetBpm: true))
        let patIdxParam = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumPatternIdx)))
        let bpmParam = try XCTUnwrap(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumBpm)))
        XCTAssertEqual(patIdxParam.value, 2.0, accuracy: 1e-4)
        XCTAssertEqual(bpmParam.value, 178.0, accuracy: 1e-2)

        let patJson = try XCTUnwrap(au.drumGetPatternJson())
        var decodedPat = try XCTUnwrap(DrumStepPattern.fromCompactJsonString(patJson))
        decodedPat.setCell(pad: .snare, bar: 0, stepInBar: 2, cell: DrumStepCell(velocity: 119, ratchet: 2))
        let updatedPatJson = try XCTUnwrap(decodedPat.toCompactJsonString())
        XCTAssertTrue(au.drumSetPatternJson(updatedPatJson))
        let roundTrippedPatJson = try XCTUnwrap(au.drumGetPatternJson())
        let roundTrippedPat = try XCTUnwrap(DrumStepPattern.fromCompactJsonString(roundTrippedPatJson))
        XCTAssertEqual(roundTrippedPat.cell(pad: .snare, bar: 0, stepInBar: 2).velocity, 119)

        let cfgJson = try XCTUnwrap(au.drumGetConfigJson())
        var decodedCfg = try XCTUnwrap(DrumRuntimeConfig.fromJsonString(cfgJson))
        decodedCfg.count_in = true
        decodedCfg.midi_map = .ggd
        decodedCfg.pads[1].vol_db = -4.0
        decodedCfg.pads[1].mute = true
        let updatedCfgJson = try XCTUnwrap(decodedCfg.toJsonString())
        XCTAssertTrue(au.drumSetConfigJson(updatedCfgJson))
        let roundTrippedCfg = try XCTUnwrap(DrumRuntimeConfig.fromJsonString(try XCTUnwrap(au.drumGetConfigJson())))
        XCTAssertTrue(roundTrippedCfg.count_in)
        XCTAssertEqual(roundTrippedCfg.midi_map, .ggd)
        XCTAssertEqual(roundTrippedCfg.pads[1].vol_db, -4.0, accuracy: 1e-4)
        XCTAssertTrue(roundTrippedCfg.pads[1].mute)

        let statusJson = try XCTUnwrap(au.drumGetStatusJson())
        let statusData = try XCTUnwrap(statusJson.data(using: .utf8))
        let status = try JSONDecoder().decode(DrumStatusInfo.self, from: statusData)
        XCTAssertFalse(status.kit_name.isEmpty)
        XCTAssertGreaterThan(status.kit_ram_bytes, 0)

        // State JSON round-trip (exportStateJsonString / importStateJsonString)
        let exportedState = try XCTUnwrap(au.exportStateJsonString())
        oversampling.value = 0.0
        drumLevel.value = 0.0
        XCTAssertTrue(au.drumSelectPreset(0, applyPresetBpm: true))
        XCTAssertTrue(au.importStateJsonString(exportedState))
        XCTAssertEqual(oversampling.value, 2.0, accuracy: 1e-4)
        XCTAssertEqual(drumLevel.value, -2.5, accuracy: 1e-4)
        XCTAssertEqual(bpmParam.value, 178.0, accuracy: 1e-2)

        // Split model/cabinet error reporting & clearing
        XCTAssertTrue(au.loadModel(pathOrDefault: "/nonexistent/invalid_model_test.json"))
        let modelErr = waitUntilNonNil(timeout: 2.0) { au.lastModelError() }
        XCTAssertNotNil(modelErr, "Expected lastModelError() after loading missing model")
        XCTAssertTrue(au.loadModel(pathOrDefault: "default"))
        XCTAssertTrue(waitUntilNil(timeout: 2.0) { au.lastModelError() })

        XCTAssertTrue(au.loadCabinet(pathOrDefault: "/nonexistent/invalid_cabinet_test.wav"))
        let cabErr = waitUntilNonNil(timeout: 2.0) { au.lastCabinetError() }
        XCTAssertNotNil(cabErr, "Expected lastCabinetError() after loading missing cabinet")
        XCTAssertTrue(au.loadCabinet(pathOrDefault: "default"))
        XCTAssertTrue(waitUntilNil(timeout: 2.0) { au.lastCabinetError() })

        // Multi-channel Standalone input configuration (8 channels) & fullState restore hook
        au.deallocateRenderResources()
        au.configureStandaloneInputChannels(8, sampleRate: 48_000.0)
        XCTAssertTrue(au.inputBusses[0].supportedChannelCounts?.contains(NSNumber(value: 8)) ?? false)
        XCTAssertEqual(au.inputBusses[0].format.channelCount, 8)
        au.configureStandaloneInputChannels(2, sampleRate: 48_000.0)
        try au.allocateRenderResources()

        let capturedFullState = try XCTUnwrap(au.fullState)
        var externalRestoreFired = false
        au.onExternalStateRestored = {
            externalRestoreFired = true
        }
        au.fullState = capturedFullState
        let restored = waitUntilNonNil(timeout: 1.0) { externalRestoreFired ? true : nil }
        XCTAssertEqual(restored, true, "Expected onExternalStateRestored to fire on fullState restore")
        au.onExternalStateRestored = nil
    }

    // MARK: - 3. AidaViewModel Wiring & AidaStandaloneAudioManager Contract

    func testViewModelInteractiveWiringAndStandaloneManager() throws {
        let au = try AidaAudioUnit(
            componentDescription: AidaAudioUnit.componentDescription,
            options: []
        )
        let tree = try XCTUnwrap(au.parameterTree)
        let vm = AidaViewModel(audioUnit: au)

        // Oversampling (76)
        vm.oversamplingFactor = 2
        XCTAssertEqual(vm.oversamplingLabel, "4x")
        XCTAssertEqual(tree.parameter(withAddress: 76)?.value ?? -1, 2.0, accuracy: 1e-4)

        // Drum interactive wiring -> AudioUnit parameter & state
        vm.toggleDrumPlay()
        XCTAssertTrue(vm.isDrumPlaying)
        XCTAssertEqual(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumPlay))?.value ?? -1, 1.0, accuracy: 1e-4)

        vm.selectDrumPreset(1)
        XCTAssertFalse(vm.drumUi.isCustom)
        XCTAssertEqual(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumPatternIdx))?.value ?? -1, 1.0, accuracy: 1e-4)

        let beforeCell = vm.drumUi.pattern.cell(pad: .kick, bar: 0, stepInBar: 5)
        vm.toggleDrumStep(pad: .kick, bar: 0, step: 5)
        let afterCell = vm.drumUi.pattern.cell(pad: .kick, bar: 0, stepInBar: 5)
        XCTAssertNotEqual(beforeCell.isActive, afterCell.isActive)
        XCTAssertTrue(vm.drumUi.isCustom)
        XCTAssertEqual(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.drumPatternIdx))?.value ?? -1, 10.0, accuracy: 1e-4)

        vm.setDrumMeter(.sevenEight)
        XCTAssertEqual(vm.drumUi.pattern.timeSignature, .sevenEight)
        vm.setDrumBars(4)
        XCTAssertEqual(vm.drumUi.pattern.bars, 4)

        vm.setPadVol(.snare, volDb: -3.5)
        vm.setPadPan(.snare, pan: 0.35)
        vm.setPadPitch(.snare, pitchSt: 2.0)
        vm.togglePadMute(.snare)
        vm.togglePadSolo(.kick)
        let cfgFromAu = try XCTUnwrap(DrumRuntimeConfig.fromJsonString(try XCTUnwrap(au.drumGetConfigJson())))
        XCTAssertEqual(cfgFromAu.pads[DrumPadId.snare.rawValue].vol_db, -3.5, accuracy: 1e-4)
        XCTAssertEqual(cfgFromAu.pads[DrumPadId.snare.rawValue].pan, 0.35, accuracy: 1e-4)
        XCTAssertEqual(cfgFromAu.pads[DrumPadId.snare.rawValue].pitch_st, 2.0, accuracy: 1e-4)
        XCTAssertTrue(cfgFromAu.pads[DrumPadId.snare.rawValue].mute)
        XCTAssertTrue(cfgFromAu.pads[DrumPadId.kick.rawValue].solo)

        // Tap tempo tracker
        var tracker = AidaTapTempoTracker()
        XCTAssertNil(tracker.tap(at: 10.0))
        let tapped = try XCTUnwrap(tracker.tap(at: 10.4))
        XCTAssertEqual(tapped, 150.0, accuracy: 1e-2)
        vm.registerDrumTapTempo()
        Thread.sleep(forTimeInterval: 0.05)
        vm.registerDrumTapTempo()
        XCTAssertGreaterThanOrEqual(vm.drumEffectiveBpm, 40.0)
        XCTAssertLessThanOrEqual(vm.drumEffectiveBpm, 260.0)

        // activeBay switching + Tuner active coupling + orientation transition cleanup
        vm.openBay(.gate)
        XCTAssertEqual(vm.activeBay, .gate)
        vm.toggleBay(.delay)
        XCTAssertEqual(vm.activeBay, .delay)
        vm.openBay(.tuner)
        XCTAssertEqual(vm.activeBay, .tuner)
        XCTAssertEqual(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.tunerActive))?.value ?? -1, 1.0, accuracy: 1e-4)

        vm.handleOrientationTransition(toLandscape: false)
        XCTAssertNil(vm.activeBay, "Transitioning to portrait must clear activeBay .tuner")
        XCTAssertTrue(vm.showTunerOverlay, "Transitioning from .tuner to portrait must surface Portrait tuner overlay")
        vm.handleOrientationTransition(toLandscape: true)
        XCTAssertEqual(vm.activeBay, .tuner)
        XCTAssertFalse(vm.showTunerOverlay)

        vm.closeAllBays()
        XCTAssertNil(vm.activeBay)
        XCTAssertFalse(vm.showTunerOverlay)
        XCTAssertEqual(tree.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.tunerActive))?.value ?? -1, 0.0, accuracy: 1e-4)

        // EQPOS PRE/POST pill title & chain order
        XCTAssertEqual(vm.toneEqNodeTitle, "TONE EQ")
        XCTAssertEqual(vm.signalBlockTitle(.eq), "EQ")
        vm.toggleSwitch(.eqPos)
        XCTAssertEqual(vm.toneEqNodeTitle, "TONE EQ · PRE")
        XCTAssertEqual(vm.signalBlockTitle(.eq), "PRE EQ")

        // PARAM 1 / PARAM 2 lock state with default 1-param LSTM model (after a render tick)
        au.maximumFramesToRender = 512
        try au.allocateRenderResources()
        let deadline = Date().addingTimeInterval(2.0)
        while Date() < deadline {
            try renderStereoBlock(au: au, renderBlock: au.internalRenderBlock, frames: 128)
            vm.pollMetersTick()
            if vm.meterSnapshot.model_input_size != 0 {
                break
            }
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        au.deallocateRenderResources()
        if vm.meterSnapshot.model_input_size == 1 {
            XCTAssertTrue(vm.isLocked(.param1))
            XCTAssertTrue(vm.isLocked(.param2))
            XCTAssertEqual(vm.formattedReadout(.param1), "LOCKED")
            let prevP1 = vm.plainValue(.param1)
            vm.setNormalizedValue(.param1, normalized: 0.99)
            XCTAssertEqual(vm.plainValue(.param1), prevP1, accuracy: 1e-5)
        }

        // Recent & Default Folder Persistence
        let tmpDirA = FileManager.default.temporaryDirectory.appendingPathComponent("aida_models_a_\(UUID().uuidString)")
        let tmpDirB = FileManager.default.temporaryDirectory.appendingPathComponent("aida_models_b_\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tmpDirA, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: tmpDirB, withIntermediateDirectories: true)
        defer {
            try? FileManager.default.removeItem(at: tmpDirA)
            try? FileManager.default.removeItem(at: tmpDirB)
        }
        vm.setDefaultModelFolder(tmpDirA.path)
        vm.setDefaultModelFolder(tmpDirB.path)
        XCTAssertEqual(vm.defaultModelDir, tmpDirB.path)
        XCTAssertEqual(vm.recentModelDirs.prefix(2), [tmpDirB.path, tmpDirA.path])
        let vmReloaded = AidaViewModel()
        XCTAssertEqual(vmReloaded.defaultModelDir, tmpDirB.path)
        XCTAssertEqual(vmReloaded.recentModelDirs.prefix(2), [tmpDirB.path, tmpDirA.path])
        vm.clearDefaultModelFolder()
        XCTAssertNil(vm.defaultModelDir)

        // AidaFolderBookmarkStore.retainAccess caching semantics
        AidaFolderBookmarkStore.saveBookmark(for: tmpDirA)
        let retainedFirst = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: tmpDirA.path)
        let retainedSecond = AidaFolderBookmarkStore.retainAccess(forPathOrBookmark: tmpDirA.path)
        XCTAssertEqual(retainedFirst.standardizedFileURL, retainedSecond.standardizedFileURL)
        let resolved = AidaFolderBookmarkStore.resolveFolder(path: tmpDirA.path)
        XCTAssertEqual(resolved.url.standardizedFileURL, retainedFirst.standardizedFileURL)
        XCTAssertFalse(resolved.didStartAccess, "resolveFolder must retain access in cache rather than letting callers stop access")
        AidaFolderBookmarkStore.releaseAccess(forPath: tmpDirA.path)

        // resetAllParameters
        vm.setPlainValue(.bass, plain: 4.5)
        vm.resetAllParameters()
        XCTAssertEqual(vm.plainValue(.bass), 0.0, accuracy: 1e-4)
        XCTAssertEqual(vm.oversamplingFactor, 0)
        XCTAssertFalse(vm.drumUi.isCustom)
        XCTAssertEqual(vm.drumUi.lastFactoryPresetIdx, 4)

        // StandaloneAudioManager supportedBufferFrames & session state keys
        XCTAssertEqual(AidaStandaloneAudioManager.supportedBufferFrames, [64, 128, 256, 512, 1024])
        XCTAssertTrue(AidaStandaloneAudioManager.supportedBufferFrames.contains(1024))
        XCTAssertFalse(AidaStandaloneAudioManager.sessionStateDefaultsKey.isEmpty)
        XCTAssertFalse(AidaStandaloneAudioManager.manualBpmDefaultsKey.isEmpty)

        let standalone = AidaStandaloneAudioManager()
        let auDeadline = Date().addingTimeInterval(2.0)
        while standalone.audioUnit == nil && Date() < auDeadline {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        let attachedStandaloneAU = try XCTUnwrap(standalone.audioUnit, "Standalone audioUnit nil: \(standalone.routeDescription)")
        XCTAssertFalse(standalone.isInputEnabled, "Standalone should boot in output-only mode without mic prompt")
        standalone.selectBufferFrames(1024)
        XCTAssertEqual(standalone.bufferFrames, 1024)
        attachedStandaloneAU.parameterTree?.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.oversampling))?.value = 1.0
        standalone.updateManualBpm(142.0)
        standalone.saveSessionState(manualBpm: 142.0)

        let savedJson = try XCTUnwrap(sharedDefaults().string(forKey: AidaStandaloneAudioManager.sessionStateDefaultsKey))
        XCTAssertFalse(savedJson.isEmpty)
        attachedStandaloneAU.parameterTree?.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.oversampling))?.value = 0.0
        standalone.restoreSessionState()
        XCTAssertEqual(
            attachedStandaloneAU.parameterTree?.parameter(withAddress: AUParameterAddress(AidaExtParamAddr.oversampling))?.value ?? -1,
            1.0,
            accuracy: 1e-4
        )
        XCTAssertEqual(standalone.manualBpm, 142.0, accuracy: 1e-3)
    }

    // MARK: - 4. UI Snapshot Rendering Matrix (14 Landscape & Portrait PNGs)

    func testRenderAllUiSnapshotsToPng() throws {
        let outDir = resolveSnapshotOutputDirectory()
        try FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

        let standalone = AidaStandaloneAudioManager()
        let auDeadline = Date().addingTimeInterval(2.0)
        while standalone.audioUnit == nil && Date() < auDeadline {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        let standaloneAU = try XCTUnwrap(standalone.audioUnit, "Standalone audioUnit nil: \(standalone.routeDescription)")
        let auv3AU = try AidaAudioUnit(componentDescription: AidaAudioUnit.componentDescription, options: [])

        // Prime both AudioUnits with one stereo block so bundled default model/IR handoffs swap in
        // and Portrait AMP stage displays real knobs instead of "No model loaded".
        for au in [standaloneAU, auv3AU] {
            au.maximumFramesToRender = 512
            try au.allocateRenderResources()
            let deadline = Date().addingTimeInterval(2.0)
            while Date() < deadline {
                try renderStereoBlock(au: au, renderBlock: au.internalRenderBlock, frames: 128)
                let tel = au.pollTelemetry()
                if tel.meters.model_input_size != 0 {
                    break
                }
                RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
            }
            au.deallocateRenderResources()
        }

        // Seed realistic tone & telemetry values so meters, knobs, and LEDs look alive
        let seedViewModel: (AidaViewModel) -> Void = { vm in
            vm.setPlainValue(.inLevel, plain: 1.5)
            vm.setPlainValue(.bass, plain: 2.0)
            vm.setPlainValue(.mid, plain: -1.5)
            vm.setPlainValue(.treble, plain: 2.5)
            vm.setPlainValue(.depth, plain: 0.62)
            vm.setPlainValue(.presence, plain: 0.58)
            vm.setPlainValue(.outLevel, plain: 0.5)
            vm.setPlainValue(address: AidaExtParamAddr.gateBypass, plain: 0.0)
            vm.setPlainValue(address: AidaExtParamAddr.delayBypass, plain: 0.0)
            vm.setPlainValue(address: AidaExtParamAddr.reverbBypass, plain: 0.0)
            vm.setPlainValue(address: AidaExtParamAddr.oversampling, plain: 1.0)
            vm.pollMetersTick()
        }

        let standaloneVM = AidaViewModel(audioUnit: standaloneAU, standaloneAudio: standalone)
        seedViewModel(standaloneVM)

        let auv3VM = AidaViewModel(audioUnit: auv3AU, standaloneAudio: nil)
        seedViewModel(auv3VM)

        // Load a minimal valid SMF .mid groove so the Drum MIDI Piano Roll snapshot renders real hits
        let tempMidiURL = FileManager.default.temporaryDirectory.appendingPathComponent("parity_test_groove.mid")
        try writeMinimalDrumMidiFile(to: tempMidiURL)
        defer { try? FileManager.default.removeItem(at: tempMidiURL) }
        standaloneVM.loadDrumMidiFile(url: tempMidiURL)
        standaloneVM.drumUi.view = .grid
        standaloneVM.drumUi.config.playback_source = .grid

        // Helper to render and assert PNG validity, pixel dimensions, and non-uniformity
        func capture(
            filename: String,
            size: CGSize,
            sizeClass: UIUserInterfaceSizeClass,
            view: some View
        ) throws {
            let swiftUISizeClass: UserInterfaceSizeClass = (sizeClass == .regular) ? .regular : .compact
            let wrapped = view
                .environment(\.horizontalSizeClass, swiftUISizeClass)
                .preferredColorScheme(.dark)

            let image = renderSwiftUIView(wrapped, size: size, horizontalSizeClass: sizeClass)
            let cg = try XCTUnwrap(image.cgImage, "Missing CGImage for \(filename)")
            XCTAssertEqual(cg.width, Int(size.width), "Unexpected width for \(filename)")
            XCTAssertEqual(cg.height, Int(size.height), "Unexpected height for \(filename)")

            let pngData = try XCTUnwrap(image.pngData(), "Failed to encode PNG for \(filename)")
            XCTAssertGreaterThan(pngData.count, 1024, "Suspiciously tiny PNG for \(filename)")
            XCTAssertTrue(hasNonUniformPixels(cg), "Snapshot \(filename) appears blank or uniform")

            let fileURL = outDir.appendingPathComponent(filename)
            try pngData.write(to: fileURL, options: .atomic)

            let attachment = XCTAttachment(image: image)
            attachment.name = filename
            attachment.lifetime = .keepAlways
            add(attachment)
        }

        // 1. Standalone Landscape 1280x720 (.regular)
        standaloneVM.closeAllBays()
        try capture(
            filename: "ios_landscape_standalone_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 1b. iPad 10th Gen Landscape 1180x820 (.regular — 1.44:1 full-bleed check)
        try capture(
            filename: "ios_landscape_ipad10_1180x820.png",
            size: CGSize(width: 1180, height: 820),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 1c. iPhone 15 Landscape 844x390 (.compact — 2.16:1 full-bleed check)
        try capture(
            filename: "ios_landscape_iphone15_844x390.png",
            size: CGSize(width: 844, height: 390),
            sizeClass: .compact,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 2. AUv3 Landscape 960x540 (.regular)
        auv3VM.closeAllBays()
        try capture(
            filename: "ios_landscape_auv3_960x540.png",
            size: CGSize(width: 960, height: 540),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: auv3VM, standaloneAudio: nil)
        )

        // 3. iPhone Landscape 656x369 (.compact)
        standaloneVM.closeAllBays()
        try capture(
            filename: "ios_landscape_iphone_656x369.png",
            size: CGSize(width: 656, height: 369),
            sizeClass: .compact,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 4. Gate Bay 1280x720
        standaloneVM.openBay(.gate)
        try capture(
            filename: "ios_landscape_gate_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 5. Delay Bay 1280x720
        standaloneVM.openBay(.delay)
        try capture(
            filename: "ios_landscape_delay_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 6. Reverb Bay 1280x720
        standaloneVM.openBay(.reverb)
        try capture(
            filename: "ios_landscape_reverb_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 7. Drums Grid 1280x720
        standaloneVM.openBay(.drums)
        standaloneVM.drumUi.view = .grid
        try capture(
            filename: "ios_landscape_drums_grid_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 8. Drums MIDI 1280x720
        standaloneVM.drumUi.view = .midi
        try capture(
            filename: "ios_landscape_drums_midi_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 9. Drums Mixer 1280x720
        standaloneVM.drumUi.view = .mixer
        try capture(
            filename: "ios_landscape_drums_mixer_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 10. Tuner 1280x720
        standaloneVM.openBay(.tuner)
        try capture(
            filename: "ios_landscape_tuner_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 11. Standalone Audio & I/O Settings 1280x720
        standaloneVM.openBay(.standaloneSettings)
        try capture(
            filename: "ios_landscape_settings_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 11b. Fine-Tune Top Drop-Down 1280x720
        standaloneVM.openBay(.fineTune)
        try capture(
            filename: "ios_landscape_finetune_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 11c. Cab IR Top Drop-Down 1280x720
        standaloneVM.openBay(.cabIR)
        try capture(
            filename: "ios_landscape_cab_ir_1280x720.png",
            size: CGSize(width: 1280, height: 720),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 12. Portrait Standalone 390x844 (.compact)
        standaloneVM.closeAllBays()
        standaloneVM.selectBlock(.amp)
        try capture(
            filename: "ios_portrait_standalone_390x844.png",
            size: CGSize(width: 390, height: 844),
            sizeClass: .compact,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 13. Portrait AUv3 Compact 390x540 (.compact)
        auv3VM.closeAllBays()
        auv3VM.selectBlock(.amp)
        try capture(
            filename: "ios_portrait_auv3_390x540.png",
            size: CGSize(width: 390, height: 540),
            sizeClass: .compact,
            view: AidaAmpHeadView(viewModel: auv3VM, standaloneAudio: nil)
        )

        // 14. Portrait Drums Stage 390x844 (.compact)
        standaloneVM.drumUi.view = .grid
        try capture(
            filename: "ios_portrait_drums_390x844.png",
            size: CGSize(width: 390, height: 844),
            sizeClass: .compact,
            view: AidaDrumStageView(viewModel: standaloneVM) {}
        )

        // 15. iPad Portrait Studio 820x1180 (.regular)
        standaloneVM.closeAllBays()
        standaloneVM.selectBlock(.amp)
        try capture(
            filename: "ios_ipad_portrait_820x1180.png",
            size: CGSize(width: 820, height: 1180),
            sizeClass: .regular,
            view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
        )

        // 16-20. Portrait Docked Companion Bay Views (Gate, Fine-Tune/EQ, Cab, Delay, Reverb)
        for (bay, name) in [
            (AidaActiveBay.gate, "ios_portrait_gate_390x844.png"),
            (AidaActiveBay.fineTune, "ios_portrait_eq_390x844.png"),
            (AidaActiveBay.cabIR, "ios_portrait_cab_390x844.png"),
            (AidaActiveBay.delay, "ios_portrait_delay_390x844.png"),
            (AidaActiveBay.reverb, "ios_portrait_reverb_390x844.png"),
        ] {
            standaloneVM.openBay(bay)
            try capture(
                filename: name,
                size: CGSize(width: 390, height: 844),
                sizeClass: .compact,
                view: AidaAmpHeadView(viewModel: standaloneVM, standaloneAudio: standalone)
            )
        }
        standaloneVM.closeAllBays()

        // 21. Portrait Tuner Overlay 390x844
        try capture(
            filename: "ios_portrait_tuner_390x844.png",
            size: CGSize(width: 390, height: 844),
            sizeClass: .compact,
            view: AidaTunerOverlayView(viewModel: standaloneVM) {}
        )

        // 22. Rigs Sheet 390x844
        try capture(
            filename: "ios_portrait_rigs_390x844.png",
            size: CGSize(width: 390, height: 844),
            sizeClass: .compact,
            view: AidaRigsSheetView(viewModel: standaloneVM) {}
        )

        // 23. Fine-Tune & I/O Sheet 390x844
        try capture(
            filename: "ios_portrait_finetune_io_390x844.png",
            size: CGSize(width: 390, height: 844),
            sizeClass: .compact,
            view: AidaFineTuneIOSheetView(viewModel: standaloneVM, standaloneAudio: standalone) {}
        )

        print("AIDA_IOS_SNAPSHOT_DIR=\(outDir.path)")
    }

    // MARK: - Helpers

    private func resolveSnapshotOutputDirectory() -> URL {
        if let envDir = ProcessInfo.processInfo.environment["AIDA_SNAPSHOT_DIR"], !envDir.isEmpty {
            return URL(fileURLWithPath: envDir, isDirectory: true)
        }
        // #filePath -> <repo>/ios/AidaX/Tests/AidaXParityTests.swift -> <repo>/target/ios-ui-snapshots
        let repoRoot = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // AidaX
            .deletingLastPathComponent() // ios
            .deletingLastPathComponent() // repo root
        let targetDir = repoRoot.appendingPathComponent("target/ios-ui-snapshots", isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: targetDir, withIntermediateDirectories: true)
            let probe = targetDir.appendingPathComponent(".write_probe")
            try Data("ok".utf8).write(to: probe)
            try? FileManager.default.removeItem(at: probe)
            return targetDir
        } catch {
            return URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
                .appendingPathComponent("ios-ui-snapshots", isDirectory: true)
        }
    }

    private func renderSwiftUIView<V: View>(
        _ view: V,
        size: CGSize,
        horizontalSizeClass: UIUserInterfaceSizeClass
    ) -> UIImage {
        let host = UIHostingController(rootView: view)
        host.overrideUserInterfaceStyle = .dark
        host.sizingOptions = []
        host.traitOverrides.horizontalSizeClass = horizontalSizeClass
        host.traitOverrides.verticalSizeClass = size.width > size.height ? .compact : .regular

        let bounds = CGRect(x: 0, y: 0, width: size.width, height: size.height)
        let window = UIWindow(frame: bounds)
        window.overrideUserInterfaceStyle = .dark
        window.traitOverrides.horizontalSizeClass = horizontalSizeClass
        window.traitOverrides.verticalSizeClass = size.width > size.height ? .compact : .regular
        window.rootViewController = host
        window.makeKeyAndVisible()

        host.view.frame = bounds
        host.view.backgroundColor = UIColor(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0, alpha: 1.0)
        window.setNeedsLayout()
        window.layoutIfNeeded()
        host.view.setNeedsLayout()
        host.view.layoutIfNeeded()
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.08))

        let fmt = UIGraphicsImageRendererFormat.default()
        fmt.scale = 1.0
        fmt.opaque = true
        let renderer = UIGraphicsImageRenderer(bounds: bounds, format: fmt)
        let image = renderer.image { _ in
            if !host.view.drawHierarchy(in: bounds, afterScreenUpdates: true) {
                window.drawHierarchy(in: bounds, afterScreenUpdates: true)
            }
        }
        window.isHidden = true
        window.rootViewController = nil
        return image
    }

    private func hasNonUniformPixels(_ cgImage: CGImage) -> Bool {
        let width = cgImage.width
        let height = cgImage.height
        guard width > 0, height > 0 else { return false }

        var bytes = [UInt8](repeating: 0, count: width * height * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &bytes,
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: width * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return false
        }
        ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))

        let firstR = bytes[0]
        let firstG = bytes[1]
        let firstB = bytes[2]
        var distinct = 0
        let strideStep = max((width * height) / 4000, 1) * 4
        var idx = 0
        while idx + 3 < bytes.count {
            if abs(Int(bytes[idx]) - Int(firstR)) > 12
                || abs(Int(bytes[idx + 1]) - Int(firstG)) > 12
                || abs(Int(bytes[idx + 2]) - Int(firstB)) > 12 {
                distinct += 1
                if distinct > 32 {
                    return true
                }
            }
            idx += strideStep
        }
        return false
    }

    private func renderStereoBlock(
        au: AidaAudioUnit,
        renderBlock: AUInternalRenderBlock,
        frames: AUAudioFrameCount
    ) throws {
        var leftOut = [Float](repeating: 0.0, count: Int(frames))
        var rightOut = [Float](repeating: 0.0, count: Int(frames))

        var actionFlags = AudioUnitRenderActionFlags()
        var timeStamp = AudioTimeStamp()
        timeStamp.mSampleTime = 0
        timeStamp.mFlags = .sampleTimeValid

        let status: OSStatus = leftOut.withUnsafeMutableBufferPointer { lPtr in
            rightOut.withUnsafeMutableBufferPointer { rPtr in
                let ablPtr = AudioBufferList.allocate(maximumBuffers: 2)
                defer { free(ablPtr.unsafeMutablePointer) }
                ablPtr[0] = AudioBuffer(
                    mNumberChannels: 1,
                    mDataByteSize: UInt32(Int(frames) * MemoryLayout<Float>.size),
                    mData: lPtr.baseAddress
                )
                ablPtr[1] = AudioBuffer(
                    mNumberChannels: 1,
                    mDataByteSize: UInt32(Int(frames) * MemoryLayout<Float>.size),
                    mData: rPtr.baseAddress
                )
                let pullBlock: AURenderPullInputBlock = { _, _, frameCount, _, inputData in
                    let count = Int(frameCount)
                    let buffers = UnsafeMutableAudioBufferListPointer(inputData)
                    for b in 0..<buffers.count {
                        if let ptr = buffers[b].mData?.assumingMemoryBound(to: Float.self) {
                            for i in 0..<count {
                                ptr[i] = 0.05 * sin(Float(i) * 0.1)
                            }
                        }
                    }
                    return noErr
                }
                return renderBlock(&actionFlags, &timeStamp, frames, 0, ablPtr.unsafeMutablePointer, nil, pullBlock)
            }
        }
        XCTAssertEqual(status, noErr, "AUInternalRenderBlock returned error \(status)")
        for sample in leftOut + rightOut {
            XCTAssertTrue(sample.isFinite, "Render output produced non-finite sample")
        }
    }

    private func waitUntilNonNil<T>(timeout: TimeInterval, fetch: () -> T?) -> T? {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if let v = fetch() {
                return v
            }
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        return fetch()
    }

    private func waitUntilNil<T>(timeout: TimeInterval, fetch: () -> T?) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if fetch() == nil {
                return true
            }
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.02))
        }
        return fetch() == nil
    }

    private func writeMinimalDrumMidiFile(to url: URL) throws {
        // Format 0, 1 track, 480 PPQN, 4/4, 140 BPM, Kick (36) + Snare (38) + Closed Hat (42)
        let trackBytes: [UInt8] = [
            // Delta 0: Tempo = 428571 us/beat (~140 BPM)
            0x00, 0xFF, 0x51, 0x03, 0x06, 0x8A, 0x1B,
            // Delta 0: Note On ch10 Kick (36) vel 120
            0x00, 0x99, 36, 120,
            // Delta 0: Note On ch10 Hat (42) vel 100
            0x00, 0x99, 42, 100,
            // Delta 240 (0x81 0x70): Note Off Kick + Hat, Note On Hat
            0x81, 0x70, 0x89, 36, 0,
            0x00, 0x89, 42, 0,
            0x00, 0x99, 42, 95,
            // Delta 240: Note Off Hat, Note On Snare (38) + Hat
            0x81, 0x70, 0x89, 42, 0,
            0x00, 0x99, 38, 124,
            0x00, 0x99, 42, 110,
            // Delta 240: Note Off Snare + Hat, Note On Kick + Hat
            0x81, 0x70, 0x89, 38, 0,
            0x00, 0x89, 42, 0,
            0x00, 0x99, 36, 118,
            0x00, 0x99, 42, 95,
            // Delta 240: Note Off Kick + Hat, End of Track
            0x81, 0x70, 0x89, 36, 0,
            0x00, 0x89, 42, 0,
            0x00, 0xFF, 0x2F, 0x00,
        ]
        var data = Data()
        data.append(contentsOf: [0x4D, 0x54, 0x68, 0x64]) // MThd
        data.append(contentsOf: [0x00, 0x00, 0x00, 0x06]) // length 6
        data.append(contentsOf: [0x00, 0x00]) // format 0
        data.append(contentsOf: [0x00, 0x01]) // 1 track
        data.append(contentsOf: [0x01, 0xE0]) // 480 PPQN
        data.append(contentsOf: [0x4D, 0x54, 0x72, 0x6B]) // MTrk
        let len = UInt32(trackBytes.count).bigEndian
        withUnsafeBytes(of: len) { data.append(contentsOf: $0) }
        data.append(contentsOf: trackBytes)
        try data.write(to: url, options: .atomic)
    }
}
