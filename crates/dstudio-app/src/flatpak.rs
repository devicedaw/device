//! Running inside a Flatpak (spec 032, tools/flatpak/). The sandbox sets `FLATPAK_ID` to the app
//! id; a few things change there:
//!
//! - plugins are also searched in the Flathub plugin extensions and in the computer's own system
//!   folders, which the sandbox sees under `/run/host` (`devices::scan_dirs`, and the scanner);
//! - updates come from the software centre (or `flatpak update`), so the app doesn't check GitHub
//!   for them (`updates.rs`);
//! - an AI app starts the MCP relay through `flatpak run`, because the app's own path is inside
//!   the sandbox (`mcp::setup_snippet`).

/// Where the Flathub plugin extensions (`org.freedesktop.LinuxAudio.Plugins.*`) are mounted, one
/// folder per format (`vst3`, `clap`, ...). The manifest declares the extension point.
pub const PLUGIN_EXTENSIONS: &str = "/app/extensions/Plugins";

/// The Flatpak app id when running in one (`io.github.devicedaw.Device`), else `None`.
pub fn app_id() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().map(|id| id.trim().to_string()).filter(|id| !id.is_empty())
}

/// What the update dialog says in a Flatpak instead of checking.
pub const UPDATES_NOTE: &str = "Device was installed as a Flatpak, so it is updated by your software centre (or flatpak update).";
