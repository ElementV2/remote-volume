// Settings in %APPDATA%\RemoteVolumeNative\config.json (not "RemoteVolume": Windows paths ignore case, and
// %APPDATA%\remote-volume belongs to the Electron version), and the "start with Windows" registry entry.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

pub const DEFAULT_PORT: u16 = 2501;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "RemoteVolume";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Polling {
	/// Pick up changes made on the PC itself (keyboard, Windows mixer, apps starting).
	pub enabled: bool,
	/// Milliseconds between two reads, 100 - 10000.
	pub interval: u64,
}

impl Default for Polling {
	fn default() -> Self {
		Self { enabled: true, interval: 500 }
	}
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
	pub port: u16,
	pub polling: Polling,
	/// Also log every message received and sent.
	pub verbose: bool,
}

impl Default for Config {
	fn default() -> Self {
		Self { port: DEFAULT_PORT, polling: Polling::default(), verbose: false }
	}
}

pub fn dir() -> PathBuf {
	let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
	base.join("RemoteVolumeNative")
}

fn path() -> PathBuf {
	dir().join("config.json")
}

impl Config {
	/// Reads the config, falling back to defaults, and writes it back so every setting is visible in the file.
	pub fn load() -> Self {
		let mut config: Config =
			std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
		if config.port == 0 {
			config.port = DEFAULT_PORT;
		}
		config.polling.interval = config.polling.interval.clamp(100, 10_000);
		config.save();
		config
	}

	pub fn save(&self) {
		let _ = std::fs::create_dir_all(dir());
		if let Ok(json) = serde_json::to_string_pretty(self) {
			let _ = std::fs::write(path(), json);
		}
	}
}

pub fn autostart_enabled() -> bool {
	let Ok(exe) = std::env::current_exe() else { return false };
	RegKey::predef(HKEY_CURRENT_USER)
		.open_subkey(RUN_KEY)
		.and_then(|k| k.get_value::<String, _>(RUN_VALUE))
		.map(|v| v.trim_matches('"').eq_ignore_ascii_case(&exe.to_string_lossy()))
		.unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> std::io::Result<()> {
	let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
	if enabled {
		let exe = std::env::current_exe()?;
		key.set_value(RUN_VALUE, &format!("\"{}\"", exe.display()))
	} else {
		match key.delete_value(RUN_VALUE) {
			Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
			_ => Ok(()),
		}
	}
}
