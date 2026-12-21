use crate::{
    config::{Settings, Target},
    ffi::*,
};
use serde_json::json;
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Kind {
    Stream,
    Record,
    Replay,
    Camera,
}

struct Encoders {
    video: Handle,
    audio: std::collections::HashMap<(usize, u32), Handle>,
    prefix: &'static str,
    portrait: Option<crate::vertical::Portrait>,
}
impl Encoders {
    fn new(s: &Settings, vertical: bool, recording: bool) -> Result<Self, String> {
        let a = api();
        let portrait = vertical
            .then(|| crate::vertical::Portrait::new(s))
            .transpose()?;
        let bitrate = if vertical {
            s.vertical_bitrate
        } else {
            s.bitrate
        };
        let prefix = if recording {
            "Prisma grabación"
        } else if vertical {
            "Prisma vertical"
        } else {
            "Prisma"
        };
        let codec = if recording {
            s.record_codec()
        } else {
            &s.encoder
        };
        let name = c(&format!(
            "{prefix} {}",
            crate::engine::codec(codec).to_ascii_uppercase()
        ));
        let mut opts = if recording {
            s.record_options.clone()
        } else {
            s.stream_options.clone()
        };
        if !opts.is_object() {
            opts = json!({})
        }
        if !recording {
            opts["rate_control"] = json!("CBR");
            opts["bitrate"] = json!(bitrate);
        }
        let video_settings = Handle::data(&opts);
        unsafe {
            let video = Handle(
                (a.obs_video_encoder_create)(
                    c(codec).as_ptr(),
                    name.as_ptr(),
                    video_settings.0,
                    NIL,
                ),
                a.obs_encoder_release,
            )
            .checked(codec)?;
            (a.obs_encoder_set_video)(
                video.0,
                portrait
                    .as_ref()
                    .map_or_else(|| (a.obs_get_video)(), |p| p.video),
            );
            Ok(Self {
                video,
                audio: Default::default(),
                portrait,
                prefix,
            })
        }
    }
    fn audio(&mut self, track: usize, bitrate: u32) -> Result<Ptr, String> {
        let a = api();
        let key = (track, bitrate);
        if let Some(enc) = self.audio.get(&key) {
            return Ok(enc.0);
        }
        let name = c(&format!("{} AAC {track}", self.prefix));
        let settings = Handle::data(&json!({"bitrate":bitrate}));
        unsafe {
            let enc = Handle(
                (a.obs_audio_encoder_create)(
                    c"ffmpeg_aac".as_ptr(),
                    name.as_ptr(),
                    settings.0,
                    track - 1,
                    NIL,
                ),
                a.obs_encoder_release,
            )
            .checked("AAC")?;
            (a.obs_encoder_set_audio)(enc.0, (a.obs_get_audio)());
            let ptr = enc.0;
            self.audio.insert(key, enc);
            Ok(ptr)
        }
    }
}
fn safe_title(value: &str, mut available: usize) -> String {
    let cleaned = value
        .replace(
            |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c),
            " - ",
        )
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let text = cleaned
        .trim_matches([' ', '.', '-'])
        .chars()
        .take_while(|c| {
            if c.len_utf16() > available {
                return false;
            }
            available -= c.len_utf16();
            true
        })
        .collect::<String>();
    text.trim_end_matches([' ', '.', '-']).to_owned()
}
#[test]
fn recording_title_is_a_single_safe_component() {
    assert_eq!(
        safe_title(" ..Prueba:  noche /  🎮. ", 140),
        "Prueba - noche - 🎮"
    );
    assert_eq!(safe_title("one🎮", 4), "one");
}
fn recording_path(s: &Settings) -> std::path::PathBuf {
    let mut clock = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut clock) };
    let mut name = s.filename.clone();
    for (token, val) in [
        ("%CCYY", clock.wYear),
        ("%MM", clock.wMonth),
        ("%DD", clock.wDay),
        ("%hh", clock.wHour),
        ("%mm", clock.wMinute),
        ("%ss", clock.wSecond),
    ] {
        name = name.replace(token, &format!("{val:02}"))
    }
    name = name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    if name.trim().is_empty() {
        name = "Prisma".into()
    }
    if let Some(t) = s
        .targets
        .iter()
        .find(|t| s.twitch_title && t.provider == "Twitch" && t.account.linked())
    {
        let available = 223usize
            .saturating_sub(
                s.folder.as_os_str().len() + name.encode_utf16().count() + s.extension.len(),
            )
            .min(140);
        let title = safe_title(&t.account.saved.title, available);
        if !title.is_empty() {
            name.push_str(" - ");
            name.push_str(&title);
        }
    }
    let mut path = s.folder.join(format!("{name}.{}", s.extension));
    let mut n = 2;
    while path.exists() {
        path = s.folder.join(format!("{name} ({n}).{}", s.extension));
        n += 1;
    }
    path
}
unsafe extern "C" fn stopped(param: Ptr, _data: *mut CallData) {
    (*param.cast::<AtomicBool>()).store(true, Ordering::Release);
}
pub struct Output {
    handle: Handle,
    _service: Option<Handle>,
    pub kind: Kind,
    pub vertical: bool,
    pub name: String,
    pub initial_path: Option<String>,
    pub start: Instant,
    pub stopping: bool,
    pub timer_minutes: u32,
    linked: bool,
    pub deadline: Option<Instant>,
    pub connected: bool,
    stop_at: Option<Instant>,
    pause_changed: Cell<Option<Instant>>,
    pause_request: Cell<Option<bool>>,
    finished: Box<AtomicBool>,
    delay: u32,
    sample: (Instant, u64),
    pub kbps: f64,
}
impl Drop for Output {
    fn drop(&mut self) {
        let a = api();
        unsafe {
            let handler = (a.obs_output_get_signal_handler)(self.handle.0);
            (a.signal_handler_disconnect)(
                handler,
                c"stop".as_ptr(),
                stopped,
                self.finished.as_ptr().cast(),
            );
        }
    }
}
impl Output {
    fn sample_rate(&mut self) {
        let (time, prev) = self.sample;
        let elapsed = time.elapsed().as_secs_f64();
        if elapsed >= 1. {
            let bytes = unsafe { (api().obs_output_get_total_bytes)(self.handle.0) };
            self.kbps = bytes.saturating_sub(prev) as f64 * 0.008 / elapsed;
            self.sample = (Instant::now(), bytes);
        }
    }
    fn active(&self) -> bool {
        unsafe {
            (api().obs_output_active)(self.handle.0)
                || (api().obs_output_reconnecting)(self.handle.0)
        }
    }
    fn pause_settling(&self) -> bool {
        self.pause_changed
            .get()
            .is_some_and(|at| at.elapsed() < Duration::from_millis(200))
    }
    pub fn paused(&self) -> bool {
        self.pause_request
            .get()
            .unwrap_or_else(|| unsafe { (api().obs_output_paused)(self.handle.0) })
    }
    pub fn pause(&self, on: bool) -> bool {
        if self.stopping {
            return false;
        }
        // Rapid WebSocket commands can land in the same encoded frame. Coalesce
        // changes while libobs establishes the previous pause timestamp.
        if self.pause_settling() {
            self.pause_request.set(Some(on));
            return true;
        }
        self.pause_request.set(None);
        if self.paused() == on {
            return true;
        }
        let ok = unsafe { (api().obs_output_pause)(self.handle.0, on) };
        if ok {
            self.pause_changed.set(Some(Instant::now()));
        }
        ok
    }
    pub fn command(&self, cmd: &str) -> bool {
        unsafe {
            let mut data = CallData::default();
            let handler = (api().obs_output_get_proc_handler)(self.handle.0);
            let ok = (api().proc_handler_call)(handler, c(cmd).as_ptr(), &mut data);
            (api().bfree)(data.stack.cast());
            ok
        }
    }
    pub fn frames(&self) -> i32 {
        unsafe { (api().obs_output_get_total_frames)(self.handle.0) }
    }
    pub fn bytes(&self) -> u64 {
        unsafe { (api().obs_output_get_total_bytes)(self.handle.0) }
    }
    pub fn dropped(&self) -> i32 {
        unsafe { (api().obs_output_get_frames_dropped)(self.handle.0) }
    }
    pub fn congestion(&self) -> f32 {
        unsafe { (api().obs_output_get_congestion)(self.handle.0) }
    }
    pub fn reconnecting(&self) -> bool {
        unsafe { (api().obs_output_reconnecting)(self.handle.0) }
    }
    pub fn stats(&self) -> String {
        let a = api();
        let p = self.handle.0;
        if self.stopping {
            return "Cerrando…".into();
        }
        if self.paused() {
            return "En pausa".into();
        }
        unsafe {
            if (a.obs_output_reconnecting)(p) {
                return "Reconectando…".into();
            }
            if self.kind == Kind::Stream && !self.connected {
                return "Conectando…".into();
            }
            let secs = self.start.elapsed().as_secs();
            let mb = (a.obs_output_get_total_bytes)(p) as f64 / 1e6;
            let lost = (a.obs_output_get_frames_dropped)(p);
            format!(
                "{:02}:{:02}:{:02}   ·   {mb:.1} MB   ·   {lost} perdidos",
                secs / 3600,
                secs / 60 % 60,
                secs % 60
            )
        }
    }
    fn error(&self) -> String {
        if self.kind == Kind::Stream {
            return format!(
                "{}: conexión interrumpida. Revisá el servidor, la clave y la red.",
                self.name
            );
        }
        let detail = unsafe { string((api().obs_output_get_last_error)(self.handle.0)) };
        format!("{}: fallo de salida. {detail}", self.name)
    }
    pub fn stop(&mut self) {
        if self.stopping {
            return;
        }
        self.stopping = true;
        self.pause_request.set(None);
        if !self.pause_settling() {
            self.begin_stop()
        }
    }
    fn begin_stop(&mut self) {
        self.stop_at = Some(Instant::now());
        unsafe {
            if self.active() {
                (api().obs_output_stop)(self.handle.0)
            } else {
                (api().obs_output_force_stop)(self.handle.0)
            }
        }
    }
}

#[derive(Default)]
pub struct Outputs {
    pub list: Vec<Output>,
    encoders: Option<Encoders>,
    recording: Option<Encoders>,
    vertical: Option<Encoders>,
}
impl Outputs {
    pub fn reframe(&mut self, s: &Settings) {
        if let Some(v) = self.vertical.as_mut().and_then(|e| e.portrait.as_mut()) {
            v.reframe(s);
        }
    }
    pub fn has(&self, kind: Kind) -> bool {
        self.list.iter().any(|o| o.kind == kind)
    }
    pub fn start(
        &mut self,
        kind: Kind,
        s: &Settings,
        target: Option<&Target>,
    ) -> Result<(), String> {
        let a = api();
        if kind != Kind::Camera && self.list.iter().any(Output::paused) {
            return Err("Reanudá la grabación para compartir el codificador".into());
        }
        let mut service = None;
        let vertical = kind == Kind::Stream
            && target.is_some_and(|t| t.vertical)
            && s.aspect != crate::config::Aspect::Portrait;
        let (id, name, settings) = match kind {
            Kind::Record | Kind::Replay => {
                if crate::engine::codec(s.record_codec()) == "av1"
                    && !matches!(s.extension.as_str(), "mkv" | "mp4")
                {
                    return Err("Elegí MKV o MP4 para grabar AV1".into());
                }
                std::fs::create_dir_all(&s.folder).map_err(|e| e.to_string())?;
                if kind == Kind::Record {
                    let path = recording_path(s);
                    (
                        if s.hybrid && s.extension == "mp4" {
                            "mp4_output"
                        } else {
                            "ffmpeg_muxer"
                        },
                        "Grabación".to_owned(),
                        json!({"path":path,"directory":s.folder,"extension":s.extension,"format":s.filename,"split_file":true,"max_time_sec":s.split_minutes*60,"max_size_mb":s.split_mb}),
                    )
                } else {
                    (
                        "replay_buffer",
                        "Repetición".to_owned(),
                        json!({"directory":s.folder,"format":"Clip %CCYY-%MM-%DD %hh-%mm-%ss","extension":s.extension,"max_time_sec":s.replay_seconds,"max_size_mb":s.replay_mb}),
                    )
                }
            }
            Kind::Camera => ("virtualcam_output", "Cámara virtual".to_owned(), json!({})),
            Kind::Stream => {
                let t = target.ok_or("Falta el destino")?;
                t.validate()?;
                let (server, key) = t.connection();
                let data = Handle::data(
                    &json!({"server":server.trim(),"key":if t.mpeg_ts(){""}else{key.trim()}}),
                );
                let srv = unsafe {
                    (a.obs_service_create_private)(
                        c"rtmp_custom".as_ptr(),
                        c(&t.name).as_ptr(),
                        data.0,
                    )
                };
                service = Some(Handle(srv, a.obs_service_release).checked("servicio RTMP")?);
                let output = if t.mpeg_ts() {
                    "ffmpeg_mpegts_muxer"
                } else {
                    "rtmp_output"
                };
                (output, t.name.clone(), json!({}))
            }
        };
        let data = Handle::data(&settings);
        unsafe {
            let handle = Handle(
                (a.obs_output_create)(c(id).as_ptr(), c(&name).as_ptr(), data.0, NIL),
                a.obs_output_release,
            )
            .checked(id)?;
            let out = handle.0;
            if kind == Kind::Camera {
                (a.obs_output_set_media)(out, (a.obs_get_video)(), (a.obs_get_audio)());
            } else {
                let recording = kind != Kind::Stream && !s.record_encoder.is_empty();
                let pool = if vertical {
                    &mut self.vertical
                } else if recording {
                    &mut self.recording
                } else {
                    &mut self.encoders
                };
                if pool.is_none() {
                    *pool = Some(Encoders::new(s, vertical, recording)?);
                }
                let enc = pool.as_mut().unwrap();
                (a.obs_output_set_video_encoder)(out, enc.video.0);
                let tracks = if kind == Kind::Stream {
                    let mut tracks = vec![s.stream_track.clamp(1, 6)];
                    if target.is_some_and(|t| t.provider == "Twitch" && !t.mpeg_ts())
                        && (1..=6).contains(&s.vod_track)
                        && s.vod_track != tracks[0]
                    {
                        tracks.push(s.vod_track);
                    }
                    tracks
                } else {
                    (1..=6)
                        .filter(|n| s.recording_mask() & (1 << (n - 1)) != 0)
                        .collect()
                };
                for (slot, track) in tracks.into_iter().enumerate() {
                    let mut rate = s.track_rates[track - 1];
                    if rate == 0 {
                        rate = s.audio;
                    }
                    if let Some(t) = target.filter(|t| t.audio_override > 0) {
                        rate = t.audio_override;
                    }
                    let audio = enc.audio(track, rate)?;
                    (a.obs_output_set_audio_encoder)(out, audio, slot);
                    if (a.obs_output_get_audio_encoder)(out, slot) != audio {
                        return Err(format!("No se pudo asignar la pista {track}"));
                    }
                }
                if (a.obs_output_get_video_encoder)(out) != enc.video.0 {
                    return Err("No se pudo compartir el codificador".into());
                }
                if let Some(srv) = &service {
                    (a.obs_output_set_service)(out, srv.0);
                    (a.obs_output_set_reconnect_settings)(out, s.retry_max, s.retry_delay);
                    if s.delay > 0 {
                        (a.obs_output_set_delay)(out, s.delay, u32::from(s.preserve_delay));
                    }
                }
            }
            let finished = Box::new(AtomicBool::new(false));
            let handler = (a.obs_output_get_signal_handler)(out);
            (a.signal_handler_connect)(
                handler,
                c"stop".as_ptr(),
                stopped,
                finished.as_ptr().cast(),
            );
            let delay = if kind == Kind::Stream { s.delay } else { 0 };
            let output = Output {
                handle,
                _service: service,
                initial_path: settings["path"].as_str().map(str::to_owned),
                kind,
                vertical,
                name,
                start: Instant::now(),
                stopping: false,
                timer_minutes: 60,
                linked: false,
                deadline: None,
                connected: false,
                stop_at: None,
                pause_changed: Cell::new(None),
                pause_request: Cell::new(None),
                finished,
                delay,
                sample: (Instant::now(), 0),
                kbps: 0.,
            };
            if !(a.obs_output_start)(out) {
                return Err(output.error());
            }
            self.list.push(output);
        }
        Ok(())
    }
    pub fn start_linked(&mut self, s: &Settings) -> Vec<String> {
        let mut errors = Vec::new();
        if !self.has(Kind::Stream) {
            return errors;
        }
        for (kind, enabled) in [(Kind::Record, s.auto_record), (Kind::Replay, s.auto_replay)] {
            if enabled && !self.has(kind) {
                match self.start(kind, s, None) {
                    Ok(()) => self.list.last_mut().unwrap().linked = !s.keep_local,
                    Err(e) => errors.push(e),
                }
            }
        }
        errors
    }
    pub fn save_replay(&self) -> Result<(), String> {
        let o = self
            .list
            .iter()
            .find(|o| o.kind == Kind::Replay && o.active())
            .ok_or("Activá el búfer primero")?;
        if o.command("save") {
            Ok(())
        } else {
            Err("No se pudo guardar el clip".into())
        }
    }
    pub fn stop(&mut self, kind: Kind) {
        for o in &mut self.list {
            if o.kind == kind {
                o.stop()
            }
        }
    }
    pub fn poll(&mut self) -> Vec<String> {
        let mut errors = vec![];
        self.list.retain_mut(|o| {
            if o.deadline.is_some_and(|t| t <= Instant::now()) {
                o.deadline = None;
                o.stop();
            }
            if o.stopping && o.stop_at.is_none() {
                if o.pause_settling() {
                    return true;
                }
                o.begin_stop();
            } else if !o.pause_settling() {
                if let Some(on) = o.pause_request.take() {
                    if !o.pause(on) {
                        errors.push("No se pudo cambiar la pausa de grabación".into())
                    }
                }
            }
            o.sample_rate();
            if o.active() {
                if o.frames() > 0 {
                    o.connected = true;
                }
                if o.stop_at
                    .is_some_and(|t| t.elapsed().as_secs() > 8 + o.delay as u64)
                {
                    // Do not restart libobs shutdown on each subsequent render tick.
                    o.stop_at = Some(Instant::now());
                    unsafe { (api().obs_output_force_stop)(o.handle.0) }
                }
                return true;
            }
            // libobs may clear 'active' while the muxer is still draining.
            // Keep the output and shared encoders alive through the stop signal.
            if o.stopping
                && !o.finished.load(Ordering::Acquire)
                && o.stop_at
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(8 + u64::from(o.delay)))
            {
                return true;
            }
            if !o.stopping
                && !o.connected
                && !o.finished.load(Ordering::Acquire)
                && o.start.elapsed().as_secs() < 30 + o.delay as u64
            {
                return true;
            }
            if !o.stopping {
                errors.push(o.error())
            }
            false
        });
        if !self.has(Kind::Stream) {
            for o in self.list.iter_mut().filter(|o| o.linked) {
                o.stop()
            }
        }
        if !self.has(Kind::Record) && !self.has(Kind::Replay) {
            self.recording = None;
        }
        if !self.list.iter().any(|o| o.vertical) {
            self.vertical = None;
        } else if let Some(view) = self.vertical.as_mut().and_then(|v| v.portrait.as_mut()) {
            view.sync();
        }
        if self
            .list
            .iter()
            .all(|o| o.kind == Kind::Camera || o.vertical)
        {
            self.encoders = None;
        }
        errors
    }
}
impl Drop for Outputs {
    fn drop(&mut self) {
        for o in &mut self.list {
            o.stop();
            if o.delay > 0 {
                unsafe { (api().obs_output_force_stop)(o.handle.0) }
            }
        }
        let now = Instant::now();
        while !self.list.is_empty() && now.elapsed().as_secs() < 10 {
            self.poll();
            thread::sleep(Duration::from_millis(40));
        }
    }
}
