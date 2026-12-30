//! Structural & FFI symbol integrity tests for the native SwiftUI iOS AUv3 + Standalone project
//! (`ios/AidaX/` and `scripts/build-ios.sh`, `TICKET-011`).

use std::fs;
use std::path::Path;

#[test]
fn ios_xcodegen_plists_and_swift_sources_match_auv3_and_ffi_contracts() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ios_root = repo_root.join("ios/AidaX");
    let header_src =
        fs::read_to_string(repo_root.join("crates/aidadx_ios/include/aidadx_ios.h")).unwrap();

    // 1. Standalone Info.plist (ported from utils/Info.plist + iOS background audio & orientations)
    let app_plist = fs::read_to_string(ios_root.join("AidaXApp/Info.plist")).unwrap();
    assert!(app_plist.contains("<key>NSMicrophoneUsageDescription</key>"));
    assert!(app_plist.contains("<string>audio</string>"));
    assert!(app_plist.contains("UIInterfaceOrientationPortrait"));
    assert!(app_plist.contains("UIInterfaceOrientationLandscapeLeft"));
    assert!(app_plist.contains("UIInterfaceOrientationLandscapeRight"));

    // 2. AUv3 Extension Info.plist (`com.apple.AudioUnit-UI`, `aufx` / `aida` / `AIDA`)
    let auv3_plist = fs::read_to_string(ios_root.join("AidaXAUv3/Info.plist")).unwrap();
    assert!(auv3_plist.contains("<string>com.apple.AudioUnit-UI</string>"));
    assert!(auv3_plist.contains("<string>AidaAudioUnitViewController</string>"));
    assert!(auv3_plist.contains("<string>aufx</string>"));
    assert!(auv3_plist.contains("<string>aida</string>"));
    assert!(auv3_plist.contains("<string>AIDA</string>"));
    assert!(auv3_plist.contains("<integer>66048</integer>"));

    // 3. `AUParameterTree` builder uses single-source Rust introspection (`0..=23` + `24..=86`).
    let tree_swift =
        fs::read_to_string(ios_root.join("Shared/Audio/AidaParameterTreeBuilder.swift")).unwrap();
    assert!(tree_swift.contains("aidadx_ios_param_count()"));
    assert!(tree_swift.contains("aidadx_ios_param_descriptor("));
    assert!(tree_swift.contains("aidadx_ios_extended_param_count()"));
    assert!(tree_swift.contains("aidadx_ios_extended_param_descriptor("));
    assert!(tree_swift.contains("oversamplingAddress: AUParameterAddress = 76"));
    assert!(tree_swift.contains("case 0...23, 76:"));
    assert!(tree_swift.contains("case 77...86:"));
    assert!(tree_swift.contains("withIdentifier: \"drums\""));
    assert!(tree_swift.contains("AUParameterTree.createParameter("));
    assert!(tree_swift.contains("AUParameterTree.createGroup("));

    let au_swift = fs::read_to_string(ios_root.join("Shared/Audio/AidaAudioUnit.swift")).unwrap();
    assert!(au_swift.contains("override var latency: TimeInterval"));
    assert!(au_swift.contains("aidadx_ios_graph_latency_samples("));
    assert!(au_swift.contains("aidadx_ios_graph_poll_telemetry("));
    assert!(au_swift.contains("aidadx_ios_graph_set_manual_bpm("));
    assert!(au_swift.contains("aidadx_ios_graph_drum_audition_pad("));
    assert!(au_swift.contains("aidadx_ios_graph_last_model_error("));
    assert!(au_swift.contains("aidadx_ios_graph_last_cabinet_error("));
    assert!(au_swift.contains("func configureStandaloneInputChannels("));
    assert!(au_swift.contains("var onExternalStateRestored:"));

    // 4. Every `aidadx_ios_*` C-ABI call in Swift/ObjC sources is declared in `aidadx_ios.h`.
    for rel in [
        "Shared/Bridging/AidaRealtimeKernel.m",
        "Shared/Audio/AidaParameterTreeBuilder.swift",
        "Shared/Audio/AidaAudioUnit.swift",
        "Shared/UI/AidaTheme.swift",
        "Shared/UI/AidaViewModel.swift",
        "Shared/UI/AidaLandscapeAmpHeadView.swift",
        "Shared/UI/AidaLandscapeOverlaysView.swift",
        "Shared/UI/AidaDrumBayView.swift",
    ] {
        let content = fs::read_to_string(ios_root.join(rel)).unwrap();
        for token in content.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if token.starts_with("aidadx_ios_") && token != "aidadx_ios_h" {
                assert!(
                    header_src.contains(token),
                    "{rel} references undeclared FFI symbol '{token}'"
                );
            }
        }
    }

    // 5. Touch ergonomics & UIDocumentPickerViewController presence
    let picker_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaDocumentPicker.swift")).unwrap();
    assert!(picker_swift.contains("UIDocumentPickerViewController"));
    assert!(picker_swift.contains("func retainAccess("));

    let widgets_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaTouchWidgets.swift")).unwrap();
    assert!(widgets_swift.contains("minHeight: 44"));
    assert!(widgets_swift.contains("minWidth: compactMode ? (dialSize < 30 ? max(dialSize * 0.95, 34) : max(dialSize * 1.05, 42)) : 64"));
    assert!(widgets_swift.contains("compactMode ? (dialSize < 30 ? max(dialSize * 1.35, 44) : max(dialSize * 1.45, 58)) : 92"));

    let session_swift =
        fs::read_to_string(ios_root.join("Shared/Audio/AidaStandaloneAudioManager.swift")).unwrap();
    assert!(session_swift.contains(".playAndRecord"));
    assert!(session_swift.contains("setPreferredIOBufferDuration"));
    assert!(session_swift.contains("[64, 128, 256, 512, 1024]"));

    // 6. Compact iOS shell contracts (`TICKET-040`)
    let shell_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaAmpHeadView.swift")).unwrap();
    let theme_swift = fs::read_to_string(ios_root.join("Shared/UI/AidaTheme.swift")).unwrap();
    let vm_swift = fs::read_to_string(ios_root.join("Shared/UI/AidaViewModel.swift")).unwrap();
    assert!(shell_swift.contains("AidaSignalChainStrip"));
    assert!(shell_swift.contains("baffleHeroBanner"));
    assert!(shell_swift.contains("ipadStudioStage"));
    assert!(shell_swift.contains("showRigsSheet"));
    assert!(shell_swift.contains("showTunerOverlay"));
    assert!(shell_swift.contains("showFineTuneSheet"));
    assert!(vm_swift.contains("class AidaTelemetryState: ObservableObject"));
    assert!(shell_swift.contains("#Preview(\"iPhone Portrait"));
    assert!(shell_swift.contains("#Preview(\"iPad Landscape"));
    assert!(shell_swift.contains("#Preview(\"AUv3 Compact"));
    assert!(!shell_swift.to_ascii_lowercase().contains("egui"));
    assert!(theme_swift.contains("struct AidaAxMonogramShape"));
    assert!(vm_swift.contains("enum AidaSignalBlock"));
    assert!(vm_swift.contains("enum AidaExtParamAddr"));
    assert!(vm_swift.contains("func handleTapTempo()"));

    // 7. Focused block stage views & enhanced touch widgets (`TICKET-041`)
    assert!(widgets_swift.contains("accessibilityAdjustableAction"));
    assert!(widgets_swift.contains("warnAbove"));
    assert!(widgets_swift.contains("keyRingNormalized"));
    for (file, needle) in [
        ("Shared/UI/AidaGateStageView.swift", "1.5 ms PDC"),
        ("Shared/UI/AidaEqStageView.swift", "FREQ / Q"),
        ("Shared/UI/AidaCabStageView.swift", "Import Cabinet IR"),
        ("Shared/UI/AidaDelayStageView.swift", "warnAbove: 100.0"),
        ("Shared/UI/AidaReverbStageView.swift", "FREEZE"),
    ] {
        let src = fs::read_to_string(ios_root.join(file)).unwrap();
        assert!(src.contains(needle), "{file} missing expected token '{needle}'");
    }
    assert!(shell_swift.contains("AidaGateStageView"));
    assert!(shell_swift.contains("AidaDelayStageView"));
    assert!(shell_swift.contains("AidaReverbStageView"));

    // 8. Live Tuner, User Rigs, .aidax Picker & AVRoutePickerView I/O Sheet (`TICKET-042`)
    assert!(picker_swift.contains("aidax"));
    assert!(picker_swift.contains("flac"));
    let tuner_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaTunerOverlayView.swift")).unwrap();
    assert!(tuner_swift.contains("STROBE"));
    assert!(tuner_swift.contains("NEEDLE"));
    assert!(tuner_swift.contains("432.0"));
    assert!(tuner_swift.contains("440.0"));
    assert!(tuner_swift.contains("442.0"));
    assert!(tuner_swift.contains("MUTE OUTPUT"));
    assert!(tuner_swift.contains("AidaHaptics.successLock()"));
    assert!(tuner_swift.contains("accessibilityReduceMotion"));

    let rigs_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaRigsSheetView.swift")).unwrap();
    assert!(rigs_swift.contains("saveCurrentRig"));
    assert!(rigs_swift.contains("renameUserRig"));
    assert!(rigs_swift.contains("deleteUserRig"));

    let io_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaFineTuneIOSheetView.swift")).unwrap();
    assert!(io_swift.contains("AVRoutePickerView"));
    assert!(io_swift.contains("HOST AUDIO STATUS (AUv3)"));

    let project_yml = fs::read_to_string(ios_root.join("project.yml")).unwrap();
    assert!(project_yml.contains("AVKit.framework"));

    // 9. Standalone iOS physical-device readiness, signing & mono/stereo pull contracts
    let assets_root_json =
        fs::read_to_string(ios_root.join("AidaXApp/Assets.xcassets/Contents.json")).unwrap();
    assert!(assets_root_json.contains("\"version\""));
    let appicon_json = fs::read_to_string(
        ios_root.join("AidaXApp/Assets.xcassets/AppIcon.appiconset/Contents.json"),
    )
    .unwrap();
    assert!(appicon_json.contains("AppIcon-1024.png"));
    assert!(ios_root
        .join("AidaXApp/Assets.xcassets/AppIcon.appiconset/AppIcon-1024.png")
        .is_file());

    assert!(project_yml.contains("CODE_SIGN_STYLE: Automatic"));
    assert!(!project_yml.contains("DEVELOPMENT_TEAM"));
    assert!(!project_yml.contains("PROVISIONING_PROFILE_SPECIFIER"));
    assert!(project_yml.contains("schemes:\n  AidaXApp:"));

    for ent in [
        "AidaXApp/AidaXApp.entitlements",
        "AidaXAUv3/AidaXAUv3.entitlements",
    ] {
        let content = fs::read_to_string(ios_root.join(ent)).unwrap();
        assert!(
            !content.contains("com.apple.security.application-groups"),
            "{ent} should not require com.apple.security.application-groups for Personal Team signing"
        );
    }

    assert!(au_swift.contains("override var canProcessInPlace: Bool { false }"));
    let kernel_h =
        fs::read_to_string(ios_root.join("Shared/Bridging/AidaRealtimeKernel.h")).unwrap();
    assert!(kernel_h.contains("#define kAidaMaxInputChannels 16"));
    let kernel_m =
        fs::read_to_string(ios_root.join("Shared/Bridging/AidaRealtimeKernel.m")).unwrap();
    assert!(kernel_m.contains("scratch->input_channels"));
    assert!(kernel_m.contains("(scratch->input_channels >= 2) ? 2 : 1"));
    assert!(kernel_m.contains("aidadx_ios_graph_set_transport_ex("));

    // 10. Landscape Comp 3, Drum Machine (`77..=86`), Oversampling (`76`), XcodeGen plist safety & AidaXTests
    for rel in [
        "Shared/UI/AidaLandscapeAmpHeadView.swift",
        "Shared/UI/AidaLandscapeOverlaysView.swift",
        "Shared/UI/AidaDrumBayView.swift",
        "Tests/AidaXParityTests.swift",
    ] {
        assert!(
            ios_root.join(rel).is_file(),
            "missing required iOS source/test file: {rel}"
        );
    }

    let landscape_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaLandscapeAmpHeadView.swift")).unwrap();
    assert!(landscape_swift.contains("AidaStageLayout"));
    assert!(landscape_swift.contains("AidaDrumBayOverlay"));
    assert!(landscape_swift.contains("AidaGateBayOverlay"));
    assert!(landscape_swift.contains("AidaDelayBayOverlay"));
    assert!(landscape_swift.contains("AidaReverbBayOverlay"));

    assert!(vm_swift.contains("public static let oversampling: UInt32 = 76"));
    assert!(vm_swift.contains("public static let drumPlay: UInt32 = 77"));
    assert!(vm_swift.contains("public static let drumPatternIdx: UInt32 = 86"));

    assert!(project_yml.contains("AidaXTests:"));
    assert!(project_yml.contains("type: bundle.unit-test"));
    assert!(project_yml.contains("INFOPLIST_FILE: AidaXApp/Info.plist"));
    assert!(project_yml.contains("INFOPLIST_FILE: AidaXAUv3/Info.plist"));
    assert!(!project_yml.contains("\n    info:\n"));

    let build_sh = fs::read_to_string(repo_root.join("scripts/build-ios.sh")).unwrap();
    assert!(build_sh.contains("SIM_ARCH_ARGS=(ARCHS=arm64 ONLY_ACTIVE_ARCH=NO)"));
    assert!(ios_root.join("project.yml").is_file());
}
