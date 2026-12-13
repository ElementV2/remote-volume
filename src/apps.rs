// Groups raw audio sessions into apps and resolves the app a request refers to.
// Same rules as apps.js in the Electron version, so clients see identical data.

use serde::Serialize;

/// One audio session on one output device.
#[derive(Clone, Debug)]
pub struct Session {
	pub pid: u32,
	pub name: String,
	pub title: String,
	pub volume: u32,
	pub muted: bool,
	pub active: bool,
}

/// What clients receive under `apps`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct App {
	pub name: String,
	pub title: String,
	pub pids: Vec<u32>,
	pub volume: u32,
	pub muted: bool,
	pub active: bool,
}

pub enum Target {
	App(String),
	Pid(i64),
}

/// Lowercased, without a trailing ".exe": "Spotify.exe", "spotify" and "SPOTIFY" all match.
pub fn normalize(name: &str) -> String {
	let n = name.trim().to_lowercase();
	match n.strip_suffix(".exe") {
		Some(s) => s.to_string(),
		None => n,
	}
}

/// One entry per process name. An app's volume is its loudest session; it is muted only if all are.
pub fn group(sessions: &[Session]) -> Vec<App> {
	let mut groups: Vec<(String, App)> = Vec::new();
	for s in sessions {
		let key = normalize(&s.name);
		let index = match groups.iter().position(|(k, _)| *k == key) {
			Some(i) => i,
			None => {
				let title = if s.title.is_empty() { s.name.clone() } else { s.title.clone() };
				groups.push((
					key,
					App { name: s.name.clone(), title, pids: Vec::new(), volume: 0, muted: true, active: false },
				));
				groups.len() - 1
			}
		};
		let app = &mut groups[index].1;
		if !app.pids.contains(&s.pid) {
			app.pids.push(s.pid);
		}
		app.volume = app.volume.max(s.volume);
		app.muted &= s.muted;
		app.active |= s.active;
	}
	let mut apps: Vec<App> = groups.into_iter().map(|(_, a)| a).collect();
	apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name)));
	apps
}

/// `pid` matches any process of the app; `app` matches the process name, then the display title.
pub fn find<'a>(apps: &'a [App], target: &Target) -> Option<&'a App> {
	match target {
		Target::Pid(pid) => {
			let pid = u32::try_from(*pid).ok()?;
			apps.iter().find(|a| a.pids.contains(&pid))
		}
		Target::App(name) => {
			let wanted = normalize(name);
			apps.iter()
				.find(|a| normalize(&a.name) == wanted)
				.or_else(|| apps.iter().find(|a| normalize(&a.title) == wanted))
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn s(pid: u32, name: &str, title: &str, volume: u32, muted: bool, active: bool) -> Session {
		Session { pid, name: name.into(), title: title.into(), volume, muted, active }
	}

	#[test]
	fn groups_sessions_by_process_name() {
		let apps = group(&[
			s(11, "chrome", "Google Chrome", 100, false, true),
			s(10, "Spotify", "Spotify", 80, false, true),
			s(12, "chrome", "Google Chrome", 50, true, false),
		]);
		assert_eq!(apps.len(), 2);
		assert_eq!(apps[0].name, "chrome");
		assert_eq!(apps[0].pids, vec![11, 12]);
		assert_eq!(apps[0].volume, 100);
		assert!(!apps[0].muted);
		assert_eq!(apps[1].name, "Spotify");
	}

	#[test]
	fn finds_by_name_title_or_pid() {
		let apps = group(&[s(10, "Spotify", "Spotify", 80, false, true), s(11, "chrome", "Google Chrome", 100, false, true)]);
		assert_eq!(find(&apps, &Target::App("SPOTIFY.exe".into())).unwrap().name, "Spotify");
		assert_eq!(find(&apps, &Target::App("google chrome".into())).unwrap().name, "chrome");
		assert_eq!(find(&apps, &Target::Pid(11)).unwrap().name, "chrome");
		assert!(find(&apps, &Target::Pid(-1)).is_none());
		assert!(find(&apps, &Target::App("discord".into())).is_none());
	}
}
