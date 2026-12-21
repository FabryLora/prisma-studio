//! Twitch accepts multiple IRC lines on receive, but expects a separate
//! WebSocket text message for each outbound command.
use super::{Event, Line, Worker};
use std::{
    io::{ErrorKind, Read, Write},
    time::{Duration, Instant},
};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

pub(super) enum Removal {
    Message(String),
    User(String),
    Room,
}
impl Removal {
    pub(super) fn matches(&self, line: &Line) -> bool {
        match self {
            Self::Message(id) => line.id.as_ref() == Some(id),
            Self::User(login) => line.user.eq_ignore_ascii_case(login),
            Self::Room => true,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Failure {
    Retry(&'static str),
    Stop(&'static str),
}
use Failure::*;
const CLOSED: Failure = Retry("Twitch cerró la conexión");
const AUTH: Failure = Stop("Acceso rechazado. Renová en Canales o revisá el token");
type Result<T> = std::result::Result<T, Failure>;

struct Irc<'a> {
    tags: &'a str,
    prefix: &'a str,
    command: &'a str,
    params: &'a str,
}
impl<'a> Irc<'a> {
    fn parse(line: &'a str) -> Self {
        let (tags, rest) = line
            .strip_prefix('@')
            .and_then(|s| s.split_once(' '))
            .unwrap_or(("", line));
        let (prefix, rest) = rest
            .strip_prefix(':')
            .and_then(|s| s.split_once(' '))
            .unwrap_or(("", rest));
        let (command, params) = rest.split_once(' ').unwrap_or((rest, ""));
        Self {
            tags,
            prefix,
            command,
            params,
        }
    }
    fn tag(&self, name: &str) -> Option<&'a str> {
        self.tags
            .split(';')
            .filter_map(|s| s.split_once('='))
            .find_map(|(k, v)| (k == name && !v.is_empty()).then_some(v))
    }
}
fn send<S: Read + Write>(ws: &mut WebSocket<S>, command: &str) -> Result<()> {
    ws.send(Message::text(format!("{command}\r\n")))
        .map_err(|_| CLOSED)
}

impl Worker {
    pub(super) fn run_twitch(&self) {
        self.retry_twitch(|| self.connect_twitch());
    }
    fn retry_twitch(&self, mut connect: impl FnMut() -> Result<()>) {
        let mut delay = 2;
        while !self.stopped() {
            self.status("Conectando…");
            let started = Instant::now();
            let reason = match connect() {
                Ok(()) => break,
                Err(Stop(reason)) => {
                    self.status(reason);
                    break;
                }
                Err(Retry(reason)) => reason,
            };
            if started.elapsed() >= Duration::from_secs(60) {
                delay = 2;
            }
            let wait = Duration::from_secs(delay);
            let _ = self
                .tx
                .send(Event::Retry(self.index, reason, Instant::now() + wait));
            self.wait(wait);
            delay = (delay * 2).min(30);
        }
    }
    fn connect_twitch(&self) -> Result<()> {
        let (mut ws, _) =
            tungstenite::client::connect_with_config("wss://irc-ws.chat.twitch.tv:443/", None, 0)
                .map_err(|_| Retry("No se pudo conectar con Twitch"))?;
        let MaybeTlsStream::NativeTls(tls) = ws.get_mut() else {
            return Err(Stop("Se requiere TLS"));
        };
        let tcp = tls.get_mut();
        tcp.set_read_timeout(Some(Duration::from_secs(2)))
            .and_then(|_| tcp.set_write_timeout(Some(Duration::from_secs(8))))
            .map_err(|_| Retry("Error de conexión"))?;
        self.twitch_session(&mut ws)
    }
    fn twitch_session<S: Read + Write>(&self, ws: &mut WebSocket<S>) -> Result<()> {
        let login = self
            .target
            .channel
            .trim()
            .trim_start_matches(['#', '@'])
            .to_ascii_lowercase();
        if login.is_empty()
            || !login
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err(Stop("Revisá el nombre del canal"));
        }
        if self.stopped() {
            return Ok(());
        }
        let room = format!("#{login}");
        let raw = self.target.token.trim();
        let nick = if raw.is_empty() {
            "justinfan486237"
        } else {
            let token = raw.strip_prefix("oauth:").unwrap_or(raw);
            if token.is_empty()
                || !token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
            {
                return Err(Stop("Token de Twitch inválido"));
            }
            send(ws, &format!("PASS oauth:{token}"))?;
            &login
        };
        send(ws, &format!("NICK {nick}"))?;
        send(ws, "CAP REQ :twitch.tv/tags twitch.tv/commands")?;
        let mut requested = false;
        let mut ready = false;
        let start = Instant::now();
        let mut received = start;
        let mut ping = start;
        while !self.stopped() {
            if !ready && start.elapsed() >= Duration::from_secs(20) {
                return Err(Retry(if requested {
                    "El canal no confirmó la entrada"
                } else {
                    "Twitch no confirmó el acceso"
                }));
            }
            if received.elapsed() >= Duration::from_secs(90) {
                return Err(Retry("Twitch dejó de responder"));
            }
            if ping.elapsed() >= Duration::from_secs(40) {
                send(ws, "PING :tmi.twitch.tv")?;
                ping = Instant::now();
            }
            let packet = match ws.read() {
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue
                }
                Err(_) | Ok(Message::Close(_)) => return Err(CLOSED),
                Ok(msg) => msg,
            };
            received = Instant::now();
            let Message::Text(payload) = packet else {
                continue;
            };
            for raw in payload.lines() {
                let irc = Irc::parse(raw);
                let (target, body) = irc.params.split_once(" :").unwrap_or((irc.params, ""));
                let here = requested && target.eq_ignore_ascii_case(&room);
                if here && irc.command == "ROOMSTATE" {
                    if let Some(id) = irc.tag("room-id") {
                        let _ = self.tx.send(Event::Room(self.index, id.into()));
                    }
                }
                let removal = match irc.command {
                    "PING" => {
                        send(ws, &format!("PONG {}", irc.params))?;
                        continue;
                    }
                    "001" if !requested => {
                        send(ws, &format!("JOIN {room}"))?;
                        requested = true;
                        continue;
                    }
                    "RECONNECT" => return Err(Retry("Twitch solicitó reconectar")),
                    "NOTICE" if target == "*" && !ready => {
                        return Err(match body {
                            "Login authentication failed"
                            | "Improperly formatted auth"
                            | "Invalid NICK" => AUTH,
                            _ => Retry("Twitch rechazó la conexión"),
                        });
                    }
                    "NOTICE"
                        if here
                            && matches!(
                                irc.tag("msg-id"),
                                Some("msg_banned" | "msg_channel_suspended" | "msg_room_not_found")
                            ) =>
                    {
                        return Err(Stop("El canal no está disponible para esta cuenta"))
                    }
                    "NOTICE" if here && !ready => {
                        return Err(Retry("Twitch rechazó la entrada al canal"))
                    }
                    "JOIN" | "ROOMSTATE" | "366"
                        if requested
                            && !ready
                            && irc
                                .params
                                .split_whitespace()
                                .any(|s| s.eq_ignore_ascii_case(&room)) =>
                    {
                        ready = true;
                        self.status("Conectado");
                        continue;
                    }
                    "PRIVMSG" if here => {
                        if let Some((user, _)) = irc.prefix.split_once('!') {
                            let style = super::art::Style::twitch(
                                irc.tag("badges"),
                                irc.tag("color"),
                                irc.tag("emotes"),
                                irc.tag("display-name"),
                                body,
                            );
                            self.styled_line(user, body, irc.tag("id").map(str::to_owned), style);
                        }
                        continue;
                    }
                    "CLEARMSG" if here => irc
                        .tag("target-msg-id")
                        .map(|id| Removal::Message(id.into())),
                    "CLEARCHAT" if here => Some(if body.is_empty() {
                        Removal::Room
                    } else {
                        Removal::User(body.into())
                    }),
                    _ => continue,
                };
                if let Some(removal) = removal {
                    let _ = self.tx.send(Event::Clear(self.index, removal));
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
    use crate::config::Target;
    use std::{
        net::{TcpListener, TcpStream},
        sync::{
            mpsc::{sync_channel, Receiver},
            Arc,
        },
        thread,
    };

    fn session(
        token: &str,
        server: impl FnOnce(WebSocket<TcpStream>) + Send + 'static,
    ) -> (Failure, Receiver<Event>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let stream = listener.accept().unwrap().0;
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            server(tungstenite::accept(stream).unwrap());
        });
        let mut target = Target::new("Twitch", "");
        target.channel = "#Mi_Canal".into();
        target.token = token.into();
        let (tx, rx) = sync_channel(32);
        let worker = Worker {
            index: 1,
            target,
            stop: Arc::default(),
            tx,
            http: ureq::Agent::new_with_defaults(),
        };
        let tcp = TcpStream::connect(address).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (mut ws, _) = tungstenite::client(format!("ws://{address}"), tcp).unwrap();
        let result = worker.twitch_session(&mut ws);
        handle.join().unwrap();
        (result.unwrap_err(), rx)
    }
    fn expect(ws: &mut WebSocket<TcpStream>, command: &str) {
        assert_eq!(ws.read().unwrap(), Message::text(format!("{command}\r\n")));
    }
    #[test]
    fn separate_commands_wait_for_welcome_and_parse_batched_chat() {
        let (result, rx) = session("oauth:mock", |mut ws| {
            expect(&mut ws, "PASS oauth:mock");
            expect(&mut ws, "NICK mi_canal");
            expect(&mut ws, "CAP REQ :twitch.tv/tags twitch.tv/commands");
            send(&mut ws, "PING :pre-login").unwrap();
            expect(&mut ws, "PONG :pre-login");
            send(&mut ws, ":tmi.twitch.tv 001 mi_canal :Welcome, GLHF!").unwrap();
            expect(&mut ws, "JOIN #mi_canal");
            send(
                &mut ws,
                concat!(
                    ":tmi.twitch.tv 001 mi_canal :Welcome\r\n",
                    "@room-id=9 :tmi.twitch.tv ROOMSTATE #mi_canal\r\n",
                    ":tmi.twitch.tv 366 mi_canal #mi_canal :End\r\n",
                    ":ana!a@a PRIVMSG #otra :ignorar\r\n",
                    "@badges=;id=ab-42;room-id=9 :ana!a@a PRIVMSG #mi_canal :hola :D RECONNECT\r\n",
                    "PING :tmi.twitch.tv"
                ),
            )
            .unwrap();
            expect(&mut ws, "PONG :tmi.twitch.tv");
            send(&mut ws, ":tmi.twitch.tv RECONNECT").unwrap();
        });
        assert!(matches!(result, Retry(_)));
        assert!(matches!(rx.recv().unwrap(),Event::Room(1,s) if s=="9"));
        assert!(matches!(rx.recv().unwrap(),Event::Status(1,s) if s=="Conectado"));
        let Event::Message(1, line) = rx.recv().unwrap() else {
            panic!("no llegó el mensaje")
        };
        assert_eq!(line.user, "ana");
        assert!(line.matches_query("@ana"));
        assert!(line.matches_query("hola"));
        assert!(!line.matches_query("@hola"));
        assert_eq!(line.text, "hola :D RECONNECT");
        assert_eq!(line.id.as_deref(), Some("ab-42"));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn transient_failure_retries_but_auth_stops() {
        let (tx, rx) = sync_channel(10);
        let worker = Worker {
            index: 1,
            target: Target::default(),
            stop: Arc::default(),
            tx,
            http: ureq::Agent::new_with_defaults(),
        };
        let mut attempts = [Err(CLOSED), Err(AUTH)].into_iter();
        worker.retry_twitch(|| attempts.next().unwrap());
        let events: Vec<_> = rx.try_iter().collect();
        assert!(matches!(events.as_slice(), [
            Event::Status(1,_), Event::Retry(1,_,deadline),
            Event::Status(1,_), Event::Status(1,cause)
        ] if *deadline <= Instant::now() && cause.contains("Acceso rechazado")));
    }
    #[test]
    fn invalid_access_requires_action_instead_of_retrying() {
        let (result, rx) = session("mock", |mut ws| {
            expect(&mut ws, "PASS oauth:mock");
            expect(&mut ws, "NICK mi_canal");
            expect(&mut ws, "CAP REQ :twitch.tv/tags twitch.tv/commands");
            send(
                &mut ws,
                ":tmi.twitch.tv NOTICE * :Login authentication failed",
            )
            .unwrap();
        });
        assert_eq!(result, AUTH);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn anonymous_and_moderation_events() {
        let (_, rx) = session("", |mut ws| {
            expect(&mut ws, "NICK justinfan486237");
            expect(&mut ws, "CAP REQ :twitch.tv/tags twitch.tv/commands");
            send(&mut ws, ":tmi.twitch.tv 001 justinfan486237 :Welcome").unwrap();
            expect(&mut ws, "JOIN #mi_canal");
            send(
                &mut ws,
                concat!(
                    ":justinfan486237!x@y JOIN #mi_canal\r\n",
                    "@id=1 :ana!a@a PRIVMSG #mi_canal :hola\r\n",
                    "@id=2 :luz!a@a PRIVMSG #mi_canal :hola\r\n",
                    ":tmi.twitch.tv CLEARCHAT #otra\r\n",
                    "@target-msg-id=1 :tmi.twitch.tv CLEARMSG #mi_canal :hola\r\n",
                    ":tmi.twitch.tv CLEARCHAT #mi_canal :LUZ\r\n",
                    ":tmi.twitch.tv CLEARCHAT #mi_canal\r\n",
                    ":tmi.twitch.tv RECONNECT"
                ),
            )
            .unwrap();
        });
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(events.len(), 6);
        let [Event::Status(..), Event::Message(_, a), Event::Message(_, b), Event::Clear(_, msg), Event::Clear(_, user), Event::Clear(_, room)] =
            events.as_slice()
        else {
            panic!("eventos inesperados")
        };
        assert!(msg.matches(a) && !msg.matches(b));
        assert!(!user.matches(a) && user.matches(b));
        assert!(room.matches(a) && room.matches(b));
    }
}
