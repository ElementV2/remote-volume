// The Windows Firewall rule that lets Companion on another PC connect.
//
// At launch, if the rule is missing (and the user hasn't said no before), Remote Volume explains
// why it needs it and asks; Windows then asks the user to confirm as administrator (UAC) and the
// rule is created with netsh. The window shows the state and offers the same button later.
// The rule only admits the local subnet, on the app's own executable and port.

use crate::config::Config;
use crate::{error, info, warn};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, VARIANT_TRUE, WAIT_OBJECT_0};
use windows::Win32::NetworkManagement::WindowsFirewall::{
	INetFwPolicy2, NET_FW_ACTION_ALLOW, NET_FW_RULE_DIR_IN, NetFwPolicy2,
};
use windows::Win32::System::Com::{
	CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoCreateInstance,
	CoInitializeEx,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{
	IDYES, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW, SW_HIDE,
};
use windows::core::{BSTR, HSTRING, PCWSTR, w};

const RULE: &str = "Remote Volume";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
	Unknown = 0,
	Allowed = 1,
	Missing = 2,
}

static STATE: AtomicU8 = AtomicU8::new(State::Unknown as u8);
static CHECKED: Mutex<Option<Instant>> = Mutex::new(None);
static BUSY: AtomicU8 = AtomicU8::new(0);

pub fn state() -> State {
	match STATE.load(Ordering::Relaxed) {
		1 => State::Allowed,
		2 => State::Missing,
		_ => State::Unknown,
	}
}

pub fn busy() -> bool {
	BUSY.load(Ordering::Relaxed) != 0
}

fn exe() -> String {
	std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Reads the rule (no admin rights needed). Runs on its own thread so COM is set up there and
/// never on the UI thread, which WebView2 needs in its own apartment.
pub fn check(port: u16) -> State {
	let state = std::thread::spawn(move || unsafe {
		let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
		let Ok(policy) = CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) else {
			return State::Unknown;
		};
		let Ok(rule) = policy.Rules().and_then(|rules| rules.Item(&BSTR::from(RULE))) else {
			return State::Missing;
		};
		let enabled = rule.Enabled().map(|e| e == VARIANT_TRUE).unwrap_or(false);
		let allow = rule.Action().map(|a| a == NET_FW_ACTION_ALLOW).unwrap_or(false);
		let inbound = rule.Direction().map(|d| d == NET_FW_RULE_DIR_IN).unwrap_or(false);
		let port_ok = rule
			.LocalPorts()
			.map(|p| String::try_from(&p).unwrap_or_default().split(',').any(|p| p.trim() == port.to_string()))
			.unwrap_or(false);
		let app_ok = rule.ApplicationName().map(|a| String::try_from(&a).unwrap_or_default().eq_ignore_ascii_case(&exe())).unwrap_or(false);
		if enabled && allow && inbound && port_ok && app_ok { State::Allowed } else { State::Missing }
	})
	.join()
	.unwrap_or(State::Unknown);
	STATE.store(state as u8, Ordering::Relaxed);
	*CHECKED.lock().unwrap() = Some(Instant::now());
	state
}

/// Re-checks in the background if the last check is older than 10 s (the window polls this).
pub fn refresh_soon(port: u16) {
	let stale = CHECKED.lock().unwrap().is_none_or(|t| t.elapsed() > Duration::from_secs(10));
	if stale && !busy() {
		*CHECKED.lock().unwrap() = Some(Instant::now());
		std::thread::spawn(move || {
			check(port);
		});
	}
}

/// Creates the rule with netsh, as administrator: Windows shows its UAC prompt. First removes any
/// earlier "Remote Volume" rule (for instance one for the executable's old location, which would
/// otherwise be read instead of the new one) and any other rule on this executable, such as the
/// block rules Windows adds when its own "allow access" prompt is cancelled.
/// Returns Ok(true) when the rule is in place, Ok(false) when the user said no.
pub fn allow(port: u16) -> Result<bool, String> {
	BUSY.store(1, Ordering::Relaxed);
	let result = (|| {
		let exe = exe();
		let command = format!(
			"/c \"netsh advfirewall firewall delete rule name=\"{RULE}\" & \
			 netsh advfirewall firewall delete rule name=all program=\"{exe}\" & \
			 netsh advfirewall firewall add rule name=\"{RULE}\" dir=in action=allow protocol=TCP localport={port} \
			 program=\"{exe}\" profile=any remoteip=localsubnet enable=yes \
			 description=\"Bitfocus Companion connections to Remote Volume\"\""
		);
		let parameters = HSTRING::from(command);
		unsafe {
			let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
			let mut run = SHELLEXECUTEINFOW {
				cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
				fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
				lpVerb: w!("runas"),
				lpFile: w!("cmd.exe"),
				lpParameters: PCWSTR(parameters.as_ptr()),
				nShow: SW_HIDE.0,
				..Default::default()
			};
			if let Err(e) = ShellExecuteExW(&mut run) {
				if e.code() == ERROR_CANCELLED.to_hresult() {
					info!("Firewall: the user declined the administrator prompt");
					return Ok(false);
				}
				return Err(e.message());
			}
			if !run.hProcess.is_invalid() {
				let done = WaitForSingleObject(run.hProcess, 30_000);
				let _ = CloseHandle(run.hProcess);
				if done != WAIT_OBJECT_0 {
					return Err("netsh did not finish in time".into());
				}
			}
		}
		match check(port) {
			State::Allowed => {
				info!("Firewall rule created for port {port}");
				Ok(true)
			}
			_ => Err("the rule could not be created".into()),
		}
	})();
	BUSY.store(0, Ordering::Relaxed);
	result
}

/// At launch: ask once if the rule is missing. Runs before the server starts listening, so Windows'
/// own firewall prompt does not show up as well.
pub fn on_launch(shared: &Arc<Mutex<Config>>, port: u16) {
	let state = check(port);
	info!("Firewall rule: {state:?}");
	if state != State::Missing || shared.lock().unwrap().firewall_declined {
		return;
	}
	let text = format!(
		"Autoriser Remote Volume sur le réseau ?\n\n\
		 Pour que Companion puisse régler le son de ce PC depuis un autre ordinateur (la régie), \
		 Windows doit autoriser les connexions sur le port {port}.\n\n\
		 Windows va vous demander de confirmer. Seuls les appareils de votre réseau local seront autorisés.\n\n\
		 (Inutile si Companion tourne sur ce PC. Vous pourrez le faire plus tard depuis la fenêtre de Remote Volume.)"
	);
	let answer = unsafe {
		MessageBoxW(
			None,
			&HSTRING::from(text),
			w!("Remote Volume – pare-feu Windows"),
			MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND,
		)
	};
	if answer != IDYES {
		info!("Firewall: the user chose not to allow network access");
		let mut config = shared.lock().unwrap();
		config.firewall_declined = true;
		config.save();
		return;
	}
	match allow(port) {
		Ok(true) => {}
		Ok(false) => warn!("Firewall rule not created (prompt declined)"),
		Err(e) => {
			error!("Firewall rule not created: {e}");
			unsafe {
				MessageBoxW(
					None,
					&HSTRING::from(format!(
						"La règle de pare-feu n'a pas pu être créée ({e}).\n\nVous pouvez réessayer depuis la fenêtre de Remote Volume."
					)),
					w!("Remote Volume – pare-feu Windows"),
					MB_OK | MB_ICONERROR | MB_TOPMOST,
				);
			}
		}
	}
}
