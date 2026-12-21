//! Native authorization code flow. The only inbound HTTP route is a short-lived
//! loopback callback. Never include request URLs or response bodies in errors.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Twitch,
    Kick,
    YouTube,
}
use Service::*;
impl Service {
    pub fn parse(provider: &str) -> Option<Self> {
        match provider {
            "Twitch" => Some(Twitch),
            "Kick" => Some(Kick),
            "YouTube" => Some(YouTube),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Twitch => "Twitch",
            Kick => "Kick",
            YouTube => "YouTube",
        }
    }
    pub fn redirect(self, port: u16) -> String {
        match self {
            Twitch => "http://localhost:43781/oauth/twitch".into(),
            Kick => "http://localhost:43782/oauth/kick".into(),
            YouTube => format!("http://127.0.0.1:{port}/"),
        }
    }
    pub fn console(self) -> &'static str {
        match self {
            Twitch => "https://dev.twitch.tv/console/apps",
            Kick => "https://kick.com/settings/developer",
            YouTube => "https://console.cloud.google.com/auth/clients",
        }
    }
    fn endpoint(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Twitch => (
                "https://id.twitch.tv/oauth2/authorize",
                "https://id.twitch.tv/oauth2/token",
                "channel:read:stream_key channel:manage:broadcast chat:read",
            ),
            Kick => (
                "https://id.kick.com/oauth/authorize",
                "https://id.kick.com/oauth/token",
                "channel:read channel:write streamkey:read",
            ),
            YouTube => (
                "https://accounts.google.com/o/oauth2/v2/auth",
                "https://oauth2.googleapis.com/token",
                "https://www.googleapis.com/auth/youtube.force-ssl",
            ),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Client {
    pub id: String,
    pub secret: String,
}
impl Client {
    pub fn ready(&self, service: Service) -> bool {
        !self.id.trim().is_empty() && (service == Twitch || !self.secret.trim().is_empty())
    }
    pub fn environment(service: Service) -> Self {
        let prefix = format!("PRISMA_{}_CLIENT", service.name().to_uppercase());
        Self {
            id: std::env::var(format!("{prefix}_ID")).unwrap_or_default(),
            secret: std::env::var(format!("{prefix}_SECRET")).unwrap_or_default(),
        }
    }
    pub fn google_json(bytes: &[u8]) -> Result<Self> {
        let json: Value = serde_json::from_slice(bytes).map_err(|_| "Archivo JSON inválido")?;
        let data = &json["installed"];
        Ok(Self {
            id: required(&data["client_id"], "Elegí el JSON de cliente de escritorio")?,
            secret: required(&data["client_secret"], "Falta el secreto del cliente")?,
        })
    }
}
pub fn required(value: &Value, error: &str) -> Result<String> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| error.to_string())
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Tokens {
    pub access: String,
    pub write_chat: bool,
    refresh: String,
    pub expires: u64,
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(18)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
}
pub fn decode(
    resp: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    oauth: bool,
) -> Result<Value> {
    let mut r = resp.map_err(|_| "No hubo respuesta. Revisá la conexión y volvé a intentar.")?;
    match r.status().as_u16() {
        204 => Ok(Value::Null),
        200..=299 => r
            .body_mut()
            .with_config()
            .limit(2_000_000)
            .read_json()
            .map_err(|_| "Respuesta inválida de la plataforma".into()),
        400 | 401 | 403 if oauth => {
            Err("Autorización rechazada. Revisá la aplicación y volvé a vincular la cuenta.".into())
        }
        401 => Err(UNAUTHORIZED.into()),
        403 => Err(
            "Sin permisos o cuota disponible. Revisá que el canal tenga habilitados los directos."
                .into(),
        ),
        404 => Err("No se encontró el canal o el evento. Actualizá la lista.".into()),
        429 => Err("Demasiadas solicitudes. Probá nuevamente en unos minutos.".into()),
        status => Err(format!(
            "La plataforma rechazó la operación (HTTP {status}). Revisá los campos."
        )),
    }
}
pub const UNAUTHORIZED: &str = "Sesión vencida. Volvé a conectar la cuenta.";
impl Tokens {
    fn update(&mut self, data: &Value) -> Result<()> {
        let access = required(&data["access_token"], "No se recibió un token de acceso")?;
        if let Ok(rotated) = required(&data["refresh_token"], "") {
            self.refresh = rotated
        }
        self.access = access;
        self.expires = now().saturating_add(data["expires_in"].as_u64().unwrap_or(3600));
        Ok(())
    }
    fn exchange<'a>(
        &mut self,
        http: &ureq::Agent,
        service: Service,
        client: &'a Client,
        mut args: Vec<(&str, &'a str)>,
    ) -> Result<()> {
        let id = client.id.trim();
        let secret = client.secret.trim();
        args.push(("client_id", id));
        if service != Twitch {
            args.push(("client_secret", secret))
        }
        let data = decode(http.post(service.endpoint().1).send_form(args), true)?;
        self.update(&data)?;
        let needed = match service {
            Twitch => "user:write:chat",
            Kick => "chat:write",
            YouTube => "https://www.googleapis.com/auth/youtube.force-ssl",
        };
        match &data["scope"] {
            Value::Array(scopes) => self.write_chat = scopes.iter().any(|v| v == needed),
            Value::String(scopes) => {
                self.write_chat = scopes.split_ascii_whitespace().any(|s| s == needed)
            }
            _ => {}
        }
        Ok(())
    }
    pub fn refresh(&mut self, http: &ureq::Agent, service: Service, client: &Client) -> Result<()> {
        if self.refresh.is_empty() {
            return Err(UNAUTHORIZED.into());
        }
        let old = self.refresh.clone();
        self.exchange(
            http,
            service,
            client,
            vec![("grant_type", "refresh_token"), ("refresh_token", &old)],
        )
    }
}
fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "No se pudo iniciar una sesión segura")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()))
}
fn auth_url(
    service: Service,
    id: &str,
    redirect: &str,
    state: &str,
    verifier: &str,
    write: bool,
) -> Url {
    let (authorize, _, scope) = service.endpoint();
    let scope = match (write, service) {
        (true, Twitch) => format!("{scope} user:write:chat"),
        (true, Kick) => format!("{scope} chat:write"),
        _ => scope.to_owned(),
    };
    let mut url = Url::parse(authorize).unwrap();
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", id.trim())
        .append_pair("redirect_uri", redirect)
        .append_pair("scope", &scope)
        .append_pair("state", state)
        .append_pair("code_challenge", &challenge(verifier))
        .append_pair("code_challenge_method", "S256");
    if service == YouTube {
        url.query_pairs_mut()
            .append_pair("access_type", "offline")
            .append_pair("prompt", "select_account consent");
    } else if service == Twitch {
        url.query_pairs_mut().append_pair("force_verify", "true");
    }
    url
}
fn parse_callback(request: &str, redirect: &Url, state: &str) -> Option<Result<String>> {
    let mut lines = request.lines();
    let mut parts = lines.next()?.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let (path, query) = parts.next()?.split_once('?')?;
    let authority = &redirect[url::Position::BeforeHost..url::Position::AfterPort];
    let mut hosts = lines
        .filter_map(|s| s.split_once(':'))
        .filter(|(k, _)| k.eq_ignore_ascii_case("host"));
    if path != redirect.path()
        || !hosts.next()?.1.trim().eq_ignore_ascii_case(authority)
        || hosts.next().is_some()
    {
        return None;
    }
    let mut code = None;
    let mut matched = false;
    let mut denied = false;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "state" if matched || v != state => return None,
            "state" => matched = true,
            "code" if v.is_empty() || code.is_some() => return None,
            "code" => code = Some(v.into_owned()),
            "error" => denied = true,
            _ => (),
        }
    }
    if !matched {
        return None;
    }
    if denied {
        Some(Err("No se concedió acceso al canal.".into()))
    } else {
        Some(Ok(code?))
    }
}
fn callback(mut socket: TcpStream, redirect: &Url, state: &str) -> Option<Result<String>> {
    let _ = socket.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = socket.set_write_timeout(Some(Duration::from_secs(2)));
    let mut reader = BufReader::new((&socket).take(16384));
    let mut header = String::new();
    let start = Instant::now();
    while !header.ends_with("\r\n\r\n") {
        if reader.read_line(&mut header).ok()? == 0 || start.elapsed() > Duration::from_secs(3) {
            return None;
        }
    }
    let result = parse_callback(&header, redirect, state);
    let (status,body)=match &result{
        Some(Ok(_))=>("200 OK","Autorización recibida. Volvé a Prisma Studio para verificar la conexión. Ya podés cerrar esta pestaña."),
        Some(Err(_))=>("200 OK","Inicio de sesión cancelado. Podés cerrar esta pestaña."),
        None=>("400 Bad Request","Solicitud inválida."),
    };
    let _=write!(socket,"HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",body.len());
    result
}
pub fn authorize(
    http: &ureq::Agent,
    service: Service,
    client: &Client,
    cancel: &AtomicBool,
    write: bool,
) -> Result<Tokens> {
    if !client.ready(service) {
        return Err("Configurá el cliente OAuth primero.".into());
    }
    let port = Url::parse(&service.redirect(0))
        .unwrap()
        .port()
        .unwrap_or(0);
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|_| "Puerto de autorización ocupado")?;
    let address = listener
        .local_addr()
        .map_err(|_| "No se pudo leer el puerto")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Error en el servidor local")?;
    let redirect = service.redirect(address.port());
    let local = Url::parse(&redirect).unwrap();
    let state = random()?;
    let verifier = random()?;
    let url = auth_url(service, &client.id, &redirect, &state, &verifier, write);
    webbrowser::open(url.as_str()).map_err(|_| "No se pudo abrir el navegador")?;
    let start = Instant::now();
    while !cancel.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(240) {
        match listener.accept() {
            Ok((socket, _)) => {
                socket
                    .set_nonblocking(false)
                    .map_err(|_| "Error de conexión local")?;
                if let Some(result) = callback(socket, &local, &state) {
                    let code = result?;
                    drop(listener);
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut tokens = Tokens {
                        write_chat: write,
                        ..Default::default()
                    };
                    tokens.exchange(
                        http,
                        service,
                        client,
                        vec![
                            ("code", &code),
                            ("code_verifier", &verifier),
                            ("grant_type", "authorization_code"),
                            ("redirect_uri", &redirect),
                        ],
                    )?;
                    return Ok(tokens);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80))
            }
            Err(_) => return Err("Error al recibir la autorización".into()),
        }
    }
    Err("Inicio de sesión cancelado o vencido.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pkce_rfc7636_and_official_urls() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_ne!(random().unwrap(), random().unwrap());
        for service in [Twitch, Kick, YouTube] {
            let redirect = service.redirect(3456);
            let url = auth_url(service, "demo", &redirect, "random", verifier, false);
            let upgraded = auth_url(service, "demo", &redirect, "random", verifier, true);
            if service != YouTube {
                let scope = if service == Twitch {
                    "user:write:chat"
                } else {
                    "chat:write"
                };
                assert!(!url.query_pairs().any(|(_, v)| v.contains(scope)));
                assert!(upgraded
                    .query_pairs()
                    .any(|(k, v)| k == "scope" && v.contains(scope)));
            }
            let args: std::collections::HashMap<_, _> = url.query_pairs().collect();
            assert_eq!(args["state"], "random");
            assert_eq!(args["code_challenge_method"], "S256");
            assert_eq!(args["redirect_uri"], redirect);
            assert!(!url.as_str().contains(verifier));
            assert!(!args.contains_key("client_secret"));
        }
    }
    #[test]
    fn loopback_checks_authority_path_and_state() {
        let url = Url::parse(&Twitch.redirect(0)).unwrap();
        let valid="GET /oauth/twitch?code=abc%2Bdef&state=nonce HTTP/1.1\r\nHost: localhost:43781\r\n\r\n";
        assert_eq!(
            parse_callback(valid, &url, "nonce").unwrap().unwrap(),
            "abc+def"
        );
        for invalid in [
            valid.replace("nonce", "other"),
            valid.replace("code", "code=2&code"),
            valid.replace("localhost", "other"),
            valid.replace("twitch", "kick"),
            valid.replace("nonce", "nonce&state=nonce"),
        ] {
            assert!(parse_callback(&invalid, &url, "nonce").is_none());
        }
        assert!(
            parse_callback(&valid.replace("code", "error"), &url, "nonce")
                .unwrap()
                .is_err()
        );
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut browser = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        browser.write_all(valid.as_bytes()).unwrap();
        assert_eq!(
            callback(server.accept().unwrap().0, &url, "nonce")
                .unwrap()
                .unwrap(),
            "abc+def"
        );
        let mut page = String::new();
        browser.read_to_string(&mut page).unwrap();
        assert!(page.contains("200 OK") && !page.contains("abc") && !page.contains("nonce"));
    }
    #[test]
    fn refresh_rotation_and_desktop_config() {
        let mut tokens = Tokens::default();
        tokens
            .update(&json!({"access_token":"a","refresh_token":"old"}))
            .unwrap();
        tokens.update(&json!({"access_token":"b"})).unwrap();
        assert_eq!(tokens.refresh, "old");
        tokens
            .update(&json!({"access_token":"c","refresh_token":"rotated"}))
            .unwrap();
        assert_eq!(tokens.refresh, "rotated");
        assert!(tokens.update(&json!({"error":"invalid_grant"})).is_err());
        assert_eq!(tokens.access, "c");
        assert!(Client::google_json(br#"{"web":{"client_id":"id"}}"#).is_err());
        assert!(
            Client::google_json(br#"{"installed":{"client_id":"id","client_secret":"s"}}"#)
                .unwrap()
                .ready(YouTube)
        );
    }
}
