//! Import the active OBS profile and scene collection without starting devices,
//! loading browser URLs or modifying OBS. Never log profile data or secrets.
use crate::{
    config::{Aspect, Project, Settings},
    engine::{Catalog, Engine},
    import,
    output::{Kind, Outputs},
    scene::{Layer, Program, Scene},
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;
fn read(file: &Path) -> Result<String> {
    fs::read_to_string(file)
        .map(|s| s.trim_start_matches('\u{feff}').to_string())
        .map_err(|_| format!("No se pudo leer {}", file.display()))
}
fn data(file: &Path) -> Result<Value> {
    serde_json::from_str(&read(file)?).map_err(|_| format!("JSON inválido en {}", file.display()))
}
struct Ini(HashMap<String, String>);
impl Ini {
    fn parse(text: &str) -> Self {
        let mut section = "";
        let mut values = HashMap::new();
        for line in text.lines().map(str::trim) {
            if let Some(key) = line.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                section = key;
                continue;
            }
            if matches!(
                section,
                "Basic" | "Output" | "AdvOut" | "Audio" | "Video" | "General" | "BasicWindow"
            ) {
                if let Some((key, v)) = line.split_once('=') {
                    values.insert(
                        format!("{section}.{}", key.trim()).to_ascii_lowercase(),
                        v.trim().to_string(),
                    );
                }
            }
        }
        Self(values)
    }
    fn get(&self, k: &str) -> &str {
        self.0
            .get(&k.to_ascii_lowercase())
            .map_or("", String::as_str)
    }
    fn n(&self, k: &str, fallback: u32) -> u32 {
        self.get(k).parse().unwrap_or(fallback)
    }
    fn yes(&self, k: &str) -> bool {
        self.get(k).eq_ignore_ascii_case("true")
    }
}
fn leaf(s: &str) -> Result<&str> {
    if s.is_empty() || s.contains(['/', '\\', ':']) || matches!(s, "." | "..") {
        return Err("Perfil o colección de OBS inválidos".into());
    }
    Ok(s)
}
fn config(s: &mut Settings, p: &Path, ini: &Ini) -> Result<()> {
    if ini.get("Output.Mode") != "Advanced" || ini.get("AdvOut.RecType") != "Standard" {
        return Err("Este importador usa la salida avanzada estándar de OBS".into());
    }
    let w = ini.n("Video.BaseCX", 0);
    let h = ini.n("Video.BaseCY", 0);
    if !(320..=7680).contains(&w)
        || w * 9 != h * 16
        || ini.n("Video.OutputCX", w) != w
        || ini.n("Video.OutputCY", h) != h
    {
        return Err(
            "Este perfil requiere escalado independiente. Se conservó tu estudio anterior.".into(),
        );
    }
    s.aspect = Aspect::Landscape;
    s.width = w;
    s.fps = ini.n("Video.FPSCommon", 60).clamp(1, 120);
    s.encoder = ini.get("AdvOut.Encoder").into();
    s.stream_options = data(&p.join("streamEncoder.json"))?;
    s.bitrate = s.stream_options["bitrate"]
        .as_u64()
        .unwrap_or(6000)
        .clamp(500, 50000) as u32;
    s.record_encoder = ini.get("AdvOut.RecEncoder").into();
    if matches!(s.record_encoder.as_str(), "none" | "") {
        s.record_encoder.clear()
    } else {
        s.record_options = data(&p.join("recordEncoder.json"))?;
    }
    let format = ini.get("AdvOut.RecFormat2");
    s.hybrid = format == "hybrid_mp4";
    s.extension = match format {
        "hybrid_mp4" | "mp4" => "mp4",
        "mkv" | "mov" | "ts" => format,
        _ => return Err("Formato de grabación no compatible".into()),
    }
    .into();
    let folder = ini.get("AdvOut.RecFilePath");
    if folder.is_empty() {
        return Err("Falta la carpeta de grabación".into());
    }
    s.folder = folder.into();
    let pattern = ini.get("Output.FilenameFormatting");
    if !pattern.is_empty() && !pattern.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        s.filename = pattern.into();
    }
    s.delay = if ini.yes("Output.DelayEnable") {
        ini.n("Output.DelaySec", 20)
    } else {
        0
    };
    s.preserve_delay = ini.yes("Output.DelayPreserve");
    s.retry_max = if ini.yes("Output.Reconnect") {
        ini.n("Output.MaxRetries", 25).min(1000) as i32
    } else {
        0
    };
    s.retry_delay = ini.n("Output.RetryDelay", 2).clamp(1, 120) as i32;
    s.stream_track = ini.n("AdvOut.TrackIndex", 1).clamp(1, 6) as usize;
    s.vod_track = if ini.yes("AdvOut.VodTrackEnabled") {
        ini.n("AdvOut.VodTrackIndex", 6).clamp(1, 6) as usize
    } else {
        0
    };
    s.record_mask = (ini.n("AdvOut.RecTracks", 1) & 63).max(1);
    s.tracks = s.record_mask.count_ones() as usize;
    s.track_rates = std::array::from_fn(|i| {
        ini.n(&format!("AdvOut.Track{}Bitrate", i + 1), 160)
            .clamp(64, 320)
    });
    s.audio = s.track_rates[s.stream_track - 1];
    s.replay_seconds = ini.n("AdvOut.RecRBTime", 20);
    s.replay_mb = ini.n("AdvOut.RecRBSize", 512);
    s.split_minutes = 0;
    s.split_mb = 0;
    if ini.yes("AdvOut.RecSplitFile") {
        match ini.get("AdvOut.RecSplitFileType") {
            "Time" => s.split_minutes = ini.n("AdvOut.RecSplitFileTime", 15),
            "Size" => s.split_mb = ini.n("AdvOut.RecSplitFileSize", 2048),
            _ => {}
        }
    }
    s.monitor = (
        ini.get("Audio.MonitoringDeviceId").into(),
        ini.get("Audio.MonitoringDeviceName").into(),
    );
    if s.monitor.0.is_empty() || s.monitor.0 == "default" {
        s.monitor = Settings::default().monitor;
    }
    // Keep the existing OAuth sessions. Reject unrelated credentials instead
    // of assigning an OBS stream key to a different owner's channel.
    let service = data(&p.join("service.json"))?;
    let origin = &service["settings"];
    let twitch = s
        .targets
        .iter_mut()
        .find(|t| {
            t.provider == "Twitch"
                && t.connection().1 == origin["key"].as_str().unwrap_or_default()
                && !t.connection().1.is_empty()
        })
        .ok_or("El destino de OBS no coincide con la cuenta de Twitch vinculada")?;
    if origin["service"] != "Twitch" || origin["server"] != "auto" {
        return Err("El perfil no usa Twitch automático".into());
    }
    twitch.enabled = true;
    twitch.vertical = false;
    twitch.audio_override = 0;
    let aitum = p.join("aitum.json");
    if aitum.exists() {
        let a = data(&aitum)?;
        for v in a["canvas"].as_array().into_iter().flatten() {
            if v["width"] == 1080 && v["height"] == 1920 {
                s.vertical_height = 1920;
            }
        }
        for out in a["outputs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["type"] == "stream")
        {
            let key = out["stream_key"].as_str().unwrap_or_default();
            let server = out["stream_server"].as_str().unwrap_or_default();
            let dest = s
                .targets
                .iter_mut()
                .find(|t| {
                    !key.is_empty()
                        && t.connection().1 == key
                        && t.connection().0.trim_end_matches('/') == server.trim_end_matches('/')
                })
                .ok_or("Hay un destino de Aitum sin vincular. No se cambió el estudio.")?;
            dest.enabled = out["enabled"].as_bool().unwrap_or(false);
            dest.vertical = out["video_encoders"][0]["canvas"] == "Vertical";
            dest.audio_override = out["audio_encoder_settings"]["bitrate"]
                .as_u64()
                .unwrap_or_default() as u32;
        }
    }
    Ok(())
}
// Embed small copies of the installed scene-button-colors images, so the
// project's grid will also work after the collection is renamed in OBS.
fn cover(dir: &Path, item: &Value) -> Option<String> {
    use base64::Engine;
    let path = Path::new(item["private_settings"]["scene_button_custom_image_v1"].as_str()?);
    let allowed = dir.join("plugin_config/scene-button-colors/images");
    if path.parent() != Some(allowed.as_path())
        || path.extension()? != "png"
        || fs::metadata(path).ok()?.len() > 12 * 1024 * 1024
    {
        return None;
    }
    let image = image::open(path).ok()?.thumbnail(384, 216);
    let mut buf = std::io::Cursor::new(Vec::new());
    image.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}
fn prepare(dir: &Path, cat: &Catalog, mut project: Project) -> Result<Project> {
    let user = Ini::parse(&read(&dir.join("user.ini"))?);
    let basic = dir.join("basic");
    let profile = basic
        .join("profiles")
        .join(leaf(user.get("Basic.ProfileDir"))?);
    let file = leaf(user.get("Basic.SceneCollectionFile"))?;
    let mut path = basic.join("scenes").join(file);
    if path.extension().is_none() {
        path.set_extension("json");
    }
    let root = data(&path)?;
    let ini = Ini::parse(&read(&profile.join("basic.ini"))?);
    let s = &mut project.settings;
    config(s, &profile, &ini)?;
    s.custom_covers = true;
    s.swap_preview = user.yes("BasicWindow.SwapScenesMode");
    let snap = user.yes("BasicWindow.SnappingEnabled");
    project.guides.snap = snap && user.yes("BasicWindow.ScreenSnapping");
    project.guides.neighbors = snap && user.yes("BasicWindow.SourceSnapping");
    project.guides.center = snap && user.yes("BasicWindow.CenterSnapping");
    s.twitch_title = root["modules"]["scripts-tool"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|item| {
            item["path"].as_str().is_some_and(|p| {
                Path::new(p)
                    .file_name()
                    .is_some_and(|v| v == "twitch_recording_title.py")
            }) && item["settings"]["enabled"] == true
                && s.targets.iter().any(|t| {
                    t.provider == "Twitch"
                        && t.account.linked()
                        && item["settings"]["channel"]
                            .as_str()
                            .is_some_and(|v| v.eq_ignore_ascii_case(&t.account.channel))
                })
        });
    s.auto_record = user.yes("BasicWindow.RecordWhenStreaming");
    s.auto_replay = user.yes("BasicWindow.ReplayBufferWhileStreaming");
    s.keep_local = user.yes("BasicWindow.KeepRecordingWhenStreamStops");
    for codec in [&s.encoder, s.record_codec()] {
        if !cat.encoders.iter().any(|(id, _)| id == codec) {
            return Err(format!("Codificador no disponible: {codec}"));
        }
    }
    if s.hybrid && !cat.outputs.iter().any(|id| id == "mp4_output") {
        return Err("El motor no incluye MP4 híbrido".into());
    }
    let (scenes, mut issues) = import::build(&root, cat, s.dimensions())?;
    project.global = import::globals(&root, cat, &mut issues);
    if !issues.is_empty() {
        return Err(issues.join(" · "));
    }
    project.active = scenes
        .iter()
        .position(|v| root["current_program_scene"] == v.name)
        .unwrap_or_default();
    project.scenes = scenes;
    for scene in &mut project.scenes {
        if let Some(item) = root["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["name"] == scene.name)
        {
            scene.cover = cover(dir, item).unwrap_or_default();
        }
    }
    s.duration = root["transition_duration"].as_u64().unwrap_or(300) as u32;
    for t in root["transitions"].as_array().into_iter().flatten() {
        if let Some(id) = t["id"].as_str() {
            if !cat.transitions.iter().any(|(kind, _)| kind == id) {
                return Err(format!("Falta la transición {id}"));
            }
            s.transitions.insert(id.into(), t["settings"].clone());
            if root["current_transition"] == t["name"] {
                s.transition = id.into();
            }
        }
    }
    Ok(project)
}
fn check_scenes(mut p: Project) -> Result<()> {
    // Exercise the real project graph without starting cameras, opening
    // browser sources, capturing windows or connecting to any account.
    p.global.layers.clear();
    let mut unique = HashSet::new();
    for l in p.scenes.iter_mut().flat_map(|s| &mut s.layers) {
        if l.kind == "scene" {
            continue;
        }
        l.kind = "color_source".into();
        l.settings = json!({"width":1920,"height":1080,"color":4294901760u32});
        l.filters.clear();
        if !l.shared_id.is_empty() {
            unique.insert(l.shared_id.clone());
        }
    }
    for t in p.settings.targets.iter().filter(|t| t.enabled) {
        t.validate()?;
    }
    p.settings.check_shortcuts()?;
    if !p.open_scenes()?.is_empty() {
        return Err("No se pudo validar el armado de las escenas".into());
    }
    let actual = p
        .scenes
        .iter()
        .flat_map(|s| &s.layers)
        .filter(|l| !l.shared_id.is_empty())
        .map(|l| l.ptr())
        .collect::<HashSet<_>>();
    if actual.len() != unique.len() {
        return Err("No se conservaron las referencias compartidas".into());
    }
    let _program = Program::new(&p.settings.transition, &p.scenes[p.active], &json!({}))?;
    println!(
        "PRISMA · grafo comprobado con sustitutos de color y transición {}",
        p.settings.transition
    );
    Ok(())
}
fn check_output(dir: &Path, s: &Settings) -> Result<()> {
    let mut demo = Scene::new("Verificación");
    demo.open()?;
    demo.add(Layer::new(
        "color_source",
        "Prueba",
        json!({"color":4294901760u32,"width":1920,"height":1080}),
    ))?;
    let _program = Program::new("fade_transition", &demo, &json!({}))?;
    let mut test = s.clone();
    test.folder = dir.to_owned();
    test.targets.clear();
    test.delay = 0;
    test.filename = "Prueba %CCYY-%MM-%DD %hh-%mm-%ss".into();
    let mut out = Outputs::default();
    out.start(Kind::Record, &test, None)?;
    let network = std::env::args().any(|a| a == "--loopback");
    if network {
        for (name, port) in [("Twitch", 29561), ("Kick", 29562)] {
            let mut t = crate::config::Target::new(name, &format!("rtmp://127.0.0.1:{port}/live"));
            t.key = "test".into();
            t.audio_override = s
                .targets
                .iter()
                .find(|t| t.provider == name)
                .map_or(0, |t| t.audio_override);
            out.start(Kind::Stream, &test, Some(&t))?;
        }
    }
    std::thread::sleep(Duration::from_secs(4));
    let issues = out.poll();
    if !issues.is_empty() || out.list.iter().any(|o| o.frames() < 30) {
        return Err(format!("No se confirmó la salida de prueba: {issues:?}"));
    }
    println!("PRISMA · prueba local de {} salidas", out.list.len());
    drop(out);
    Ok(())
}
fn summarize(project: &Project) {
    let layers: Vec<_> = project.scenes.iter().flat_map(|s| &s.layers).collect();
    let ids: HashSet<_> = layers.iter().map(|l| &l.shared_id).collect();
    let missing: HashSet<_> = layers
        .iter()
        .flat_map(|l| {
            ["file", "local_file"]
                .iter()
                .filter_map(|&k| l.settings[k].as_str())
        })
        .filter(|v| !v.is_empty() && !Path::new(v).exists())
        .collect();
    let s = &project.settings;
    println!(
        "PRISMA · {} caminos para volver a vincular",
        crate::settings::missing(project).len()
    );
    println!(
        "PRISMA · {} portadas, {} colores, título de Twitch {}, intercambio de escenas {}",
        project
            .scenes
            .iter()
            .filter(|v| !v.cover.is_empty())
            .count(),
        project.scenes.iter().filter(|v| v.accent.is_some()).count(),
        s.twitch_title,
        s.swap_preview
    );
    println!(
        "PRISMA · {} escenas, {} elementos, {} fuentes, {} globales, {} medios faltantes",
        project.scenes.len(),
        layers.len(),
        ids.len(),
        project.global.layers.len(),
        missing.len()
    );
    println!("PRISMA · {:?} a {} fps, directo {} kb/s, pistas {} / VOD {}, máscara de grabación {}, híbrido {}",s.dimensions(),s.fps,s.bitrate,s.stream_track,s.vod_track,s.recording_mask(),s.hybrid);
}
pub fn run(dir: &Path, mode: &str) -> Result<()> {
    let path = dir.join("Estudio.prisma");
    let project = Project::load(&path)?;
    let obs = PathBuf::from(std::env::var_os("APPDATA").ok_or("Falta APPDATA")?).join("obs-studio");
    let testdir = std::env::temp_dir().join("prisma-obs-test");
    fs::create_dir_all(&testdir).map_err(|e| e.to_string())?;
    let engine = Engine::new(
        &testdir,
        project.settings.dimensions(),
        project.settings.fps,
    )?;
    if mode == "--test-obs-output" {
        return check_output(&testdir, &project.settings);
    }
    if mode == "--verify-obs" {
        summarize(&project);
        check_scenes(project)?;
        return Ok(());
    }
    let next = prepare(&obs, &engine.catalog, project)?;
    summarize(&next);
    if mode == "--preview-obs" {
        return Ok(());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let folder = dir.join("Copias");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    fs::copy(&path, folder.join(format!("Antes-OBS-{stamp}.prisma"))).map_err(|e| e.to_string())?;
    let stage = dir.join(format!("Migracion-{stamp}.prisma"));
    next.save(&stage)?;
    let check = Project::load(&stage)?;
    if serde_json::to_vec(&check).map_err(|e| e.to_string())?
        != serde_json::to_vec(&next).map_err(|e| e.to_string())?
    {
        return Err("Falló la verificación de la copia cifrada".into());
    }
    fs::rename(stage, path).map_err(|e| e.to_string())?;
    println!("PRISMA · estudio cifrado instalado y verificado");
    Ok(())
}
#[test]
fn profile_is_scoped_and_paths_are_relative() {
    let ini = Ini::parse("[Basic]\nProfileDir=Current\n[Auth]\nProfileDir=Wrong");
    assert_eq!(ini.get("Basic.ProfileDir"), "Current");
    assert!(leaf("..").is_err());
    assert!(leaf("D:/other").is_err());
}
