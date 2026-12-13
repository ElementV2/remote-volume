// Change notifications from Windows instead of re-reading the audio state every half second.
//
// Windows calls these objects on its own threads when:
// - the default output's volume or mute changes (IAudioEndpointVolumeCallback),
// - an output is plugged, unplugged or made the default (IMMNotificationClient),
// - an app opens audio (IAudioSessionNotification),
// - an app's volume, mute or state changes, or its session goes away (IAudioSessionEvents),
// - and, watched directly, a process that has audio exits.
// Each callback only posts a `Change` to the audio worker, which coalesces them and refreshes.
// Changes made by Remote Volume itself carry OUR_CONTEXT and are ignored here: the worker
// already pushes the result of its own actions.

use crate::server::WorkerRequest;
use crate::{debug, warn};
use std::sync::OnceLock;
use std::sync::mpsc::Sender;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::{
	AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateExpired,
	DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioSessionControl, IAudioSessionControl2,
	IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionManager2, IAudioSessionNotification,
	IAudioSessionNotification_Impl, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, eMultimedia,
	eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{
	INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, RegisterWaitForSingleObject, UnregisterWait, WT_EXECUTEONLYONCE,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, Ref, Result, implement};

/// Passed with every change Remote Volume makes, so its own changes don't come back as events.
pub const OUR_CONTEXT: GUID = GUID::from_u128(0x7f1c_2a64_9b3e_4d1a_8c55_52_45_4d_56_4f_4c);

/// What a notification says needs refreshing.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Change {
	pub master: bool,
	pub apps: bool,
	/// Devices or sessions came or went: register the callbacks again.
	pub rewire: bool,
}

impl std::ops::BitOrAssign for Change {
	fn bitor_assign(&mut self, o: Self) {
		self.master |= o.master;
		self.apps |= o.apps;
		self.rewire |= o.rewire;
	}
}

const MASTER: Change = Change { master: true, apps: false, rewire: false };
const APPS: Change = Change { master: false, apps: true, rewire: false };
const REWIRE: Change = Change { master: true, apps: true, rewire: true };

static WORKER: OnceLock<Sender<WorkerRequest>> = OnceLock::new();

pub fn init(worker: Sender<WorkerRequest>) {
	let _ = WORKER.set(worker);
}

fn notify(change: Change) {
	if let Some(worker) = WORKER.get() {
		let _ = worker.send(WorkerRequest::Changed(change));
	}
}

fn ours(context: *const GUID) -> bool {
	!context.is_null() && unsafe { *context } == OUR_CONTEXT
}

#[implement(IAudioEndpointVolumeCallback)]
struct MasterWatch;

impl IAudioEndpointVolumeCallback_Impl for MasterWatch_Impl {
	fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
		if data.is_null() || unsafe { (*data).guidEventContext } != OUR_CONTEXT {
			notify(MASTER);
		}
		Ok(())
	}
}

#[implement(IMMNotificationClient)]
struct DeviceWatch;

impl IMMNotificationClient_Impl for DeviceWatch_Impl {
	fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
		notify(REWIRE);
		Ok(())
	}
	fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
		notify(REWIRE);
		Ok(())
	}
	fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
		notify(REWIRE);
		Ok(())
	}
	fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _id: &PCWSTR) -> Result<()> {
		if flow == eRender && role == eMultimedia {
			notify(REWIRE);
		}
		Ok(())
	}
	fn OnPropertyValueChanged(&self, _id: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
		// Only a renamed output matters; other properties change often and say nothing new.
		if key.fmtid == PKEY_Device_FriendlyName.fmtid && key.pid == PKEY_Device_FriendlyName.pid {
			notify(MASTER);
		}
		Ok(())
	}
}

#[implement(IAudioSessionNotification)]
struct NewSessionWatch;

impl IAudioSessionNotification_Impl for NewSessionWatch_Impl {
	fn OnSessionCreated(&self, _session: Ref<IAudioSessionControl>) -> Result<()> {
		notify(REWIRE);
		Ok(())
	}
}

#[implement(IAudioSessionEvents)]
struct SessionWatch;

impl IAudioSessionEvents_Impl for SessionWatch_Impl {
	fn OnDisplayNameChanged(&self, _name: &PCWSTR, _context: *const GUID) -> Result<()> {
		Ok(())
	}
	fn OnIconPathChanged(&self, _path: &PCWSTR, _context: *const GUID) -> Result<()> {
		Ok(())
	}
	fn OnSimpleVolumeChanged(&self, _volume: f32, _mute: BOOL, context: *const GUID) -> Result<()> {
		if !ours(context) {
			notify(APPS);
		}
		Ok(())
	}
	fn OnChannelVolumeChanged(&self, _count: u32, _volumes: *const f32, _changed: u32, _context: *const GUID) -> Result<()> {
		Ok(())
	}
	fn OnGroupingParamChanged(&self, _param: *const GUID, _context: *const GUID) -> Result<()> {
		Ok(())
	}
	fn OnStateChanged(&self, state: AudioSessionState) -> Result<()> {
		// Active <-> inactive changes the "active" flag; expired means the session is gone.
		notify(if state == AudioSessionStateExpired { REWIRE } else { APPS });
		Ok(())
	}
	fn OnSessionDisconnected(&self, _reason: AudioSessionDisconnectReason) -> Result<()> {
		notify(REWIRE);
		Ok(())
	}
}

/// Called by the thread pool when a watched process exits.
unsafe extern "system" fn process_exited(_context: *mut core::ffi::c_void, _timed_out: u8) {
	notify(REWIRE);
}

/// The registrations currently in place, so they can be undone before wiring again.
pub struct Watcher {
	master_cb: IAudioEndpointVolumeCallback,
	device_cb: IMMNotificationClient,
	new_session_cb: IAudioSessionNotification,
	session_cb: IAudioSessionEvents,
	enumerator: Option<IMMDeviceEnumerator>,
	endpoint: Option<IAudioEndpointVolume>,
	managers: Vec<IAudioSessionManager2>,
	sessions: Vec<IAudioSessionControl>,
	/// (wait registration, process handle) per process that has audio.
	processes: Vec<(HANDLE, HANDLE, u32)>,
}

impl Watcher {
	pub fn new() -> Self {
		Self {
			master_cb: MasterWatch.into(),
			device_cb: DeviceWatch.into(),
			new_session_cb: NewSessionWatch.into(),
			session_cb: SessionWatch.into(),
			enumerator: None,
			endpoint: None,
			managers: Vec::new(),
			sessions: Vec::new(),
			processes: Vec::new(),
		}
	}

	pub fn active(&self) -> bool {
		self.enumerator.is_some()
	}

	/// Registers every callback on the current devices and sessions (undoing any earlier wiring).
	pub fn wire(&mut self, enumerator: &IMMDeviceEnumerator) {
		self.unwire();
		unsafe {
			if let Err(e) = enumerator.RegisterEndpointNotificationCallback(&self.device_cb) {
				warn!("Cannot watch audio devices: {}", e.message());
			}
			self.enumerator = Some(enumerator.clone());

			if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
				if let Ok(endpoint) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
					if endpoint.RegisterControlChangeNotify(&self.master_cb).is_ok() {
						self.endpoint = Some(endpoint);
					}
				}
			}

			let mut pids = Vec::new();
			if let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
				for d in 0..devices.GetCount().unwrap_or(0) {
					let Ok(device) = devices.Item(d) else { continue };
					let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
					if manager.RegisterSessionNotification(&self.new_session_cb).is_err() {
						continue;
					}
					// New-session notifications only start once the sessions have been enumerated.
					if let Ok(list) = manager.GetSessionEnumerator() {
						for i in 0..list.GetCount().unwrap_or(0) {
							let Ok(session) = list.GetSession(i) else { continue };
							if session.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
								continue;
							}
							if session.RegisterAudioSessionNotification(&self.session_cb).is_ok() {
								if let Ok(pid) = session.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()) {
									if pid != 0 && !pids.contains(&pid) {
										pids.push(pid);
									}
								}
								self.sessions.push(session);
							}
						}
					}
					self.managers.push(manager);
				}
			}

			for pid in pids {
				let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { continue };
				let mut wait = HANDLE::default();
				match RegisterWaitForSingleObject(&mut wait, process, Some(process_exited), None, INFINITE, WT_EXECUTEONLYONCE) {
					Ok(()) => self.processes.push((wait, process, pid)),
					Err(_) => {
						let _ = CloseHandle(process);
					}
				}
			}
		}
		debug!(
			"Watching {} output(s), {} session(s), {} process(es)",
			self.managers.len(),
			self.sessions.len(),
			self.processes.len()
		);
	}

	pub fn unwire(&mut self) {
		unsafe {
			for (wait, process, _) in self.processes.drain(..) {
				let _ = UnregisterWait(wait);
				let _ = CloseHandle(process);
			}
			for session in self.sessions.drain(..) {
				let _ = session.UnregisterAudioSessionNotification(&self.session_cb);
			}
			for manager in self.managers.drain(..) {
				let _ = manager.UnregisterSessionNotification(&self.new_session_cb);
			}
			if let Some(endpoint) = self.endpoint.take() {
				let _ = endpoint.UnregisterControlChangeNotify(&self.master_cb);
			}
			if let Some(enumerator) = self.enumerator.take() {
				let _ = enumerator.UnregisterEndpointNotificationCallback(&self.device_cb);
			}
		}
	}
}

impl Drop for Watcher {
	fn drop(&mut self) {
		self.unwire();
	}
}
