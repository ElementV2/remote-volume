// Windows Core Audio (WASAPI): master volume of the default output and per-application sessions.
// Must be used from a thread where COM is initialised (the worker thread, multithreaded apartment).

use crate::apps::Session;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
	AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
	IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia,
	eRender,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Diagnostics::ToolHelp::{
	CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
	OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::Foundation::S_OK;
use windows::core::{HSTRING, Interface, PWSTR, Result, w};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Master {
	pub volume: u32,
	pub muted: bool,
	#[serde(rename = "outputDevice")]
	pub output_device: String,
}

pub struct Audio {
	enumerator: IMMDeviceEnumerator,
	/// pid -> (image path, process name, display title); a reused pid has a different path.
	names: HashMap<u32, (String, String, String)>,
}

fn percent(level: f32) -> u32 {
	(level * 100.0).round().clamp(0.0, 100.0) as u32
}

fn create_enumerator() -> Result<IMMDeviceEnumerator> {
	unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// A session as enumerated; its COM objects are only used inside the callback.
struct RawSession<'a> {
	pid: u32,
	system_sounds: bool,
	active: bool,
	control: &'a IAudioSessionControl2,
	volume: &'a ISimpleAudioVolume,
}

/// Visits every live session on every active output device.
fn each_session(enumerator: &IMMDeviceEnumerator, mut f: impl FnMut(RawSession) -> Result<()>) -> Result<()> {
	unsafe {
		let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
		for d in 0..devices.GetCount()? {
			let Ok(device) = devices.Item(d) else { continue };
			let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
			let sessions = manager.GetSessionEnumerator()?;
			for i in 0..sessions.GetCount()? {
				let Ok(session) = sessions.GetSession(i) else { continue };
				let Ok(control) = session.cast::<IAudioSessionControl2>() else { continue };
				let Ok(state) = control.GetState() else { continue };
				if state == AudioSessionStateExpired {
					continue;
				}
				let system_sounds = control.IsSystemSoundsSession() == S_OK;
				let pid = if system_sounds {
					0
				} else {
					match control.GetProcessId() {
						Ok(pid) => pid,
						Err(_) => continue,
					}
				};
				let Ok(volume) = session.cast::<ISimpleAudioVolume>() else { continue };
				f(RawSession { pid, system_sounds, active: state == AudioSessionStateActive, control: &control, volume: &volume })?;
			}
		}
	}
	Ok(())
}

fn friendly_name(device: &IMMDevice) -> String {
	unsafe {
		device
			.OpenPropertyStore(STGM_READ)
			.and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
			.map(|value| value.to_string())
			.unwrap_or_default()
	}
}

fn take_pwstr(p: PWSTR) -> String {
	if p.is_null() {
		return String::new();
	}
	unsafe {
		let s = p.to_string().unwrap_or_default();
		CoTaskMemFree(Some(p.0 as _));
		s
	}
}

/// Full path of a process's executable, or None if it is gone or can't be opened.
fn image_path(pid: u32) -> Option<String> {
	unsafe {
		let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
		let mut buf = vec![0u16; 1024];
		let mut size = buf.len() as u32;
		let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size).is_ok();
		let _ = CloseHandle(handle);
		ok.then(|| String::from_utf16_lossy(&buf[..size as usize]))
	}
}

/// Fallback for processes that can't be opened with limited rights: their name from a process snapshot.
fn snapshot_name(pid: u32) -> Option<String> {
	unsafe {
		let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
		let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
		let mut found = None;
		let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
		while more {
			if entry.th32ProcessID == pid {
				let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
				let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
				found = Some(stem(&exe));
				break;
			}
			more = Process32NextW(snapshot, &mut entry).is_ok();
		}
		let _ = CloseHandle(snapshot);
		found
	}
}

fn stem(path: &str) -> String {
	Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// The "File description" from the executable's version resource, e.g. "Mozilla Firefox".
fn file_description(path: &str) -> Option<String> {
	unsafe {
		let file = HSTRING::from(path);
		let size = GetFileVersionInfoSizeW(&file, None);
		if size == 0 {
			return None;
		}
		let mut data = vec![0u8; size as usize];
		GetFileVersionInfoW(&file, None, size, data.as_mut_ptr() as _).ok()?;
		let mut ptr = std::ptr::null_mut();
		let mut len = 0u32;
		let mut translations = Vec::new();
		if VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool() {
			let words = std::slice::from_raw_parts(ptr as *const u16, (len / 2) as usize);
			for pair in words.chunks_exact(2) {
				translations.push((pair[0], pair[1]));
			}
		}
		translations.extend([(0x0409, 0x04b0), (0x0409, 0x04e4)]);
		for (lang, codepage) in translations {
			let key = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"));
			if VerQueryValueW(data.as_ptr() as _, &key, &mut ptr, &mut len).as_bool() && len > 0 {
				let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
				let text = text.trim_end_matches('\0').trim();
				if !text.is_empty() {
					return Some(text.to_string());
				}
			}
		}
		None
	}
}

impl Audio {
	pub fn new() -> Result<Self> {
		Ok(Self { enumerator: create_enumerator()?, names: HashMap::new() })
	}

	/// A fresh device enumerator: the old one can go stale when the audio service restarts (e.g. after sleep).
	pub fn reset(&mut self) -> Result<()> {
		self.enumerator = create_enumerator()?;
		self.names.clear();
		Ok(())
	}

	pub fn enumerator(&self) -> &IMMDeviceEnumerator {
		&self.enumerator
	}

	fn endpoint(&self) -> Result<(IMMDevice, IAudioEndpointVolume)> {
		unsafe {
			let device = self.enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
			let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
			Ok((device, volume))
		}
	}

	pub fn master(&self) -> Result<Master> {
		let (device, volume) = self.endpoint()?;
		unsafe {
			Ok(Master {
				volume: percent(volume.GetMasterVolumeLevelScalar()?),
				muted: volume.GetMute()?.as_bool(),
				output_device: friendly_name(&device),
			})
		}
	}

	pub fn set_volume(&self, value: u32) -> Result<()> {
		unsafe { self.endpoint()?.1.SetMasterVolumeLevelScalar(value as f32 / 100.0, &crate::watch::OUR_CONTEXT) }
	}

	pub fn set_muted(&self, muted: bool) -> Result<()> {
		unsafe { self.endpoint()?.1.SetMute(muted, &crate::watch::OUR_CONTEXT) }
	}

	pub fn sessions(&mut self) -> Result<Vec<Session>> {
		let mut found = Vec::new();
		let names = &mut self.names;
		each_session(&self.enumerator, |s| {
			let Some((name, title)) = process_info(names, &s) else { return Ok(()) };
			unsafe {
				found.push(Session {
					pid: s.pid,
					name,
					title,
					volume: percent(s.volume.GetMasterVolume()?),
					muted: s.volume.GetMute()?.as_bool(),
					active: s.active,
				});
			}
			Ok(())
		})?;
		Ok(found)
	}

	/// Applies to every session of the given processes, on every device. Returns how many changed.
	pub fn set_sessions_volume(&self, pids: &[u32], value: u32) -> Result<usize> {
		let mut count = 0;
		each_session(&self.enumerator, |s| {
			if pids.contains(&s.pid) {
				unsafe { s.volume.SetMasterVolume(value as f32 / 100.0, &crate::watch::OUR_CONTEXT)? };
				count += 1;
			}
			Ok(())
		})?;
		Ok(count)
	}

	pub fn set_sessions_muted(&self, pids: &[u32], muted: bool) -> Result<usize> {
		let mut count = 0;
		each_session(&self.enumerator, |s| {
			if pids.contains(&s.pid) {
				unsafe { s.volume.SetMute(muted, &crate::watch::OUR_CONTEXT)? };
				count += 1;
			}
			Ok(())
		})?;
		Ok(count)
	}
}

/// (process name, display title), or None if the process no longer exists.
fn process_info(cache: &mut HashMap<u32, (String, String, String)>, s: &RawSession) -> Option<(String, String)> {
	if s.system_sounds {
		return Some(("System Sounds".into(), "System Sounds".into()));
	}
	let path = image_path(s.pid);
	let name = match &path {
		Some(p) => stem(p),
		None => match snapshot_name(s.pid) {
			Some(n) => n,
			None => {
				cache.remove(&s.pid);
				return None;
			}
		},
	};
	let key = path.clone().unwrap_or_else(|| name.clone());
	if let Some((k, n, t)) = cache.get(&s.pid) {
		if *k == key {
			return Some((n.clone(), t.clone()));
		}
	}
	let display = unsafe { s.control.GetDisplayName().map(take_pwstr).unwrap_or_default() };
	let title = if !display.is_empty() && !display.starts_with('@') {
		Some(display)
	} else {
		path.as_deref().and_then(file_description)
	}
	.unwrap_or_else(|| name.clone());
	cache.insert(s.pid, (key, name.clone(), title.clone()));
	Some((name, title))
}
