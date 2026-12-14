//! Links macOS `AVFoundation`, `CoreFoundation`, and `objc` when building the standalone
//! target so `AVCaptureDevice` microphone authorization status can be queried natively.

fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let has_standalone = std::env::var_os("CARGO_FEATURE_STANDALONE").is_some();
    if target_os == "macos" && has_standalone {
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=objc");
    }
}
