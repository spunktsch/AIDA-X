//! Compiles `cpp/shim.cpp` against the vendored MIT-licensed Dougal-s/Aether
//! C++ DSP headers (`vendor/aether/src/DSP` and `vendor/aether/src/common`).

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.join("../..");
    let aether_root = repo_root.join("vendor/aether");
    let aether_dsp = aether_root.join("src/DSP");
    let aether_common = aether_root.join("src/common");
    let cpp_dir = manifest_dir.join("cpp");
    let shim_cpp = cpp_dir.join("shim.cpp");

    if !aether_dsp.join("delayline.hpp").is_file() {
        panic!(
            "Vendored Aether DSP headers not found at {}",
            aether_dsp.display()
        );
    }

    rerun(&shim_cpp);
    rerun(&aether_dsp);
    rerun(&aether_common);

    let target = env::var("TARGET").unwrap_or_default();
    if target == "wasm32-unknown-unknown" {
        // UI-only wasm32-unknown-unknown builds (aidadx_web) never execute DSP;
        // real browser DSP runs in aidadx_web_dsp on wasm32-unknown-emscripten.
        return;
    }
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .file(&shim_cpp)
        .include(&aether_dsp)
        .include(&aether_common)
        .define("NDEBUG", None)
        .opt_level(3)
        .debug(false)
        .warnings(false);

    if !target.contains("msvc") {
        build
            .flag_if_supported("-fno-math-errno")
            .flag_if_supported("-fno-trapping-math")
            .flag_if_supported("-ffp-contract=fast");
        if target == "aarch64-apple-ios" {
            build.flag_if_supported("-mcpu=apple-a12");
        }
    }

    if target.contains("msvc") {
        build.flag("/EHsc").flag("/Zc:__cplusplus");
    } else if target.contains("windows-gnu") {
        build.cpp_set_stdlib(None);
    }
    if target_arch == "wasm32" {
        build.pic(true);
    }

    build.compile("aidadx_aether_shim");
}

fn rerun(p: &Path) {
    println!("cargo:rerun-if-changed={}", p.display());
}
