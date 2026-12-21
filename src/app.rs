use crate::{
    chat::Chat,
    config::{Project, Settings},
    engine::Engine,
    ffi::*,
    output::{Kind, Outputs},
    properties::Editor,
    scene::{Layer, Program, Scene},
    starter,
    studio::Studio,
};
use eframe::egui::{self, TextureHandle};
use serde_json::json;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    General,
    Destinations,
    Output,
    Recording,
    Audio,
    Vertical,
    Advanced,
    Video,
    Controls,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Inspector {
    Source,
    Transform,
    Audio,
    Filters,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Selection {
    Layer(usize),
    Global(usize),
}
pub struct App {
    pub channels: crate::channels::Panel,
    pub remote: Option<crate::remote::Server>,
    pub remote_open: bool,
    pub remote_port: u16,
    pub outputs: Outputs,
    pub multiview: Option<crate::multiview::Multiview>,
    pub studio: Option<Studio>,
    pub program: Program,
    pub transition_editor: Option<Editor>,
    pub editor: Option<Editor>,
    pub inspector: Option<Inspector>,
    pub filter: Option<usize>,
    pub p: Project,
    pub selected: usize,
    pub selection: Option<Selection>,
    pub missing_files: Vec<crate::settings::Missing>,
    pub settings_message: Option<(bool, String)>,
    pub config: Option<(Tab, Settings)>,
    pub chat: Chat,
    pub chat_filter: String,
    pub web: [crate::webpanel::Panel; 2],
    pub desk: crate::dock::Workspace,
    pub test_detached: bool,
    pub open_notes: bool,
    pub open_rules: bool,
    pub thumbs: crate::multiview::Multiview,
    pub cues: crate::extras::Cues,
    pub preview: Option<TextureHandle>,
    pub live: Option<TextureHandle>,
    pub notice: Option<(String, Instant)>,
    pub errors: Vec<String>,
    pub path: PathBuf,
    pub last_save: Instant,
    pub previous: Vec<u8>,
    pub remux: Option<std::process::Child>,
    pub show_outputs: bool,
    pub projector: bool,
    pub confirm_exit: bool,
    pub rename: Option<String>,
    pub confirm_remove: bool,
    pub clipboard: Option<Vec<u8>>,
    pub removed: Option<Vec<u8>>,
    hotkeys: [bool; 256],
    pub test: bool,
    pub started: Instant,
    // Drop the engine after every object that holds references into libobs.
    pub engine: Engine,
}
impl App {
    pub fn new(dir: PathBuf, test: bool) -> Result<Self, String> {
        let path = dir.join("Estudio.prisma");
        let existing = !test && path.is_file();
        let mut p = if existing {
            Project::load(&path)?
        } else {
            starter::create(&dir)?
        };
        let engine = Engine::new(&dir, p.settings.dimensions(), p.settings.fps)?;
        let mut errors = vec![];
        if !existing
            || !engine
                .catalog
                .encoders
                .iter()
                .any(|e| e.0 == p.settings.encoder)
        {
            p.settings.encoder = if engine
                .catalog
                .encoders
                .iter()
                .any(|e| e.0 == "obs_nvenc_h264_tex")
            {
                "obs_nvenc_h264_tex"
            } else {
                "obs_x264"
            }
            .into();
        }
        let mut p = p;
        if let Err(e) = crate::engine::monitor(&p.settings.monitor) {
            errors.push(e)
        }
        errors.extend(p.open_scenes()?);
        unsafe { (api().obs_set_output_source)(1, p.global.source()) }
        let params = p
            .settings
            .transitions
            .entry(p.settings.transition.clone())
            .or_insert(json!({}));
        let program = Program::new(&p.settings.transition, &p.scenes[p.active], params)?;
        let chat = Chat::start(&p.settings.targets);
        Ok(Self {
            remote: None,
            remote_open: false,
            remote_port: 4455,
            outputs: Outputs::default(),
            multiview: None,
            studio: None,
            program,
            transition_editor: None,
            editor: None,
            inspector: None,
            filter: None,
            selected: p.active,
            selection: None,
            missing_files: Vec::new(),
            settings_message: None,
            config: None,
            channels: if test {
                Default::default()
            } else {
                crate::channels::Panel::for_targets(&p.settings.targets)
            },
            chat,
            chat_filter: String::new(),
            desk: if test {
                Default::default()
            } else {
                crate::dock::Workspace::load(&path)
            },
            web: Default::default(),
            test_detached: false,
            open_notes: false,
            open_rules: false,
            thumbs: Default::default(),
            cues: Default::default(),
            preview: None,
            live: None,
            notice: None,
            errors,
            path,
            last_save: Instant::now(),
            previous: vec![],
            remux: None,
            show_outputs: false,
            projector: false,
            confirm_exit: false,
            rename: None,
            confirm_remove: false,
            clipboard: None,
            removed: None,
            hotkeys: [false; 256],
            test,
            started: Instant::now(),
            p,
            engine,
        })
    }
    pub fn save(&mut self) {
        self.p.sync_layers();
        if self.test {
            return;
        }
        if let Err(e) = self.desk.save(&self.path) {
            self.error(format!("No se guardaron los paneles: {e}"))
        }
        let Ok(bytes) = serde_json::to_vec(&self.p) else {
            return;
        };
        if self.previous == bytes {
            return;
        }
        match self.p.save(&self.path) {
            Ok(()) => self.previous = bytes,
            Err(e) => self.error(format!("No se pudo guardar: {e}")),
        }
    }
    pub fn error(&mut self, s: String) {
        if !self.errors.contains(&s) {
            self.errors.push(s)
        }
    }
    pub fn inform(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), Instant::now()))
    }
    pub fn selected_layer(&mut self) -> Option<&mut Layer> {
        match self.selection? {
            Selection::Layer(i) => self.p.scenes[self.selected].layers.get_mut(i),
            Selection::Global(i) => self.p.global.layers.get_mut(i),
        }
    }
    pub fn select(&mut self, selection: Option<Selection>) {
        self.editor = None;
        self.inspector = None;
        self.filter = None;
        self.selection = selection;
    }
    pub fn inspect(&mut self, tab: Inspector) {
        let tab = if self.selected_layer().is_some_and(|l| l.kind == "scene") {
            Inspector::Transform
        } else {
            tab
        };
        self.inspector = Some(tab);
        self.filter = None;
        self.editor = None;
        if tab == Inspector::Source {
            if let Some(layer) = self.selected_layer() {
                if !layer.ptr().is_null() {
                    self.editor = Some(Editor::new(layer.ptr()))
                }
            }
        }
    }
    pub fn choose_scene(&mut self, i: usize) {
        if i >= self.p.scenes.len() {
            return;
        }
        self.select(None);
        self.rename = None;
        if self.studio.is_some() {
            match Studio::new(self.p.scenes[i].source(), self.engine.pixels().size) {
                Ok(view) => {
                    self.studio = Some(view);
                    self.preview = None;
                }
                Err(e) => {
                    self.error(e);
                    return;
                }
            }
        }
        self.selected = i;
        if self.studio.is_none() {
            self.take(false)
        }
    }
    pub fn toggle_studio(&mut self) {
        if self.studio.is_some() {
            self.studio = None;
            self.preview = None;
            self.selected = self.p.active;
            self.rename = None;
            self.select(None);
        } else {
            match Studio::new(
                self.p.scenes[self.selected].source(),
                self.engine.pixels().size,
            ) {
                Ok(view) => self.studio = Some(view),
                Err(e) => self.error(e),
            }
        }
    }
    pub fn take(&mut self, cut: bool) {
        let duration = if cut { 0 } else { self.p.settings.duration };
        self.program.take(&self.p.scenes[self.selected], duration);
        let previous = self.p.active;
        self.p.active = self.selected;
        if previous != self.selected && self.studio.is_some() && self.p.settings.swap_preview {
            self.choose_scene(previous)
        }
    }
    pub fn change_transition(&mut self, id: String) {
        self.transition_editor = None;
        let params = self
            .p
            .settings
            .transitions
            .entry(id.clone())
            .or_insert(json!({}));
        match Program::new(&id, &self.p.scenes[self.p.active], params) {
            Ok(p) => {
                self.program = p;
                self.p.settings.transition = id;
            }
            Err(e) => self.error(e),
        }
    }
    pub fn add_scene(&mut self, duplicate: bool) {
        let mut scene = if duplicate {
            let source = &self.p.scenes[self.selected];
            let mut copy: Scene =
                serde_json::from_value(serde_json::to_value(source).unwrap()).unwrap();
            copy.renew_id();
            copy.name.push_str(" · copia");
            copy
        } else {
            Scene::new(&format!("Escena {}", self.p.scenes.len() + 1))
        };
        let mut shared = self.p.shared_sources();
        match scene.open_shared(&mut shared) {
            Ok(errors) => {
                self.errors.extend(errors);
                self.errors.extend(scene.resolve(&self.p.references()));
                self.p.scenes.push(scene);
                self.choose_scene(self.p.scenes.len() - 1);
                self.rename = Some(self.p.scenes[self.selected].name.clone());
            }
            Err(e) => self.error(e),
        }
    }
    pub fn remove_scene(&mut self) {
        if self.p.scenes.len() <= 1 {
            return;
        }
        let i = self.selected;
        self.select(None);
        let removed = self.p.scenes.remove(i);
        for scene in &mut self.p.scenes {
            for index in (0..scene.layers.len()).rev() {
                let l = &scene.layers[index];
                if l.kind == "scene" && l.settings["scene"] == removed.id {
                    scene.remove(index)
                }
            }
        }
        self.p.active = if self.p.active == i {
            0
        } else {
            self.p.active - usize::from(self.p.active > i)
        };
        self.choose_scene(self.p.active);
        self.take(true);
    }
    pub fn nest(&mut self, other: usize) {
        let source = &self.p.scenes[other];
        let (id, label, ptr) = (source.id.clone(), source.name.clone(), source.source());
        let dest = &mut self.p.scenes[self.selected];
        let i = dest.layers.len();
        match dest.add_scene(&id, &label, ptr) {
            Ok(()) => self.select(Some(Selection::Layer(i))),
            Err(e) => self.error(e),
        }
    }
    pub fn add(&mut self, id: &str, label: &str) {
        let settings = match id {
            "image_source" | "ffmpeg_source" => {
                let Some(file) = rfd::FileDialog::new().pick_file() else {
                    return;
                };
                if id == "image_source" {
                    json!({"file":file})
                } else {
                    json!({"local_file":file,"is_local_file":true,"looping":true})
                }
            }
            "text_gdiplus" => {
                json!({"text":"Nuevo texto","font":{"face":"Segoe UI","flags":1,"size":100}})
            }
            "color_source" => json!({"width":1920,"height":1080,"color":4282794266u32}),
            "browser_source" => json!({"url":"about:blank","width":1920,"height":1080}),
            "wasapi_input_capture" | "wasapi_output_capture" => json!({"device_id":"default"}),
            _ => json!({}),
        };
        let mut layer = Layer::new(id, label, settings);
        if id == "text_gdiplus" {
            layer.pos = [0.25, 0.4];
            layer.size = [0.5, 0.2]
        }
        if id == "dshow_input" {
            layer.pos = [0.66, 0.66];
            layer.size = [0.31, 0.31]
        }
        let global = id.starts_with("wasapi_");
        let scene = if global {
            &mut self.p.global
        } else {
            &mut self.p.scenes[self.selected]
        };
        let i = scene.layers.len();
        match scene.add(layer) {
            Ok(()) => {
                self.select(Some(if global {
                    Selection::Global(i)
                } else {
                    Selection::Layer(i)
                }));
                self.inspect(Inspector::Source);
            }
            Err(e) => self.error(e),
        }
    }
    pub fn move_scene(&mut self, next: usize) {
        let current = self.selected;
        self.p.scenes.swap(current, next);
        if self.p.active == current {
            self.p.active = next
        } else if self.p.active == next {
            self.p.active = current
        }
        self.selected = next;
    }
    pub fn copy_layer(&mut self) {
        if let Some(layer) = self.selected_layer() {
            self.clipboard = serde_json::to_vec(layer).ok();
            self.inform("Fuente copiada");
        }
    }
    pub fn paste_layer(&mut self, restore: bool) {
        let Some(bytes) = (if restore {
            &self.removed
        } else {
            &self.clipboard
        }) else {
            return;
        };
        let Ok(mut layer) = serde_json::from_slice::<Layer>(bytes) else {
            return;
        };
        if layer.kind == "scene" {
            if let Some(i) = self
                .p
                .scenes
                .iter()
                .position(|s| layer.settings["scene"] == s.id)
            {
                self.nest(i);
            } else {
                self.error("Falta la escena original".into())
            }
            return;
        }
        if !restore {
            layer.shared_id.clear();
        }
        let mut shared = self.p.shared_sources();
        let global = matches!(
            layer.kind.as_str(),
            "wasapi_input_capture" | "wasapi_output_capture"
        );
        let dest = if global {
            &mut self.p.global
        } else {
            &mut self.p.scenes[self.selected]
        };
        let i = dest.layers.len();
        match dest.add_shared(layer, &mut shared) {
            Ok(()) => {
                self.select(Some(if global {
                    Selection::Global(i)
                } else {
                    Selection::Layer(i)
                }));
                if restore {
                    self.removed = None
                }
            }
            Err(e) => self.error(e),
        }
    }
    pub fn remove_layer(&mut self) {
        self.removed = self
            .selected_layer()
            .and_then(|layer| serde_json::to_vec(layer).ok());
        match self.selection {
            Some(Selection::Layer(i)) => self.p.scenes[self.selected].remove(i),
            Some(Selection::Global(i)) => self.p.global.remove(i),
            None => {}
        }
        self.select(None)
    }
    pub fn toggle(&mut self, k: Kind) {
        if self.outputs.has(k) {
            self.outputs.stop(k);
            return;
        }
        if k == Kind::Stream {
            if self.channels.changing_route() {
                self.inform("Esperá a que se actualice la conexión del canal.");
                return;
            }
            let targets: Vec<_> = self
                .p
                .settings
                .targets
                .iter()
                .filter(|t| t.enabled)
                .cloned()
                .collect();
            if targets.is_empty() {
                self.open_settings(Tab::Destinations);
                return;
            }
            for t in &targets {
                if let Err(e) = t.validate() {
                    self.error(e);
                    self.open_settings(Tab::Destinations);
                    return;
                }
            }
            for t in targets {
                if let Err(e) = self.outputs.start(k, &self.p.settings, Some(&t)) {
                    self.error(e)
                }
            }
            for e in self.outputs.start_linked(&self.p.settings) {
                self.error(e)
            }
            self.show_outputs = true;
        } else if let Err(e) = self.outputs.start(k, &self.p.settings, None) {
            self.error(e)
        }
    }
    pub fn clip(&mut self) {
        match self.outputs.save_replay() {
            Ok(()) => self.inform("Guardando repetición…"),
            Err(e) => self.error(e),
        }
    }
    pub fn open_settings(&mut self, tab: Tab) {
        if self.channels.busy() {
            self.inform("Esperá a que termine la operación en Canales.");
            return;
        }
        self.missing_files = crate::settings::missing(&self.p);
        self.settings_message = None;
        self.config = Some((tab, self.p.settings.clone()))
    }
    pub fn apply_modal(&mut self, s: Settings) -> Result<(), String> {
        if self
            .missing_files
            .iter()
            .any(|f| f.replacement.as_ref().is_some_and(|p| !p.is_file()))
        {
            return Err("No se encontró el archivo de reemplazo".into());
        }
        self.apply(s)?;
        let mut refresh = false;
        let mut changed = std::collections::HashSet::new();
        for f in &self.missing_files {
            let Some(path) = &f.replacement else { continue };
            for l in self.p.scenes.iter_mut().flat_map(|scene| &mut scene.layers) {
                if l.settings[f.key] != f.path {
                    continue;
                }
                l.settings[f.key] = json!(path);
                refresh = true;
                if !l.ptr().is_null() && changed.insert(l.ptr()) {
                    let data = Handle::data(&l.settings);
                    unsafe { (api().obs_source_update)(l.ptr(), data.0) };
                }
            }
        }
        if refresh {
            self.editor = None;
            self.inspector = None;
            self.missing_files = crate::settings::missing(&self.p);
            self.save();
        }
        if !self.test && serde_json::to_vec(&self.p).ok().as_ref() != Some(&self.previous) {
            return Err("No se pudieron guardar los cambios en disco.".into());
        }
        Ok(())
    }
    pub fn apply(&mut self, mut s: Settings) -> Result<(), String> {
        if self.channels.busy() {
            return Err("Esperá a que termine la operación en Canales.".into());
        }
        s.check_shortcuts()?;
        if s.stream_track == s.vod_track {
            return Err("Elegí dos pistas diferentes para el directo y el VOD de Twitch.".into());
        }
        if s.filename.trim().is_empty()
            || s.filename
                .contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        {
            return Err("Revisá el nombre de archivo en Grabación.".into());
        }
        if crate::engine::codec(s.record_codec()) == "av1"
            && !matches!(s.extension.as_str(), "mkv" | "mp4")
        {
            return Err("AV1 requiere MKV o MP4.".into());
        }
        let mut labels = std::collections::HashSet::new();
        for t in &mut s.targets {
            t.name = t.name.trim().to_string();
            if t.name.is_empty() || !labels.insert(t.name.to_lowercase()) {
                return Err("Cada destino necesita un nombre distinto".into());
            }
            if t.enabled {
                t.validate()?
            }
            if t.chat && t.chat_route().0.trim().is_empty() {
                return Err(format!("Falta configurar el chat de {}", t.name));
            }
        }
        let old = &self.p.settings;
        for output in self.outputs.list.iter().filter(|o| o.kind == Kind::Stream) {
            let before = old.targets.iter().find(|t| t.name == output.name);
            let next = s.targets.iter().find(|t| t.name == output.name);
            if !matches!((before,next),(Some(a),Some(b)) if a.enabled==b.enabled && a.connection()==b.connection() && a.vertical==b.vertical && a.audio_override==b.audio_override)
            {
                return Err(format!(
                    "Detené la salida de {} antes de cambiar su conexión",
                    output.name
                ));
            }
        }
        if !self.outputs.list.is_empty()
            && (s.dimensions() != old.dimensions()
                || s.vertical_height != old.vertical_height
                || s.vertical_bitrate != old.vertical_bitrate
                || s.vertical_focus != old.vertical_focus
                || s.vertical_fit != old.vertical_fit
                || s.fps != old.fps
                || s.encoder != old.encoder
                || s.bitrate != old.bitrate
                || s.audio != old.audio
                || s.tracks != old.tracks
                || s.record_encoder != old.record_encoder
                || s.record_options != old.record_options
                || s.stream_options != old.stream_options
                || s.track_rates != old.track_rates
                || s.record_mask != old.record_mask
                || s.stream_track != old.stream_track
                || s.vod_track != old.vod_track)
        {
            return Err("Detené las salidas para cambiar el formato".into());
        }
        if s.monitor != old.monitor {
            crate::engine::monitor(&s.monitor)?
        }
        if (s.dimensions(), s.fps) != (old.dimensions(), old.fps) {
            self.web = Default::default();
            self.thumbs = Default::default();
            self.multiview = None;
            let studio = self.studio.take().is_some();
            if let Err(e) = self.engine.set_video(s.dimensions(), s.fps) {
                self.engine.set_video(old.dimensions(), old.fps)?;
                return Err(e);
            }
            for scene in &self.p.scenes {
                for l in &scene.layers {
                    l.transform()
                }
            }
            if studio {
                self.toggle_studio()
            }
        }
        s.transition = self.p.settings.transition.clone();
        s.duration = self.p.settings.duration;
        s.transitions = self.p.settings.transitions.clone();
        if serde_json::to_vec(&s.targets).ok() != serde_json::to_vec(&self.p.settings.targets).ok()
        {
            self.chat.configure(&s.targets, false);
            if !self.chat.feeds.iter().any(|f| f.name == self.chat_filter) {
                self.chat_filter.clear();
            }
        }
        self.p.settings = s;
        self.save();
        self.inform("Ajustes guardados");
        Ok(())
    }
    pub fn hotkeys(&mut self) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        if !self.p.settings.hotkeys
            || self.config.is_some()
            || self.confirm_remove
            || self.confirm_exit
            || self.rename.is_some()
        {
            return;
        }
        let down = |key: i32| unsafe { GetAsyncKeyState(key) < 0 };
        let ctrl_alt = down(17) && down(18);
        for key in 49..=57 {
            let pressed = ctrl_alt && down(key);
            if pressed && !self.hotkeys[key as usize] {
                self.choose_scene(key as usize - 49)
            }
            self.hotkeys[key as usize] = pressed;
        }
        for (action, _, default) in crate::config::SHORTCUTS {
            let key = self.p.settings.shortcut(action, default);
            if key == 0 {
                continue;
            }
            let pressed = ctrl_alt && down(i32::from(key));
            if pressed && !self.hotkeys[key as usize] {
                match action {
                    "record" => self.toggle(Kind::Record),
                    "stream" => self.toggle(Kind::Stream),
                    "clip" => self.clip(),
                    "transition" => self.take(false),
                    "cut" => self.take(true),
                    "mic" => self.mute_group("wasapi_input_capture", "Micrófonos"),
                    "desktop" => self.mute_group("wasapi_output_capture", "Escritorio"),
                    "snapshot" => self.engine.request_snapshot(),
                    "buffer" => self.toggle(Kind::Replay),
                    "studio" => self.toggle_studio(),
                    _ => {}
                }
            }
            self.hotkeys[key as usize] = pressed;
        }
    }
    fn mute_group(&mut self, kind: &str, name: &str) {
        let class = &mut self.p.global.layers;
        if !class.iter().any(|l| l.kind == kind) {
            self.inform(format!("{name} · sin dispositivos"));
            return;
        }
        let mute = class.iter().any(|l| l.kind == kind && !l.muted);
        for l in class.iter_mut().filter(|l| l.kind == kind) {
            l.muted = mute;
            l.mix();
        }
        self.inform(format!(
            "{name} · {}",
            if mute { "silencio" } else { "activo" }
        ))
    }
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.p.sync_layers();
        self.process_requests();
        self.run_cues();
        self.hotkeys();
        if !ctx.wants_keyboard_input()
            && self.config.is_none()
            && !self.confirm_remove
            && !self.confirm_exit
        {
            use egui::Key;
            self.canvas_keys(ctx);
            let (copy, paste, delete) = ctx.input(|i| {
                (
                    i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                        || i.modifiers.command && i.key_pressed(Key::C),
                    i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))
                        || i.modifiers.command && i.key_pressed(Key::V),
                    i.key_pressed(Key::Delete),
                )
            });
            if copy {
                self.copy_layer()
            }
            if paste {
                self.paste_layer(false)
            }
            if delete && self.selection.is_some() {
                self.remove_layer()
            }
        }
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(path) = file.path {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let layer = match ext.as_str() {
                    "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" => {
                        Layer::new("image_source", &name, json!({"file":path}))
                    }
                    "mp4" | "mov" | "mkv" | "webm" | "mp3" | "wav" | "flac" | "m4a" | "avi" => {
                        Layer::new(
                            "ffmpeg_source",
                            &name,
                            json!({"is_local_file":true,"local_file":path,"looping":true}),
                        )
                    }
                    _ => {
                        self.error("Arrastrá archivos de imagen, video o audio".into());
                        continue;
                    }
                };
                let scene = &mut self.p.scenes[self.selected];
                let i = scene.layers.len();
                match scene.add(layer) {
                    Ok(()) => self.select(Some(Selection::Layer(i))),
                    Err(e) => self.error(e),
                }
            }
        }
        self.poll_channels();
        self.chat.poll();
        if let Some(proc) = &mut self.remux {
            if let Ok(Some(status)) = proc.try_wait() {
                self.remux = None;
                if status.success() {
                    self.inform("Archivo MP4 guardado")
                } else {
                    self.error("FFmpeg no pudo convertir el contenedor".into())
                }
            }
        }
        self.snapshot();
        for e in self.outputs.poll() {
            self.error(e)
        }
        if self.last_save.elapsed() > Duration::from_secs(2) {
            self.save();
            self.last_save = Instant::now();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.outputs.list.is_empty()
            && !self.confirm_exit
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_exit = true;
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.save()
    }
}
