use crate::{
    app::App,
    config::{Project, Settings},
    ffi::api,
    scene::{Program, Scene},
};
use eframe::egui::Ui;
use rfd::FileDialog;
use std::{
    os::windows::process::CommandExt,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

impl App {
    pub fn file_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Archivo", |ui| {
            ui.set_min_width(205.);
            let label = if self.remote.is_some() {
                "Control local · activo…"
            } else {
                "Control local · WebSocket…"
            };
            if ui.button(label).clicked() {
                self.remote_open = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Guardar estudio como…").clicked() {
                ui.close();
                if let Some(file) = FileDialog::new()
                    .add_filter("Estudio", &["prisma"])
                    .set_file_name("Estudio.prisma")
                    .save_file()
                {
                    match self.p.save(&file) {
                        Ok(()) => self.inform("Copia cifrada guardada"),
                        Err(e) => self.error(e),
                    }
                }
            }
            ui.add_enabled_ui(self.outputs.list.is_empty(), |ui| {
                if ui.button("Abrir estudio…").clicked() {
                    ui.close();
                    if let Some(file) = FileDialog::new()
                        .add_filter("Estudio", &["prisma"])
                        .pick_file()
                    {
                        if let Err(e) = Project::load(&file).and_then(|p| self.replace_project(p)) {
                            self.error(e)
                        }
                    }
                }
                if ui.button("Nueva colección de escenas").clicked() {
                    ui.close();
                    let mut next = Project {
                        settings: self.p.settings.clone(),
                        ..Default::default()
                    };
                    next.scenes.push(Scene::new("Principal"));
                    if let Err(e) = self.replace_project(next) {
                        self.error(e)
                    }
                }
                if ui.button("Importar escenas de OBS…").clicked() {
                    ui.close();
                    if let Some(file) = FileDialog::new()
                        .add_filter("Colección OBS", &["json"])
                        .pick_file()
                    {
                        if let Err(e) = self.import_obs(&file) {
                            self.error(e)
                        }
                    }
                }
                ui.separator();
                if ui.button("Guardar perfil de salida…").clicked() {
                    ui.close();
                    if let Some(file) = FileDialog::new()
                        .add_filter("Perfil", &["perfil"])
                        .set_file_name("Directo.perfil")
                        .save_file()
                    {
                        let data = Project {
                            settings: self.p.settings.clone(),
                            ..Default::default()
                        };
                        if let Err(e) = data.save(&file) {
                            self.error(e)
                        } else {
                            self.inform("Perfil cifrado guardado")
                        }
                    }
                }
                if ui.button("Cargar perfil de salida…").clicked() {
                    ui.close();
                    if let Some(file) = FileDialog::new()
                        .add_filter("Perfil", &["perfil"])
                        .pick_file()
                    {
                        if let Err(e) = Project::load(&file).and_then(|p| self.apply(p.settings)) {
                            self.error(e)
                        }
                    }
                }
            });
            ui.separator();
            if ui.button("Capturar programa en PNG").clicked() {
                self.engine.request_snapshot();
                ui.close();
            }
            if ui
                .add_enabled(
                    self.remux.is_none(),
                    eframe::egui::Button::new(if self.remux.is_some() {
                        "Convirtiendo…"
                    } else {
                        "Remultiplexar a MP4…"
                    }),
                )
                .clicked()
            {
                ui.close();
                if let Err(e) = self.start_remux() {
                    self.error(e)
                }
            }
        });
    }
    fn replace_project(&mut self, mut next: Project) -> Result<(), String> {
        if self.channels.busy() {
            return Err("Esperá a que termine la operación en Canales.".into());
        }
        if !self.outputs.list.is_empty() {
            return Err("Hay salidas activas".into());
        }
        let directory = self.path.parent().unwrap().join("Copias");
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let backup = directory.join(format!("Estudio-{}.prisma", timestamp()));
        self.p.save(&backup)?;
        self.web = Default::default();
        self.cues = Default::default();
        self.thumbs = Default::default();
        self.multiview = None;
        self.studio = None;
        self.select(None);
        self.transition_editor = None;
        self.config = None;
        self.channels = crate::channels::Panel::for_targets(&next.settings.targets);
        self.rename = None;
        if !self
            .engine
            .catalog
            .encoders
            .iter()
            .any(|x| x.0 == next.settings.encoder)
        {
            next.settings.encoder = Settings::default().encoder
        }
        let old = (self.engine.size, self.engine.fps);
        if old != (next.settings.dimensions(), next.settings.fps) {
            if let Err(e) = self
                .engine
                .set_video(next.settings.dimensions(), next.settings.fps)
            {
                self.engine.set_video(old.0, old.1)?;
                return Err(e);
            }
        }
        if let Err(e) = crate::engine::monitor(&next.settings.monitor) {
            self.error(e)
        }
        self.errors.extend(next.open_scenes()?);
        let params = next
            .settings
            .transitions
            .entry(next.settings.transition.clone())
            .or_insert(serde_json::json!({}));
        let program = Program::new(&next.settings.transition, &next.scenes[next.active], params)?;
        self.program = program;
        unsafe { (api().obs_set_output_source)(1, next.global.source()) }
        self.selected = next.active;
        self.p = next;
        self.chat_filter.clear();
        self.chat = crate::chat::Chat::start(&self.p.settings.targets);
        self.save();
        self.inform(format!(
            "Estudio cargado. Copia anterior en {}",
            backup.display()
        ));
        Ok(())
    }
    pub fn snapshot(&mut self) {
        let Some(([width, height], frame)) = self.engine.take_snapshot() else {
            return;
        };
        let folder = &self.p.settings.folder;
        if let Err(e) = std::fs::create_dir_all(folder) {
            self.error(e.to_string());
            return;
        }
        let file = folder.join(format!("Programa-{}.png", timestamp()));
        match image::save_buffer(&file, &frame, width, height, image::ColorType::Rgba8) {
            Ok(()) => self.inform(format!("Captura en {}", file.display())),
            Err(e) => self.error(e.to_string()),
        }
    }
    fn start_remux(&mut self) -> Result<(), String> {
        let Some(file) = FileDialog::new()
            .set_directory(&self.p.settings.folder)
            .add_filter("Grabaciones", &["mkv", "ts", "mov", "flv"])
            .pick_file()
        else {
            return Ok(());
        };
        let dest = file.with_extension("mp4");
        if dest.exists() {
            return Err(format!("Ya existe {}", dest.display()));
        }
        let proc = Command::new("ffmpeg.exe")
            .args(["-nostdin", "-n", "-i"])
            .arg(file)
            .args([
                "-map",
                "0:v",
                "-map",
                "0:a?",
                "-c",
                "copy",
                "-movflags",
                "+faststart",
            ])
            .arg(dest)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("FFmpeg: {e}"))?;
        self.remux = Some(proc);
        self.inform("Remultiplexando sin recodificar…");
        Ok(())
    }
}
fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
