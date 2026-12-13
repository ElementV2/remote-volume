// The WebSocket protocol, identical to server.js of the Electron version.
//
// Compatibility contract with the Bitfocus Companion module (companion-module-uts-remotevolume):
//   - it sends setVolume, increaseVolume, decreaseVolume, mute, unmute, toggleMute and getState;
//   - it treats ANY message with a top-level `volume`, `muted` or `outputDevice` key as master state.
// So only master-state messages carry those keys at the top level; per-app data travels under
// `apps`, and errors under `{action, response: {error}}`.
//
// Kept free of Windows and networking so it can be tested with a fake backend.

use crate::apps::{self, App, Session, Target};
use crate::audio::Master;
use serde_json::{Map, Value, json};

pub trait Backend {
	fn reset(&mut self) -> Result<(), String>;
	fn master(&mut self) -> Result<Master, String>;
	fn set_volume(&mut self, value: u32) -> Result<(), String>;
	fn set_muted(&mut self, muted: bool) -> Result<(), String>;
	fn sessions(&mut self) -> Result<Vec<Session>, String>;
	fn set_sessions_volume(&mut self, pids: &[u32], value: u32) -> Result<usize, String>;
	fn set_sessions_muted(&mut self, pids: &[u32], muted: bool) -> Result<usize, String>;
}

/// Which state an action changed, so it can be pushed to every client afterwards.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Refresh {
	pub master: bool,
	pub apps: bool,
}

impl std::ops::BitOrAssign for Refresh {
	fn bitor_assign(&mut self, other: Self) {
		self.master |= other.master;
		self.apps |= other.apps;
	}
}

pub struct Handled {
	/// Messages for the client that sent the request.
	pub replies: Vec<String>,
	pub refresh: Refresh,
	/// An unexpected failure worth logging (bad requests are not logged).
	pub failure: Option<String>,
}

struct ActionError {
	message: String,
	/// Caused by the request (bad value, unknown app), not by the system.
	client: bool,
}

impl From<String> for ActionError {
	fn from(message: String) -> Self {
		Self { message, client: false }
	}
}

fn client_error(message: impl Into<String>) -> ActionError {
	ActionError { message: message.into(), client: true }
}

fn clamp(value: f64) -> u32 {
	value.round().clamp(0.0, 100.0) as u32
}

/// `value` as a number in [min, max]: a JSON number or a numeric string, like `Number()` in JS.
fn number(message: &Value, action: &str, min: i32, max: i32) -> Result<f64, ActionError> {
	let n = match message.get("value") {
		Some(Value::Number(n)) => n.as_f64(),
		Some(Value::String(s)) if !s.trim().is_empty() => s.trim().parse::<f64>().ok(),
		_ => None,
	};
	match n {
		Some(n) if n.is_finite() && n >= min as f64 && n <= max as f64 => Ok(n),
		_ => Err(client_error(format!("Invalid value for {action}. Must be between {min} and {max}."))),
	}
}

fn target(message: &Value) -> Result<Target, ActionError> {
	let pid = match message.get("pid") {
		Some(Value::Number(n)) => n.as_f64(),
		Some(Value::String(s)) if !s.is_empty() => {
			let t = s.trim();
			if t.is_empty() { Some(0.0) } else { t.parse::<f64>().ok() }
		}
		_ => None,
	}
	.filter(|n| n.is_finite() && n.fract() == 0.0);
	if let Some(pid) = pid {
		return Ok(Target::Pid(pid as i64));
	}
	match message.get("app").and_then(Value::as_str) {
		Some(app) if !app.trim().is_empty() => Ok(Target::App(app.to_string())),
		_ => Err(client_error("Missing \"app\" (process name) or \"pid\"")),
	}
}

pub struct Protocol<B: Backend> {
	pub backend: B,
	// What all clients were last told, so refreshes and polls only send changes.
	last_volume: Option<u32>,
	last_muted: Option<bool>,
	last_device: Option<String>,
	last_apps: Option<String>,
}

impl<B: Backend> Protocol<B> {
	pub fn new(backend: B) -> Self {
		Self { backend, last_volume: None, last_muted: None, last_device: None, last_apps: None }
	}

	/// Forget what clients were told, so the next refresh sends the full state.
	pub fn forget(&mut self) {
		self.last_volume = None;
		self.last_muted = None;
		self.last_device = None;
		self.last_apps = None;
	}

	fn apps(&mut self) -> Result<Vec<App>, String> {
		Ok(apps::group(&self.backend.sessions()?))
	}

	fn resolve(&mut self, target: &Target) -> Result<App, ActionError> {
		let apps = self.apps()?;
		match apps::find(&apps, target) {
			Some(app) => Ok(app.clone()),
			None => Err(client_error(match target {
				Target::Pid(pid) => format!("No app with an audio session matches process {pid}"),
				Target::App(name) => format!("No app with an audio session matches \"{name}\""),
			})),
		}
	}

	fn set_app_volume(&mut self, app: &App, value: f64) -> Result<(), ActionError> {
		self.backend.set_sessions_volume(&app.pids, clamp(value))?;
		Ok(())
	}

	/// Messages a client gets as soon as it connects: the master state, then the app list.
	pub fn initial(&mut self) -> (Vec<String>, Vec<String>) {
		let mut out = Vec::new();
		let mut errors = Vec::new();
		match self.backend.master() {
			Ok(m) => out.push(json!(m).to_string()),
			Err(e) => errors.push(format!("Failed to read state for new client: {e}")),
		}
		match self.apps() {
			Ok(apps) => out.push(json!({ "apps": apps }).to_string()),
			Err(e) => errors.push(format!("apps: {e}")),
		}
		(out, errors)
	}

	pub fn handle(&mut self, raw: &str) -> Handled {
		let message: Value = match serde_json::from_str(raw) {
			Ok(v) => v,
			Err(_) => {
				return Handled {
					replies: vec![json!({ "error": "Failed to process message" }).to_string()],
					refresh: Refresh::default(),
					failure: Some("Received a message that is not valid JSON".into()),
				};
			}
		};
		let action_value = message.get("action").cloned();
		let action = action_value.as_ref().and_then(Value::as_str).unwrap_or("").to_string();
		let mut replies = Vec::new();
		let master = Refresh { master: true, apps: false };
		let app = Refresh { master: false, apps: true };

		let result: Result<Refresh, ActionError> = (|| match action.as_str() {
			// --- master volume (used by Companion) ---
			"setVolume" => {
				let n = number(&message, &action, 0, 100)?;
				self.backend.set_volume(clamp(n))?;
				Ok(master)
			}
			"increaseVolume" | "decreaseVolume" => {
				let n = number(&message, &action, 1, 99)?;
				let current = self.backend.master()?.volume as f64;
				let next = if action == "increaseVolume" { current + n } else { current - n };
				self.backend.set_volume(clamp(next))?;
				Ok(master)
			}
			"mute" => {
				self.backend.set_muted(true)?;
				Ok(master)
			}
			"unmute" => {
				self.backend.set_muted(false)?;
				Ok(master)
			}
			"toggleMute" => {
				let muted = self.backend.master()?.muted;
				self.backend.set_muted(!muted)?;
				Ok(master)
			}
			"getState" => {
				replies.push(json!(self.backend.master()?).to_string());
				Ok(Refresh::default())
			}
			"isMuted" => {
				replies.push(json!({ "muted": self.backend.master()?.muted }).to_string());
				Ok(Refresh::default())
			}

			// --- per-application volume ---
			"getApps" => {
				replies.push(json!({ "apps": self.apps()? }).to_string());
				Ok(Refresh::default())
			}
			"setAppVolume" => {
				let t = target(&message)?;
				let n = number(&message, &action, 0, 100)?;
				let a = self.resolve(&t)?;
				self.set_app_volume(&a, n)?;
				Ok(app)
			}
			"increaseAppVolume" | "decreaseAppVolume" => {
				let t = target(&message)?;
				let n = number(&message, &action, 1, 99)?;
				let a = self.resolve(&t)?;
				let next = if action == "increaseAppVolume" { a.volume as f64 + n } else { a.volume as f64 - n };
				self.set_app_volume(&a, next)?;
				Ok(app)
			}
			"muteApp" | "unmuteApp" | "toggleAppMute" => {
				let t = target(&message)?;
				let a = self.resolve(&t)?;
				let muted = match action.as_str() {
					"muteApp" => true,
					"unmuteApp" => false,
					_ => !a.muted,
				};
				self.backend.set_sessions_muted(&a.pids, muted)?;
				Ok(app)
			}
			_ => Err(ActionError { message: "Invalid action".into(), client: true }),
		})();

		match result {
			Ok(refresh) => Handled { replies, refresh, failure: None },
			Err(error) => {
				let mut reply = Map::new();
				if let Some(a) = action_value {
					reply.insert("action".into(), a);
				}
				reply.insert("response".into(), json!({ "error": error.message }));
				replies.push(Value::Object(reply).to_string());
				let failure = if action.is_empty() || error.message == "Invalid action" {
					Some(format!("Invalid action received from client: {action}"))
				} else if error.client {
					None
				} else {
					Some(format!("Error handling {action}: {}", error.message))
				};
				Handled { replies, refresh: Refresh::default(), failure }
			}
		}
	}

	/// The master fields that changed since clients were last told, as one message.
	pub fn refresh_master(&mut self) -> Result<Option<String>, String> {
		let m = self.backend.master()?;
		let mut changed = Map::new();
		if self.last_volume != Some(m.volume) {
			changed.insert("volume".into(), json!(m.volume));
			self.last_volume = Some(m.volume);
		}
		if self.last_muted != Some(m.muted) {
			changed.insert("muted".into(), json!(m.muted));
			self.last_muted = Some(m.muted);
		}
		if self.last_device.as_deref() != Some(m.output_device.as_str()) {
			changed.insert("outputDevice".into(), json!(m.output_device));
			self.last_device = Some(m.output_device);
		}
		Ok((!changed.is_empty()).then(|| Value::Object(changed).to_string()))
	}

	/// The app list, if it changed since clients were last told.
	pub fn refresh_apps(&mut self) -> Result<Option<String>, String> {
		let apps = self.apps()?;
		let json = serde_json::to_string(&apps).unwrap_or_default();
		if self.last_apps.as_deref() == Some(json.as_str()) {
			return Ok(None);
		}
		self.last_apps = Some(json);
		Ok(Some(json!({ "apps": apps }).to_string()))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fake {
		master: Master,
		sessions: Vec<Session>,
	}

	impl Backend for Fake {
		fn reset(&mut self) -> Result<(), String> {
			Ok(())
		}
		fn master(&mut self) -> Result<Master, String> {
			Ok(self.master.clone())
		}
		fn set_volume(&mut self, v: u32) -> Result<(), String> {
			self.master.volume = v;
			Ok(())
		}
		fn set_muted(&mut self, m: bool) -> Result<(), String> {
			self.master.muted = m;
			Ok(())
		}
		fn sessions(&mut self) -> Result<Vec<Session>, String> {
			Ok(self.sessions.clone())
		}
		fn set_sessions_volume(&mut self, pids: &[u32], v: u32) -> Result<usize, String> {
			let mut n = 0;
			for s in self.sessions.iter_mut().filter(|s| pids.contains(&s.pid)) {
				s.volume = v;
				n += 1;
			}
			Ok(n)
		}
		fn set_sessions_muted(&mut self, pids: &[u32], m: bool) -> Result<usize, String> {
			let mut n = 0;
			for s in self.sessions.iter_mut().filter(|s| pids.contains(&s.pid)) {
				s.muted = m;
				n += 1;
			}
			Ok(n)
		}
	}

	fn protocol() -> Protocol<Fake> {
		let s = |pid, name: &str, title: &str, volume, active| Session {
			pid,
			name: name.into(),
			title: title.into(),
			volume,
			muted: false,
			active,
		};
		Protocol::new(Fake {
			master: Master { volume: 40, muted: false, output_device: "Speakers".into() },
			sessions: vec![
				s(10, "Spotify", "Spotify", 80, true),
				s(11, "chrome", "Google Chrome", 100, true),
				s(12, "chrome", "Google Chrome", 50, false),
			],
		})
	}

	fn reply(p: &mut Protocol<Fake>, raw: &str) -> Value {
		let h = p.handle(raw);
		serde_json::from_str(h.replies.last().expect("a reply")).unwrap()
	}

	#[test]
	fn get_state_sends_master_fields_only() {
		let mut p = protocol();
		assert_eq!(reply(&mut p, r#"{"action":"getState"}"#), json!({"volume":40,"muted":false,"outputDevice":"Speakers"}));
		assert_eq!(reply(&mut p, r#"{"action":"isMuted"}"#), json!({"muted":false}));
	}

	#[test]
	fn master_actions_change_volume_and_ask_for_a_master_refresh() {
		let mut p = protocol();
		let h = p.handle(r#"{"action":"setVolume","value":"55"}"#);
		assert!(h.replies.is_empty());
		assert_eq!(h.refresh, Refresh { master: true, apps: false });
		assert_eq!(p.backend.master.volume, 55);
		p.handle(r#"{"action":"increaseVolume","value":60}"#);
		assert_eq!(p.backend.master.volume, 100);
		p.handle(r#"{"action":"decreaseVolume","value":10}"#);
		assert_eq!(p.backend.master.volume, 90);
		p.handle(r#"{"action":"toggleMute"}"#);
		assert!(p.backend.master.muted);
		p.handle(r#"{"action":"unmute"}"#);
		assert!(!p.backend.master.muted);
	}

	#[test]
	fn errors_use_the_same_shape_and_text_as_the_electron_version() {
		let mut p = protocol();
		assert_eq!(
			reply(&mut p, r#"{"action":"setVolume","value":101}"#),
			json!({"action":"setVolume","response":{"error":"Invalid value for setVolume. Must be between 0 and 100."}})
		);
		assert_eq!(
			reply(&mut p, r#"{"action":"increaseVolume","value":0}"#),
			json!({"action":"increaseVolume","response":{"error":"Invalid value for increaseVolume. Must be between 1 and 99."}})
		);
		assert_eq!(reply(&mut p, r#"{"action":"nope"}"#), json!({"action":"nope","response":{"error":"Invalid action"}}));
		assert_eq!(reply(&mut p, r#"{"foo":1}"#), json!({"response":{"error":"Invalid action"}}));
		assert_eq!(reply(&mut p, "not json"), json!({"error":"Failed to process message"}));
		assert_eq!(
			reply(&mut p, r#"{"action":"muteApp","app":"discord"}"#),
			json!({"action":"muteApp","response":{"error":"No app with an audio session matches \"discord\""}})
		);
		assert_eq!(
			reply(&mut p, r#"{"action":"muteApp","pid":999}"#),
			json!({"action":"muteApp","response":{"error":"No app with an audio session matches process 999"}})
		);
		assert_eq!(
			reply(&mut p, r#"{"action":"muteApp"}"#),
			json!({"action":"muteApp","response":{"error":"Missing \"app\" (process name) or \"pid\""}})
		);
	}

	#[test]
	fn app_actions_apply_to_every_session_of_the_app() {
		let mut p = protocol();
		let h = p.handle(r#"{"action":"setAppVolume","app":"Google Chrome","value":30}"#);
		assert_eq!(h.refresh, Refresh { master: false, apps: true });
		assert!(p.backend.sessions.iter().filter(|s| s.name == "chrome").all(|s| s.volume == 30));
		p.handle(r#"{"action":"increaseAppVolume","app":"chrome.exe","value":5}"#);
		assert!(p.backend.sessions.iter().filter(|s| s.name == "chrome").all(|s| s.volume == 35));
		p.handle(r#"{"action":"toggleAppMute","pid":"10"}"#);
		assert!(p.backend.sessions[0].muted);
		p.handle(r#"{"action":"toggleAppMute","app":"spotify"}"#);
		assert!(!p.backend.sessions[0].muted);
		let apps = reply(&mut p, r#"{"action":"getApps"}"#);
		assert_eq!(apps["apps"][0], json!({"name":"chrome","title":"Google Chrome","pids":[11,12],"volume":35,"muted":false,"active":true}));
		assert!(apps.get("volume").is_none());
	}

	#[test]
	fn refreshes_only_send_what_changed() {
		let mut p = protocol();
		let first: Value = serde_json::from_str(&p.refresh_master().unwrap().unwrap()).unwrap();
		assert_eq!(first, json!({"volume":40,"muted":false,"outputDevice":"Speakers"}));
		assert_eq!(p.refresh_master().unwrap(), None);
		p.backend.master.volume = 41;
		assert_eq!(p.refresh_master().unwrap().unwrap(), r#"{"volume":41}"#);
		assert!(p.refresh_apps().unwrap().is_some());
		assert!(p.refresh_apps().unwrap().is_none());
		p.forget();
		assert!(p.refresh_apps().unwrap().is_some());
	}
}
