//! Cross-platform AIDA-X Standalone Desktop Application (`TICKET-010`).
//!
//! Combines:
//! - [`aidadx_core::pipeline::AudioGraph`] + background [`aidadx_core::pipeline::FileLoader`]
//!   (automatically preloading the bundled default `.json` neural model and `.wav` cabinet IR)
//! - [`audio_io::CpalAudioBackend`] for input/output device enumeration, `64..=1024` buffer sizes,
//!   and lock-free real-time streaming
//! - [`permission::SystemMicrophonePermission`] for OS microphone consent (`AVCaptureDevice` on macOS)
//! - [`files::NativeFileDialog`] (`rfd`) for native `.json` and `.wav`/`.flac` file selection
//! - [`window::StandaloneWindowApp`] (`winit` + `egui-winit` + [`aidadx_ui::backend::WgpuUiBackend`])
//!   with canonical window title `"AIDA-X Standalone v1.2.0"`.

pub mod audio_io;
pub mod controller;
pub mod dwarf;
pub use crate::files;
pub mod permission;
pub mod state;
pub mod window;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use aidadx_core::pipeline::ModelInputSize;
use aidadx_ui::backend::WgpuUiBackend;
use aidadx_ui::model::{STANDALONE_BUFFER_SIZES, STANDALONE_WINDOW_TITLE};

use self::audio_io::{AudioBackend, CpalAudioBackend};
use self::controller::{StandaloneController, StandaloneInitOptions};

/// Parsed command-line options for the standalone desktop binary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandaloneCliArgs {
    /// Selected buffer size (`64`, `128`, `256`, `512`, or `1024`; defaults to `128`).
    pub buffer_size: Option<u32>,
    /// Arm live audio input immediately on startup.
    pub enable_input: bool,
    /// Optional initial `.json` neural model path.
    pub model_path: Option<PathBuf>,
    /// Optional initial `.wav` / `.flac` cabinet IR path.
    pub cabinet_path: Option<PathBuf>,
    /// Print enumerated audio input/output devices and exit `0`.
    pub list_devices: bool,
    /// Run a full headless boot + bundled asset load + DSP block + offscreen `wgpu` UI render check.
    pub headless_check: bool,
    /// Print version/title banner and exit `0`.
    pub show_version: bool,
    /// Print CLI help usage and exit `0`.
    pub show_help: bool,
}

impl StandaloneCliArgs {
    /// Parses CLI arguments (excluding `argv[0]`).
    pub fn parse<I, S>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut parsed = Self::default();
        let mut iter = args.into_iter();
        while let Some(raw) = iter.next() {
            match raw.as_ref() {
                "-h" | "--help" => parsed.show_help = true,
                "-V" | "--version" => parsed.show_version = true,
                "--enable-input" => parsed.enable_input = true,
                "--list-devices" => parsed.list_devices = true,
                "--headless-check" => parsed.headless_check = true,
                "--buffer-size" => {
                    let val = iter
                        .next()
                        .ok_or_else(|| "Missing value after --buffer-size".to_owned())?;
                    let size: u32 = val
                        .as_ref()
                        .parse()
                        .map_err(|_| format!("Invalid --buffer-size '{}'", val.as_ref()))?;
                    if !STANDALONE_BUFFER_SIZES.contains(&size) {
                        return Err(format!(
                            "Unsupported --buffer-size {size}; supported sizes: 64, 128, 256, 512, 1024"
                        ));
                    }
                    parsed.buffer_size = Some(size);
                }
                "--model" => {
                    let val = iter
                        .next()
                        .ok_or_else(|| "Missing path after --model".to_owned())?;
                    parsed.model_path = Some(PathBuf::from(val.as_ref()));
                }
                "--cabinet" => {
                    let val = iter
                        .next()
                        .ok_or_else(|| "Missing path after --cabinet".to_owned())?;
                    parsed.cabinet_path = Some(PathBuf::from(val.as_ref()));
                }
                other => {
                    return Err(format!("Unknown argument '{other}' (try --help)"));
                }
            }
        }
        Ok(parsed)
    }

    pub fn usage_text() -> String {
        format!(
            "{STANDALONE_WINDOW_TITLE}\n\n\
             Usage: AIDA-X [OPTIONS]\n\n\
             Options:\n  \
               --buffer-size <N>   Audio buffer size in samples (64, 128, 256, 512, 1024) [default: 128]\n  \
               --enable-input      Enable live audio input capture on startup\n  \
               --model <FILE>      Load custom RTNeural/AIDA-X .json or .aidax model on startup\n  \
               --cabinet <FILE>    Load custom .wav or .flac cabinet IR on startup\n  \
               --list-devices      Enumerate host audio input/output devices and exit\n  \
               --headless-check    Verify bundled model/IR DSP + headless wgpu UI render and exit\n  \
               -V, --version       Print standalone application title/version and exit\n  \
               -h, --help          Print this help message and exit"
        )
    }
}

/// Runs the standalone application using `std::env::args()`.
pub fn run_standalone_from_env() -> Result<(), String> {
    let cli = StandaloneCliArgs::parse(std::env::args().skip(1))?;
    run_standalone(cli)
}

/// Executes [`StandaloneCliArgs`], either servicing CLI inspection modes (`--help`, `--version`,
/// `--list-devices`, `--headless-check`) or opening the native `"AIDA-X Standalone v1.2.0"` window.
pub fn run_standalone(cli: StandaloneCliArgs) -> Result<(), String> {
    if cli.show_help {
        println!("{}", StandaloneCliArgs::usage_text());
        return Ok(());
    }
    if cli.show_version {
        println!("{STANDALONE_WINDOW_TITLE}");
        return Ok(());
    }
    if cli.list_devices {
        let backend = CpalAudioBackend::new();
        let devs = backend.enumerate_devices();
        println!("{STANDALONE_WINDOW_TITLE}");
        println!("Input devices ({}):", devs.input_devices.len());
        for (i, name) in devs.input_devices.iter().enumerate() {
            let mark = if i == devs.default_input {
                " [default]"
            } else {
                ""
            };
            println!("  [{i}] {name}{mark}");
        }
        println!("Output devices ({}):", devs.output_devices.len());
        for (i, name) in devs.output_devices.iter().enumerate() {
            let mark = if i == devs.default_output {
                " [default]"
            } else {
                ""
            };
            println!("  [{i}] {name}{mark}");
        }
        return Ok(());
    }

    let init = StandaloneInitOptions {
        buffer_size_samples: cli.buffer_size.unwrap_or(128),
        enable_input_on_startup: cli.enable_input,
        initial_model_path: cli.model_path,
        initial_cabinet_path: cli.cabinet_path,
    };

    let mut controller = StandaloneController::new_production(init);

    if cli.headless_check {
        return run_headless_self_check(&mut controller);
    }

    window::run_native_window(controller)
}

/// End-to-end headless self-check executed by `AIDA-X --headless-check` (and integration tests):
/// waits for the background loader to hand off the bundled default `.json` model and `.wav` IR,
/// runs audio blocks through `AudioGraph`, and renders a `1280x720` frame of the standalone UI
/// (with the `"Enable Audio Input"` pill and Audio Settings modal) via [`WgpuUiBackend`].
pub fn run_headless_self_check(controller: &mut StandaloneController) -> Result<(), String> {
    let attrs = window::StandaloneWindowApp::window_attributes();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut block = [0.05_f32; 128];

    loop {
        controller.process_offline_block(&mut block);
        if controller.outputs().model_input_size() != ModelInputSize::Error {
            break;
        }
        if Instant::now() >= deadline {
            return Err("Timed out waiting for bundled default model handoff".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    if !block.iter().all(|s| s.is_finite()) {
        return Err("Non-finite audio sample produced during headless self-check".to_owned());
    }

    let mut ui_backend = WgpuUiBackend::new_headless()
        .map_err(|e| format!("Headless wgpu initialization failed: {e}"))?;
    let image = controller
        .with_ui_frame(|model, sink| ui_backend.render_offscreen_rgba(1280, 720, 1.0, model, sink))
        .map_err(|e| format!("Headless wgpu offscreen render failed: {e}"))?;

    if image.width != 1280 || image.height != 720 {
        return Err(format!(
            "Unexpected offscreen frame dimensions {}x{}",
            image.width, image.height
        ));
    }

    let _ = attrs;
    println!(
        "{STANDALONE_WINDOW_TITLE}: headless self-check OK (model_input_size={:?}, buffer={} spl)",
        controller.outputs().model_input_size(),
        controller.ui_model.block_size
    );
    controller.shutdown();
    Ok(())
}
