// Remote Volume: controls the Windows volume (master and per application) over a WebSocket,
// for Bitfocus Companion. A native rewrite of the Electron app with the same protocol.

#![windows_subsystem = "windows"]

mod apps;
mod audio;
mod config;
mod log;
mod protocol;
mod server;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
	DispatchMessageW, GetMessageW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, PostQuitMessage,
	SW_SHOWNORMAL, SetTimer, TranslateMessage, WM_TIMER,
};
use windows::core::{HSTRING, w};

fn message_box(text: &str, error: bool) {
	let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
	unsafe {
		MessageBoxW(None, &HSTRING::from(text), w!("Remote Volume"), MB_OK | icon);
	}
}

/// The PC's address on the LAN, to show in the menu (no packet is sent).
fn local_ip() -> String {
	std::net::UdpSocket::bind("0.0.0.0:0")
		.and_then(|s| s.connect("8.8.8.8:80").map(|_| s))
		.and_then(|s| s.local_addr())
		.map(|a| a.ip().to_string())
		.unwrap_or_else(|_| "?".into())
}

fn open(path: &std::path::Path) {
	unsafe {
		ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL);
	}
}

fn main() {
	// One copy only: a second launch just says so.
	unsafe {
		let _ = CreateMutexW(None, true, w!("Local\\RemoteVolumeNative"));
		if GetLastError() == ERROR_ALREADY_EXISTS {
			message_box("Remote Volume est déjà lancé (icône dans la barre des tâches).", false);
			return;
		}
	}

	let config = config::Config::load();
	log::init(config::dir().join("remote-volume.log"), config.verbose);
	info!("Remote Volume {} (native) starting", env!("CARGO_PKG_VERSION"));

	let listener = match std::net::TcpListener::bind(("0.0.0.0", config.port)) {
		Ok(l) => l,
		Err(e) => {
			error!("Cannot listen on port {}: {e}", config.port);
			message_box(
				&format!(
					"Le port {} est déjà utilisé (une autre copie de Remote Volume, peut-être la version Electron ?).\n\n\
					 Change \"port\" dans :\n{}",
					config.port,
					config::dir().join("config.json").display()
				),
				true,
			);
			return;
		}
	};
	listener.set_nonblocking(true).expect("non-blocking listener");
	info!("WebSocket server started on ws://0.0.0.0:{}", config.port);

	let port = config.port;
	let shared = Arc::new(Mutex::new(config));
	let clients = Arc::new(AtomicUsize::new(0));
	let (requests_tx, requests_rx) = mpsc::channel();
	let (broadcast, _) = tokio::sync::broadcast::channel(256);

	server::start_worker(requests_rx, broadcast.clone(), shared.clone());
	{
		let clients = clients.clone();
		std::thread::Builder::new()
			.name("websocket".into())
			.spawn(move || {
				let runtime =
					tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
				runtime.block_on(server::serve(listener, requests_tx, broadcast, clients));
			})
			.expect("websocket thread");
	}

	// --- tray icon ---
	let address = MenuItem::new(format!("ws://{}:{port}", local_ip()), false, None);
	let status = MenuItem::new("0 client connecté", false, None);
	let polling = CheckMenuItem::new(
		"Suivre les changements faits sur ce PC",
		true,
		shared.lock().unwrap().polling.enabled,
		None,
	);
	let autostart = CheckMenuItem::new("Lancer au démarrage de Windows", true, config::autostart_enabled(), None);
	let folder = MenuItem::new("Ouvrir le dossier (réglages et journal)", true, None);
	let quit = MenuItem::new("Quitter", true, None);
	let menu = Menu::new();
	let _ = menu.append_items(&[
		&address,
		&status,
		&PredefinedMenuItem::separator(),
		&polling,
		&autostart,
		&folder,
		&PredefinedMenuItem::separator(),
		&quit,
	]);
	let icon = Icon::from_resource(1, Some((32, 32))).ok();
	let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(format!("Remote Volume – port {port}"));
	if let Some(icon) = icon {
		builder = builder.with_icon(icon);
	}
	let tray = builder.build().expect("tray icon");

	// Refresh the client count every 2 s (a thread timer posts WM_TIMER to this loop).
	unsafe {
		SetTimer(None, 0, 2000, None);
	}
	let mut shown_clients = usize::MAX;
	let mut quit_chosen = false;
	let mut msg = MSG::default();
	loop {
		let got = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
		if got == 0 {
			// WM_QUIT. Only the menu's "Quitter" may stop the app; anything else is logged and ignored.
			if quit_chosen {
				break;
			}
			warn!("Ignored an unexpected request to quit (WM_QUIT, code {})", msg.wParam.0);
			continue;
		}
		if got == -1 {
			error!("GetMessage failed");
			std::thread::sleep(std::time::Duration::from_millis(100));
			continue;
		}
		unsafe {
			let _ = TranslateMessage(&msg);
			DispatchMessageW(&msg);
		}
		if msg.message == WM_TIMER {
			let n = clients.load(Ordering::Relaxed);
			if n != shown_clients {
				shown_clients = n;
				let text = match n {
					0 => "0 client connecté".to_string(),
					1 => "1 client connecté".to_string(),
					n => format!("{n} clients connectés"),
				};
				status.set_text(&text);
				let _ = tray.set_tooltip(Some(format!("Remote Volume – port {port} – {text}")));
			}
		}
		while let Ok(event) = MenuEvent::receiver().try_recv() {
			if event.id == quit.id() {
				info!("Quit chosen from the menu");
				quit_chosen = true;
				unsafe { PostQuitMessage(0) };
			} else if event.id == polling.id() {
				let mut config = shared.lock().unwrap();
				config.polling.enabled = polling.is_checked();
				config.save();
				info!("Polling {}", if config.polling.enabled { "enabled" } else { "disabled" });
			} else if event.id == autostart.id() {
				let enabled = autostart.is_checked();
				if let Err(e) = config::set_autostart(enabled) {
					error!("Cannot change autostart: {e}");
					autostart.set_checked(!enabled);
				}
			} else if event.id == folder.id() {
				open(&config::dir());
			}
		}
	}
	info!("Quitting");
	drop(tray);
	std::process::exit(0);
}
