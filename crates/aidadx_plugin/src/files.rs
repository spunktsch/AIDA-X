//! Native OS file dialog integration (`rfd`) and sibling directory preset scanning (`TICKET-010`).

use std::fs;
use std::path::{Path, PathBuf};

use aidadx_core::pipeline::STATE_DEFAULT_FILE;
use aidadx_ui::model::{FilePresetEntry, FileSlotKind};

/// Canonical display name for the bundled default `.json` neural model.
pub const DEFAULT_MODEL_DISPLAY_NAME: &str = "tw40_california_clean.json";
/// Canonical display name for the bundled default `.wav` cabinet IR.
pub const DEFAULT_CABINET_DISPLAY_NAME: &str = "V30-P2-audix-i5.wav";

/// Abstraction over OS file-open dialogs so standalone file selection can be tested headlessly.
pub trait FileDialogBackend: Send {
    /// Opens a modal/native file picker filtered for `slot` (`NeuralModel` = `.json`,
    /// `CabinetIr` = `.wav`/`.flac`) starting in `initial_dir` if provided.
    fn pick_file(&mut self, slot: FileSlotKind, initial_dir: Option<&Path>) -> Option<PathBuf>;
}

/// Production native OS file picker backed by [`rfd::FileDialog`] (`NSOpenPanel` on macOS,
/// `IFileOpenDialog` on Windows, XDG Desktop Portal on Linux).
#[derive(Debug, Default)]
pub struct NativeFileDialog;

impl FileDialogBackend for NativeFileDialog {
    fn pick_file(&mut self, slot: FileSlotKind, initial_dir: Option<&Path>) -> Option<PathBuf> {
        let mut dialog = match slot {
            FileSlotKind::NeuralModel => rfd::FileDialog::new()
                .set_title("Load Neural Amp Model (.json, .aidax, .nam)")
                .add_filter("Neural Amp Model", &["json", "aidax", "nam"]),
            FileSlotKind::CabinetIr => rfd::FileDialog::new()
                .set_title("Load Cabinet Impulse Response (.wav, .flac)")
                .add_filter("Cabinet Impulse Response", &["wav", "flac"]),
            FileSlotKind::DrumMidi => rfd::FileDialog::new()
                .set_title("Load Drum MIDI Groove (.mid)")
                .add_filter("Standard MIDI File", &["mid", "midi"]),
            FileSlotKind::DrumSample(_) => rfd::FileDialog::new()
                .set_title("Load Drum Sample (.wav, .flac)")
                .add_filter("Audio Sample", &["wav", "flac"]),
            FileSlotKind::DrumKit => rfd::FileDialog::new()
                .set_title("Load Drum Kit Manifest (.aidax-kit.json)")
                .add_filter("AIDA-X Drum Kit", &["json"]),
        };
        if let Some(dir) = initial_dir {
            if dir.is_dir() {
                dialog = dialog.set_directory(dir);
            }
        }
        dialog.pick_file()
    }
}

/// Returns `true` when `path` has a valid extension for `slot` (`.json` or `.aidax` for models,
/// `.wav` or `.flac` case-insensitively for cabinet IRs).
pub fn is_matching_preset_file(path: &Path, slot: FileSlotKind) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    match slot {
        FileSlotKind::NeuralModel => {
            ext.eq_ignore_ascii_case("json")
                || ext.eq_ignore_ascii_case("aidax")
                || ext.eq_ignore_ascii_case("nam")
        }
        FileSlotKind::CabinetIr | FileSlotKind::DrumSample(_) => {
            ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("flac")
        }
        FileSlotKind::DrumMidi => {
            ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi")
        }
        FileSlotKind::DrumKit => ext.eq_ignore_ascii_case("json"),
    }
}

/// Builds the top-bar [`FilePresetEntry`] list starting with the bundled default at index `0`,
/// followed by all sorted matching files inside `dir`.
pub fn build_preset_entries_for_dir(dir: &Path, slot: FileSlotKind) -> Vec<FilePresetEntry> {
    let default_name = match slot {
        FileSlotKind::NeuralModel => DEFAULT_MODEL_DISPLAY_NAME,
        FileSlotKind::CabinetIr => DEFAULT_CABINET_DISPLAY_NAME,
        FileSlotKind::DrumMidi => "No MIDI",
        FileSlotKind::DrumSample(_) => "Starter Sample",
        FileSlotKind::DrumKit => "AIDA-X Metal Starter",
    };
    let mut entries = vec![FilePresetEntry {
        display_name: default_name.to_owned(),
        state_value: STATE_DEFAULT_FILE.to_owned(),
    }];

    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(read_dir) = fs::read_dir(dir) {
        for entry in read_dir.flatten() {
            let p = entry.path();
            if p.is_file() && is_matching_preset_file(&p, slot) {
                files.push(p);
            }
        }
    }

    files.sort_by(|a, b| {
        let a_key = a
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let b_key = b
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        a_key.cmp(&b_key)
    });

    for path in files {
        let display = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("custom")
            .to_owned();
        let state_val = path.to_string_lossy().into_owned();
        entries.push(FilePresetEntry {
            display_name: display,
            state_value: state_val,
        });
    }

    entries
}

/// Builds the top-bar [`FilePresetEntry`] list starting with the bundled default at index `0`,
/// followed by all sorted matching sibling files in `selected_file`'s parent directory, and
/// returns `(entries, active_index)`.
pub fn build_preset_entries_for_path(
    selected_file: &Path,
    slot: FileSlotKind,
) -> (Vec<FilePresetEntry>, usize) {
    let mut entries = match selected_file.parent() {
        Some(parent) => build_preset_entries_for_dir(parent, slot),
        None => build_preset_entries_for_dir(Path::new(""), slot),
    };

    let canonical_target =
        fs::canonicalize(selected_file).unwrap_or_else(|_| selected_file.to_path_buf());

    let mut selected_idx = None;
    for (idx, entry) in entries.iter().enumerate().skip(1) {
        let p = Path::new(&entry.state_value);
        let canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        if canon == canonical_target {
            selected_idx = Some(idx);
            break;
        }
    }

    let selected_idx = match selected_idx {
        Some(idx) => idx,
        None => {
            let display = selected_file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("custom")
                .to_owned();
            let idx = entries.len();
            entries.push(FilePresetEntry {
                display_name: display,
                state_value: selected_file.to_string_lossy().into_owned(),
            });
            idx
        }
    };

    (entries, selected_idx)
}

/// Locates the bundled `files/drums` directory containing `.aidax-kit.json` acoustic drum kits
/// (e.g. AVL Drumkits Balanced), searching in priority order:
/// 1. `AIDA_X_DRUMS_DIR` environment override
/// 2. `<exe_dir>/drums` and `<exe_dir>/files/drums`
/// 3. macOS app bundle `<exe_dir>/../Resources/drums` and `<exe_dir>/../Resources/files/drums`
/// 4. `./files/drums` relative to current working directory
/// 5. Compile-time workspace `files/drums` directory (for local `cargo run` / dev builds)
pub fn find_bundled_drums_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(env_dir) = std::env::var_os("AIDA_X_DRUMS_DIR") {
        if !env_dir.is_empty() {
            candidates.push(PathBuf::from(env_dir));
        }
    }
    // On macOS/Linux plugin hosts (AU .component, VST3, CLAP), resolve this shared library's
    // own bundle `Contents/Resources/drums` rather than the host DAW executable's directory.
    #[cfg(unix)]
    if let Some(lib_dir) = current_module_dir() {
        candidates.push(lib_dir.join("drums"));
        if let Some(contents_dir) = lib_dir.parent() {
            candidates.push(contents_dir.join("Resources").join("drums"));
            candidates.push(contents_dir.join("Resources").join("files").join("drums"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("drums"));
            candidates.push(exe_dir.join("files").join("drums"));
            if let Some(contents_dir) = exe_dir.parent() {
                candidates.push(contents_dir.join("Resources").join("drums"));
                candidates.push(contents_dir.join("Resources").join("files").join("drums"));
            }
        }
    }
    candidates.push(PathBuf::from("files").join("drums"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../files/drums"));

    for dir in candidates {
        if dir.is_dir() && dir_contains_aidax_kit(&dir) {
            return Some(fs::canonicalize(&dir).unwrap_or(dir));
        }
    }
    None
}

#[cfg(unix)]
fn current_module_dir() -> Option<PathBuf> {
    #[repr(C)]
    struct DlInfo {
        dli_fname: *const std::ffi::c_char,
        dli_fbase: *mut std::ffi::c_void,
        dli_sname: *const std::ffi::c_char,
        dli_saddr: *mut std::ffi::c_void,
    }
    extern "C" {
        fn dladdr(addr: *const std::ffi::c_void, info: *mut DlInfo) -> std::ffi::c_int;
    }
    let mut info = DlInfo {
        dli_fname: std::ptr::null(),
        dli_fbase: std::ptr::null_mut(),
        dli_sname: std::ptr::null(),
        dli_saddr: std::ptr::null_mut(),
    };
    let ok = unsafe { dladdr(current_module_dir as *const std::ffi::c_void, &mut info) };
    if ok == 0 || info.dli_fname.is_null() {
        return None;
    }
    let cstr = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) };
    let path = PathBuf::from(cstr.to_str().ok()?);
    path.parent().map(Path::to_path_buf)
}

fn dir_contains_aidax_kit(dir: &Path) -> bool {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return false;
    };
    read_dir.flatten().any(|entry| {
        let p = entry.path();
        p.is_file()
            && p.file_name()
                .and_then(|s| s.to_str())
                .map(|n| n.to_ascii_lowercase().ends_with(".aidax-kit.json"))
                .unwrap_or(false)
    })
}

fn read_manifest_display_name(path: &Path) -> String {
    if let Some(name) = aidadx_core::pipeline::drums::read_drum_kit_manifest_name(path) {
        return name;
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Drum Kit")
        .trim_end_matches(".aidax-kit")
        .replace('_', " ")
}

/// Canonical filename of the default bundled acoustic drum kit inside `files/drums/`.
pub const DEFAULT_BUNDLED_KIT_FILENAME: &str = "Tiny_Black_Pearl.aidax-kit.json";

/// Locates the default bundled acoustic drum kit manifest (`Tiny_Black_Pearl.aidax-kit.json`)
/// inside [`find_bundled_drums_dir`], if present on disk.
pub fn find_default_bundled_drum_kit() -> Option<PathBuf> {
    let path = find_bundled_drums_dir()?.join(DEFAULT_BUNDLED_KIT_FILENAME);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

/// Discovers all bundled `.aidax-kit.json` acoustic drum kits inside [`find_bundled_drums_dir`]
/// (with `AVL Tiny Black Pearl` placed first as the `"default"` kit when available), followed by
/// the synthesized `"AIDA-X Metal Starter (Synth)"` fallback (`"synth"`).
pub fn discover_bundled_drum_kits() -> Vec<FilePresetEntry> {
    let Some(dir) = find_bundled_drums_dir() else {
        return vec![FilePresetEntry {
            display_name: "AIDA-X Metal Starter".to_owned(),
            state_value: STATE_DEFAULT_FILE.to_owned(),
        }];
    };

    let Ok(read_dir) = fs::read_dir(&dir) else {
        return vec![FilePresetEntry {
            display_name: "AIDA-X Metal Starter".to_owned(),
            state_value: STATE_DEFAULT_FILE.to_owned(),
        }];
    };

    let mut default_entry: Option<FilePresetEntry> = None;
    let mut others: Vec<FilePresetEntry> = Vec::new();
    for entry in read_dir.flatten() {
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !p.is_file() || !fname.to_ascii_lowercase().ends_with(".aidax-kit.json") {
            continue;
        }
        let display_name = read_manifest_display_name(&p);
        if fname.eq_ignore_ascii_case(DEFAULT_BUNDLED_KIT_FILENAME) {
            default_entry = Some(FilePresetEntry {
                display_name,
                state_value: STATE_DEFAULT_FILE.to_owned(),
            });
        } else {
            others.push(FilePresetEntry {
                display_name,
                state_value: p.to_string_lossy().into_owned(),
            });
        }
    }

    others.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
    });

    let mut entries = Vec::with_capacity(others.len() + 2);
    if let Some(def) = default_entry {
        entries.push(def);
    }
    entries.extend(others);
    entries.push(FilePresetEntry {
        display_name: "AIDA-X Metal Starter".to_owned(),
        state_value: "synth".to_owned(),
    });
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_bundled_drum_kits_finds_avl_kits() {
        assert!(
            find_default_bundled_drum_kit().is_some(),
            "expected Tiny_Black_Pearl.aidax-kit.json in files/drums/"
        );
        let kits = discover_bundled_drum_kits();
        assert_eq!(kits[0].display_name, "AVL Tiny Black Pearl");
        assert_eq!(kits[0].state_value, STATE_DEFAULT_FILE);
        assert!(
            kits.len() >= 5,
            "expected 4 AVL kits + synth starter, found: {kits:?}"
        );
        let names: Vec<&str> = kits.iter().map(|k| k.display_name.as_str()).collect();
        for expected in [
            "AVL Tiny Black Pearl",
            "AVL Tiny Blonde Bop",
            "AVL Tiny Buskman",
            "AVL Tiny Red Zeppelin",
            "AIDA-X Metal Starter",
        ] {
            assert!(
                names.contains(&expected),
                "missing bundled kit {expected} in {names:?}"
            );
        }
    }

    #[test]
    fn is_matching_preset_file_accepts_expected_extensions_case_insensitively() {
        for name in ["amp.json", "amp.JSON", "amp.aidax", "amp.AIDAX"] {
            assert!(
                is_matching_preset_file(Path::new(name), FileSlotKind::NeuralModel),
                "expected {name} to match NeuralModel"
            );
            assert!(
                !is_matching_preset_file(Path::new(name), FileSlotKind::CabinetIr),
                "expected {name} NOT to match CabinetIr"
            );
        }

        for name in ["cab.wav", "cab.WAV", "cab.flac", "cab.FLAC"] {
            assert!(
                is_matching_preset_file(Path::new(name), FileSlotKind::CabinetIr),
                "expected {name} to match CabinetIr"
            );
            assert!(
                !is_matching_preset_file(Path::new(name), FileSlotKind::NeuralModel),
                "expected {name} NOT to match NeuralModel"
            );
        }

        for name in ["notes.txt", "no_ext", "model.bin"] {
            assert!(!is_matching_preset_file(Path::new(name), FileSlotKind::NeuralModel));
            assert!(!is_matching_preset_file(Path::new(name), FileSlotKind::CabinetIr));
        }
    }
}
