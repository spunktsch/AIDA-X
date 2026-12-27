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

#[cfg(test)]
mod tests {
    use super::*;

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
