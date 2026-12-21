use crate::{engine, ffi::*};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
pub type SharedSources = std::collections::HashMap<String, (Ptr, Vec<Ptr>)>;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    pub layers: Vec<Layer>,
    pub notes: String,
    pub accent: Option<[u8; 3]>,
    pub cover: String,
    #[serde(skip)]
    pub cover_texture: Option<eframe::egui::TextureHandle>,
    pub rule: crate::extras::Rule,
    #[serde(default = "new_id")]
    pub id: String,
    #[serde(skip)]
    handle: Option<Handle>,
}
fn new_id() -> String {
    static SEQUENCE: AtomicU32 = AtomicU32::new(1);
    format!(
        "{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}
impl Scene {
    pub fn cover_image(
        &mut self,
        ctx: &eframe::egui::Context,
    ) -> Option<&eframe::egui::TextureHandle> {
        use base64::Engine;
        if self.cover.is_empty() {
            return None;
        }
        if self.cover_texture.is_none() {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&self.cover)
                .ok()?;
            let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .ok()?
                .to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            self.cover_texture = Some(ctx.load_texture(
                format!("cover-{}", self.id),
                eframe::egui::ColorImage::from_rgba_unmultiplied(size, &image),
                Default::default(),
            ));
        }
        self.cover_texture.as_ref()
    }
    pub fn renew_id(&mut self) {
        self.id = new_id();
    }
    pub fn add_scene(&mut self, id: &str, name: &str, ptr: Ptr) -> Result<(), String> {
        let mut layer = Layer::new("scene", name, json!({"scene":id}));
        layer.attach_scene(self.handle.as_ref().unwrap().0, ptr)?;
        self.layers.push(layer);
        Ok(())
    }
    pub fn resolve(&mut self, refs: &std::collections::HashMap<String, Ptr>) -> Vec<String> {
        let mut errors = vec![];
        for (i, l) in self.layers.iter_mut().enumerate() {
            if l.kind != "scene" || l.handle.is_some() {
                continue;
            }
            if let Some(ptr) = l.settings["scene"].as_str().and_then(|id| refs.get(id)) {
                if let Err(e) = l.attach_scene(self.handle.as_ref().unwrap().0, *ptr) {
                    errors.push(e)
                } else {
                    unsafe { (api().obs_sceneitem_set_order_position)(l.item, i as i32) }
                }
            } else {
                errors.push(format!("Falta la escena {}", l.name))
            }
        }
        errors
    }
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            id: new_id(),
            ..Default::default()
        }
    }
    pub fn open(&mut self) -> Result<Vec<String>, String> {
        self.open_shared(&mut SharedSources::new())
    }
    pub fn open_shared(&mut self, shared: &mut SharedSources) -> Result<Vec<String>, String> {
        if self.id.is_empty() {
            self.renew_id()
        }
        let a = api();
        let scene = Handle(
            unsafe { (a.obs_scene_create_private)(c(&self.name).as_ptr()) },
            a.obs_scene_release,
        )
        .checked("escena")?;
        let mut warnings = vec![];
        for layer in &mut self.layers {
            if layer.kind != "scene" {
                if let Err(err) = layer.open_shared(scene.0, shared) {
                    warnings.push(err)
                }
            }
        }
        self.handle = Some(scene);
        Ok(warnings)
    }
    pub fn source(&self) -> Ptr {
        unsafe { (api().obs_scene_get_source)(self.handle.as_ref().unwrap().0) }
    }
    pub fn add(&mut self, layer: Layer) -> Result<(), String> {
        self.add_shared(layer, &mut SharedSources::new())
    }
    pub fn add_shared(
        &mut self,
        mut layer: Layer,
        shared: &mut SharedSources,
    ) -> Result<(), String> {
        if let Err(e) = layer.open_shared(self.handle.as_ref().unwrap().0, shared) {
            if !layer.item.is_null() {
                unsafe { (api().obs_sceneitem_remove)(layer.item) }
            }
            return Err(e);
        }
        self.layers.push(layer);
        Ok(())
    }
    pub fn remove(&mut self, index: usize) {
        let l = self.layers.remove(index);
        if !l.item.is_null() {
            unsafe { (api().obs_sceneitem_remove)(l.item) }
        }
    }
    pub fn reorder(&mut self, i: usize, j: usize) {
        let layer = self.layers.remove(i);
        if !layer.item.is_null() {
            let position = self.layers[..j]
                .iter()
                .filter(|x| !x.item.is_null())
                .count();
            unsafe { (api().obs_sceneitem_set_order_position)(layer.item, position as i32) }
        }
        self.layers.insert(j, layer);
    }
}

struct Meter {
    handle: Handle,
    peak: Box<[AtomicU32; 2]>,
}
unsafe extern "C" fn update_meter(
    data: Ptr,
    _mag: *const f32,
    peak: *const f32,
    _input: *const f32,
) {
    for i in 0..2 {
        let db = *peak.add(i);
        let value = ((db.clamp(-60., 0.) + 60.) * 100. / 60.) as u32;
        (*data.cast::<[AtomicU32; 2]>())[i].fetch_max(value, Ordering::Relaxed);
    }
}
impl Meter {
    fn new(source: Ptr) -> Self {
        unsafe {
            let a = api();
            let handle = Handle((a.obs_volmeter_create)(0), a.obs_volmeter_destroy);
            let mut peak = Box::default();
            (a.obs_volmeter_attach_source)(handle.0, source);
            (a.obs_volmeter_add_callback)(
                handle.0,
                update_meter,
                (&mut *peak as *mut [AtomicU32; 2]).cast(),
            );
            Self { handle, peak }
        }
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        unsafe {
            (api().obs_volmeter_remove_callback)(
                self.handle.0,
                update_meter,
                (&mut *self.peak as *mut [AtomicU32; 2]).cast(),
            )
        }
    }
}
#[derive(Serialize, Deserialize)]
pub struct Filter {
    pub kind: String,
    pub settings: Value,
    pub enabled: bool,
    #[serde(skip)]
    pub handle: Option<Handle>,
}
impl Filter {
    pub fn shared_copy(&self) -> Self {
        Self {
            kind: self.kind.clone(),
            enabled: self.enabled,
            settings: self.settings.clone(),
            handle: self.handle.as_ref().map(|h| {
                Handle(
                    unsafe { (api().obs_source_get_ref)(h.0) },
                    api().obs_source_release,
                )
            }),
        }
    }
    fn open(&mut self, src: Ptr) -> Result<(), String> {
        let f = engine::source(&self.kind, &self.kind, &self.settings, true)?;
        unsafe {
            (api().obs_source_filter_add)(src, f.0);
            (api().obs_source_set_enabled)(f.0, self.enabled);
        }
        self.handle = Some(f);
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub shared_id: String,
    #[serde(skip)]
    pub mix_dirty: std::cell::Cell<bool>,
    #[serde(skip)]
    pub history: crate::canvas::History,
    pub kind: String,
    pub name: String,
    pub settings: Value,
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub crop: [i32; 4],
    pub angle: f32,
    pub mirrored: [bool; 2],
    pub bounds: i32,
    pub locked: bool,
    pub visible: bool,
    pub volume: f32,
    pub muted: bool,
    pub pan: f32,
    pub sync: i64,
    pub monitor: i32,
    pub tracks: u32,
    pub filters: Vec<Filter>,
    pub mono: bool,
    pub scale_filter: i32,
    pub blend: i32,
    pub deinterlace: i32,
    #[serde(skip)]
    meter: Option<Meter>,
    #[serde(skip)]
    pub handle: Option<Handle>,
    #[serde(skip)]
    item: Ptr,
    #[serde(skip)]
    pub flags: u32,
    pub import_size: Option<[f32; 2]>,
    #[serde(skip)]
    level: [f32; 2],
    pub motion: crate::extras::Motion,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            history: Default::default(),
            shared_id: String::new(),
            mix_dirty: Default::default(),
            kind: "color_source".into(),
            name: "Fondo".into(),
            settings: json!({}),
            pos: [0.; 2],
            size: [1.; 2],
            crop: [0; 4],
            angle: 0.,
            mirrored: [false; 2],
            bounds: 2,
            locked: false,
            visible: true,
            volume: 1.,
            muted: false,
            pan: 0.5,
            sync: 0,
            monitor: 0,
            tracks: 1,
            filters: vec![],
            mono: false,
            scale_filter: 0,
            blend: 0,
            deinterlace: 0,
            meter: None,
            handle: None,
            item: NIL,
            flags: 0,
            import_size: None,
            level: [0.; 2],
            motion: Default::default(),
        }
    }
}
impl Layer {
    pub fn new(kind: &str, name: &str, settings: Value) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            settings,
            ..Default::default()
        }
    }
    fn attach_scene(&mut self, scene: Ptr, src: Ptr) -> Result<(), String> {
        let a = api();
        unsafe {
            self.item = (a.obs_scene_add)(scene, src);
            if self.item.is_null() {
                return Err("Esta combinación formaría un ciclo de escenas".into());
            }
            self.handle = Some(Handle((a.obs_source_get_ref)(src), a.obs_source_release));
        }
        self.flags = 1;
        self.transform();
        Ok(())
    }
    fn open_shared(&mut self, scene: Ptr, shared: &mut SharedSources) -> Result<(), String> {
        let existing = shared.get(&self.shared_id);
        let src = if let Some((ptr, _)) = existing {
            Handle(
                unsafe { (api().obs_source_get_ref)(*ptr) },
                api().obs_source_release,
            )
            .checked("referencia compartida")?
        } else {
            engine::source(&self.kind, &self.name, &self.settings, false)?
        };
        unsafe {
            self.flags = (api().obs_source_get_output_flags)(src.0);
            self.item = (api().obs_scene_add)(scene, src.0);
        }
        if self.item.is_null() {
            return Err(format!("No se pudo agregar {}", self.name));
        }
        if self.audio() {
            self.meter = Some(Meter::new(src.0))
        }
        self.handle = Some(src);
        self.resolve_size();
        self.transform();
        if let Some((_, filters)) = existing {
            for (f, ptr) in self.filters.iter_mut().zip(filters) {
                f.handle = Some(Handle(
                    unsafe { (api().obs_source_get_ref)(*ptr) },
                    api().obs_source_release,
                ));
            }
            return Ok(());
        }
        self.mix();
        self.mix_dirty.set(false);
        let src = self.ptr();
        for f in &mut self.filters {
            f.open(src)?;
        }
        if !self.shared_id.is_empty() {
            shared.insert(
                self.shared_id.clone(),
                (
                    src,
                    self.filters
                        .iter()
                        .filter_map(|f| f.handle.as_ref().map(|h| h.0))
                        .collect(),
                ),
            );
        }
        Ok(())
    }
    pub fn resolve_size(&mut self) {
        let Some(reference) = self.import_size else {
            return;
        };
        if self.ptr().is_null() || !self.video() {
            return;
        }
        let dims = unsafe {
            [
                (api().obs_source_get_width)(self.ptr()),
                (api().obs_source_get_height)(self.ptr()),
            ]
        };
        if dims.contains(&0) {
            return;
        }
        for i in 0..2 {
            self.size[i] *= (dims[i] as f32 - self.crop[i] as f32 - self.crop[i + 2] as f32)
                .max(1.)
                / reference[i].max(1.);
        }
        self.import_size = None;
        self.transform();
    }
    pub fn item_id(&self) -> i64 {
        if self.item.is_null() {
            return -1;
        }
        unsafe { (api().obs_sceneitem_get_id)(self.item) }
    }
    pub fn source_uuid(&self) -> String {
        if self.ptr().is_null() {
            return String::new();
        }
        unsafe { string((api().obs_source_get_uuid)(self.ptr())) }
    }
    pub fn audio(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn video(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn ptr(&self) -> Ptr {
        self.handle.as_ref().map_or(NIL, |h| h.0)
    }
    pub fn add_filter(&mut self, kind: &str) -> Result<(), String> {
        let mut filter = Filter {
            kind: kind.into(),
            settings: json!({}),
            handle: None,
            enabled: true,
        };
        filter.open(self.ptr())?;
        self.filters.push(filter);
        Ok(())
    }
    pub fn remove_filter(&mut self, i: usize) {
        if let Some(h) = self.filters.remove(i).handle {
            unsafe { (api().obs_source_filter_remove)(self.ptr(), h.0) }
        }
    }
    pub fn meter(&mut self) -> [f32; 2] {
        if let Some(m) = &self.meter {
            for (level, peak) in self.level.iter_mut().zip(m.peak.iter()) {
                *level = (*level - 0.035).max(peak.swap(0, Ordering::Relaxed) as f32 / 100.);
            }
        }
        self.level
    }
    pub fn mix(&self) {
        if !self.audio() {
            return;
        }
        let a = api();
        let p = self.ptr();
        self.mix_dirty.set(!self.shared_id.is_empty());
        unsafe {
            (a.obs_source_set_volume)(p, self.volume);
            (a.obs_source_set_muted)(p, self.muted);
            (a.obs_source_set_balance_value)(p, self.pan);
            (a.obs_source_set_sync_offset)(p, self.sync * 1_000_000);
            let flags = (a.obs_source_get_flags)(p);
            (a.obs_source_set_flags)(p, if self.mono { flags | 2 } else { flags & !2 });
            (a.obs_source_set_monitoring_enabled)(p, self.monitor != 0);
            (a.obs_source_set_audio_mixers)(p, if self.monitor == 1 { 0 } else { self.tracks });
        }
    }
    pub fn transform(&self) {
        if self.item.is_null() {
            return;
        }
        let a = api();
        unsafe {
            (a.obs_sceneitem_set_visible)(self.item, self.visible);
            if !self.video() {
                return;
            }
            let mut info = std::mem::MaybeUninit::<VideoInfo>::uninit();
            if !(a.obs_get_video_info)(info.as_mut_ptr()) {
                return;
            }
            let info = info.assume_init();
            let dims = [info.width as f32, info.height as f32];
            let pos = [self.pos[0] * dims[0], self.pos[1] * dims[1]];
            let size = [self.size[0] * dims[0], self.size[1] * dims[1]];
            (a.obs_sceneitem_set_pos)(self.item, pos.as_ptr());
            (a.obs_sceneitem_set_scale)(
                self.item,
                std::array::from_fn::<_, 2, _>(|i| {
                    (if self.mirrored[i] { -1. } else { 1. })
                        * if self.import_size.is_some() {
                            self.size[i]
                        } else {
                            1.
                        }
                })
                .as_ptr(),
            );
            (a.obs_sceneitem_set_crop)(self.item, self.crop.as_ptr());
            (a.obs_sceneitem_set_bounds_type)(
                self.item,
                if self.import_size.is_some() {
                    0
                } else {
                    self.bounds
                },
            );
            (a.obs_sceneitem_set_bounds_crop)(self.item, self.bounds == 3);
            (a.obs_sceneitem_set_bounds)(self.item, size.as_ptr());
            (a.obs_sceneitem_set_rot)(self.item, self.angle);
            (a.obs_sceneitem_set_scale_filter)(self.item, self.scale_filter);
            (a.obs_sceneitem_set_blending_mode)(self.item, self.blend);
            if self.flags & 4 != 0 {
                (a.obs_source_set_deinterlace_mode)(self.ptr(), self.deinterlace);
            }
        }
    }
}

pub struct Program {
    transition: Handle,
}
impl Program {
    pub fn new(kind: &str, scene: &Scene, settings: &Value) -> Result<Self, String> {
        let transition = engine::source(kind, "Transición", settings, true)?;
        unsafe {
            (api().obs_transition_set)(transition.0, scene.source());
            (api().obs_set_output_source)(0, transition.0);
        }
        Ok(Self { transition })
    }
    pub fn ptr(&self) -> Ptr {
        self.transition.0
    }
    pub fn take(&self, scene: &Scene, ms: u32) {
        unsafe {
            if ms == 0 || !(api().obs_transition_start)(self.transition.0, 0, ms, scene.source()) {
                (api().obs_transition_set)(self.transition.0, scene.source())
            }
        }
    }
}
