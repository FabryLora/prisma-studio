use crate::{config::*, engine::Catalog};
use eframe::egui::{self, Ui};
pub const SERVICES: [(&str, &str); 6] = [
    (
        "Twitch",
        "rtmps://ingest.global-contribute.live-video.net:443/app",
    ),
    ("YouTube", "rtmps://a.rtmps.youtube.com:443/live2"),
    ("Kick", ""),
    ("TikTok", ""),
    ("Facebook", "rtmps://rtmp-api.facebook.com:443/rtmp/"),
    ("Personalizado", ""),
];

pub fn field(ui: &mut Ui, title: &str, s: &mut String, secret: bool) {
    ui.label(title);
    ui.add(
        egui::TextEdit::singleline(s)
            .password(secret)
            .desired_width(f32::INFINITY),
    );
}
pub fn destinations(ui: &mut Ui, settings: &mut Settings) {
    ui.label("Elegí dónde emitir y qué chats leer. Configurá las pistas en Audio.");
    let mut remove = None;
    for (index, t) in settings.targets.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(&mut t.enabled, "Emitir");
                if t.provider != "TikTok" {ui.checkbox(&mut t.chat, "Leer chat");}
                ui.strong(&t.name);
            });
            if settings.aspect != Aspect::Portrait {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut t.vertical, false, "Programa");
                    ui.selectable_value(&mut t.vertical, true, "Vertical 9:16");
                });
            }
            ui.horizontal(|ui|{
                ui.label("Audio AAC");
                rate(ui,index,&mut t.audio_override,"Usar pista");
            });
            if t.account.linked() {
                ui.label(format!("Cuenta de {}  ·  {}", t.provider, t.account.name));
                ui.label("Gestioná los datos y el acceso desde Canales.");
                field(ui, "Nombre del destino", &mut t.name, false);
                return;
            }
            egui::CollapsingHeader::new("Servidor, clave y chat")
                .default_open(index == 0 || t.provider=="TikTok")
                .show(ui, |ui| {
                    field(ui, "Nombre", &mut t.name, false);
                    field(ui, "Servidor RTMP, RTMPS, SRT o RIST", &mut t.server, false);
                    if t.mpeg_ts() {
                        ui.label("Incluí el puerto y las opciones en la URL del servidor.");
                    } else {
                        field(ui, "Clave de transmisión", &mut t.key, true);
                    }
                    ui.add_space(4.);
                    ui.horizontal_wrapped(|ui| {
                        for provider in ["Twitch", "YouTube", "Kick", "Facebook", "TikTok", "WebSocket"] {
                            if ui
                                .selectable_label(t.provider == provider, provider)
                                .clicked()
                                && t.provider != provider
                            {
                                t.provider = provider.into();
                                if provider=="TikTok" {t.chat=false;t.vertical=true;}
                                t.account = Default::default();
                                t.channel.clear();
                                t.token.clear();
                            }
                        }
                    });
                    match t.provider.as_str() {
                        "TikTok" => {ui.label("Usá la URL y la clave de TikTok LIVE si tu cuenta tiene acceso a RTMP. El chat de TikTok requiere un puente aparte.");}
                        "Twitch" => {
                            field(ui, "Nombre del canal", &mut t.channel, false);
                            field(
                                ui,
                                "Token OAuth del canal · chat:read (opcional)",
                                &mut t.token,
                                true,
                            );
                        }
                        "YouTube" => {
                            field(ui, "URL o ID del video en directo", &mut t.channel, false);
                            field(ui, "Clave de YouTube Data API v3", &mut t.token, true);
                        }
                        "Facebook" => {
                            field(ui, "ID del video en directo", &mut t.channel, false);
                            field(ui, "Token de la página de Facebook", &mut t.token, true);
                        }
                        "Kick" => {
                            field(
                                ui,
                                "Canal o ID numérico de sala · conector no oficial",
                                &mut t.channel,
                                false,
                            );
                            field(
                                ui,
                                "Clave pública de Pusher (opcional)",
                                &mut t.token,
                                false,
                            );
                        }
                        _ => {
                            field(
                                ui,
                                "URL del puente de chat ws:// o wss://",
                                &mut t.channel,
                                false,
                            );
                            ui.monospace(r#"{"author":"Ana","text":"Hola"}"#);
                        }
                    }
                    if ui.small_button("Quitar destino").clicked() {
                        remove = Some(index)
                    }
                });
        });
    }
    if let Some(i) = remove {
        settings.targets.remove(i);
    }
    ui.separator();
    ui.menu_button("+ Agregar destino", |ui| {
        for (name, server) in SERVICES {
            if ui.button(name).clicked() {
                let mut target = Target::new(name, server);
                if name == "TikTok" {
                    target.provider = name.into();
                }
                let mut n = 2;
                while settings.targets.iter().any(|t| t.name == target.name) {
                    target.name = format!("{name} {n}");
                    n += 1
                }
                settings.targets.push(target);
                ui.close();
            }
        }
    });
}
pub fn vertical(ui: &mut Ui, settings: &mut Settings) {
    if settings.aspect == Aspect::Portrait {
        ui.label("El programa ya está en vertical. Todos los destinos reciben la misma señal.");
        return;
    }
    ui.label("Asigná los destinos verticales en Emisión y chat.");
    ui.strong("Salida vertical compartida");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut settings.vertical_height, 1280, "720 × 1280");
        ui.selectable_value(&mut settings.vertical_height, 1920, "1080 × 1920");
    });
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut settings.vertical_fit, false, "Rellenar");
        ui.selectable_value(&mut settings.vertical_fit, true, "Ajustar con bandas");
    });
    if !settings.vertical_fit {
        ui.add(
            egui::Slider::new(&mut settings.vertical_focus, 0..=100)
                .text("Encuadre horizontal")
                .suffix("%"),
        );
    }
    ui.add(
        egui::Slider::new(&mut settings.vertical_bitrate, 1000..=20000)
            .text("Video vertical")
            .suffix(" kb/s"),
    );
    ui.label(
        "Sigue el programa y sus transiciones. Usa otro codificador solo si emitís ambos formatos.",
    );
    ui.separator();
}

pub struct Missing {
    pub key: &'static str,
    pub path: String,
    pub name: String,
    pub replacement: Option<std::path::PathBuf>,
}
pub fn missing(p: &Project) -> Vec<Missing> {
    let mut seen = std::collections::HashSet::new();
    p.scenes
        .iter()
        .flat_map(|s| &s.layers)
        .filter_map(|l| {
            let key = match l.kind.as_str() {
                "image_source" => "file",
                "ffmpeg_source" if l.settings["is_local_file"] != false => "local_file",
                _ => return None,
            };
            let path = l.settings[key].as_str()?;
            if path.is_empty() || !seen.insert((key, path)) || std::path::Path::new(path).is_file()
            {
                return None;
            }
            Some(Missing {
                key,
                path: path.into(),
                name: l.name.clone(),
                replacement: None,
            })
        })
        .collect()
}
pub fn missing_panel(ui: &mut Ui, files: &mut [Missing]) {
    if files.is_empty() {
        return;
    }
    ui.separator();
    ui.colored_label(crate::ui::RED, "Archivos que faltan");
    for f in files {
        ui.horizontal_wrapped(|ui| {
            ui.strong(&f.name).on_hover_text(&f.path);
            if ui.button("Localizar…").clicked() {
                let picker = rfd::FileDialog::new();
                let picker = if f.key == "file" {
                    picker.add_filter("Imagen", &["png", "bmp", "gif", "jpg", "jpeg", "webp"])
                } else {
                    picker.add_filter(
                        "Multimedia",
                        &[
                            "mp4", "mkv", "mov", "webm", "ts", "wav", "mp3", "m4a", "avi", "flv",
                        ],
                    )
                };
                if let Some(path) = picker.pick_file() {
                    f.replacement = Some(path);
                }
            }
            if let Some(path) = &f.replacement {
                ui.label(path.display().to_string());
            }
        });
    }
    ui.label("Al aplicar, se actualizarán las escenas que usan ese archivo.");
}
pub fn general(ui: &mut Ui, s: &mut Settings) {
    let [w, h] = s.dimensions();
    egui::Frame::new()
        .fill(crate::ui::HEADER)
        .inner_margin(15.)
        .corner_radius(9.)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(format!(
                "{w} × {h}    ·    {} FPS    ·    {} kb/s",
                s.fps, s.bitrate
            ));
            let names = s
                .targets
                .iter()
                .filter(|t| t.enabled)
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>();
            ui.label(if names.is_empty() {
                "Sin destinos activos".into()
            } else {
                format!("Emisión     {}", names.join("   +   "))
            });
            ui.label(format!(
                "Grabación     {}    ·    {}",
                if s.hybrid {
                    "MP4 híbrido".into()
                } else {
                    s.extension.to_uppercase()
                },
                s.folder.display()
            ));
        });
    ui.add_space(6.);
    ui.strong("Al iniciar un directo");
    ui.checkbox(&mut s.auto_record, "Grabar una copia local");
    ui.checkbox(&mut s.auto_replay, "Activar el búfer de repetición");
    if s.auto_record || s.auto_replay {
        ui.checkbox(
            &mut s.keep_local,
            "Mantener estas salidas al terminar el directo",
        );
    }
    ui.separator();

    ui.strong("Escenas");
    ui.checkbox(
        &mut s.custom_covers,
        "Usar las imágenes y los colores importados de OBS",
    );
    ui.checkbox(
        &mut s.swap_preview,
        "Intercambiar la vista previa y el programa al terminar la transición",
    );
}
pub fn video(ui: &mut Ui, s: &mut Settings) {
    ui.strong("Lienzo y salida");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut s.aspect, Aspect::Landscape, "Horizontal 16:9");
        ui.selectable_value(&mut s.aspect, Aspect::Portrait, "Vertical 9:16");
        ui.selectable_value(&mut s.aspect, Aspect::Square, "Cuadrado 1:1");
    });
    ui.horizontal_wrapped(|ui| {
        for width in [1280, 1920, 2560, 3840] {
            ui.selectable_value(&mut s.width, width, format!("{}p", width * 9 / 16));
        }
    });
    ui.horizontal(|ui| {
        let [width, height] = s.dimensions();
        ui.label(format!("{width} × {height}   ·   FPS"));
        for fps in [24, 25, 30, 50, 60] {
            ui.selectable_value(&mut s.fps, fps, fps.to_string());
        }
    });
    ui.separator();

    ui.label("La resolución del lienzo y la salida principal se ajustan juntas.");
    ui.label("NV12    ·    Rec. 709    ·    Rango limitado");
}
fn encoder(
    ui: &mut Ui,
    cat: &Catalog,
    id: &mut String,
    options: &mut serde_json::Value,
    local: bool,
) {
    use serde_json::json;
    let previous = id.clone();
    egui::ComboBox::from_id_salt(("codec", local))
        .width(320.)
        .truncate()
        .selected_text(if local && id.is_empty() {
            "Usar el de emisión"
        } else {
            cat.encoders
                .iter()
                .find(|e| e.0 == *id)
                .map_or("Elegí un codificador", |e| e.1.as_str())
        })
        .show_ui(ui, |ui| {
            if local {
                ui.selectable_value(id, String::new(), "Usar el de emisión");
            }
            for codec in ["h264", "hevc", "av1"] {
                for (key, label) in &cat.encoders {
                    if crate::engine::codec(key) == codec {
                        ui.selectable_value(id, key.clone(), label);
                    }
                }
            }
        });
    if previous != *id {
        *options = if local && id.contains("nvenc") {
            json!({"rate_control":"CQP","cqp":21,"preset":"p5","keyint_sec":2,"lookahead":false})
        } else {
            json!({"rate_control":"CBR","bitrate":12000,"keyint_sec":2})
        };
    }
    if id.is_empty() {
        return;
    }
    let nv = id.contains("nvenc");
    if local {
        ui.horizontal_wrapped(|ui| {
            ui.label("Control de tasa");
            let mut cqp = nv && options["rate_control"] == "CQP";
            if nv {
                ui.selectable_value(&mut cqp, true, "CQP");
            }
            ui.selectable_value(&mut cqp, false, "CBR");
            options["rate_control"] = json!(if cqp { "CQP" } else { "CBR" });
            if cqp {
                let mut q = options["cqp"].as_u64().unwrap_or(21);
                ui.add(egui::DragValue::new(&mut q).range(1..=51));
                options["cqp"] = json!(q);
                ui.label("Menor valor, mayor calidad");
            } else {
                let mut rate = options["bitrate"].as_u64().unwrap_or(12000);
                ui.add(
                    egui::DragValue::new(&mut rate)
                        .range(500..=200000)
                        .speed(100.)
                        .suffix(" kb/s"),
                );
                options["bitrate"] = json!(rate);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Fotogramas clave");
        let mut sec = options["keyint_sec"].as_u64().unwrap_or(0);
        if ui
            .add(egui::DragValue::new(&mut sec).range(0..=20).suffix(" s"))
            .changed()
        {
            options["keyint_sec"] = json!(sec);
        }
        if nv {
            ui.label("Preajuste");
            let current = options["preset"].as_str().unwrap_or("Auto").to_uppercase();
            egui::ComboBox::from_id_salt(("nv", local))
                .width(78.)
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for p in 1..=7 {
                        ui.selectable_value(
                            &mut options["preset"],
                            json!(format!("p{p}")),
                            format!("P{p}"),
                        );
                    }
                });
            let mut look = options["lookahead"].as_bool().unwrap_or(false);
            if ui.checkbox(&mut look, "Look-ahead").changed() {
                options["lookahead"] = json!(look);
            }
        }
    });
}
pub fn stream(ui: &mut Ui, s: &mut Settings, cat: &Catalog) {
    ui.strong("Codificador de emisión");
    encoder(ui, cat, &mut s.encoder, &mut s.stream_options, false);
    ui.add(
        egui::Slider::new(&mut s.bitrate, 500..=50000)
            .logarithmic(true)
            .suffix(" kb/s")
            .text("Video CBR"),
    );
    ui.separator();
    let mut total = 0;
    for t in s.targets.iter().filter(|t| t.enabled) {
        let vertical = t.vertical && s.aspect != Aspect::Portrait;
        let v = if vertical {
            s.vertical_bitrate
        } else {
            s.bitrate
        };
        let rate = |i: usize| {
            if t.audio_override > 0 {
                t.audio_override
            } else {
                match s.track_rates[i.clamp(1, 6) - 1] {
                    0 => s.audio,
                    n => n,
                }
            }
        };
        let vod = if t.provider == "Twitch" && s.vod_track > 0 {
            rate(s.vod_track)
        } else {
            0
        };
        total += v + rate(s.stream_track) + vod;
        ui.label(format!(
            "{}    ·    {}    ·    {} kb/s de video    ·    {} kb/s de audio{}",
            t.name,
            if vertical { "Vertical" } else { "Programa" },
            v,
            rate(s.stream_track),
            if vod > 0 { " + VOD" } else { "" }
        ));
    }
    ui.strong(format!(
        "Subida estimada    {:.2} Mb/s",
        total as f32 / 1000.
    ));
    ui.label("Los destinos del mismo formato comparten el codificador de video.");
}
fn rate(ui: &mut Ui, id: usize, value: &mut u32, default: &str) {
    let label = |n: u32| {
        if n == 0 {
            default.to_string()
        } else {
            format!("{n} kb/s")
        }
    };
    egui::ComboBox::from_id_salt(("aac", id))
        .width(133.)
        .selected_text(label(*value))
        .show_ui(ui, |ui| {
            for n in [0, 64, 96, 112, 128, 160, 192, 224, 256, 288, 320] {
                ui.selectable_value(value, n, label(n));
            }
        });
}
pub fn audio(ui: &mut Ui, s: &mut Settings, cat: &Catalog) {
    ui.strong("Mezcla estéreo    ·    48 kHz");
    egui::ComboBox::from_label("Salida de monitor")
        .selected_text(&s.monitor.1)
        .width(230.)
        .truncate()
        .show_ui(ui, |ui| {
            for device in &cat.monitors {
                ui.selectable_value(&mut s.monitor, device.clone(), &device.1);
            }
        });
    ui.separator();

    ui.add(
        egui::Slider::new(&mut s.audio, 64..=320)
            .suffix(" kb/s")
            .text("AAC predeterminado"),
    );
    egui::Grid::new("audio-routing")
        .striped(true)
        .spacing(egui::vec2(21., 5.))
        .show(ui, |ui| {
            for col in ["Pista", "Audio AAC", "Directo", "VOD Twitch", "Grabar"] {
                ui.strong(col);
            }
            ui.end_row();
            for i in 1..=6 {
                ui.label(format!("  {i}"));
                rate(ui, i, &mut s.track_rates[i - 1], "Predeterminado");
                if ui.radio_value(&mut s.stream_track, i, "").changed() && s.vod_track == i {
                    s.vod_track = 0;
                }
                ui.add_enabled_ui(s.stream_track != i, |ui| {
                    if ui.radio(s.vod_track == i, "").clicked() {
                        s.vod_track = if s.vod_track == i { 0 } else { i };
                    }
                });
                track(ui, s, i, "");
                ui.end_row();
            }
        });
    ui.label("Volvé a elegir la pista de VOD para desactivarla. Asigná cada fuente a sus pistas desde el mezclador.");
}
fn track(ui: &mut Ui, s: &mut Settings, i: usize, label: &str) {
    let mut mask = s.recording_mask();
    let bit = 1 << (i - 1);
    let mut checked = mask & bit != 0;
    if ui
        .add_enabled(mask != bit, egui::Checkbox::new(&mut checked, label))
        .changed()
    {
        mask ^= bit;
        s.record_mask = mask;
        s.tracks = mask.count_ones() as usize;
    }
}
pub fn recording(ui: &mut Ui, s: &mut Settings, cat: &Catalog) {
    ui.horizontal_wrapped(|ui| {
        if ui.button("Elegir carpeta…").clicked() {
            if let Some(folder) = rfd::FileDialog::new()
                .set_directory(&s.folder)
                .pick_folder()
            {
                s.folder = folder;
            }
        }
        ui.label(s.folder.display().to_string());
    });
    ui.horizontal(|ui| {
        ui.label("Nombre de archivo");
        ui.text_edit_singleline(&mut s.filename)
            .on_hover_text("%CCYY-%MM-%DD %hh-%mm-%ss");
    });
    ui.horizontal_wrapped(|ui| {
        for (name, ext, hybrid) in [
            ("MKV", "mkv", false),
            ("MP4 híbrido", "mp4", true),
            ("MP4", "mp4", false),
            ("MOV", "mov", false),
            ("TS", "ts", false),
        ] {
            if ui
                .selectable_label(s.extension == ext && s.hybrid == hybrid, name)
                .clicked()
            {
                s.extension = ext.into();
                s.hybrid = hybrid;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Pistas de audio");
        for i in 1..=6 {
            track(ui, s, i, &i.to_string());
        }
    });
    ui.separator();
    ui.checkbox(
        &mut s.twitch_title,
        "Agregar el título de Twitch al nombre del archivo",
    )
    .on_hover_text("Usa el último título sincronizado en Canales al comenzar a grabar.");
    ui.strong("Codificador de grabación");
    encoder(ui, cat, &mut s.record_encoder, &mut s.record_options, true);
    ui.separator();
    ui.label("División automática · 0 desactiva el límite");
    ui.horizontal(|ui| {
        ui.add(
            egui::DragValue::new(&mut s.split_minutes)
                .range(0..=1440)
                .suffix(" min"),
        );
        ui.add(
            egui::DragValue::new(&mut s.split_mb)
                .range(0..=200000)
                .suffix(" MB"),
        );
    });

    ui.horizontal_wrapped(|ui| {
        ui.label("Búfer de repetición");
        ui.add(
            egui::DragValue::new(&mut s.replay_seconds)
                .range(5..=3600)
                .suffix(" s"),
        );
        ui.add(
            egui::DragValue::new(&mut s.replay_mb)
                .range(16..=65536)
                .suffix(" MB"),
        );
    });
}
pub fn controls(ui: &mut Ui, s: &mut Settings) {
    ui.checkbox(&mut s.hotkeys, "Activar atajos globales");
    ui.label("Ctrl + Alt + 1–9   ·   Elegir escena");
    ui.label("Los demás atajos también usan Ctrl + Alt.");
    let label = |key: u8| match key {
        13 => "Enter".to_owned(),
        112..=123 => format!("F{}", key - 111),
        b'A'..=b'Z' => (key as char).to_string(),
        _ => "Ninguno".to_owned(),
    };
    for (action, description, default) in SHORTCUTS {
        ui.horizontal(|ui| {
            let mut key = s.shortcut(action, default);
            egui::ComboBox::from_id_salt(action)
                .width(93.)
                .selected_text(label(key))
                .show_ui(ui, |ui| {
                    for option in [0, 13].into_iter().chain(b'A'..=b'Z').chain(112..=123) {
                        if ui
                            .selectable_value(&mut key, option, label(option))
                            .changed()
                        {
                            s.shortcuts.insert(action.into(), key);
                        }
                    }
                });
            ui.label(description);
        });
    }
    if ui.button("Restablecer atajos").clicked() {
        s.shortcuts.clear()
    }
    if let Err(msg) = s.check_shortcuts() {
        ui.colored_label(crate::ui::RED, msg);
    }
    ui.separator();
}
pub fn advanced(ui: &mut Ui, s: &mut Settings, cat: &Catalog) {
    ui.strong("Reconexión automática");
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::DragValue::new(&mut s.retry_max)
                .range(0..=1000)
                .suffix(" intentos"),
        );
        ui.label("Intervalo");
        ui.add(
            egui::DragValue::new(&mut s.retry_delay)
                .range(1..=120)
                .suffix(" s"),
        );
    });
    ui.label("Con cero intentos la reconexión queda desactivada.");
    ui.separator();
    ui.strong("Retardo de emisión");
    ui.add(egui::Slider::new(&mut s.delay, 0..=900).suffix(" s"));
    ui.checkbox(&mut s.preserve_delay, "Conservar el retardo al reconectar");
    ui.separator();
    ui.strong("Motor libobs 33");
    ui.label(format!(
        "{} fuentes   ·   {} filtros   ·   {} salidas",
        cat.sources.len(),
        cat.filters.len(),
        cat.outputs.len()
    ));
    if !cat.failures.is_empty() {
        ui.label(format!("Módulos sin cargar: {}", cat.failures.join(", ")));
    }
}
