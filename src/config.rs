use crate::scene::Scene;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Target {
    pub name: String,
    pub server: String,
    pub key: String,
    pub enabled: bool,
    pub vertical: bool,
    pub audio_override: u32,
    pub provider: String,
    pub channel: String,
    pub token: String,
    pub chat: bool,
    pub account: crate::accounts::Account,
}
impl Default for Target {
    fn default() -> Self {
        Self::new(
            "Twitch",
            "rtmps://ingest.global-contribute.live-video.net:443/app",
        )
    }
}
impl Target {
    pub fn new(name: &str, url: &str) -> Self {
        Self {
            name: name.into(),
            server: url.into(),
            key: String::new(),
            enabled: false,
            vertical: name == "TikTok",
            audio_override: 0,
            provider: match name {
                "Twitch" | "YouTube" | "Kick" | "Facebook" => name,
                _ => "WebSocket",
            }
            .into(),
            channel: String::new(),
            token: String::new(),
            chat: false,
            account: Default::default(),
        }
    }
    pub fn connection(&self) -> (&str, &str) {
        if self.account.linked() {
            (&self.account.server, &self.account.key)
        } else {
            (&self.server, &self.key)
        }
    }
    pub fn chat_route(&self) -> (&str, String) {
        if self.account.linked() {
            (
                &self.account.channel,
                match self.provider.as_str() {
                    "Twitch" => self.account.tokens.access.clone(),
                    "YouTube" => format!("oauth:{}", self.account.tokens.access),
                    _ => String::new(),
                },
            )
        } else {
            (&self.channel, self.token.clone())
        }
    }
    pub fn mpeg_ts(&self) -> bool {
        let server = self.connection().0.trim();
        server.starts_with("srt://") || server.starts_with("rist://")
    }
    pub fn validate(&self) -> Result<(), String> {
        let (server, key) = self.connection();
        if self.account.linked() && !self.account.ready() {
            return Err(format!("Revisá la conexión de {} en Canales", self.name));
        }
        let url = url::Url::parse(server.trim()).map_err(|_| "Servidor de emisión inválido")?;
        if self.mpeg_ts() {
            if url.host_str().is_none() || url.port().is_none() {
                return Err(format!("{} necesita servidor y puerto", self.name));
            }
            return Ok(());
        }
        if !matches!(url.scheme(), "rtmp" | "rtmps")
            || url.host_str().is_none()
            || key.trim().is_empty()
        {
            return Err(format!(
                "{} necesita un servidor RTMP(S) y una clave",
                self.name
            ));
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
pub enum Aspect {
    #[default]
    Landscape,
    Portrait,
    Square,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub aspect: Aspect,
    pub vertical_height: u32,
    pub vertical_bitrate: u32,
    pub vertical_fit: bool,
    pub vertical_focus: u32,
    pub width: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub audio: u32,
    pub encoder: String,
    pub stream_options: serde_json::Value,
    pub record_encoder: String,
    pub record_options: serde_json::Value,
    pub record_mask: u32,
    pub stream_track: usize,
    pub vod_track: usize,
    pub track_rates: [u32; 6],
    pub hybrid: bool,
    pub retry_max: i32,
    pub retry_delay: i32,
    pub preserve_delay: bool,
    pub replay_mb: u32,
    pub filename: String,
    pub twitch_title: bool,
    pub custom_covers: bool,
    pub folder: PathBuf,
    pub extension: String,
    pub delay: u32,
    pub replay_seconds: u32,
    pub tracks: usize,
    pub targets: Vec<Target>,
    pub transition: String,
    pub duration: u32,
    pub hotkeys: bool,
    pub swap_preview: bool,
    pub shortcuts: std::collections::BTreeMap<String, u8>,
    pub auto_record: bool,
    pub auto_replay: bool,
    pub keep_local: bool,
    pub split_minutes: u32,
    pub split_mb: u32,
    pub monitor: (String, String),
    pub transitions: std::collections::BTreeMap<String, serde_json::Value>,
}
pub const SHORTCUTS: [(&str, &str, u8); 10] = [
    ("record", "Iniciar o detener grabación", b'R'),
    ("stream", "Iniciar o detener directo", b'E'),
    ("clip", "Guardar repetición", b'C'),
    ("transition", "Pasar a programa", 13),
    ("cut", "Corte", b'X'),
    ("mic", "Silenciar o activar micrófonos", b'M'),
    ("desktop", "Silenciar o activar escritorio", b'D'),
    ("snapshot", "Capturar programa en PNG", b'P'),
    ("buffer", "Activar o detener búfer", b'B'),
    ("studio", "Alternar modo estudio", b'S'),
];
impl Settings {
    pub fn recording_mask(&self) -> u32 {
        let mask = self.record_mask & 63;
        if mask == 0 {
            (1 << self.tracks.clamp(1, 6)) - 1
        } else {
            mask
        }
    }
    pub fn record_codec(&self) -> &str {
        if self.record_encoder.is_empty() {
            &self.encoder
        } else {
            &self.record_encoder
        }
    }
    pub fn shortcut(&self, action: &str, default: u8) -> u8 {
        self.shortcuts.get(action).copied().unwrap_or(default)
    }
    pub fn check_shortcuts(&self) -> Result<(), String> {
        let mut used = std::collections::HashSet::new();
        for (action, _, key) in SHORTCUTS {
            let key = self.shortcut(action, key);
            if key != 0 && (!matches!(key,13|65..=90|112..=123) || !used.insert(key)) {
                return Err("Elegí una tecla distinta para cada atajo o desactivalo".into());
            }
        }
        Ok(())
    }
    pub fn dimensions(&self) -> [u32; 2] {
        let short = self.width * 9 / 16;
        match self.aspect {
            Aspect::Landscape => [self.width, short],
            Aspect::Portrait => [short, self.width],
            Aspect::Square => [short, short],
        }
    }
}
impl Default for Settings {
    fn default() -> Self {
        let folder = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Videos/Prisma");
        Self {
            aspect: Aspect::Landscape,
            vertical_height: 1280,
            vertical_bitrate: 4500,
            vertical_fit: false,
            vertical_focus: 50,
            width: 1920,
            fps: 30,
            bitrate: 6000,
            audio: 160,
            encoder: "obs_x264".into(),
            stream_options: serde_json::json!({"keyint_sec":2}),
            record_encoder: String::new(),
            record_options: serde_json::json!({"rate_control":"CQP","cqp":21,"keyint_sec":2,"preset":"p5"}),
            record_mask: 0,
            stream_track: 1,
            vod_track: 0,
            track_rates: [0; 6],
            hybrid: false,
            retry_max: 15,
            retry_delay: 3,
            preserve_delay: true,
            replay_mb: 1024,
            twitch_title: false,
            custom_covers: true,
            filename: "Prisma %CCYY-%MM-%DD %hh-%mm-%ss".into(),
            folder,
            extension: "mkv".into(),
            delay: 0,
            replay_seconds: 30,
            tracks: 1,
            targets: vec![
                Target::default(),
                Target::new("YouTube", "rtmps://a.rtmps.youtube.com:443/live2"),
                Target::new("Kick", ""),
            ],
            transition: "fade_transition".into(),
            duration: 350,
            hotkeys: false,
            swap_preview: false,
            shortcuts: Default::default(),
            auto_record: false,
            auto_replay: false,
            keep_local: false,
            split_minutes: 0,
            split_mb: 0,
            monitor: ("default".into(), "Predeterminado".into()),
            transitions: Default::default(),
        }
    }
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Project {
    pub guides: crate::canvas::Guides,
    pub settings: Settings,
    pub scenes: Vec<Scene>,
    pub active: usize,
    pub global: Scene,
    pub web: [crate::webpanel::WebConfig; 2],
}

pub(crate) fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(format!(
                "Protección de Windows: {}",
                std::io::Error::last_os_error()
            ));
        }
        let v = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(v)
    }
}
impl Project {
    pub fn shared_sources(&self) -> crate::scene::SharedSources {
        self.scenes
            .iter()
            .flat_map(|s| &s.layers)
            .filter(|l| !l.shared_id.is_empty() && !l.ptr().is_null())
            .map(|l| {
                (
                    l.shared_id.clone(),
                    (
                        l.ptr(),
                        l.filters
                            .iter()
                            .filter_map(|f| f.handle.as_ref().map(|h| h.0))
                            .collect(),
                    ),
                )
            })
            .collect()
    }
    pub fn sync_layers(&mut self) {
        let mut changed = std::collections::HashMap::new();
        for l in self.scenes.iter_mut().flat_map(|scene| &mut scene.layers) {
            if l.import_size.is_some() {
                l.resolve_size();
            }
            if l.mix_dirty.replace(false) && !l.ptr().is_null() {
                changed.insert(
                    l.ptr(),
                    (
                        l.volume,
                        l.pan,
                        l.sync,
                        l.muted,
                        l.monitor,
                        l.tracks,
                        l.mono,
                        l.deinterlace,
                    ),
                );
            }
        }
        if !changed.is_empty() {
            for l in self.scenes.iter_mut().flat_map(|scene| &mut scene.layers) {
                if let Some(mix) = changed.get(&l.ptr()) {
                    (
                        l.volume,
                        l.pan,
                        l.sync,
                        l.muted,
                        l.monitor,
                        l.tracks,
                        l.mono,
                        l.deinterlace,
                    ) = *mix;
                }
            }
        }
    }
    pub fn open_scenes(&mut self) -> Result<Vec<String>, String> {
        if self.scenes.is_empty() {
            self.scenes.push(Scene::new("Principal"))
        }
        self.active = self.active.min(self.scenes.len() - 1);
        self.global.name = "Mezclador".into();
        let mut errors = self.global.open()?;
        let mut shared = crate::scene::SharedSources::new();
        for scene in &mut self.scenes {
            errors.extend(scene.open_shared(&mut shared)?)
        }
        let refs = self.references();
        for scene in &mut self.scenes {
            errors.extend(scene.resolve(&refs))
        }
        Ok(errors)
    }
    pub fn references(&self) -> std::collections::HashMap<String, crate::ffi::Ptr> {
        self.scenes
            .iter()
            .map(|s| (s.id.clone(), s.source()))
            .collect()
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        let json = protect(&data, false)?;
        serde_json::from_slice(&json).map_err(|e| e.to_string())
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        let bytes = protect(&json, true)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, bytes)
            .and_then(|_| fs::rename(&tmp, path))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_profile_defaults_and_shortcuts() {
        let mut s: Settings = serde_json::from_str(r#"{"width":1280,"hotkeys":true}"#).unwrap();
        assert_eq!(s.dimensions(), [1280, 720]);
        assert!(!s.auto_record && !s.auto_replay);
        assert!(s.check_shortcuts().is_ok());
        s.shortcuts.insert("record".into(), b'E');
        assert!(s.check_shortcuts().is_err());
        s.shortcuts.insert("stream".into(), 0);
        assert!(s.check_shortcuts().is_ok());
        s.aspect = Aspect::Portrait;
        assert_eq!(s.dimensions(), [720, 1280]);
        s.aspect = Aspect::Square;
        assert_eq!(s.dimensions(), [720, 720]);
    }
}
