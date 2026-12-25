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

    // 3. `AUParameterTree` builder uses single-source Rust introspection (`0..=23` + `24..=75`).
    let tree_swift =
        fs::read_to_string(ios_root.join("Shared/Audio/AidaParameterTreeBuilder.swift")).unwrap();
    assert!(tree_swift.contains("aidadx_ios_param_count()"));
    assert!(tree_swift.contains("aidadx_ios_param_descriptor("));
    assert!(tree_swift.contains("aidadx_ios_extended_param_count()"));
    assert!(tree_swift.contains("aidadx_ios_extended_param_descriptor("));
    assert!(tree_swift.contains("AUParameterTree.createParameter("));
    assert!(tree_swift.contains("AUParameterTree.createGroup("));

    let au_swift = fs::read_to_string(ios_root.join("Shared/Audio/AidaAudioUnit.swift")).unwrap();
    assert!(au_swift.contains("override var latency: TimeInterval"));
    assert!(au_swift.contains("aidadx_ios_graph_latency_samples("));
    assert!(au_swift.contains("aidadx_ios_graph_poll_telemetry("));
    assert!(au_swift.contains("aidadx_ios_graph_set_manual_bpm("));

    // 4. Every `aidadx_ios_*` C-ABI call in Swift/ObjC sources is declared in `aidadx_ios.h`.
    for rel in [
        "Shared/Bridging/AidaRealtimeKernel.m",
        "Shared/Audio/AidaParameterTreeBuilder.swift",
        "Shared/Audio/AidaAudioUnit.swift",
        "Shared/UI/AidaTheme.swift",
        "Shared/UI/AidaViewModel.swift",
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

    let widgets_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaTouchWidgets.swift")).unwrap();
    assert!(widgets_swift.contains("minHeight: 44"));
    assert!(widgets_swift.contains("minWidth: 64, minHeight: 92"));

    let session_swift =
        fs::read_to_string(ios_root.join("Shared/Audio/AidaStandaloneAudioManager.swift")).unwrap();
    assert!(session_swift.contains(".playAndRecord"));
    assert!(session_swift.contains("setPreferredIOBufferDuration"));

    // 6. Compact iOS shell contracts (`TICKET-040`)
    let shell_swift =
        fs::read_to_string(ios_root.join("Shared/UI/AidaAmpHeadView.swift")).unwrap();
    let theme_swift = fs::read_to_string(ios_root.join("Shared/UI/AidaTheme.swift")).unwrap();
    let vm_swift = fs::read_to_string(ios_root.join("Shared/UI/AidaViewModel.swift")).unwrap();
    assert!(shell_swift.contains("AidaSignalChainStrip"));
    assert!(shell_swift.contains("baffleHeroBanner"));
    assert!(shell_swift.contains("ipadStudioStage"));
    assert!(shell_swift.contains("\"Rigs\""));
    assert!(shell_swift.contains("\"Tuner\""));
    assert!(shell_swift.contains("\"Tap\""));
    assert!(shell_swift.contains("\"I/O\""));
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
    let kernel_m =
        fs::read_to_string(ios_root.join("Shared/Bridging/AidaRealtimeKernel.m")).unwrap();
    assert!(kernel_m.contains("scratch->input_channels"));
    assert!(kernel_m.contains("(scratch->input_channels >= 2) ? 2 : 1"));

    assert!(repo_root.join("scripts/build-ios.sh").is_file());
    assert!(ios_root.join("project.yml").is_file());
}
