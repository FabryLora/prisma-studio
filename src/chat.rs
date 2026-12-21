pub mod art;
mod compose;
mod images;
mod twitch;
use crate::config::Target;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io::ErrorKind,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tungstenite::{client::IntoClientRequest, stream::MaybeTlsStream, Message};

pub struct Line {
    pub style: art::Style,
    pub source: String,
    pub user: String,
    pub text: String,
    pub time: String,
    id: Option<String>,
}
impl Line {
    pub fn matches_query(&self, query: &str) -> bool {
        if let Some(author) = query.strip_prefix('@') {
            return self.user.trim().to_lowercase() == author;
        }
        self.user.to_lowercase().contains(query)
            || self.style.display.to_lowercase().contains(query)
            || self.text.to_lowercase().contains(query)
    }
}
enum Event {
    Room(usize, String),
    KickBadges(usize, Vec<(u64, String)>),
    Status(usize, String),
    Message(usize, Line),
    Retry(usize, &'static str, Instant),
    Clear(usize, twitch::Removal),
}
pub struct Feed {
    index: usize,
    pub name: String,
    pub provider: String,
    pub room_id: String,
    pub selected: bool,
    pub badges: Vec<(u64, String)>,
    channel: String,
    token: String,
    pub status: String,
    pub retry_at: Option<Instant>,
    stop: Arc<AtomicBool>,
    recent: VecDeque<String>,
    ids: std::collections::HashSet<String>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Feed {
    fn remember(&mut self, id: String) -> bool {
        if !self.ids.insert(id.clone()) {
            return false;
        }
        self.recent.push_back(id);
        if self.recent.len() > 2048 {
            self.ids.remove(&self.recent.pop_front().unwrap());
        }
        true
    }
}
pub struct Chat {
    pub art: art::Art,
    pub compose: compose::Composer,
    tx: SyncSender<Event>,
    rx: Receiver<Event>,
    sequence: usize,
    pub lines: VecDeque<Line>,
    pub feeds: Vec<Feed>,
    pub query: String,
}
impl Chat {
    pub fn start(targets: &[Target]) -> Self {
        let (tx, rx) = sync_channel(1024);
        let mut chat = Self {
            art: Default::default(),
            compose: Default::default(),
            tx,
            rx,
            sequence: 0,
            lines: VecDeque::new(),
            feeds: vec![],
            query: String::new(),
        };
        chat.configure(targets, false);
        chat
    }
    pub fn configure(&mut self, targets: &[Target], force: bool) {
        self.poll();
        let mut old = std::mem::take(&mut self.feeds);
        for t in targets.iter().filter(|t| t.chat) {
            let (room, token) = t.chat_route();
            if room.trim().is_empty() {
                continue;
            }
            // Keep live connections when only the encoder or another channel changes.
            let existing = old
                .iter()
                .position(|f| f.provider == t.provider && f.channel == room && f.name == t.name);
            let mut feed = if let Some(index) = existing {
                let f = old.swap_remove(index);
                if !force && f.token == token {
                    self.feeds.push(f);
                    continue;
                }
                f
            } else {
                self.lines.retain(|l| l.source != t.name);
                Feed {
                    room_id: String::new(),
                    selected: false,
                    badges: vec![],
                    index: 0,
                    name: t.name.clone(),
                    provider: t.provider.clone(),
                    channel: room.into(),
                    token: String::new(),
                    status: String::new(),
                    retry_at: None,
                    stop: Arc::new(AtomicBool::new(false)),
                    recent: VecDeque::new(),
                    ids: Default::default(),
                }
            };
            feed.token = token;
            self.feeds.push(feed);
            self.reconnect(self.feeds.len() - 1);
        }
        if !old.is_empty() {
            self.art.refresh();
        }
        self.lines
            .retain(|l| self.feeds.iter().any(|f| f.name == l.source));
    }
    pub fn reconnect(&mut self, index: usize) {
        let feed = &mut self.feeds[index];
        feed.stop.store(true, Ordering::Release);
        feed.retry_at = None;
        feed.room_id.clear();
        self.sequence += 1;
        feed.index = self.sequence;
        feed.stop = Arc::new(AtomicBool::new(false));
        feed.status = "Conectando…".into();
        let worker = Worker {
            index: feed.index,
            target: Target {
                name: feed.name.clone(),
                provider: feed.provider.clone(),
                channel: feed.channel.clone(),
                token: feed.token.clone(),
                ..Target::new("", "")
            },
            stop: feed.stop.clone(),
            tx: self.tx.clone(),
            http: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .build()
                .into(),
        };
        thread::spawn(move || worker.run());
    }
    pub fn poll(&mut self) {
        for event in self.rx.try_iter().take(250) {
            let (Event::Status(i, _)
            | Event::Room(i, _)
            | Event::KickBadges(i, _)
            | Event::Message(i, _)
            | Event::Clear(i, _)
            | Event::Retry(i, _, _)) = &event;
            let Some(feed) = self.feeds.iter_mut().find(|f| f.index == *i) else {
                continue;
            };
            match event {
                Event::Room(_, id) => feed.room_id = id,
                Event::KickBadges(_, badges) => feed.badges = badges,
                Event::Status(_, s) => {
                    feed.retry_at = None;
                    feed.status = s;
                }
                Event::Retry(_, reason, at) => {
                    feed.retry_at = Some(at);
                    feed.status = reason.to_owned();
                }
                Event::Clear(_, removal) => {
                    self.lines
                        .retain(|line| line.source != feed.name || !removal.matches(line));
                }
                Event::Message(_, line) => {
                    if line
                        .id
                        .as_ref()
                        .is_some_and(|id| !feed.remember(id.clone()))
                    {
                        continue;
                    }
                    if self.lines.len() >= 500 {
                        self.lines.pop_front();
                    }
                    self.lines.push_back(line);
                }
            }
        }
    }
}
struct Worker {
    index: usize,
    target: Target,
    stop: Arc<AtomicBool>,
    tx: SyncSender<Event>,
    http: ureq::Agent,
}
type ChatResult<T> = Result<T, &'static str>;

// Read-only diagnostic. No streaming engine, project writes or message logging.
pub fn check(targets: &[Target], provider: &str, extended: bool) -> Result<(), String> {
    let enabled: Vec<_> = targets
        .iter()
        .filter(|t| t.chat && t.provider == provider)
        .cloned()
        .collect();
    let mut chat = Chat::start(&enabled);
    if chat.feeds.is_empty() || chat.feeds.len() != enabled.len() {
        return Err(format!("{provider} · Falta habilitar o configurar el chat"));
    }
    let start = Instant::now();
    let mut connected = None;
    let duration = Duration::from_secs(if extended { 100 } else { 5 });
    while start.elapsed() < duration + Duration::from_secs(30) {
        chat.poll();
        if let Some(f) = chat
            .feeds
            .iter()
            .find(|f| !matches!(f.status.as_str(), "Conectando…" | "Conectado"))
        {
            return Err(format!("{provider} · {}", f.status));
        }
        if chat.feeds.iter().all(|f| f.status == "Conectado")
            && connected.get_or_insert_with(Instant::now).elapsed() >= duration
        {
            println!(
                "{provider} · suscripción confirmada en {} sala(s) durante {} s",
                chat.feeds.len(),
                duration.as_secs()
            );
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("{provider} · tiempo de espera agotado"))
}

fn local_time() -> String {
    let mut clock = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // GetLocalTime fills the entire SYSTEMTIME synchronously.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut clock) };
    format!("{:02}:{:02}", clock.wHour, clock.wMinute)
}
fn json_id(v: &Value) -> Option<String> {
    v["id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| v["id"].as_u64().map(|n| n.to_string()))
}
fn chat_pair(v: &Value) -> Option<(&str, &str)> {
    let user = v["authorDetails"]["displayName"]
        .as_str()
        .or_else(|| v["sender"]["username"].as_str())
        .or_else(|| v["author"].as_str())?;
    let body = v["snippet"]["displayMessage"]
        .as_str()
        .or_else(|| v["content"].as_str())
        .or_else(|| v["text"].as_str())?;
    Some((user, body))
}
impl Worker {
    fn status(&self, s: &str) {
        let _ = self.tx.send(Event::Status(self.index, s.into()));
    }
    fn line(&self, user: &str, text: &str, id: Option<String>) {
        self.styled_line(user, text, id, Default::default());
    }
    fn styled_line(&self, user: &str, text: &str, id: Option<String>, style: art::Style) {
        let id = id.filter(|i| !i.is_empty() && i.len() <= 512);
        let _ = self.tx.send(Event::Message(
            self.index,
            Line {
                style,
                id,
                time: local_time(),
                source: self.target.name.clone(),
                user: user.chars().take(100).collect(),
                text: text.chars().take(2048).collect(),
            },
        ));
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    fn wait(&self, duration: Duration) {
        let now = Instant::now();
        while !self.stopped() && now.elapsed() < duration {
            thread::sleep(Duration::from_millis(250));
        }
    }
    fn run(&self) {
        if self.target.provider == "Twitch" {
            return self.run_twitch();
        }
        while !self.stopped() {
            self.status("Conectando…");
            let result = match self.target.provider.as_str() {
                "YouTube" => self.youtube(),
                "Facebook" => self.facebook(),
                "Kick" | "WebSocket" => self.socket(),
                _ => Err("Proveedor desconocido"),
            };
            let Err(reason) = result else { break };
            let wait = Duration::from_secs(30);
            let _ = self
                .tx
                .send(Event::Retry(self.index, reason, Instant::now() + wait));
            self.wait(wait);
        }
    }
    fn facebook(&self) -> ChatResult<()> {
        let video = self.target.channel.trim();
        if video.is_empty() || !video.chars().all(|ch| ch.is_ascii_digit()) {
            return Err("Usá el ID numérico del directo");
        }
        let token = self.target.token.trim();
        if token.is_empty() {
            return Err("Falta el token de página");
        }
        let endpoint = format!("https://graph.facebook.com/v27.0/{video}/comments");
        while !self.stopped() {
            let data: Value = self
                .http
                .get(&endpoint)
                .header("Authorization", format!("Bearer {token}"))
                .query("fields", "id,from,message,created_time")
                .query("filter", "stream")
                .query("limit", "100")
                .call()
                .map_err(|_| "Revisá el ID y los permisos de Meta")?
                .body_mut()
                .read_json()
                .map_err(|_| "Respuesta inválida")?;
            let mut messages = data["data"]
                .as_array()
                .ok_or("Sin comentarios disponibles")?
                .iter()
                .collect::<Vec<_>>();
            messages.sort_by_key(|v| v["created_time"].as_str().unwrap_or_default());
            self.status("Conectado");
            for message in messages {
                if let Some(body) = message["message"].as_str() {
                    self.line(
                        message["from"]["name"].as_str().unwrap_or("Facebook"),
                        body,
                        json_id(message),
                    );
                }
            }
            self.wait(Duration::from_secs(8));
        }
        Ok(())
    }
    fn youtube(&self) -> ChatResult<()> {
        let target = &self.target;
        let key = target.token.trim();
        if key.is_empty() {
            return Err("Falta la clave de API");
        }
        let input = target.channel.trim();
        let id = if let Ok(link) = url::Url::parse(input) {
            link.query_pairs()
                .find(|(k, _)| k == "v")
                .map(|(_, v)| v.into_owned())
                .or_else(|| link.path_segments()?.next_back().map(String::from))
                .unwrap_or_default()
        } else {
            input.to_string()
        };
        let request = |endpoint: &str| {
            let req = self.http.get(format!(
                "https://youtube.googleapis.com/youtube/v3/{endpoint}"
            ));
            if let Some(token) = key.strip_prefix("oauth:") {
                req.header("Authorization", format!("Bearer {token}"))
            } else {
                req.query("key", key)
            }
        };
        let details: Value = request("videos")
            .query("part", "liveStreamingDetails")
            .query("id", &id)
            .call()
            .map_err(|_| "Revisá la API y el video")?
            .body_mut()
            .read_json()
            .map_err(|_| "Respuesta inválida")?;
        let chat = details["items"][0]["liveStreamingDetails"]["activeLiveChatId"]
            .as_str()
            .ok_or("Sin chat activo")?;
        let _ = self.tx.send(Event::Room(self.index, chat.into()));
        let mut page = String::new();
        while !self.stopped() {
            let mut req = request("liveChat/messages")
                .query("part", "snippet,authorDetails")
                .query("liveChatId", chat);
            if !page.is_empty() {
                req = req.query("pageToken", &page)
            }
            let data: Value = req
                .call()
                .map_err(|_| "Revisá el directo y la cuota de API")?
                .body_mut()
                .read_json()
                .map_err(|_| "Respuesta inválida")?;
            self.status("Conectado");
            if let Some(items) = data["items"].as_array() {
                for v in items {
                    if let Some((who, body)) = chat_pair(v) {
                        self.styled_line(who, body, json_id(v), art::Style::youtube(v))
                    }
                }
            }
            if data["offlineAt"].is_string() {
                return Err("Directo finalizado");
            }
            page = data["nextPageToken"]
                .as_str()
                .ok_or("Chat finalizado")?
                .to_string();
            self.wait(Duration::from_millis(
                data["pollingIntervalMillis"]
                    .as_u64()
                    .unwrap_or(5000)
                    .max(3000),
            ));
        }
        Ok(())
    }
    fn kick_room(&self, channel: &str) -> ChatResult<u64> {
        if let Ok(id) = channel.parse() {
            return Ok(id);
        }
        let data: Value = self
            .http
            .get(format!("https://kick.com/api/v2/channels/{channel}"))
            .call()
            .map_err(|_| "Usá el ID numérico de la sala")?
            .body_mut()
            .read_json()
            .map_err(|_| "Respuesta inválida")?;
        if let Some(id) = data["user_id"].as_u64() {
            let _ = self.tx.send(Event::Room(self.index, id.to_string()));
        }
        let badges = data["subscriber_badges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| {
                Some((
                    v["months"].as_u64()?,
                    v["badge_image"]["src"].as_str()?.to_string(),
                ))
            })
            .take(100)
            .collect();
        let _ = self.tx.send(Event::KickBadges(self.index, badges));
        data["chatroom"]["id"].as_u64().ok_or("Sala no encontrada")
    }
    fn socket(&self) -> ChatResult<()> {
        let t = &self.target;
        let channel = t.channel.trim().trim_start_matches(['#', '@']);
        let kick = t.provider == "Kick";
        if !(kick || channel.starts_with("wss://") || channel.starts_with("ws://")) {
            return Err("Usá una URL WebSocket");
        }
        if channel.is_empty()
            || (kick
                && !channel
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)))
        {
            return Err("Revisá el canal");
        }
        let mut room = 0;
        let endpoint = if kick {
            room = self.kick_room(channel)?;
            let public_key = if t.token.is_empty() {
                "34bf7a0ff419a2a775b9"
            } else {
                t.token.trim()
            };
            format!("wss://ws-us2.pusher.com/app/{public_key}?protocol=7&client=js&version=8.4.0&flash=false")
        } else {
            channel.to_owned()
        };
        let mut request = endpoint
            .into_client_request()
            .map_err(|_| "URL WebSocket inválida")?;
        if kick {
            request
                .headers_mut()
                .insert("Origin", "https://kick.com".parse().unwrap());
        }
        let (mut ws, _) = tungstenite::connect(request).map_err(|_| "Error de conexión")?;
        let tcp = match ws.get_mut() {
            MaybeTlsStream::Plain(s) => s,
            MaybeTlsStream::NativeTls(s) => s.get_mut(),
            _ => return Err("Transporte desconocido"),
        };
        tcp.set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| "Error de conexión")?;
        let closed = "Se interrumpió la conexión";
        if kick {
            let sub = json!({"event":"pusher:subscribe","data":{"channel":format!("chatrooms.{room}.v2")}});
            ws.send(Message::text(sub.to_string()))
                .map_err(|_| closed)?;
        }
        let mut ready = !kick;
        if ready {
            self.status("Conectado")
        }
        let started = Instant::now();
        let mut ping = started;
        while !self.stopped() {
            if !ready && started.elapsed().as_secs() > 20 {
                return Err("Sin respuesta del canal");
            }
            if ping.elapsed().as_secs() > 45 {
                ws.send(Message::Ping(Default::default()))
                    .map_err(|_| closed)?;
                ping = Instant::now();
            }
            let payload = match ws.read() {
                Ok(Message::Text(s)) => s,
                Ok(Message::Close(_)) => return Err(closed),
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue
                }
                Err(_) => return Err(closed),
                _ => continue,
            };
            if let Ok(mut data) = serde_json::from_str::<Value>(&payload) {
                if kick {
                    match data["event"].as_str().unwrap_or_default() {
                        "pusher_internal:subscription_succeeded" => {
                            self.status("Conectado");
                            ready = true;
                            continue;
                        }
                        "pusher:error" => return Err("Conexión de Kick rechazada"),
                        "pusher:ping" => {
                            ws.send(Message::text(r#"{"event":"pusher:pong","data":{}}"#))
                                .map_err(|_| closed)?;
                            continue;
                        }
                        event if event.ends_with("ChatMessageEvent") => {
                            data = if let Some(raw) = data["data"].as_str() {
                                serde_json::from_str(raw).unwrap_or_default()
                            } else {
                                data["data"].take()
                            };
                        }
                        _ => continue,
                    }
                }
                if let Some((who, text)) = chat_pair(&data) {
                    if kick || data["sender"]["identity"].is_object() {
                        self.styled_line(who, text, json_id(&data), art::Style::kick(&data))
                    } else {
                        self.line(who, text, json_id(&data))
                    }
                }
            }
        }
        let _ = ws.close(None);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_messages() {
        assert_eq!(
            chat_pair(&json!({"sender":{"username":"Max"},"content":"hey"})),
            Some(("Max", "hey"))
        );
        assert_eq!(
            chat_pair(
                &json!({"authorDetails":{"displayName":"Luz"},"snippet":{"displayMessage":"sí"}})
            ),
            Some(("Luz", "sí"))
        );
    }
    #[test]
    fn reconnect_deduplicates_by_message_id() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut target = Target::new("A", "");
        target.chat = true;
        target.channel = format!("ws://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for last in [2, 3] {
                let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
                for id in 1..=last {
                    ws.send(Message::text(
                        json!({"id":id,"author":"Luz","text":"Igual"}).to_string(),
                    ))
                    .unwrap()
                }
                ws.send(Message::text(
                    json!({"author":"Luz","text":"Sin ID"}).to_string(),
                ))
                .unwrap();
            }
        });
        let mut chat = Chat::start(std::slice::from_ref(&target));
        for expected in [3, 5] {
            for _ in 0..120 {
                chat.poll();
                if chat.lines.len() >= expected {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(chat.lines.len(), expected);
            if expected == 3 {
                let generation = chat.feeds[0].index;
                target.key = "solo cambió la clave de emisión".into();
                chat.configure(std::slice::from_ref(&target), false);
                assert_eq!(chat.feeds[0].index, generation);
                chat.configure(std::slice::from_ref(&target), true);
                assert_eq!(chat.lines.len(), 3);
            }
        }
        assert_eq!(chat.lines.iter().filter(|l| l.text == "Igual").count(), 3);
        assert_eq!(chat.lines.iter().filter(|l| l.text == "Sin ID").count(), 2);
        chat.configure(&[], false);
        assert!(chat.lines.is_empty());
    }
    #[test]
    fn two_local_chats_merge() {
        let mut targets = vec![];
        for name in ["A", "B"] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut t = Target::new(name, "");
            t.chat = true;
            t.channel = format!("ws://{}", listener.local_addr().unwrap());
            targets.push(t);
            thread::spawn(move || {
                let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
                ws.send(Message::text(
                    json!({"id":"1","author":"user","text":name}).to_string(),
                ))
                .unwrap();
            });
        }
        let mut chat = Chat::start(&targets);
        for _ in 0..100 {
            chat.poll();
            if chat.lines.len() == 2 {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(chat.lines.len(), 2);
        assert_ne!(chat.lines[0].source, chat.lines[1].source);
        assert!(chat.lines.iter().all(|l| l.source == l.text));
        let original = [chat.feeds[0].index, chat.feeds[1].index];
        chat.reconnect(0);
        assert_ne!(chat.feeds[0].index, original[0]);
        assert_eq!(chat.feeds[1].index, original[1]);
        // Discard delayed moderation from a replaced connection.
        chat.tx
            .send(Event::Clear(original[0], twitch::Removal::Room))
            .unwrap();
        chat.poll();
        assert_eq!(chat.lines.len(), 2);
        chat.tx
            .send(Event::Clear(chat.feeds[0].index, twitch::Removal::Room))
            .unwrap();
        chat.poll();
        assert_eq!(chat.lines.len(), 1);
        assert_eq!(chat.lines[0].source, "B");
    }
}
