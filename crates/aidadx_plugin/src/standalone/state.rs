//! Persistent standalone session state (`standalone_state.json`).
//!
//! Saves and restores:
//! - All 21 base DSP parameters and all extended parameters (Gate, Tuner, Delay, Reverb, Drums)
//! - Active neural model (`.aidax`/`.json`) and cabinet IR (`.wav`/`.flac`) sources
//! - Recently used model & cabinet folders plus the user's selectable default folder per slot
//! - Standalone audio I/O preferences (device names, input channel, buffer size) and BPM

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use aidadx_core::pipeline::{
    ParamSnapshot, ParameterIndex, DELAY_PARAMETERS, DRUM_PARAMETERS, GATE_PARAMETERS,
    PARAMETERS, REVERB2_PARAMETERS, REVERB_PARAMETERS, TUNER_ACTIVE_ID, TUNER_PARAMETERS,
};
use serde::{Deserialize, Serialize};

/// Maximum number of recently used directories remembered per slot (`AMP` / `CAB`).
pub const MAX_RECENT_DIRS: usize = 10;

/// On-disk JSON schema for standalone session persistence.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StandalonePersistedState {
    pub version: u32,
    pub params: BTreeMap<String, f32>,
    pub internal_bpm: Option<f64>,
    pub model_source: Option<String>,
    pub cabinet_source: Option<String>,
    pub recent_model_dirs: Vec<String>,
    pub default_model_dir: Option<String>,
    pub recent_cabinet_dirs: Vec<String>,
    pub default_cabinet_dir: Option<String>,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub input_channel: Option<usize>,
    pub buffer_size_samples: Option<u32>,
}

/// Returns the canonical OS-specific path for `standalone_state.json`:
/// - macOS: `~/Library/Application Support/AIDA-X/standalone_state.json`
/// - Linux: `$XDG_CONFIG_HOME/aida-x/standalone_state.json` or `~/.config/aida-x/standalone_state.json`
/// - Windows: `%APPDATA%\AIDA-X\standalone_state.json`
pub fn default_standalone_state_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("AIDA-X")
                .join("standalone_state.json")
        })
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|dir| PathBuf::from(dir).join("AIDA-X").join("standalone_state.json"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Some(
                    PathBuf::from(xdg)
                        .join("aida-x")
                        .join("standalone_state.json"),
                );
            }
        }
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("aida-x")
                .join("standalone_state.json")
        })
    }
}

/// Loads persisted standalone state from `path`, returning `None` if missing or invalid.
pub fn load_state(path: &Path) -> Option<StandalonePersistedState> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Writes `state` to `path`, creating parent directories as needed.
pub fn save_state(path: &Path, state: &StandalonePersistedState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("serialize standalone state failed: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json.as_bytes()).map_err(|e| format!("write tmp state failed: {e}"))?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("rename standalone state failed: {err}"));
    }
    Ok(())
}

/// Captures all 21 base parameters + extended parameters into a symbol-keyed map.
pub fn snapshot_to_param_map(snapshot: &ParamSnapshot) -> BTreeMap<String, f32> {
    let mut map = BTreeMap::new();
    for (i, desc) in PARAMETERS.iter().enumerate().take(21) {
        if let Some(pi) = ParameterIndex::from_index(i as u32) {
            if let Some(val) = snapshot.get(pi) {
                map.insert(desc.symbol.to_owned(), val);
            }
        }
    }
    for desc in GATE_PARAMETERS
        .iter()
        .chain(TUNER_PARAMETERS.iter())
        .chain(DELAY_PARAMETERS.iter())
        .chain(REVERB_PARAMETERS.iter())
        .chain(REVERB2_PARAMETERS.iter())
        .chain(DRUM_PARAMETERS.iter())
    {
        if desc.id == TUNER_ACTIVE_ID {
            continue;
        }
        if let Some(val) = snapshot.get_extended_param(desc.id) {
            map.insert(desc.symbol.to_owned(), val);
        }
    }
    map
}

/// Restores saved symbol-keyed parameters into `snapshot`, clamping to each descriptor's range.
pub fn apply_param_map_to_snapshot(map: &BTreeMap<String, f32>, snapshot: &mut ParamSnapshot) {
    for (i, desc) in PARAMETERS.iter().enumerate().take(21) {
        if let Some(&val) = map.get(desc.symbol) {
            if val.is_finite() {
                if let Some(pi) = ParameterIndex::from_index(i as u32) {
                    let _ = snapshot.set(pi, val.clamp(desc.min, desc.max));
                }
            }
        }
    }
    for desc in GATE_PARAMETERS
        .iter()
        .chain(TUNER_PARAMETERS.iter())
        .chain(DELAY_PARAMETERS.iter())
        .chain(REVERB_PARAMETERS.iter())
        .chain(REVERB2_PARAMETERS.iter())
        .chain(DRUM_PARAMETERS.iter())
    {
        if desc.id == TUNER_ACTIVE_ID {
            continue;
        }
        if let Some(&val) = map.get(desc.symbol) {
            if val.is_finite() {
                let _ = snapshot.set_extended_param(desc.id, val.clamp(desc.min, desc.max));
            }
        }
    }
}

/// Records `dir` into `recent` (most-recent-first, deduplicated, capped at [`MAX_RECENT_DIRS`]),
/// and updates `default_dir` when `set_as_default` is `true` or no default is set yet.
pub fn record_recent_dir(
    recent: &mut Vec<String>,
    default_dir: &mut Option<String>,
    dir: &Path,
    set_as_default: bool,
) {
    let dir_str = dir.to_string_lossy().into_owned();
    if dir_str.is_empty() {
        return;
    }
    recent.retain(|d| d != &dir_str);
    recent.insert(0, dir_str.clone());
    if recent.len() > MAX_RECENT_DIRS {
        recent.truncate(MAX_RECENT_DIRS);
    }
    if set_as_default || default_dir.is_none() {
        *default_dir = Some(dir_str);
    }
}

/// Updates only the recent/default folder preferences in `path` without clobbering
/// standalone parameters, active file sources, or audio settings.
pub fn save_folder_prefs(
    path: &Path,
    recent_model_dirs: &[String],
    default_model_dir: Option<&str>,
    recent_cabinet_dirs: &[String],
    default_cabinet_dir: Option<&str>,
) -> Result<(), String> {
    let mut state = load_state(path).unwrap_or_default();
    if state.version == 0 {
        state.version = 1;
    }
    state.recent_model_dirs = recent_model_dirs.to_vec();
    state.default_model_dir = default_model_dir.map(str::to_owned);
    state.recent_cabinet_dirs = recent_cabinet_dirs.to_vec();
    state.default_cabinet_dir = default_cabinet_dir.map(str::to_owned);
    save_state(path, &state)
}
