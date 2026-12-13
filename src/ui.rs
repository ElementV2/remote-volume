// The window and the tray panel: WebView2 pages (src/ui.html) in frameless windows. They exist
// only while open; closing one destroys its WebView2 so the app falls back to a few MB.
// The page gets the audio state from the WebSocket server like any client, and the rest
// (address, clients, settings) over IPC from here.

use crate::{config, error};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder, WindowId};
use tray_icon::menu::MenuEvent;
use tray_icon::{Rect, TrayIconEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;
use wry::{WebContext, WebView, WebViewBuilder};

const HTML: &str = include_str!("ui.html");
const PANEL_WIDTH: f64 = 340.0;
/// A tray click that arrives this soon after the panel closed is the click that closed it.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
	Main,
	Panel,
}

pub enum UserEvent {
	Tray(TrayIconEvent),
	Menu(MenuEvent),
	/// A second launch of the app.
	Show,
	Ipc(Kind, String),
}

struct Open {
	// Dropped first: the page before its window.
	webview: WebView,
	window: Window,
}

pub struct Windows {
	proxy: EventLoopProxy<UserEvent>,
	port: u16,
	context: WebContext,
	main: Option<Open>,
	panel: Option<Open>,
	panel_anchor: Option<Rect>,
	panel_closed_at: Option<Instant>,
	panel_opened_at: Option<Instant>,
}

/// The PC's address on the LAN (no packet is sent).
pub fn local_ip() -> String {
	std::net::UdpSocket::bind("0.0.0.0:0")
		.and_then(|s| s.connect("8.8.8.8:80").map(|_| s))
		.and_then(|s| s.local_addr())
		.map(|a| a.ip().to_string())
		.unwrap_or_else(|_| "127.0.0.1".into())
}

pub fn open_path(path: &std::path::Path) {
	unsafe {
		ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL);
	}
}

/// The system's double-click time (500 ms by default).
fn double_click_time() -> Duration {
	Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}

fn dark_mode() -> bool {
	RegKey::predef(HKEY_CURRENT_USER)
		.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
		.and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
		.map(|v| v == 0)
		.unwrap_or(false)
}

fn round_corners(window: &Window) {
	unsafe {
		let preference = DWMWCP_ROUND;
		let _ = DwmSetWindowAttribute(
			HWND(window.hwnd() as _),
			DWMWA_WINDOW_CORNER_PREFERENCE,
			&preference as *const _ as _,
			size_of_val(&preference) as u32,
		);
	}
}

impl Windows {
	pub fn new(proxy: EventLoopProxy<UserEvent>, port: u16) -> Self {
		Self {
			proxy,
			port,
			context: WebContext::new(Some(config::dir().join("webview"))),
			main: None,
			panel: None,
			panel_anchor: None,
			panel_closed_at: None,
			panel_opened_at: None,
		}
	}

	fn get(&self, kind: Kind) -> Option<&Open> {
		match kind {
			Kind::Main => self.main.as_ref(),
			Kind::Panel => self.panel.as_ref(),
		}
	}

	pub fn kind_of(&self, id: WindowId) -> Option<Kind> {
		if self.main.as_ref().is_some_and(|o| o.window.id() == id) {
			Some(Kind::Main)
		} else if self.panel.as_ref().is_some_and(|o| o.window.id() == id) {
			Some(Kind::Panel)
		} else {
			None
		}
	}

	fn build(&mut self, target: &EventLoopWindowTarget<UserEvent>, kind: Kind, size: LogicalSize<f64>) -> Option<Open> {
		let mut builder = WindowBuilder::new()
			.with_title("Remote Volume")
			.with_inner_size(size)
			.with_decorations(false)
			.with_undecorated_shadow(true)
			.with_visible(false)
			.with_window_icon(Icon::from_resource(1, None).ok());
		builder = match kind {
			Kind::Main => builder.with_min_inner_size(LogicalSize::new(720.0, 520.0)),
			Kind::Panel => builder.with_resizable(false).with_always_on_top(true).with_skip_taskbar(true),
		};
		let window = builder.build(target).map_err(|e| error!("Cannot create the window: {e}")).ok()?;
		round_corners(&window);

		let mode = if kind == Kind::Main { "main" } else { "panel" };
		let init = format!(
			"window.__RV={{mode:'{mode}',port:{},version:'{}'}};",
			self.port,
			env!("CARGO_PKG_VERSION")
		);
		let proxy = self.proxy.clone();
		let background = if dark_mode() { (30, 30, 32, 255) } else { (255, 255, 255, 255) };
		let webview = WebViewBuilder::new_with_web_context(&mut self.context)
			.with_html(HTML)
			.with_initialization_script(init)
			.with_background_color(background)
			.with_devtools(cfg!(debug_assertions))
			.with_ipc_handler(move |request| {
				let _ = proxy.send_event(UserEvent::Ipc(kind, request.into_body()));
			})
			.build(&window)
			.map_err(|e| error!("Cannot create the page (is WebView2 installed?): {e}"))
			.ok()?;
		Some(Open { webview, window })
	}

	pub fn open_main(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
		if let Some(open) = &self.main {
			open.window.set_minimized(false);
			open.window.set_visible(true);
			open.window.set_focus();
			return;
		}
		let Some(open) = self.build(target, Kind::Main, LogicalSize::new(900.0, 640.0)) else { return };
		if let Some(monitor) = open.window.current_monitor() {
			let (m, size) = (monitor.position(), monitor.size());
			let outer = open.window.outer_size();
			open.window.set_outer_position(PhysicalPosition::new(
				m.x + (size.width as i32 - outer.width as i32) / 2,
				m.y + (size.height as i32 - outer.height as i32) / 2,
			));
		}
		open.window.set_visible(true);
		open.window.set_focus();
		self.main = Some(open);
	}

	/// A click on the tray icon. A double click is not a separate gesture: its second click
	/// (and the focus it takes from the panel) is ignored, so the panel just stays open.
	pub fn toggle_panel(&mut self, target: &EventLoopWindowTarget<UserEvent>, anchor: Rect) {
		if let Some(open) = &self.panel {
			if self.panel_opened_at.is_some_and(|t| t.elapsed() < double_click_time()) {
				open.window.set_focus();
			} else {
				self.close(Kind::Panel);
			}
			return;
		}
		if self.panel_closed_at.is_some_and(|t| t.elapsed() < REOPEN_GUARD) {
			return;
		}
		let Some(open) = self.build(target, Kind::Panel, LogicalSize::new(PANEL_WIDTH, 420.0)) else { return };
		self.panel_anchor = Some(anchor);
		self.panel = Some(open);
		self.panel_opened_at = Some(Instant::now());
		self.place_panel();
		if let Some(open) = &self.panel {
			open.window.set_visible(true);
			open.window.set_focus();
		}
	}

	/// Above the tray icon (or below it when the taskbar is at the top), kept on its screen.
	fn place_panel(&self) {
		let (Some(open), Some(anchor)) = (&self.panel, &self.panel_anchor) else { return };
		let size = open.window.outer_size();
		let (w, h) = (size.width as f64, size.height as f64);
		let gap = 10.0 * open.window.scale_factor();
		let (mx, my, mw, mh) = match open.window.current_monitor() {
			Some(m) => (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64),
			None => (0.0, 0.0, 1920.0, 1080.0),
		};
		let center = anchor.position.x + anchor.size.width as f64 / 2.0;
		let x = (center - w / 2.0).clamp(mx + gap, (mx + mw - w - gap).max(mx + gap));
		let taskbar_on_top = anchor.position.y < my + mh / 2.0;
		let y = if taskbar_on_top {
			anchor.position.y + anchor.size.height as f64 + gap
		} else {
			anchor.position.y - h - gap
		};
		open.window.set_outer_position(PhysicalPosition::new(x, y.max(my)));
	}

	/// The page reports its height so the panel fits its content.
	pub fn set_panel_height(&mut self, height: f64) {
		if !(100.0..=1200.0).contains(&height) {
			return;
		}
		if let Some(open) = &self.panel {
			open.window.set_inner_size(LogicalSize::new(PANEL_WIDTH, height));
		}
		self.place_panel();
	}

	pub fn panel_lost_focus(&mut self) {
		// The second click of a double click on the tray icon takes the focus: not a click elsewhere.
		if self.panel_opened_at.is_some_and(|t| t.elapsed() < double_click_time()) {
			return;
		}
		self.close(Kind::Panel);
		self.panel_closed_at = Some(Instant::now());
	}

	pub fn close(&mut self, kind: Kind) {
		match kind {
			Kind::Main => self.main = None,
			Kind::Panel => self.panel = None,
		}
	}

	pub fn send_info(&self, kind: Kind, json: &str) {
		if let Some(open) = self.get(kind) {
			let _ = open.webview.evaluate_script(&format!("window.__info&&window.__info({json})"));
		}
	}

	pub fn drag(&self, kind: Kind) {
		if let Some(open) = self.get(kind) {
			let _ = open.window.drag_window();
		}
	}

	pub fn minimize(&self, kind: Kind) {
		if let Some(open) = self.get(kind) {
			open.window.set_minimized(true);
		}
	}

	pub fn toggle_maximize(&self, kind: Kind) {
		if let (Kind::Main, Some(open)) = (kind, self.get(kind)) {
			open.window.set_maximized(!open.window.is_maximized());
		}
	}
}
