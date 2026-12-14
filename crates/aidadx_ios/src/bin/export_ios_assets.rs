//! Build-time CLI helper materializing `Assets.xcassets`, `Fonts/*.ttf`, and `Vectors/*.svg`
//! from [`aidadx_ios::export_swiftui_bundle`] into `ios/AidaX/Shared/GeneratedAssets/`
//! during Xcode / CI builds (`TICKET-011`, `TICKET-014`).

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let target_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ios/AidaX/Shared/GeneratedAssets"));

    match aidadx_ios::export_swiftui_bundle(&target_dir) {
        Ok(report) => {
            println!(
                "Exported AIDA-X iOS SwiftUI assets ({} bytes) -> {}",
                report.payload_bytes_written,
                target_dir.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!(
                "Failed to export AIDA-X iOS SwiftUI assets to '{}': {err}",
                target_dir.display()
            );
            ExitCode::FAILURE
        }
    }
}
