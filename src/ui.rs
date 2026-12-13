// The tray panel: a small WebView2 page (src/ui.html) in a frameless window above the tray icon,
// like the Windows sound flyout. It exists only while open; closing it destroys the WebView2, so
// the app falls back to a few MB. It shows what an agent needs: the address to give Companion,
// who is connected, the firewall state and "start with Windows". Everything it shows comes from
// here over IPC.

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
const WIDTH: f64 = 320.0;
/// A tray click that arrives this soon after the panel closed is the click that closed it.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

pub enum UserEvent {
	Tray(TrayIconEvent),
	Menu(MenuEvent),
	/// A second launch of the app.
	Show,
	Ipc(String),
}

struct Open {
	// Dropped first: the page before its window.
	webview: WebView,
	window: Window,
}

pub struct Panel {
	proxy: EventLoopProxy<UserEvent>,
	context: WebContext,
	open: Option<Open>,
	anchor: Option<Rect>,
	opened_at: Option<Instant>,
	closed_at: Option<Instant>,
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

impl Panel {
	pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
		Self {
			proxy,
			context: WebContext::new(Some(config::dir().join("webview"))),
			open: None,
			anchor: None,
			opened_at: None,
			closed_at: None,
		}
	}

	pub fn is(&self, id: WindowId) -> bool {
		self.open.as_ref().is_some_and(|o| o.window.id() == id)
	}

	/// A click on the tray icon. A double click is not a separate gesture: its second click
	/// (and the focus it takes from the panel) is ignored, so the panel just stays open.
	pub fn toggle(&mut self, target: &EventLoopWindowTarget<UserEvent>, anchor: Option<Rect>) {
		if let Some(open) = &self.open {
			if self.opened_at.is_some_and(|t| t.elapsed() < double_click_time()) {
				open.window.set_focus();
			} else {
				self.close();
			}
			return;
		}
		if self.closed_at.is_some_and(|t| t.elapsed() < REOPEN_GUARD) {
			return;
		}
		self.show(target, anchor);
	}

	/// Opens the panel (or brings it forward), above the tray icon.
	pub fn show(&mut self, target: &EventLoopWindowTarget<UserEvent>, anchor: Option<Rect>) {
		if let Some(open) = &self.open {
			open.window.set_focus();
			return;
		}
		let window = match WindowBuilder::new()
			.with_title("Remote Volume")
			.with_inner_size(LogicalSize::new(WIDTH, 300.0))
			.with_decorations(false)
			.with_undecorated_shadow(true)
			.with_resizable(false)
			.with_always_on_top(true)
			.with_skip_taskbar(true)
			.with_visible(false)
			.with_window_icon(Icon::from_resource(1, None).ok())
			.build(target)
		{
			Ok(w) => w,
			Err(e) => {
				error!("Cannot create the panel: {e}");
				return;
			}
		};
		round_corners(&window);
		let proxy = self.proxy.clone();
		let background = if dark_mode() { (30, 30, 32, 255) } else { (255, 255, 255, 255) };
		let webview = match WebViewBuilder::new_with_web_context(&mut self.context)
			.with_html(HTML)
			.with_initialization_script(format!("window.__RV={{version:'{}'}};", env!("CARGO_PKG_VERSION")))
			.with_background_color(background)
			.with_devtools(cfg!(debug_assertions))
			.with_ipc_handler(move |request| {
				let _ = proxy.send_event(UserEvent::Ipc(request.into_body()));
			})
			.build(&window)
		{
			Ok(w) => w,
			Err(e) => {
				error!("Cannot create the panel page (is WebView2 installed?): {e}");
				return;
			}
		};
		self.anchor = anchor;
		self.open = Some(Open { webview, window });
		self.opened_at = Some(Instant::now());
		self.place();
		if let Some(open) = &self.open {
			open.window.set_visible(true);
			open.window.set_focus();
		}
	}

	/// Above the tray icon (below it when the taskbar is at the top), kept on its screen.
	/// Without an icon position, in the bottom-right corner.
	fn place(&self) {
		let Some(open) = &self.open else { return };
		let size = open.window.outer_size();
		let (w, h) = (size.width as f64, size.height as f64);
		let gap = 10.0 * open.window.scale_factor();
		let (mx, my, mw, mh) = match open.window.current_monitor() {
			Some(m) => (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64),
			None => (0.0, 0.0, 1920.0, 1080.0),
		};
		let (x, y) = match &self.anchor {
			Some(anchor) => {
				let center = anchor.position.x + anchor.size.width as f64 / 2.0;
				let x = (center - w / 2.0).clamp(mx + gap, (mx + mw - w - gap).max(mx + gap));
				let y = if anchor.position.y < my + mh / 2.0 {
					anchor.position.y + anchor.size.height as f64 + gap
				} else {
					anchor.position.y - h - gap
				};
				(x, y)
			}
			None => (mx + mw - w - gap, my + mh - h - 60.0 * open.window.scale_factor()),
		};
		open.window.set_outer_position(PhysicalPosition::new(x, y.max(my)));
	}

	/// The page reports its height so the panel fits its content.
	pub fn set_height(&mut self, height: f64) {
		if !(100.0..=1200.0).contains(&height) {
			return;
		}
		if let Some(open) = &self.open {
			open.window.set_inner_size(LogicalSize::new(WIDTH, height));
		}
		self.place();
	}

	/// The panel behaves like a menu: it goes away as soon as something else is clicked.
	pub fn lost_focus(&mut self) {
		// The second click of a double click on the tray icon takes the focus: not a click elsewhere.
		if self.opened_at.is_some_and(|t| t.elapsed() < double_click_time()) {
			return;
		}
		self.close();
		self.closed_at = Some(Instant::now());
	}

	pub fn close(&mut self) {
		self.open = None;
	}

	pub fn send_info(&self, json: &str) {
		if let Some(open) = &self.open {
			let _ = open.webview.evaluate_script(&format!("window.__info&&window.__info({json})"));
		}
	}
}
