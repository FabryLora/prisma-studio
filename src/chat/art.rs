use super::{images::Images, Feed, Line};
use crate::{
    accounts::{Account, Api},
    config::Target,
    oauth::Service,
    ui::{bold, BLUE, MUTED, TEXT},
};
use eframe::egui::*;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
type Map = HashMap<String, String>;
#[cfg(test)]
mod tests;
fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
#[derive(Default)]
pub struct Style {
    pub badges: Vec<(String, String)>,
    pub color: Option<Color32>,
    pub display: String,
    pub emotes: Map,
}
fn color(hex: &str) -> Option<Color32> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    let c = Color32::from_rgb(r, g, b);
    Some(if (r as u32 * 3 + g as u32 * 6 + b as u32) < 950 {
        c.lerp_to_gamma(Color32::WHITE, 0.36)
    } else {
        c
    })
}
impl Style {
    pub fn twitch(
        badges: Option<&str>,
        hex: Option<&str>,
        emotes: Option<&str>,
        display: Option<&str>,
        body: &str,
    ) -> Self {
        let mut s = Self {
            color: hex.and_then(color),
            display: display.unwrap_or_default().chars().take(80).collect(),
            ..Default::default()
        };
        for badge in badges.unwrap_or_default().split(',').take(12) {
            if let Some((kind, v)) = badge.split_once('/') {
                s.badges.push((kind.into(), v.into()))
            }
        }
        for e in emotes.unwrap_or_default().split('/').take(64) {
            let Some((id, range)) = e.split_once(':') else {
                continue;
            };
            let Some((a, b)) = range.split(',').next().and_then(|v| v.split_once('-')) else {
                continue;
            };
            let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) else {
                continue;
            };
            if a <= b && b < 2048 && b - a < 100 && safe_id(id) {
                let code: String = body.chars().skip(a).take(b - a + 1).collect();
                if !code.is_empty() {
                    s.emotes.insert(
                        code,
                        format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0"),
                    );
                }
            }
        }
        s
    }
    pub fn kick(v: &Value) -> Self {
        let info = &v["sender"]["identity"];
        let mut s = Self {
            color: info["color"].as_str().and_then(color),
            ..Default::default()
        };
        for b in info["badges"].as_array().into_iter().flatten().take(12) {
            if let Some(kind) = b["type"].as_str() {
                let count = b["count"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                s.badges.push((kind.into(), count));
            }
        }
        s
    }
    pub fn youtube(v: &Value) -> Self {
        let mut s = Self::default();
        for (flag, role) in [
            ("isChatOwner", "broadcaster"),
            ("isChatModerator", "moderator"),
            ("isChatSponsor", "member"),
            ("isVerified", "verified"),
        ] {
            if v["authorDetails"][flag] == true {
                s.badges.push((role.into(), String::new()))
            }
        }
        s
    }
}
pub fn logo(ui: &mut Ui, provider: &str, side: f32) -> Response {
    let data: &[u8] = match provider {
        "Twitch" => include_bytes!("icons/twitch.png"),
        "Kick" => include_bytes!("icons/kick.png"),
        "YouTube" => include_bytes!("icons/youtube.png"),
        "Facebook" => include_bytes!("icons/facebook.png"),
        "TikTok" => include_bytes!("icons/tiktok.png"),
        _ => return ui.label(RichText::new("◆").color(BLUE)),
    };
    let id = Id::new(("chat-logo", provider));
    let tex = ui
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let pixels = image::load_from_memory(data).expect("logo").into_rgba8();
            let img = ColorImage::from_rgba_unmultiplied(
                [pixels.width() as usize, pixels.height() as usize],
                &pixels,
            );
            let tex = ui.ctx().load_texture(provider, img, Default::default());
            ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        });
    ui.image((tex.id(), vec2(side, side)))
}

fn catalog(json: &Value, kind: &str) -> Map {
    let mut out = Map::new();
    let arrays = if kind == "7tv" {
        vec![&json["emotes"], &json["emote_set"]["emotes"]]
    } else {
        vec![json, &json["channelEmotes"], &json["sharedEmotes"]]
    };
    for e in arrays
        .into_iter()
        .filter_map(Value::as_array)
        .flatten()
        .take(4000)
    {
        let Some(name) = e["name"].as_str().or_else(|| e["code"].as_str()) else {
            continue;
        };
        let id = e["id"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| e["id"].as_u64().map(|n| n.to_string()))
            .unwrap_or_default();
        if !safe_id(&id) || name.len() > 100 {
            continue;
        }
        let url = match kind {
            "7tv" => format!("https://cdn.7tv.app/emote/{id}/2x.webp"),
            "ffz" => format!("https://cdn.betterttv.net/frankerfacez_emote/{id}/2"),
            _ => format!("https://cdn.betterttv.net/emote/{id}/2x"),
        };
        out.insert(name.into(), url);
    }
    out
}
fn twitch_badges(api: &Api, a: &Account) -> Map {
    let mut map = Map::new();
    for (path, args) in [
        ("chat/badges/global", vec![]),
        ("chat/badges", vec![("broadcaster_id", a.owner.as_str())]),
    ] {
        if let Ok(data) = api.get(a, path, &args) {
            for set in data["data"].as_array().into_iter().flatten() {
                for v in set["versions"].as_array().into_iter().flatten() {
                    if let (Some(kind), Some(id), Some(url)) = (
                        set["set_id"].as_str(),
                        v["id"].as_str(),
                        v["image_url_2x"].as_str(),
                    ) {
                        map.insert(format!("{kind}/{id}"), url.into());
                    }
                }
            }
        }
    }
    map
}
fn endpoints(platform: &str, id: &str) -> Vec<(&'static str, String)> {
    let root = "https://api.betterttv.net/3/cached";
    if id.is_empty() {
        return vec![
            ("ffz", format!("{root}/frankerfacez/emotes/global")),
            ("bttv", format!("{root}/emotes/global")),
            ("7tv", "https://7tv.io/v3/emote-sets/global".into()),
        ];
    }
    if !id.bytes().all(|b| b.is_ascii_digit()) || id.len() > 30 {
        return vec![];
    }
    let mut list = vec![];
    if platform == "Twitch" {
        list.push(("ffz", format!("{root}/frankerfacez/users/twitch/{id}")));
        list.push(("bttv", format!("{root}/users/twitch/{id}")));
    }
    if matches!(platform, "Twitch" | "Kick") {
        list.push((
            "7tv",
            format!(
                "https://7tv.io/v3/users/{}/{id}",
                platform.to_ascii_lowercase()
            ),
        ));
    }
    list
}
fn load_codes(platform: &str, id: &str) -> Map {
    let mut map = Map::new();
    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(7)))
        .max_redirects(0)
        .build()
        .into();
    for (kind, url) in endpoints(platform, id) {
        if let Ok(mut r) = http.get(&url).call() {
            if let Ok(v) = r
                .body_mut()
                .with_config()
                .limit(12_000_000)
                .read_json::<Value>()
            {
                map.extend(catalog(&v, kind))
            }
        }
    }
    map
}

pub struct Art {
    pub compact: bool,
    search: String,
    pub animate: bool,
    pub extra: bool,
    pub show_time: bool,
    pub show_badges: bool,
    images: Images,
    requested: HashSet<String>,
    maps: HashMap<String, Map>,
    tx: Sender<(String, Map)>,
    rx: Receiver<(String, Map)>,
}
impl Default for Art {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            compact: true,
            search: String::new(),
            animate: true,
            extra: true,
            show_time: true,
            show_badges: true,
            images: Default::default(),
            requested: Default::default(),
            maps: Default::default(),
            tx,
            rx,
        }
    }
}
impl Feed {
    pub fn brand(&self) -> &str {
        if self.provider == "WebSocket" {
            self.name.as_str()
        } else {
            &self.provider
        }
    }
    fn key(&self) -> String {
        format!("{}-{}", self.provider, self.room_id)
    }
}
impl Art {
    pub fn refresh(&mut self) {
        self.requested.clear();
        self.maps.clear();
        (self.tx, self.rx) = mpsc::channel();
    }
    pub fn update(&mut self, feeds: &[Feed], targets: &[Target], demo: bool) {
        self.images.poll();
        for (key, map) in self.rx.try_iter() {
            self.maps.insert(key, map);
        }
        if demo || feeds.is_empty() {
            return;
        }
        if self.extra && self.requested.insert("global".into()) {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(("global".into(), load_codes("", "")));
            });
        }
        for f in feeds
            .iter()
            .filter(|f| matches!(f.provider.as_str(), "Twitch" | "Kick") && !f.room_id.is_empty())
        {
            let key = f.key();
            if self.extra && self.requested.insert(key.clone()) {
                let tx = self.tx.clone();
                let p = f.provider.clone();
                let id = f.room_id.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((key, load_codes(&p, &id)));
                });
            }
            if f.provider != "Twitch" || !self.show_badges {
                continue;
            }
            let Some(t) = targets.iter().find(|t| {
                t.name == f.name
                    && t.provider == "Twitch"
                    && t.account.linked()
                    && t.account.owner == f.room_id
            }) else {
                continue;
            };
            let key = format!("badges-{}", f.room_id);
            if self.requested.insert(key.clone()) {
                let mut a = Account {
                    owner: t.account.owner.clone(),
                    ..Default::default()
                };
                a.client.id = t.account.client.id.clone();
                a.tokens.access = t.account.tokens.access.clone();
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((key, twitch_badges(&Api::new(Service::Twitch), &a)));
                });
            }
        }
    }
    fn badge(&mut self, ui: &mut Ui, f: &Feed, kind: &str, v: &str) {
        let months = v.parse::<u64>().unwrap_or(0);
        let url = if f.provider == "Kick" && kind == "subscriber" {
            f.badges
                .iter()
                .filter(|(n, _)| *n <= months)
                .max_by_key(|(n, _)| *n)
                .map(|(_, u)| u)
        } else if f.provider == "Twitch" {
            self.maps
                .get(&format!("badges-{}", f.room_id))
                .and_then(|m| m.get(&format!("{kind}/{v}")))
        } else {
            None
        };
        let title = format!("{kind} {v}");
        if url.is_some_and(|u| self.images.show(ui, u, 16., &title, self.animate)) {
            return;
        }
        let (bg, icon) = match kind {
            "broadcaster" | "owner" => (Color32::from_rgb(225, 50, 72), "▶"),
            "moderator" | "mod" => (Color32::from_rgb(19, 157, 106), "⚔"),
            "subscriber" | "member" | "founder" => (
                Color32::from_rgb(161, 83, 218),
                if months > 0 && f.brand() == "Kick" {
                    v
                } else {
                    "★"
                },
            ),
            "vip" => (Color32::from_rgb(219, 55, 139), "◆"),
            "verified" | "partner" => (Color32::from_rgb(71, 122, 225), "✓"),
            "premium" | "staff" => (Color32::from_rgb(92, 96, 213), "♛"),
            "sub_gifter" | "sub-gifter" | "gifter" => (Color32::from_rgb(199, 109, 47), "♥"),
            _ => (Color32::from_rgb(82, 94, 122), "✦"),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
        ui.painter().rect_filled(rect, 3, bg);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(if icon.len() > 2 && icon.is_ascii() {
                8.
            } else {
                11.
            }),
            Color32::WHITE,
        );
        response.on_hover_text(title);
    }
    pub fn picker(&mut self, ui: &mut Ui, feeds: &[Feed], draft: &mut String) {
        ui.menu_button("☺", |ui| {
            ui.set_width(246.);
            ui.label(RichText::new("Emotes").font(bold(14.)));
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("Buscar por nombre")
                    .desired_width(232.),
            );
            let mut choices = std::collections::BTreeMap::new();
            let filter = self.search.trim().to_lowercase();
            let all = !feeds.iter().any(|f| f.selected);
            let keys = std::iter::once("global".to_owned())
                .chain(feeds.iter().filter(|f| all || f.selected).map(Feed::key));
            for k in keys {
                if let Some(m) = self.maps.get(&k) {
                    for (name, url) in m {
                        if filter.is_empty() || name.to_lowercase().contains(&filter) {
                            choices.insert(name, url);
                        }
                    }
                }
            }
            if choices.is_empty() {
                ui.label("Sin emotes disponibles");
                return;
            }
            let entries: Vec<_> = choices.into_iter().collect();
            ScrollArea::vertical().max_height(236.).show_rows(
                ui,
                30.,
                entries.len(),
                |ui, rows| {
                    for row in rows {
                        let (name, url) = entries[row];
                        let r = ui.horizontal(|ui| {
                            ui.set_height(30.);
                            if !self.images.show(ui, url, 26., name, self.animate) {
                                ui.add_space(26.)
                            }
                            ui.add(Label::new(name).truncate());
                        });
                        if r.response
                            .interact(Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            if !draft.is_empty() && !draft.ends_with(' ') {
                                draft.push(' ')
                            }
                            draft.push_str(name);
                            draft.push(' ');
                            ui.close();
                        }
                    }
                },
            );
        })
        .response
        .on_hover_text("Insertar emote");
    }
    pub fn row(&mut self, ui: &mut Ui, f: &Feed, line: &Line) -> Option<String> {
        let mut query = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(4., 2.);
            ui.spacing_mut().interact_size.y = 18.;
            let body = ui.horizontal_wrapped(|ui| {
                if self.show_time {
                    ui.label(RichText::new(&line.time).size(11.).color(MUTED));
                }
                logo(ui, f.brand(), 16.).on_hover_text(&f.name);
                if self.show_badges {
                    for (kind, v) in &line.style.badges {
                        self.badge(ui, f, kind, v)
                    }
                }
                let user = if line.style.display.is_empty() {
                    &line.user
                } else {
                    &line.style.display
                };
                let c = line
                    .style
                    .color
                    .unwrap_or_else(|| crate::ui::platform(f.brand()));
                if ui
                    .add(
                        Label::new(RichText::new(user).font(bold(13.)).color(c))
                            .sense(Sense::click()),
                    )
                    .on_hover_text("Filtrar por autor")
                    .clicked()
                {
                    query = Some(format!("@{}", line.user))
                }
                if !self.compact {
                    ui.end_row();
                }
                let local = self.maps.get(&f.key());
                let global = self.maps.get("global");
                ui.spacing_mut().item_spacing = vec2(3., 2.);
                for word in line.text.split_whitespace() {
                    let kick = if f.brand() == "Kick" {
                        kick_code(word)
                    } else {
                        None
                    };
                    let url = line
                        .style
                        .emotes
                        .get(word)
                        .or_else(|| kick.as_ref().map(|(_, url)| url))
                        .or_else(|| {
                            if self.extra {
                                local
                                    .and_then(|m| m.get(word))
                                    .or_else(|| global.and_then(|m| m.get(word)))
                            } else {
                                None
                            }
                        });
                    let code = kick.as_ref().map_or(word, |(name, _)| *name);
                    if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(120., 30.)))
                        || !url.is_some_and(|u| self.images.show(ui, u, 26., code, self.animate))
                    {
                        ui.add(
                            Label::new(RichText::new(code).color(TEXT))
                                .wrap()
                                .selectable(true),
                        );
                    }
                }
            });
            body.response.interact(Sense::click()).context_menu(|ui| {
                if ui.button("Copiar mensaje").clicked() {
                    ui.ctx().copy_text(line.text.clone());
                    ui.close();
                }
                if ui.button("Ver mensajes del autor").clicked() {
                    query = Some(format!("@{}", line.user));
                    ui.close();
                }
            });
            ui.add_space(if self.compact { 3. } else { 5. });
        });
        query
    }
}
fn kick_code(word: &str) -> Option<(&str, String)> {
    let (id, name) = word
        .strip_prefix("[emote:")?
        .strip_suffix(']')?
        .split_once(':')?;
    if !safe_id(id) {
        return None;
    }
    Some((name, format!("https://files.kick.com/emotes/{id}/fullsize")))
}
