//! Provider adapters. All requests run off the render thread. Only official API
//! origins receive a bearer token, never the RTMP endpoint returned by the API.
use crate::oauth::{self, now, required, Client, Result, Service, Tokens};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use Service::*;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Choice {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Metadata {
    pub title: String,
    pub category: Choice,
    pub tags: String,
    pub language: String,
    pub description: String,
}
impl Metadata {
    fn tags(&self) -> Vec<&str> {
        self.tags
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    }
    pub fn validate(&self, service: Service) -> Result<()> {
        let title = self.title.trim();
        if title.is_empty() || title.chars().count() > limit(service) {
            return Err("Revisá la longitud del título.".into());
        }
        let tags = self.tags();
        if service == YouTube {
            if title.contains(['<', '>'])
                || self.description.contains(['<', '>'])
                || self.description.len() > 5000
            {
                return Err(
                    "YouTube admite hasta 5000 bytes de descripción y no admite < ni >.".into(),
                );
            }
            if self.category.id.is_empty() {
                return Err("Elegí una categoría para el video.".into());
            }
            if tags.join(",").chars().count() + 2 * tags.iter().filter(|t| t.contains(' ')).count()
                > 500
            {
                return Err("Las etiquetas superan los 500 caracteres.".into());
            }
        } else if tags.len() > 10 {
            return Err("Podés usar hasta diez etiquetas.".into());
        }
        if service == Twitch {
            if tags
                .iter()
                .any(|t| t.chars().count() > 25 || !t.chars().all(char::is_alphanumeric))
            {
                return Err(
                    "En Twitch usá hasta 25 letras o números por etiqueta, sin espacios.".into(),
                );
            }
            if self.language.len() != 2 || !self.language.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err("Indicá el idioma en dos letras, por ejemplo es o en.".into());
            }
        }
        Ok(())
    }
    fn patch(&self, service: Service, orig: &Self) -> Result<Value> {
        self.validate(service)?;
        let mut body = json!({});
        if self.title != orig.title {
            body[if service == Kick {
                "stream_title"
            } else {
                "title"
            }] = json!(self.title.trim())
        }
        if self.tags != orig.tags {
            body[if service == Kick {
                "custom_tags"
            } else {
                "tags"
            }] = json!(self.tags())
        }
        if self.category.id != orig.category.id {
            if service == Kick {
                body["category_id"] = json!(self
                    .category
                    .id
                    .parse::<u64>()
                    .map_err(|_| "Categoría inválida")?)
            } else {
                body["game_id"] = json!(self.category.id)
            }
        }
        if service == Twitch && self.language != orig.language {
            body["broadcaster_language"] = json!(self.language.to_ascii_lowercase())
        }
        Ok(body)
    }
}
pub fn limit(service: Service) -> usize {
    match service {
        Twitch => 140,
        YouTube => 100,
        Kick => 255,
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub client: Client,
    pub tokens: Tokens,
    pub owner: String,
    pub name: String,
    pub channel: String,
    pub server: String,
    pub key: String,
    pub event: String,
    pub visibility: String,
    pub bound: bool,
    pub saved: Metadata,
    pub draft: Metadata,
    #[serde(skip)]
    pub events: Vec<Choice>,
    #[serde(skip)]
    pub results: Vec<Choice>,
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub status: String,
    #[serde(skip)]
    pub failed: bool,
    #[serde(skip)]
    pub next_check: u64,
    #[serde(skip)]
    pub validate_by: u64,
}
impl Account {
    pub fn linked(&self) -> bool {
        !self.tokens.access.is_empty()
    }
    pub fn ready(&self) -> bool {
        self.linked() && !self.key.is_empty() && !self.server.is_empty()
    }
    pub fn dirty(&self) -> bool {
        self.saved != self.draft
    }
    fn load(&mut self, fields: Metadata) {
        self.saved = fields.clone();
        self.draft = fields;
        self.query.clear();
    }
    fn set_owner(&mut self, id: String, name: String) -> Result<()> {
        if !self.owner.is_empty() && self.owner != id {
            return Err("La identidad cambió. Desvinculá la cuenta primero.".into());
        }
        self.name = name;
        self.owner = id;
        Ok(())
    }
}
#[derive(Clone, PartialEq)]
pub enum Job {
    Login,
    Renew,
    EnableChat,
    Check,
    Read,
    Search,
    Save,
    List,
    Choose(String),
    Create(String),
    Bind,
}
impl Job {
    pub fn changes_route(&self) -> bool {
        matches!(
            self,
            Self::Login
                | Self::Renew
                | Self::EnableChat
                | Self::Read
                | Self::Choose(_)
                | Self::Create(_)
                | Self::Bind
        )
    }
}
pub(crate) struct Api {
    http: ureq::Agent,
    service: Service,
    #[cfg(test)]
    base: Option<String>,
}
fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
fn tags(v: &Value) -> String {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}
fn first(data: &Value) -> Result<&Value> {
    data.get("data")
        .or_else(|| data.get("items"))
        .and_then(|v| v.get(0))
        .ok_or_else(|| "La plataforma no devolvió datos del canal o evento.".into())
}
fn choices(data: &Value, service: Service) -> Vec<Choice> {
    data.get("data")
        .or_else(|| data.get("items"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let (id, name) = match service {
                Twitch => (string(&row["id"]), string(&row["name"])),
                Kick => (row["id"].as_u64()?.to_string(), string(&row["name"])),
                YouTube if row["snippet"]["assignable"] == true => {
                    (string(&row["id"]), string(&row["snippet"]["title"]))
                }
                YouTube => return None,
            };
            (!id.is_empty() && !name.is_empty()).then_some(Choice { id, name })
        })
        .collect()
}
fn yt_fields(snippet: &Value, categories: &[Choice]) -> Result<Metadata> {
    let id = required(&snippet["categoryId"], "El video no tiene categoría")?;
    Ok(Metadata {
        title: required(&snippet["title"], "El video no tiene título")?,
        description: string(&snippet["description"]),
        tags: tags(&snippet["tags"]),
        language: string(&snippet["defaultLanguage"]),
        category: categories
            .iter()
            .find(|x| x.id == id)
            .cloned()
            .unwrap_or_else(|| Choice {
                name: format!("Categoría {id}"),
                id,
            }),
    })
}
fn yt_update(a: &Account, video: &Value) -> Result<Value> {
    let current = &video["snippet"];
    let fields = &a.draft;
    fields.validate(YouTube)?;
    let prior = yt_fields(current, &a.results)?;
    if prior.title != a.saved.title
        || prior.category.id != a.saved.category.id
        || prior.description != a.saved.description
        || prior.tags != a.saved.tags
    {
        return Err("El video cambió en YouTube. Recargá sus datos antes de guardar.".into());
    }
    let mut snippet = json!({"title":fields.title.trim(),"description":fields.description,"categoryId":fields.category.id});
    for key in ["defaultLanguage", "defaultAudioLanguage"] {
        if current[key].is_string() {
            snippet[key] = current[key].clone()
        }
    }
    if fields.tags == a.saved.tags {
        if current["tags"].is_array() {
            snippet["tags"] = current["tags"].clone()
        }
    } else if !fields.tags().is_empty() {
        snippet["tags"] = json!(fields.tags())
    }
    Ok(json!({"id":a.event,"snippet":snippet}))
}
impl Api {
    pub(crate) fn new(service: Service) -> Self {
        Self {
            http: oauth::agent(),
            service,
            #[cfg(test)]
            base: None,
        }
    }
    fn request(
        &self,
        a: &Account,
        path: &str,
        args: &[(&str, &str)],
        method: &str,
        body: Value,
    ) -> Result<Value> {
        let root = match self.service {
            Twitch if path == "validate" => "https://id.twitch.tv/oauth2/",
            Twitch => "https://api.twitch.tv/helix/",
            Kick => "https://api.kick.com/public/v1/",
            YouTube => "https://www.googleapis.com/youtube/v3/",
        };
        #[cfg(test)]
        let root = self.base.as_deref().unwrap_or(root);
        let mut url = url::Url::parse(&format!("{root}{path}")).map_err(|_| "Ruta inválida")?;
        if !args.is_empty() {
            url.query_pairs_mut().extend_pairs(args);
        }
        let auth = format!("Bearer {}", a.tokens.access);
        macro_rules! headers {
            ($req:expr) => {{
                let req = $req.header("Authorization", &auth);
                if self.service == Twitch {
                    req.header("Client-Id", a.client.id.trim())
                } else {
                    req
                }
            }};
        }
        let response = match method {
            "GET" => headers!(self.http.get(url.as_str())).call(),
            "PATCH" => headers!(self.http.patch(url.as_str())).send_json(&body),
            "PUT" => headers!(self.http.put(url.as_str())).send_json(&body),
            "POST" if body.is_null() => headers!(self.http.post(url.as_str())).send_empty(),
            "POST" => headers!(self.http.post(url.as_str())).send_json(&body),
            _ => return Err("Método inválido".into()),
        };
        oauth::decode(response, false)
    }
    pub(crate) fn get(&self, a: &Account, path: &str, args: &[(&str, &str)]) -> Result<Value> {
        self.request(a, path, args, "GET", Value::Null)
    }
    pub(crate) fn post_chat(&self, a: &Account, room: &str, text: &str) -> Result<()> {
        let text = text.trim();
        let max = if self.service == YouTube { 200 } else { 500 };
        if !a.linked() || a.owner.is_empty() || (self.service != YouTube && !a.tokens.write_chat) {
            return Err("Habilitá el envío en Canales".into());
        }
        if text.is_empty() || text.chars().count() > max || text.chars().any(char::is_control) {
            return Err(format!("Usá entre 1 y {max} caracteres"));
        }
        // Never repeat a POST on a timeout. Delivery may have succeeded.
        let sent = match self.service {
            Twitch => {
                let r = self.request(
                    a,
                    "chat/messages",
                    &[],
                    "POST",
                    json!({"broadcaster_id":a.owner,"sender_id":a.owner,"message":text}),
                )?;
                r["data"][0]["is_sent"] == true
            }
            Kick => {
                let id = a.owner.parse::<u64>().map_err(|_| "ID de Kick inválido")?;
                let r = self.request(
                    a,
                    "chat",
                    &[],
                    "POST",
                    json!({"broadcaster_user_id":id,"type":"user","content":text}),
                )?;
                r["data"]["is_sent"] == true
            }
            YouTube => {
                if room.is_empty() {
                    return Err("Falta el chat activo del evento".into());
                }
                let r=self.request(a,"liveChat/messages",&[("part","snippet")],"POST",json!({"snippet":{"liveChatId":room,"type":"textMessageEvent","textMessageDetails":{"messageText":text}}}))?;
                r["id"].as_str().is_some_and(|s| !s.is_empty())
            }
        };
        if sent {
            Ok(())
        } else {
            Err("El servicio no confirmó el envío".into())
        }
    }
    fn twitch_id(&self, a: &mut Account) -> Result<()> {
        let data = self.get(a, "validate", &[])?;
        if let Some(scopes) = data["scopes"].as_array() {
            a.tokens.write_chat = scopes.iter().any(|v| v == "user:write:chat");
        }
        if data["client_id"] != a.client.id.trim() {
            return Err("El token corresponde a otra aplicación.".into());
        }
        a.set_owner(
            required(&data["user_id"], "Falta el usuario")?,
            required(&data["login"], "Falta el canal")?,
        )?;
        a.channel = a.name.clone();
        a.validate_by = now() + 3000;
        if let Some(expires) = data["expires_in"].as_u64() {
            a.tokens.expires = now().saturating_add(expires)
        }
        Ok(())
    }
    fn read(&self, a: &mut Account) -> Result<String> {
        let (server, key) = match self.service {
            Twitch => {
                self.twitch_id(a)?;
                let args = [("broadcaster_id", a.owner.as_str())];
                let info = self.get(a, "channels", &args)?;
                let data = first(&info)?;
                let keys = self.get(a, "streams/key", &args)?;
                a.load(Metadata {
                    title: string(&data["title"]),
                    category: Choice {
                        id: string(&data["game_id"]),
                        name: string(&data["game_name"]),
                    },
                    language: string(&data["broadcaster_language"]),
                    tags: tags(&data["tags"]),
                    ..Default::default()
                });
                (
                    crate::settings::SERVICES[0].1.to_owned(),
                    string(&first(&keys)?["stream_key"]),
                )
            }
            Kick => {
                let info = self.get(a, "channels", &[])?;
                let data = first(&info)?;
                let stream = &data["stream"];
                a.set_owner(
                    data["broadcaster_user_id"]
                        .as_u64()
                        .ok_or("Falta el canal de Kick")?
                        .to_string(),
                    required(&data["slug"], "Falta el nombre del canal")?,
                )?;
                a.channel = a.name.clone();
                a.load(Metadata {
                    title: string(&data["stream_title"]),
                    category: Choice {
                        id: data["category"]["id"]
                            .as_u64()
                            .map(|n| n.to_string())
                            .unwrap_or_default(),
                        name: string(&data["category"]["name"]),
                    },
                    language: string(&stream["language"]),
                    tags: tags(&stream["custom_tags"]),
                    ..Default::default()
                });
                (string(&stream["url"]), string(&stream["key"]))
            }
            YouTube => {
                let info = self.get(a, "channels", &[("mine", "true"), ("part", "snippet")])?;
                let data = first(&info)?;
                a.set_owner(
                    required(&data["id"], "Falta el canal")?,
                    required(&data["snippet"]["title"], "Falta el nombre del canal")?,
                )?;
                self.list(a)?;
                if a.event.is_empty() {
                    return Ok("Elegí un directo o creá uno privado.".into());
                }
                if !a.events.iter().any(|item| item.id == a.event) {
                    a.clear_event();
                    return Ok("El evento ya no está activo. Elegí otro.".into());
                }
                return self.choose(a, &a.event.clone());
            }
        };
        a.server = server;
        a.key = key;
        Ok(if a.ready() {
            "Datos del canal actualizados."
        } else {
            "Sin acceso a la clave. Revisá los permisos de emisión."
        }
        .into())
    }
    fn search(&self, a: &mut Account) -> Result<String> {
        let query = a.query.trim();
        let data = match self.service {
            Twitch => self.get(a, "search/categories", &[("query", query)])?,
            Kick => self.get(a, "categories", &[("q", query)])?,
            YouTube => self.get(
                a,
                "videoCategories",
                &[("part", "snippet"), ("regionCode", "AR"), ("hl", "es")],
            )?,
        };
        a.results = choices(&data, self.service);
        Ok(if a.results.is_empty() {
            "No hubo coincidencias."
        } else {
            "Elegí una categoría."
        }
        .into())
    }
    fn list(&self, a: &mut Account) -> Result<String> {
        let mut events = vec![];
        for status in ["active", "upcoming"] {
            let data = self.get(
                a,
                "liveBroadcasts",
                &[
                    ("part", "snippet"),
                    ("broadcastType", "all"),
                    ("broadcastStatus", status),
                    ("maxResults", "50"),
                ],
            )?;
            for item in data["items"].as_array().into_iter().flatten() {
                let label = if status == "active" {
                    "En vivo"
                } else {
                    "Próximo"
                };
                let date = string(&item["snippet"]["scheduledStartTime"]);
                events.push(Choice {
                    id: required(&item["id"], "Evento inválido")?,
                    name: format!("{label} · {} · {date}", string(&item["snippet"]["title"])),
                })
            }
        }
        a.events = events;
        Ok("Lista de directos actualizada.".into())
    }
    fn video(&self, a: &Account, id: &str) -> Result<Value> {
        let info = self.get(a, "videos", &[("part", "snippet,status"), ("id", id)])?;
        let v = first(&info)?;
        if v["snippet"]["channelId"] != a.owner || v["id"] != id {
            return Err("El evento no pertenece al canal conectado.".into());
        }
        Ok(v.clone())
    }
    fn choose(&self, a: &mut Account, id: &str) -> Result<String> {
        let info = self.get(
            a,
            "liveBroadcasts",
            &[("part", "contentDetails,status"), ("id", id)],
        )?;
        let event = first(&info)?;
        if matches!(
            event["status"]["lifeCycleStatus"].as_str(),
            Some("complete" | "revoked")
        ) {
            return Err("El evento ya terminó.".into());
        }
        let bound = string(&event["contentDetails"]["boundStreamId"]);
        let video = self.video(a, id)?;
        if a.results.is_empty() {
            self.search(a)?;
        }
        let fields = yt_fields(&video["snippet"], &a.results)?;
        let mut key = String::new();
        let mut server = String::new();
        if !bound.is_empty() {
            let streams = self.get(a, "liveStreams", &[("part", "cdn"), ("id", &bound)])?;
            let ingest = &first(&streams)?["cdn"]["ingestionInfo"];
            server = string(&ingest["rtmpsIngestionAddress"]);
            key = string(&ingest["streamName"]);
        }
        a.load(fields);
        a.visibility = match video["status"]["privacyStatus"].as_str() {
            Some("private") => "Privado",
            Some("unlisted") => "No listado",
            Some("public") => "Público",
            _ => "Sin datos",
        }
        .into();
        a.bound = !bound.is_empty();
        a.event = id.into();
        a.channel = id.into();
        a.server = server;
        a.key = key;
        Ok(if a.ready() {
            "Evento listo para emitir."
        } else if a.bound {
            "Este evento no ofrece entrada RTMPS."
        } else {
            "Falta asociar una entrada de video."
        }
        .into())
    }
    fn create(&self, a: &mut Account, title: &str) -> Result<String> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 100 || title.contains(['<', '>']) {
            return Err("Revisá el título del evento.".into());
        }
        let date = time::OffsetDateTime::now_utc() + time::Duration::minutes(5);
        let iso = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:00Z",
            date.year(),
            date.month() as u8,
            date.day(),
            date.hour(),
            date.minute()
        );
        let res=self.request(a,"liveBroadcasts",&[("part","snippet,status,contentDetails")],"POST",
            json!({"snippet":{"title":title,"scheduledStartTime":iso},"status":{"privacyStatus":"private"},
                "contentDetails":{"enableAutoStart":false,"enableAutoStop":false}}))?;
        let id = required(
            &res["id"],
            "Comprobá el evento en YouTube Studio antes de volver a crearlo.",
        )?;
        a.clear_event();
        a.events.push(Choice {
            id: id.clone(),
            name: format!("Privado · {title}"),
        });
        a.event = id.clone();
        self.choose(a, &id)
            .map_err(|_| "Evento privado creado. Volvé a cargar sus datos.".to_owned())
    }
    fn bind(&self, a: &mut Account) -> Result<String> {
        let id = a.event.clone();
        let info = self.get(
            a,
            "liveBroadcasts",
            &[("part", "contentDetails"), ("id", &id)],
        )?;
        if !string(&first(&info)?["contentDetails"]["boundStreamId"]).is_empty() {
            return self.choose(a, &id);
        }
        let res=self.request(a,"liveStreams",&[("part","snippet,cdn,contentDetails")],"POST",
            json!({"snippet":{"title":"Prisma Studio"},"cdn":{"frameRate":"variable","resolution":"variable","ingestionType":"rtmp"},"contentDetails":{"isReusable":true}}))?;
        let stream = required(&res["id"], "Revisá la entrada en YouTube Studio.")?;
        self.request(
            a,
            "liveBroadcasts/bind",
            &[("part", "id"), ("id", &id), ("streamId", &stream)],
            "POST",
            Value::Null,
        )
        .map_err(|_| {
            "Entrada creada. Revisá la asociación en YouTube Studio antes de reintentar.".to_owned()
        })?;
        self.choose(a, &id)
            .map_err(|_| "Entrada asociada. Recargá el evento.".to_owned())
    }
    fn save(&self, a: &mut Account) -> Result<String> {
        if self.service == YouTube {
            let video = self.video(a, &a.event)?;
            let payload = yt_update(a, &video)?;
            self.request(a, "videos", &[("part", "snippet")], "PUT", payload)?;
        } else {
            let payload = a.draft.patch(self.service, &a.saved)?;
            let query = [("broadcaster_id", a.owner.as_str())];
            self.request(
                a,
                "channels",
                if self.service == Twitch { &query } else { &[] },
                "PATCH",
                payload,
            )?;
        }
        a.draft.title = a.draft.title.trim().into();
        a.saved = a.draft.clone();
        Ok(format!("Cambios aplicados en {}.", self.service.name()))
    }
    fn execute(&self, a: &mut Account, job: &Job) -> Result<String> {
        match job {
            Job::Login | Job::Read => self.read(a),
            Job::Search => self.search(a),
            Job::Check => {
                if self.service == Twitch {
                    self.twitch_id(a)?
                }
                Ok(String::new())
            }
            Job::Save => self.save(a),
            Job::List if self.service == YouTube => self.list(a),
            Job::Choose(id) if self.service == YouTube => self.choose(a, id),
            Job::Create(title) if self.service == YouTube => self.create(a, title),
            Job::Bind if self.service == YouTube => self.bind(a),
            _ => Err("Operación no disponible en este canal.".into()),
        }
    }
}
impl Account {
    fn clear_event(&mut self) {
        self.channel.clear();
        self.server.clear();
        self.key.clear();
        self.bound = false;
        self.event.clear();
        self.visibility.clear();
        self.load(Metadata::default());
    }
    fn renew(&mut self, api: &Api, tokens: Tokens) -> Result<String> {
        // Check the identity before replacing any data. Never carry edits over to a different owner.
        let mut candidate = self.clone();
        candidate.tokens = tokens;
        let msg = api.read(&mut candidate)?;
        if self.dirty() {
            if candidate.event != self.event {
                return Err(
                    "El evento cambió. Conservá el borrador antes de cambiar de evento.".into(),
                );
            }
            candidate.saved = self.saved.clone();
            candidate.draft = self.draft.clone();
        }
        *self = candidate;
        Ok(format!("Acceso renovado. {msg}"))
    }
    pub fn run(&mut self, service: Service, job: &Job, cancel: &AtomicBool) -> Result<String> {
        let api = Api::new(service);
        if matches!(job, Job::Renew | Job::EnableChat) {
            let tokens = oauth::authorize(
                &api.http,
                service,
                &self.client,
                cancel,
                self.tokens.write_chat || *job == Job::EnableChat,
            )?;
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Acceso cancelado.".into());
            }
            return self.renew(&api, tokens);
        }
        if *job == Job::Login {
            self.tokens = oauth::authorize(&api.http, service, &self.client, cancel, false)?;
        } else if self.tokens.expires <= now() + 120 {
            self.tokens.refresh(&api.http, service, &self.client)?;
        }
        match api.execute(self, job) {
            Err(e) if e == oauth::UNAUTHORIZED && !matches!(job, Job::Create(_) | Job::Bind) => {
                self.tokens.refresh(&api.http, service, &self.client)?;
                api.execute(self, job)
            }
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Target;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };
    // Real HTTP requests over loopback, with canned provider replies.
    fn local(
        service: Service,
        replies: Vec<Value>,
    ) -> (Api, Account, thread::JoinHandle<Vec<(String, Value)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut api = Api::new(service);
        api.base = Some(format!("http://{}/", listener.local_addr().unwrap()));
        let received = thread::spawn(move || {
            let mut all = vec![];
            for reply in replies {
                let mut sock = listener.accept().unwrap().0;
                sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut req = BufReader::new(&sock);
                let mut header = String::new();
                while !header.ends_with("\r\n\r\n") {
                    assert!(req.read_line(&mut header).unwrap() > 0)
                }
                let lower = header.to_lowercase();
                assert!(lower.contains("authorization: bearer demo"));
                if service == Twitch {
                    assert!(lower.contains("client-id: prisma"))
                }
                let len = lower
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap_or("0")
                    .parse::<usize>()
                    .unwrap();
                let mut body = vec![0; len];
                req.read_exact(&mut body).unwrap();
                all.push((
                    header.lines().next().unwrap().to_owned(),
                    serde_json::from_slice(&body).unwrap_or(Value::Null),
                ));
                let (status, data) = if reply.is_null() {
                    ("204 No Content", String::new())
                } else {
                    ("200 OK", reply.to_string())
                };
                write!(sock,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{data}",data.len()).unwrap();
            }
            all
        });
        let mut a = Account::default();
        a.client.id = "prisma".into();
        a.tokens.access = "demo".into();
        (api, a, received)
    }
    #[test]
    fn official_chat_writes_only_to_selected_owner() {
        for (service, reply, path) in [
            (Twitch, json!({"data":[{"is_sent":true}]}), "chat/messages"),
            (Kick, json!({"data":{"is_sent":true}}), "chat"),
            (
                YouTube,
                json!({"id":"abc"}),
                "liveChat/messages?part=snippet",
            ),
        ] {
            let (api, mut a, req) = local(service, vec![reply]);
            a.owner = "42".into();
            if service != YouTube {
                assert!(api.post_chat(&a, "live", "hola").is_err());
            }
            a.tokens.write_chat = true;
            assert!(api.post_chat(&a, "live", &"a".repeat(501)).is_err());
            api.post_chat(&a, "live", "hola 🦀").unwrap();
            let written = req.join().unwrap();
            let (line, body) = &written[0];
            assert!(line.starts_with(&format!("POST /{path} HTTP")));
            match service {
                Twitch => assert_eq!(
                    body,
                    &json!({"sender_id":"42","broadcaster_id":"42","message":"hola 🦀"})
                ),
                Kick => assert_eq!(
                    body,
                    &json!({"type":"user","broadcaster_user_id":42,"content":"hola 🦀"})
                ),
                YouTube => {
                    assert_eq!(body["snippet"]["liveChatId"], "live");
                    assert_eq!(
                        body["snippet"]["textMessageDetails"]["messageText"],
                        "hola 🦀"
                    );
                }
            }
        }
        let (api, mut a, req) = local(Twitch, vec![json!({"data":[{"is_sent":false}]})]);
        a.tokens.write_chat = true;
        a.owner = "42".into();
        assert!(api.post_chat(&a, "", "hola").is_err());
        req.join().unwrap();
    }
    #[test]
    fn twitch_reads_key_and_patches_only_changed_fields() {
        let (api, mut a, requests) = local(
            Twitch,
            vec![
                json!({"client_id":"prisma","user_id":"44","login":"caster","expires_in":3600}),
                json!({"data":[{"title":"Antes","game_id":"123","game_name":"Just Chatting","broadcaster_language":"es","tags":["Prisma"]}]}),
                json!({"data":[{"stream_key":"test-key"}]}),
                json!({"data":[{"id":"71","name":"Demo"}]}),
                Value::Null,
            ],
        );
        api.read(&mut a).unwrap();
        assert!(a.ready());
        assert_eq!(a.channel, "caster");
        a.query = "demo & 2".into();
        api.search(&mut a).unwrap();
        a.draft.category = a.results[0].clone();
        a.draft.title = "Después".into();
        api.save(&mut a).unwrap();
        assert!(!a.dirty());
        let r = requests.join().unwrap();
        assert!(r[2].0.contains("/streams/key?broadcaster_id=44"));
        assert!(r[3].0.contains("demo+%26+2"));
        assert!(r[4].0.starts_with("PATCH /channels?broadcaster_id=44"));
        assert_eq!(r[4].1, json!({"game_id":"71","title":"Después"}));
    }
    #[test]
    fn kick_numeric_category_and_separate_chat() {
        let (api, mut a, requests) = local(
            Kick,
            vec![
                json!({"data":[{"slug":"caster","broadcaster_user_id":7,"stream_title":"Título","category":{"id":1,"name":"Antes"},
                "stream":{"key":"key","url":"rtmps://example.test/app","custom_tags":["Old"]}}]}),
                json!({"data":[{"id":31,"name":"Demo"}]}),
                Value::Null,
            ],
        );
        api.read(&mut a).unwrap();
        a.query = "Demo".into();
        api.search(&mut a).unwrap();
        a.draft.category = a.results[0].clone();
        a.draft.tags = "".into();
        api.save(&mut a).unwrap();
        let r = requests.join().unwrap();
        assert!(r[1].0.contains("/categories?q=Demo"));
        assert_eq!(r[2].1, json!({"category_id":31,"custom_tags":[]}));
        let mut target = Target::new("Kick", "rtmp://manual.test/app");
        target.account = a;
        assert_eq!(target.connection(), ("rtmps://example.test/app", "key"));
        assert_eq!(target.chat_route(), ("caster", String::new()));
        target.account = Account::default();
        assert_eq!(target.connection().0, "rtmp://manual.test/app");
    }
    #[test]
    fn youtube_private_event_bind_update_and_conflict() {
        let video = json!({"id":"event","snippet":{"title":"Evento","categoryId":"10","channelId":"mine","defaultAudioLanguage":"es","description":"Intro","tags":["a","b"]},"status":{"privacyStatus":"private"}});
        let videos = json!({"items":[video]});
        let event = json!({"items":[{"contentDetails":{}}]});
        let (api, mut a, requests) = local(
            YouTube,
            vec![
                json!({"id":"event"}),
                event.clone(),
                videos.clone(),
                json!({"items":[{"id":"10","snippet":{"title":"Música","assignable":true}}]}),
                event,
                json!({"id":"stream"}),
                json!({"id":"event"}),
                json!({"items":[{"contentDetails":{"boundStreamId":"stream"}}]}),
                videos.clone(),
                json!({"items":[{"cdn":{"ingestionInfo":{"rtmpsIngestionAddress":"rtmps://example.test/live2","streamName":"demo-key"}}}]}),
                videos,
                json!({"id":"event"}),
            ],
        );
        a.owner = "mine".into();
        api.create(&mut a, "Evento").unwrap();
        assert!(!a.ready());
        api.bind(&mut a).unwrap();
        assert!(a.ready());
        assert_eq!(a.channel, "event");
        assert_eq!(a.saved.category.name, "Música");
        a.draft.title = "Nuevo".into();
        api.save(&mut a).unwrap();
        assert!(yt_update(&a, &video).is_err());
        let r = requests.join().unwrap();
        assert_eq!(r[0].1["status"]["privacyStatus"], "private");
        assert_eq!(r[0].1["contentDetails"]["enableAutoStart"], false);
        assert!(r[6]
            .0
            .contains("liveBroadcasts/bind?part=id&id=event&streamId=stream"));
        assert_eq!(r[6].1, Value::Null);
        assert!(r[11].0.starts_with("PUT /videos?part=snippet"));
        assert_eq!(
            r[11].1,
            json!({"id":"event","snippet":{"title":"Nuevo","description":"Intro","defaultAudioLanguage":"es","tags":["a","b"],"categoryId":"10"}})
        );
    }
    #[test]
    fn renew_keeps_drafts_and_rejects_another_owner() {
        let data = |id| json!({"data":[{"slug":"demo","broadcaster_user_id":id,"stream_title":"directo","stream":{"url":"rtmps://example.test/app","key":"key"}}]});
        let (api, mut a, requests) = local(Kick, vec![data(8), data(7)]);
        a.owner = "7".into();
        a.draft.title = "mi borrador".into();
        let new_tokens = a.tokens.clone();
        a.tokens.access = "original".into();
        assert!(a.renew(&api, new_tokens.clone()).is_err());
        assert_eq!(a.tokens.access, "original");
        a.renew(&api, new_tokens).unwrap();
        assert_eq!(a.draft.title, "mi borrador");
        assert!(a.dirty());
        assert_eq!(requests.join().unwrap().len(), 2);
    }
    #[test]
    fn metadata_validation() {
        let mut m = Metadata {
            title: "Prueba".into(),
            language: "es".into(),
            tags: "con espacio".into(),
            ..Default::default()
        };
        assert!(m.validate(Twitch).is_err());
        m.tags = "Español, Argentina".into();
        assert!(m.validate(Twitch).is_ok());
        m.title = "a".repeat(141);
        assert!(m.validate(Twitch).is_err());
        assert!(m.validate(YouTube).is_err());
    }
}
