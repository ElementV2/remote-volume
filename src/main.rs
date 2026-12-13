// Remote Volume: controls the Windows volume (master and per application) over a WebSocket,
// for Bitfocus Companion. A native rewrite of the Electron app with the same protocol.
//
// Threads: the main thread runs the tray icon and the windows (tao event loop), "audio" owns Core
// Audio and the protocol, "websocket" serves clients. The windows are WebView2 pages created only
// while they are open, so the app stays at a few MB the rest of the time.

#![windows_subsystem = "windows"]

mod apps;
mod audio;
mod config;
mod firewall;
mod log;
mod protocol;
mod server;
mod ui;
mod watch;

use server::Clients;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use ui::{Kind, UserEvent};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::{
	CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

const SHOW_EVENT: windows::core::PCWSTR = w!("Local\\RemoteVolumeNativeShow");

fn message_box(text: &str, error: bool) {
	let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
	unsafe {
		MessageBoxW(None, &HSTRING::from(text), w!("Remote Volume"), MB_OK | icon);
	}
}

/// One copy only. A second launch asks the running one to show its window, then exits.
/// After "Redémarrer" the new copy waits a moment for the old one to finish quitting.
fn single_instance() -> bool {
	let restarting = std::env::args().any(|a| a == "--restart");
	for _ in 0..if restarting { 50 } else { 1 } {
		unsafe {
			let mutex = CreateMutexW(None, true, w!("Local\\RemoteVolumeNative"));
			if GetLastError() != ERROR_ALREADY_EXISTS {
				return true;
			}
			if let Ok(m) = mutex {
				let _ = windows::Win32::Foundation::CloseHandle(m);
			}
		}
		if restarting {
			std::thread::sleep(Duration::from_millis(100));
		}
	}
	unsafe {
		if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, SHOW_EVENT) {
			let _ = SetEvent(event);
		} else {
			message_box("Remote Volume est déjà lancé (icône dans la barre des tâches).", false);
		}
	}
	false
}

fn status_text(n: usize) -> String {
	match n {
		0 => "Aucun client connecté".into(),
		1 => "1 client connecté".into(),
		n => format!("{n} clients connectés"),
	}
}

fn main() {
	if !single_instance() {
		return;
	}

	let config = config::Config::load();
	log::init(config::dir().join("remote-volume.log"), config.verbose);
	info!("Remote Volume {} (native) starting", env!("CARGO_PKG_VERSION"));
	let port = config.port;
	let shared = Arc::new(Mutex::new(config));
	firewall::on_launch(&shared, port);
	let config = shared.lock().unwrap().clone();

	let listener = match std::net::TcpListener::bind(("0.0.0.0", config.port)) {
		Ok(l) => l,
		Err(e) => {
			error!("Cannot listen on port {}: {e}", config.port);
			message_box(
				&format!(
					"Le port {} est déjà utilisé par un autre programme.\n\nChange \"port\" dans :\n{}",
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

	let clients = Arc::new(Clients::default());
	let (requests_tx, requests_rx) = mpsc::channel();
	watch::init(requests_tx.clone());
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

	let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

	// A second launch signals this event: show the window.
	{
		let proxy = event_loop.create_proxy();
		std::thread::spawn(move || unsafe {
			let Ok(event) = CreateEventW(None, false, false, SHOW_EVENT) else { return };
			loop {
				WaitForSingleObject(event, INFINITE);
				let _ = proxy.send_event(UserEvent::Show);
			}
		});
	}
	{
		let proxy = event_loop.create_proxy();
		TrayIconEvent::set_event_handler(Some(move |e| {
			let _ = proxy.send_event(UserEvent::Tray(e));
		}));
		let proxy = event_loop.create_proxy();
		MenuEvent::set_event_handler(Some(Arc::new(move |e| {
			let _ = proxy.send_event(UserEvent::Menu(e));
		})));
	}

	// --- tray icon: left click = panel (like the Windows sound flyout), right click = this menu ---
	let open = MenuItem::new("Ouvrir Remote Volume…", true, None);
	let address = MenuItem::new(format!("ws://{}:{port}", ui::local_ip()), false, None);
	let status = MenuItem::new(status_text(0), false, None);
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
		&open,
		&PredefinedMenuItem::separator(),
		&address,
		&status,
		&PredefinedMenuItem::separator(),
		&polling,
		&autostart,
		&folder,
		&PredefinedMenuItem::separator(),
		&quit,
	]);
	let mut builder = TrayIconBuilder::new()
		.with_menu(Box::new(menu))
		.with_menu_on_left_click(false)
		.with_tooltip(format!("Remote Volume – port {port}"));
	if let Ok(icon) = Icon::from_resource(1, Some((32, 32))) {
		builder = builder.with_icon(icon);
	}
	let tray = builder.build().expect("tray icon");

	let mut windows = ui::Windows::new(event_loop.create_proxy(), port);
	let mut shown_clients = usize::MAX;
	let tick = Duration::from_secs(2);

	event_loop.run(move |event, target, control_flow| {
		match event {
			Event::NewEvents(StartCause::Init) | Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
				*control_flow = ControlFlow::WaitUntil(Instant::now() + tick);
				let n = clients.count();
				if n != shown_clients {
					shown_clients = n;
					let text = status_text(n);
					status.set_text(&text);
					let _ = tray.set_tooltip(Some(format!("Remote Volume – port {port} – {text}")));
				}
			}
			Event::UserEvent(UserEvent::Tray(TrayIconEvent::Click {
				button: MouseButton::Left,
				button_state: MouseButtonState::Up,
				rect,
				..
			})) => windows.toggle_panel(target, rect),
			Event::UserEvent(UserEvent::Show) => windows.open_main(target),
			Event::UserEvent(UserEvent::Menu(e)) => {
				if e.id == quit.id() {
					info!("Quit chosen from the menu");
					*control_flow = ControlFlow::Exit;
				} else if e.id == open.id() {
					windows.open_main(target);
				} else if e.id == polling.id() {
					set_polling(&shared, polling.is_checked());
				} else if e.id == autostart.id() {
					let enabled = autostart.is_checked();
					if let Err(err) = config::set_autostart(enabled) {
						error!("Cannot change autostart: {err}");
						autostart.set_checked(!enabled);
					}
				} else if e.id == folder.id() {
					ui::open_path(&config::dir());
				}
			}
			Event::UserEvent(UserEvent::Ipc(kind, message)) => {
				let Ok(msg) = serde_json::from_str::<serde_json::Value>(&message) else { return };
				match msg["cmd"].as_str().unwrap_or("") {
					"info" => {
						firewall::refresh_soon(port);
						windows.send_info(kind, &info_json(port, &shared, &clients));
					}
					"firewall" => {
						if !firewall::busy() {
							let shared = shared.clone();
							std::thread::spawn(move || match firewall::allow(port) {
								Ok(true) => {
									let mut config = shared.lock().unwrap();
									config.firewall_declined = false;
									config.save();
								}
								Ok(false) => {}
								Err(e) => error!("Firewall rule not created: {e}"),
							});
						}
					}
					"log" => info!("Window ({kind:?}): {}", msg["message"].as_str().unwrap_or("")),
					"drag" => windows.drag(kind),
					"close" => windows.close(kind),
					"minimize" => windows.minimize(kind),
					"maximize" => windows.toggle_maximize(kind),
					"height" => windows.set_panel_height(msg["value"].as_f64().unwrap_or(0.0)),
					"openMain" => {
						windows.close(Kind::Panel);
						windows.open_main(target);
					}
					"openFolder" => {
						windows.close(Kind::Panel);
						ui::open_path(&config::dir());
					}
					"quit" => {
						info!("Quit chosen from the panel");
						*control_flow = ControlFlow::Exit;
					}
					"set" => {
						let value = msg["value"].as_bool().unwrap_or(false);
						match msg["key"].as_str() {
							Some("polling") => {
								set_polling(&shared, value);
								polling.set_checked(value);
							}
							Some("autostart") => match config::set_autostart(value) {
								Ok(()) => autostart.set_checked(value),
								Err(err) => error!("Cannot change autostart: {err}"),
							},
							_ => {}
						}
						windows.send_info(kind, &info_json(port, &shared, &clients));
					}
					"port" => {
						if let Some(p) = msg["value"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0) {
							let mut config = shared.lock().unwrap();
							config.port = p;
							config.save();
							info!("Port set to {p} (used after a restart)");
						}
						windows.send_info(kind, &info_json(port, &shared, &clients));
					}
					"restart" => {
						info!("Restarting to apply the new port");
						if let Ok(exe) = std::env::current_exe() {
							let _ = std::process::Command::new(exe).arg("--restart").spawn();
						}
						*control_flow = ControlFlow::Exit;
					}
					_ => {}
				}
			}
			Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
				if let Some(kind) = windows.kind_of(window_id) {
					windows.close(kind);
				}
			}
			Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } => {
				// The panel behaves like a menu: it goes away as soon as something else is clicked.
				if windows.kind_of(window_id) == Some(Kind::Panel) {
					windows.panel_lost_focus();
				}
			}
			Event::LoopDestroyed => {
				info!("Quitting");
				windows.close(Kind::Panel);
				windows.close(Kind::Main);
			}
			_ => {}
		}
	});
}

fn set_polling(shared: &Arc<Mutex<config::Config>>, enabled: bool) {
	let mut config = shared.lock().unwrap();
	config.polling.enabled = enabled;
	config.save();
	info!("Polling {}", if enabled { "enabled" } else { "disabled" });
}

/// What the window shows about the app itself; the audio state comes over the WebSocket.
fn info_json(port: u16, shared: &Arc<Mutex<config::Config>>, clients: &Clients) -> String {
	let config = shared.lock().unwrap().clone();
	let ip = ui::local_ip();
	let list: Vec<_> = clients
		.list()
		.into_iter()
		.map(|c| {
			serde_json::json!({
				"address": c.address,
				"local": c.address == "127.0.0.1" || c.address == ip,
				"since": c.since.elapsed().as_secs(),
				"rtt": c.rtt_ms,
			})
		})
		.collect();
	serde_json::json!({
		"address": format!("ws://{ip}:{port}"),
		"ip": ip,
		"port": port,
		"configPort": config.port,
		"restartNeeded": config.port != port,
		"autostart": config::autostart_enabled(),
		"polling": config.polling.enabled,
		"firewall": if firewall::busy() { "busy" } else {
			match firewall::state() {
				firewall::State::Allowed => "allowed",
				firewall::State::Missing => "missing",
				firewall::State::Unknown => "unknown",
			}
		},
		"clients": list,
	})
	.to_string()
}
