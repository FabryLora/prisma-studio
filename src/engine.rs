use crate::ffi::*;
use serde_json::{json, Value};
use std::os::windows::ffi::OsStrExt;
use std::{
    path::{Path, PathBuf},
    ptr::null,
    sync::Mutex,
};
use windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW;

#[derive(Default)]
pub struct Catalog {
    pub sources: Vec<(String, String)>,
    pub filters: Vec<(String, String)>,
    pub transitions: Vec<(String, String)>,
    pub encoders: Vec<(String, String)>,
    pub outputs: Vec<String>,
    pub failures: Vec<String>,
    pub monitors: Vec<(String, String)>,
}
unsafe extern "C" fn add_monitor(data: Ptr, name: Str, id: Str) -> bool {
    let monitors = &mut *data.cast::<Vec<(String, String)>>();
    monitors.push((string(id), string(name)));
    true
}
pub fn monitor(device: &(String, String)) -> Result<(), String> {
    if unsafe {
        (api().obs_set_audio_monitoring_device)(c(&device.1).as_ptr(), c(&device.0).as_ptr())
    } {
        Ok(())
    } else {
        Err(format!("No se pudo configurar el monitor {}", device.1))
    }
}
pub fn codec(id: &str) -> String {
    unsafe { string((api().obs_get_encoder_codec)(c(id).as_ptr())) }
}
impl Catalog {
    unsafe fn read(&mut self) {
        let a = api();
        self.monitors
            .push(("default".into(), "Predeterminado".into()));
        (a.obs_enum_audio_monitoring_devices)(
            add_monitor,
            (&mut self.monitors as *mut Vec<(String, String)>).cast(),
        );
        let mut id = null();
        let mut base = null();
        let mut i = 0;
        while (a.obs_enum_input_types2)(i, &mut id, &mut base) {
            if (a.obs_get_source_output_flags)(id) & 0x500 == 0
                && id == (a.obs_get_latest_input_type_id)(base)
            {
                self.sources
                    .push((string(base), string((a.obs_source_get_display_name)(id))));
            }
            i += 1;
        }
        for (list, enumerate) in [
            (&mut self.filters, a.obs_enum_filter_types),
            (&mut self.transitions, a.obs_enum_transition_types),
        ] {
            i = 0;
            while enumerate(i, &mut id) {
                if (a.obs_get_source_output_flags)(id) & 0x500 == 0 {
                    list.push((string(id), string((a.obs_source_get_display_name)(id))));
                }
                i += 1;
            }
            list.sort_by_key(|p| p.1.clone());
        }
        i = 0;
        while (a.obs_enum_encoder_types)(i, &mut id) {
            if matches!(
                string((a.obs_get_encoder_codec)(id)).as_str(),
                "h264" | "hevc" | "av1"
            ) && (a.obs_get_encoder_caps)(id) & 9 == 0
            {
                self.encoders
                    .push((string(id), string((a.obs_encoder_get_display_name)(id))));
            }
            i += 1;
        }
        i = 0;
        while (a.obs_enum_output_types)(i, &mut id) {
            self.outputs.push(string(id));
            i += 1;
        }
    }
}

pub struct Pixels {
    pub size: [usize; 2],
    pub frame: Mutex<Option<Vec<u8>>>,
}
impl Pixels {
    pub fn new(size: [usize; 2]) -> Self {
        Self {
            size,
            frame: Mutex::new(None),
        }
    }
    pub fn take(&self) -> Option<Vec<u8>> {
        self.frame.lock().ok()?.take()
    }
}
unsafe extern "C" fn frame_callback(data: Ptr, frame: *const Frame) {
    let pixels = &*data.cast::<Pixels>();
    let Ok(mut slot) = pixels.frame.try_lock() else {
        return;
    };
    if slot.is_some() {
        return;
    }
    let [width, height] = pixels.size;
    let row = width * 4;
    if (*frame).planes[0].is_null() || ((*frame).stride[0] as usize) < row {
        return;
    }
    let mut rgba = Vec::with_capacity(row * height);
    for y in 0..height {
        let ptr = (*frame).planes[0].add(y * (*frame).stride[0] as usize);
        rgba.extend_from_slice(std::slice::from_raw_parts(ptr, row));
    }
    *slot = Some(rgba);
}

// libobs retains the callback address until disconnect. Moving a Reader
// leaves its boxed pixels at a stable address.
struct Reader(Box<Pixels>);
impl Reader {
    fn new(size: [usize; 2], divisor: u32) -> Self {
        let pixels = Box::new(Pixels::new(size));
        let scale = [6, size[0] as u32, size[1] as u32, 2, 2];
        unsafe {
            (api().obs_add_raw_video_callback2)(
                scale.as_ptr(),
                divisor,
                frame_callback,
                std::ptr::from_ref(&*pixels).cast_mut().cast(),
            )
        }
        Self(pixels)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        unsafe {
            (api().obs_remove_raw_video_callback)(
                frame_callback,
                std::ptr::from_ref(&*self.0).cast_mut().cast(),
            )
        }
    }
}

pub struct Engine {
    pub catalog: Catalog,
    preview: Option<Reader>,
    snapshot: Option<Reader>,
    pub size: [u32; 2],
    pub fps: u32,
}
impl Engine {
    pub fn new(dir: &Path, size: [u32; 2], fps: u32) -> Result<Self, String> {
        let root = std::env::var_os("PRISMA_OBS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\obs-studio"));
        let bin = root.join("bin/64bit");
        // OBS resolves its encoder probes and muxer relative to the host exe.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let folder = exe.parent().unwrap();
        for name in [
            "obs-nvenc-test.exe",
            "obs-amf-test.exe",
            "obs-qsv-test.exe",
            "obs-ffmpeg-mux.exe",
        ] {
            let file = bin.join(name);
            let dest = folder.join(name);
            if file.is_file() && !dest.exists() {
                std::fs::copy(file, dest).map_err(|e| format!("{name}: {e}"))?;
            }
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::set_var(
            "PATH",
            std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&path)))
                .map_err(|e| e.to_string())?,
        );
        let config = c(&dir.join("motor").to_string_lossy());
        unsafe {
            let path: Vec<u16> = bin.as_os_str().encode_wide().chain([0]).collect();
            SetDllDirectoryW(path.as_ptr());
            std::env::set_current_dir(&bin)
                .map_err(|_| format!("Instalá OBS Studio 33 de 64 bits en {}", root.display()))?;
            API.set(Api::load(&bin.join("obs.dll"))?)
                .map_err(|_| "El motor ya está cargado")?;
            let a = api();
            if (a.obs_get_version)() >> 24 != 33 {
                return Err("Se requiere libobs 33 de 64 bits".into());
            }
            if !(a.obs_startup)(c"es-ES".as_ptr(), config.as_ptr(), NIL) {
                return Err("Error al iniciar libobs".into());
            }
            let mut engine = Self {
                catalog: Catalog::default(),
                preview: None,
                snapshot: None,
                size,
                fps,
            };
            if !(a.obs_reset_audio)([48000, 2].as_ptr()) {
                return Err("No se pudo iniciar audio estéreo".into());
            }
            engine.set_video(size, fps)?;
            for module in [
                "image-source",
                "obs-text",
                "text-freetype2",
                "obs-ffmpeg",
                "obs-filters",
                "obs-transitions",
                "win-capture",
                "win-wasapi",
                "win-dshow",
                "obs-x264",
                "obs-nvenc",
                "obs-qsv11",
                "obs-outputs",
                "rtmp-services",
                "vlc-video",
                "obs-vst",
                "obs-browser",
            ] {
                let folder = root.join("core").join(module);
                let file = c(&folder
                    .join(format!("{module}.dll"))
                    .to_string_lossy()
                    .replace('\\', "/"));
                let data = c(&folder.join("data").to_string_lossy().replace('\\', "/"));
                let mut handle = NIL;
                if (a.obs_open_module)(&mut handle, file.as_ptr(), data.as_ptr()) != 0
                    || !(a.obs_init_module)(handle)
                {
                    engine.catalog.failures.push(module.into());
                }
            }
            (a.obs_post_load_modules)();
            engine.catalog.read();
            Ok(engine)
        }
    }
    pub fn pixels(&self) -> &Pixels {
        &self
            .preview
            .as_ref()
            .expect("vista de programa inicializada")
            .0
    }
    pub fn request_snapshot(&mut self) {
        if self.snapshot.is_none() {
            self.snapshot = Some(Reader::new(self.size.map(|n| n as usize), 1));
        }
    }
    pub fn take_snapshot(&mut self) -> Option<([u32; 2], Vec<u8>)> {
        let frame = self.snapshot.as_ref()?.0.take()?;
        self.snapshot = None;
        Some((self.size, frame))
    }
    fn disconnect(&mut self) {
        self.preview = None;
        self.snapshot = None;
    }
    pub fn set_video(&mut self, [width, height]: [u32; 2], fps: u32) -> Result<(), String> {
        self.disconnect();
        let mut info = VideoInfo {
            graphics: c"libobs-d3d11".as_ptr(),
            fps,
            denominator: 1,
            width,
            height,
            output_width: width,
            output_height: height,
            format: 2,
            adapter: 0,
            gpu: true,
            space: 2,
            range: 1,
            scale: 2,
        };
        unsafe {
            let code = (api().obs_reset_video)(&mut info);
            if code != 0 {
                return Err(format!("Error de video D3D11 ({code})"));
            }
            self.size = [width, height];
            self.fps = fps;
            let preview = match width.cmp(&height) {
                std::cmp::Ordering::Less => [540, 960],
                std::cmp::Ordering::Equal => [720, 720],
                std::cmp::Ordering::Greater => [960, 540],
            };
            self.preview = Some(Reader::new(preview, (fps / 24).max(1)));
        }
        Ok(())
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.disconnect();
        unsafe {
            (api().obs_set_output_source)(0, NIL);
            (api().obs_set_output_source)(1, NIL);
            (api().obs_wait_for_destroy_queue)();
            (api().obs_shutdown)()
        }
    }
}

pub fn source(kind: &str, name: &str, settings: &Value, private: bool) -> Result<Handle, String> {
    let a = api();
    let data = Handle::data(settings);
    let id = c(kind);
    let name = c(name);
    unsafe {
        let ptr = if private {
            (a.obs_source_create_private)(id.as_ptr(), name.as_ptr(), data.0)
        } else {
            let latest = (a.obs_get_latest_input_type_id)(id.as_ptr());
            if latest.is_null() {
                return Err(format!("Fuente no disponible: {kind}"));
            }
            (a.obs_source_create)(latest, name.as_ptr(), data.0, NIL)
        };
        Handle(ptr, a.obs_source_release).checked(kind)
    }
}

pub fn defaults(source: Ptr) -> Value {
    unsafe {
        let a = api();
        let data = Handle((a.obs_source_get_settings)(source), a.obs_data_release);
        serde_json::from_str(&string((a.obs_data_get_json_with_defaults)(data.0)))
            .unwrap_or(json!({}))
    }
}
