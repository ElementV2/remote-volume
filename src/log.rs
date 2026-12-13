// A tiny file logger: %APPDATA%\RemoteVolumeNative\remote-volume.log, rotated to .old past 1 MB.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_SIZE: u64 = 1024 * 1024;

static FILE: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);
static VERBOSE: AtomicBool = AtomicBool::new(false);

pub fn init(path: PathBuf, verbose: bool) {
	VERBOSE.store(verbose, Ordering::Relaxed);
	if let Some(dir) = path.parent() {
		let _ = std::fs::create_dir_all(dir);
	}
	if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
		*FILE.lock().unwrap() = Some((path, file));
	}
}

pub fn verbose() -> bool {
	VERBOSE.load(Ordering::Relaxed)
}

pub fn write(level: &str, message: &str) {
	let t = unsafe { GetLocalTime() };
	let line = format!(
		"[{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}] [{level}] {message}\n",
		t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
	);
	let mut guard = FILE.lock().unwrap();
	let Some((path, file)) = guard.as_mut() else { return };
	if file.metadata().map(|m| m.len() > MAX_SIZE).unwrap_or(false) {
		let old = path.with_extension("log.old");
		let _ = std::fs::rename(&*path, old);
		if let Ok(fresh) = OpenOptions::new().create(true).append(true).open(&*path) {
			*file = fresh;
		}
	}
	let _ = file.write_all(line.as_bytes());
}

#[macro_export]
macro_rules! info { ($($t:tt)*) => { $crate::log::write("info", &format!($($t)*)) } }
#[macro_export]
macro_rules! warn { ($($t:tt)*) => { $crate::log::write("warn", &format!($($t)*)) } }
#[macro_export]
macro_rules! error { ($($t:tt)*) => { $crate::log::write("error", &format!($($t)*)) } }
#[macro_export]
macro_rules! debug { ($($t:tt)*) => { if $crate::log::verbose() { $crate::log::write("debug", &format!($($t)*)) } } }
