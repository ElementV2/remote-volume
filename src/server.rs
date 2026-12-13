// The audio worker thread (owns COM and the protocol state, runs requests one at a time)
// and the WebSocket server (one async task per client).

use crate::apps::Session;
use crate::audio::{Audio, Master};
use crate::config::Config;
use crate::protocol::{Backend, Protocol, Refresh};
use crate::watch::{Change, Watcher};
use crate::{debug, error, info, warn};
use futures_util::{SinkExt, StreamExt};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

pub type Reply = mpsc::UnboundedSender<String>;

pub enum WorkerRequest {
	Connect(String, Reply),
	Message(String, Reply, String),
	/// Windows reported a change (see watch.rs).
	Changed(Change),
}

// Clients are pinged this often; one that hasn't answered by the next ping is dropped.
const HEARTBEAT: Duration = Duration::from_secs(30);
const FIRST_PING: Duration = Duration::from_secs(1);
// The worker wakes at least this often; a longer gap in wall-clock time means the system slept.
const TICK: Duration = Duration::from_secs(1);
const WAKE_GAP: Duration = Duration::from_secs(10);
// Right after a resume the audio devices may not be back yet, so the first reads can fail.
const RECOVERY_ATTEMPTS: u32 = 5;
const RECOVERY_RETRY: Duration = Duration::from_secs(2);
// Notifications that arrive this close together are handled as one refresh.
const COALESCE: Duration = Duration::from_millis(25);
// With notifications on, the state is still re-read this often, in case one was missed.
const SAFETY_POLL: Duration = Duration::from_secs(5);

/// Core Audio with one retry on a fresh device enumerator: the old one goes stale when the
/// audio service restarts or devices are re-created (e.g. after sleep).
struct Retrying(Audio, u64);

impl Retrying {
	fn call<T>(&mut self, f: impl Fn(&mut Audio) -> windows::core::Result<T>) -> Result<T, String> {
		match f(&mut self.0) {
			Ok(v) => Ok(v),
			Err(_) => {
				self.0.reset().map_err(|e| e.message())?;
				self.1 += 1; // a new enumerator: the notifications must be registered again
				f(&mut self.0).map_err(|e| e.message())
			}
		}
	}
}

impl Backend for Retrying {
	fn reset(&mut self) -> Result<(), String> {
		self.1 += 1;
		self.0.reset().map_err(|e| e.message())
	}
	fn master(&mut self) -> Result<Master, String> {
		self.call(|a| a.master())
	}
	fn set_volume(&mut self, value: u32) -> Result<(), String> {
		self.call(|a| a.set_volume(value))
	}
	fn set_muted(&mut self, muted: bool) -> Result<(), String> {
		self.call(|a| a.set_muted(muted))
	}
	fn sessions(&mut self) -> Result<Vec<Session>, String> {
		self.call(|a| a.sessions())
	}
	fn set_sessions_volume(&mut self, pids: &[u32], value: u32) -> Result<usize, String> {
		self.call(|a| a.set_sessions_volume(pids, value))
	}
	fn set_sessions_muted(&mut self, pids: &[u32], muted: bool) -> Result<usize, String> {
		self.call(|a| a.set_sessions_muted(pids, muted))
	}
}

struct Worker {
	protocol: Protocol<Retrying>,
	broadcast: broadcast::Sender<Arc<str>>,
	/// A recurring failure (e.g. on every poll) is only logged when its message changes.
	errors: HashMap<&'static str, String>,
	watcher: Watcher,
	/// The backend generation the watcher was wired for.
	wired: u64,
	pending: Change,
	due: Option<Instant>,
}

impl Worker {
	fn send_all(&self, message: String) {
		debug!("-> all: {message}");
		let _ = self.broadcast.send(message.into());
	}

	fn log_once(&mut self, source: &'static str, message: String) {
		if self.errors.get(source) != Some(&message) {
			error!("{source}: {message}");
			self.errors.insert(source, message);
		}
	}

	fn worked(&mut self, source: &'static str) {
		if self.errors.remove(source).is_some() {
			info!("{source}: reading works again");
		}
	}

	fn handle(&mut self, request: WorkerRequest) -> Refresh {
		match request {
			WorkerRequest::Connect(label, reply) => {
				let (messages, errors) = self.protocol.initial();
				for e in errors {
					error!("{e}");
				}
				for m in messages {
					debug!("-> {label}: {m}");
					let _ = reply.send(m);
				}
				Refresh::default()
			}
			WorkerRequest::Message(label, reply, raw) => {
				debug!("<- {label}: {raw}");
				let started = Instant::now();
				let handled = self.protocol.handle(&raw);
				if let Some(f) = handled.failure {
					error!("{f}");
				}
				for m in handled.replies {
					debug!("-> {label}: {m}");
					let _ = reply.send(m);
				}
				debug!("handled in {} µs", started.elapsed().as_micros());
				handled.refresh
			}
			WorkerRequest::Changed(change) => {
				self.pending |= change;
				self.due.get_or_insert_with(|| Instant::now() + COALESCE);
				Refresh::default()
			}
		}
	}

	/// Pushes the state an action changed to every client.
	fn refresh(&mut self, refresh: Refresh) {
		if refresh.master {
			match self.protocol.refresh_master() {
				Ok(Some(m)) => self.send_all(m),
				Ok(None) => {}
				Err(e) => error!("Error refreshing state: {e}"),
			}
		}
		if refresh.apps {
			match self.protocol.refresh_apps() {
				Ok(Some(m)) => self.send_all(m),
				Ok(None) => {}
				Err(e) => error!("Error refreshing apps: {e}"),
			}
		}
	}

	/// Reads the state and sends what changed. Returns whether both reads worked.
	fn poll(&mut self) -> bool {
		self.poll_apps_changed().0
	}

	/// Like poll, and also says whether the app list changed.
	fn poll_apps_changed(&mut self) -> (bool, bool) {
		let mut ok = true;
		let mut apps_changed = false;
		match self.protocol.refresh_master() {
			Ok(m) => {
				self.worked("master");
				if let Some(m) = m {
					self.send_all(m);
				}
			}
			Err(e) => {
				ok = false;
				self.log_once("master", e);
			}
		}
		match self.protocol.refresh_apps() {
			Ok(m) => {
				self.worked("apps");
				if let Some(m) = m {
					apps_changed = true;
					self.send_all(m);
				}
			}
			Err(e) => {
				ok = false;
				self.log_once("apps", e);
			}
		}
		(ok, apps_changed)
	}

	/// Registers the notifications on the current devices and sessions.
	fn rewire(&mut self) {
		self.watcher.wire(self.protocol.backend.0.enumerator());
		self.wired = self.protocol.backend.1;
	}

	/// Handles the notifications collected during the last COALESCE window.
	fn apply_changes(&mut self) {
		let change = std::mem::take(&mut self.pending);
		self.due = None;
		debug!("Change notified: {change:?}");
		if change.rewire && self.watcher.active() {
			self.rewire();
		}
		self.refresh(Refresh { master: change.master, apps: change.apps });
	}

	/// After the system slept: a fresh audio backend and the full state sent to every client.
	fn recover(&mut self, reason: &str) {
		info!("Recovering after {reason}");
		if let Err(e) = self.protocol.backend.reset() {
			error!("Failed to reset the audio backend: {e}");
		}
		self.protocol.forget();
		self.errors.clear();
		if self.watcher.active() {
			self.rewire();
		}
		for attempt in 1..=RECOVERY_ATTEMPTS {
			if self.poll() {
				info!("Recovery complete (attempt {attempt}).");
				return;
			}
			std::thread::sleep(RECOVERY_RETRY);
		}
		error!("Audio state is still unreadable; polling and actions will keep trying.");
	}

	fn run(mut self, requests: Receiver<WorkerRequest>, config: Arc<Mutex<Config>>) {
		let mut next_poll = Instant::now() + SAFETY_POLL;
		let mut last_tick = SystemTime::now();
		loop {
			// "Suivre les changements faits sur ce PC": Windows notifications plus a slow safety poll.
			let follow = config.lock().unwrap().polling.enabled;
			if follow && !self.watcher.active() {
				self.rewire();
				self.poll();
				info!("Following changes made on this PC (Windows notifications)");
			} else if !follow && self.watcher.active() {
				self.watcher.unwire();
				info!("No longer following changes made on this PC");
			}
			if self.watcher.active() && self.wired != self.protocol.backend.1 {
				self.rewire(); // the backend was reset after an error
			}

			let now = Instant::now();
			let mut wait = TICK;
			if follow {
				wait = wait.min(next_poll.saturating_duration_since(now));
			}
			if let Some(due) = self.due {
				wait = wait.min(due.saturating_duration_since(now));
			}
			match requests.recv_timeout(wait) {
				Ok(request) => {
					// Actions run one at a time, in order. The refresh waits until no more are queued,
					// so each step of a fast rotary turn isn't followed by a full app list read.
					let mut refresh = self.handle(request);
					while let Ok(next) = requests.try_recv() {
						refresh |= self.handle(next);
					}
					self.refresh(refresh);
				}
				Err(RecvTimeoutError::Timeout) => {}
				Err(RecvTimeoutError::Disconnected) => return,
			}
			let now = SystemTime::now();
			let gap = now.duration_since(last_tick).unwrap_or_default();
			last_tick = now;
			if gap > WAKE_GAP {
				self.recover(&format!("a {} s pause (system sleep?)", gap.as_secs()));
				last_tick = SystemTime::now();
				next_poll = Instant::now() + SAFETY_POLL;
				continue;
			}
			if self.due.is_some_and(|due| Instant::now() >= due) {
				self.apply_changes();
			}
			if follow && Instant::now() >= next_poll {
				let (_, apps_changed) = self.poll_apps_changed();
				if apps_changed {
					debug!("Safety poll found a change the notifications missed");
					self.rewire();
				}
				next_poll = Instant::now() + SAFETY_POLL;
			}
		}
	}
}

/// Starts the worker thread. Audio is opened there because COM objects belong to their thread.
pub fn start_worker(requests: Receiver<WorkerRequest>, broadcast: broadcast::Sender<Arc<str>>, config: Arc<Mutex<Config>>) {
	std::thread::Builder::new()
		.name("audio".into())
		.spawn(move || {
			unsafe {
				let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
			}
			let audio = loop {
				match Audio::new() {
					Ok(a) => break a,
					Err(e) => {
						error!("Cannot open Windows audio, retrying: {}", e.message());
						std::thread::sleep(RECOVERY_RETRY);
					}
				}
			};
			let worker = Worker {
				protocol: Protocol::new(Retrying(audio, 0)),
				broadcast,
				errors: HashMap::new(),
				watcher: Watcher::new(),
				wired: 0,
				pending: Change::default(),
				due: None,
			};
			worker.run(requests, config);
		})
		.expect("audio thread");
}

/// The clients connected right now, for the tray and the window. The window's own connection
/// (path `/ui`) is not a client: it is neither listed nor counted.
#[derive(Default)]
pub struct Clients {
	next: AtomicU64,
	map: Mutex<BTreeMap<u64, ClientInfo>>,
}

#[derive(Clone)]
pub struct ClientInfo {
	pub address: String,
	pub since: Instant,
	/// Round trip of the last ping, in milliseconds.
	pub rtt_ms: Option<f64>,
}

impl Clients {
	pub fn count(&self) -> usize {
		self.map.lock().unwrap().len()
	}

	pub fn list(&self) -> Vec<ClientInfo> {
		self.map.lock().unwrap().values().cloned().collect()
	}

	fn add(&self, address: String) -> (u64, usize) {
		let id = self.next.fetch_add(1, Ordering::Relaxed);
		let mut map = self.map.lock().unwrap();
		map.insert(id, ClientInfo { address, since: Instant::now(), rtt_ms: None });
		(id, map.len())
	}

	fn remove(&self, id: u64) -> usize {
		let mut map = self.map.lock().unwrap();
		map.remove(&id);
		map.len()
	}

	fn set_rtt(&self, id: u64, rtt: Duration) {
		if let Some(c) = self.map.lock().unwrap().get_mut(&id) {
			c.rtt_ms = Some(rtt.as_secs_f64() * 1000.0);
		}
	}
}

pub async fn serve(
	listener: std::net::TcpListener,
	requests: Sender<WorkerRequest>,
	broadcast: broadcast::Sender<Arc<str>>,
	clients: Arc<Clients>,
) {
	let listener = TcpListener::from_std(listener).expect("listener");
	loop {
		let (stream, address) = match listener.accept().await {
			Ok(c) => c,
			Err(e) => {
				warn!("accept failed: {e}");
				continue;
			}
		};
		let _ = stream.set_nodelay(true);
		let requests = requests.clone();
		let updates = broadcast.subscribe();
		let clients = clients.clone();
		tokio::spawn(async move {
			let label = address.to_string();
			let is_ui = Arc::new(AtomicBool::new(false));
			let flag = is_ui.clone();
			let callback = move |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
				flag.store(request.uri().path() == "/ui" && address.ip().is_loopback(), Ordering::Relaxed);
				Ok(response)
			};
			let ws = match tokio_tungstenite::accept_hdr_async(stream, callback).await {
				Ok(ws) => ws,
				Err(e) => {
					debug!("WebSocket handshake with {label} failed: {e}");
					return;
				}
			};
			if is_ui.load(Ordering::Relaxed) {
				debug!("Window connected: {label}");
				client(ws, label, requests, updates, None).await;
				return;
			}
			let (id, count) = clients.add(address.ip().to_string());
			info!("Client connected: {label} ({count} connected)");
			let reason = client(ws, label.clone(), requests, updates, Some((&clients, id))).await;
			let count = clients.remove(id);
			info!("Client disconnected: {label} ({reason}; {count} connected)");
		});
	}
}

async fn client(
	ws: tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
	label: String,
	requests: Sender<WorkerRequest>,
	mut updates: broadcast::Receiver<Arc<str>>,
	registry: Option<(&Clients, u64)>,
) -> String {
	let (mut sink, mut stream) = ws.split();
	let (reply, mut replies) = mpsc::unbounded_channel::<String>();
	if requests.send(WorkerRequest::Connect(label.clone(), reply.clone())).is_err() {
		return "server stopping".into();
	}
	// First ping after a second, so the window shows the latency right away.
	let mut heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + FIRST_PING, HEARTBEAT);
	let mut alive = true;
	let mut ping_sent: Option<Instant> = None;
	loop {
		tokio::select! {
			incoming = stream.next() => match incoming {
				Some(Ok(Message::Text(text))) => {
					let _ = requests.send(WorkerRequest::Message(label.clone(), reply.clone(), text.to_string()));
				}
				Some(Ok(Message::Binary(data))) => {
					let text = String::from_utf8_lossy(&data).into_owned();
					let _ = requests.send(WorkerRequest::Message(label.clone(), reply.clone(), text));
				}
				Some(Ok(Message::Pong(_))) => {
					alive = true;
					if let (Some(sent), Some((clients, id))) = (ping_sent.take(), registry) {
						clients.set_rtt(id, sent.elapsed());
					}
				}
				Some(Ok(Message::Close(frame))) => {
					return match frame {
						Some(f) => format!("code {}", u16::from(f.code)),
						None => "closed".into(),
					};
				}
				Some(Ok(_)) => {}
				Some(Err(e)) => return format!("error: {e}"),
				None => return "connection closed".into(),
			},
			Some(out) = replies.recv() => {
				if sink.send(Message::Text(out.into())).await.is_err() {
					return "send failed".into();
				}
			}
			update = updates.recv() => match update {
				Ok(out) => {
					if sink.send(Message::Text(out.as_ref().into())).await.is_err() {
						return "send failed".into();
					}
				}
				Err(broadcast::error::RecvError::Lagged(n)) => warn!("{label} missed {n} updates"),
				Err(broadcast::error::RecvError::Closed) => return "server stopping".into(),
			},
			_ = heartbeat.tick() => {
				if !alive {
					warn!("Client {label} did not answer the last ping; dropping the connection.");
					return "no answer to ping".into();
				}
				alive = false;
				ping_sent = Some(Instant::now());
				if sink.send(Message::Ping(Default::default())).await.is_err() {
					return "send failed".into();
				}
			}
		}
	}
}
