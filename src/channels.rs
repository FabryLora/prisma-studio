//! The channel dock edits one destination at a time. Remote writes are explicit.
use crate::{
    accounts::{limit, Account, Choice, Job, Metadata},
    app::{App, Tab},
    config::Target,
    oauth::{now, Client, Result, Service},
    output::Kind,
    ui::*,
};
use eframe::egui::{Frame, *};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};

struct Pending {
    index: usize,
    job: Job,
    cancel: Arc<AtomicBool>,
    reply: Receiver<(Account, Result<String>)>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
#[derive(Default)]
pub struct Panel {
    pub(crate) index: usize,
    job: Option<Pending>,
    disconnect: bool,
    new_title: String,
}
impl Panel {
    pub fn for_targets(targets: &[Target]) -> Self {
        let index = targets
            .iter()
            .position(|t| t.account.linked())
            .or_else(|| {
                targets.iter().position(|t| {
                    Service::parse(&t.provider).is_some_and(|s| {
                        t.account.client.ready(s) || crate::clients::configured(s).ready(s)
                    })
                })
            })
            .unwrap_or(0);
        Self {
            index,
            ..Default::default()
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn changing_route(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|pending| pending.job.changes_route())
    }
    fn launch(&mut self, index: usize, t: &Target, job: Job) {
        let Some(service) = Service::parse(&t.provider) else {
            return;
        };
        if self.busy() {
            return;
        }
        let mut account = t.account.clone();
        if job == Job::Login && !account.client.ready(service) {
            account.client = crate::clients::configured(service);
        }
        let (tx, reply) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Pending {
            index,
            job: job.clone(),
            cancel: cancel.clone(),
            reply,
        });
        std::thread::spawn(move || {
            let result = account.run(service, &job, &cancel);
            let _ = tx.send((account, result));
        });
    }
}
fn finish(t: &mut Target, job: &Job, mut a: Account, result: Result<String>) {
    let check = *job == Job::Check;
    if *job == Job::Login && a.linked() {
        t.enabled = false;
        t.chat = false;
    }
    if a.linked() && job.changes_route() && (!a.ready() || t.account.event != a.event) {
        t.enabled = false;
        if a.channel.is_empty() {
            t.chat = false
        }
    }
    let success = result.is_ok();
    if !check || !success {
        a.failed = !success;
        a.status = result.unwrap_or_else(|s| s);
    }
    // Validate Twitch every 50 minutes even for a long-lived token.
    a.next_check = if success {
        (now() + 3000)
            .min(a.tokens.expires.saturating_sub(120))
            .max(now() + 20)
    } else {
        now() + 180
    };
    if t.provider == "Twitch" && a.linked() && a.validate_by > now() {
        a.next_check = a.next_check.min(a.validate_by);
    }
    if success && check && a.failed && a.status == crate::oauth::UNAUTHORIZED {
        a.failed = false;
        a.status.clear()
    }
    t.account = a;
}
impl App {
    pub fn poll_channels(&mut self) {
        if self.test {
            return;
        }
        if let Some(pending) = self.channels.job.take() {
            let index = pending.index;
            match pending.reply.try_recv() {
                Ok((account, result)) => {
                    let t = &mut self.p.settings.targets[index];
                    let old_token = t.account.tokens.access.clone();
                    finish(t, &pending.job, account, result);
                    // A settings dialog can stay open beyond token expiry. Merge rotation
                    // into its snapshot even if the user has renamed this destination.
                    if let Some((_, draft)) = &mut self.config {
                        for d in &mut draft.targets {
                            if d.provider == t.provider
                                && !old_token.is_empty()
                                && d.account.tokens.access == old_token
                            {
                                d.account = t.account.clone();
                            }
                        }
                    }
                    if matches!(pending.job, Job::Create(_)) {
                        self.channels.new_title.clear()
                    }
                    self.chat.configure(&self.p.settings.targets, false);
                    self.save();
                }
                Err(TryRecvError::Empty) => self.channels.job = Some(pending),
                Err(TryRecvError::Disconnected) => {
                    self.error("No se completó la operación de canal.".into())
                }
            }
        } else if let Some((index, t)) = self
            .p
            .settings
            .targets
            .iter()
            .enumerate()
            .find(|(_, t)| t.account.linked() && t.account.next_check <= now())
        {
            self.channels.launch(index, t, Job::Check);
        }
    }
    pub fn demo_channel(&mut self) {
        if !self.test {
            return;
        }
        let a = &mut self.p.settings.targets[0].account;
        a.name = "estudio_demo".into();
        a.channel = a.name.clone();
        a.tokens.access = "demo".into();
        a.key = "demo".into();
        a.server = "rtmp://127.0.0.1/demo".into();
        a.saved = Metadata {
            title: "Sesión de juegos con la comunidad".into(),
            category: Choice {
                id: "1".into(),
                name: "Just Chatting".into(),
            },
            language: "es".into(),
            tags: "Argentina, Español, Juegos".into(),
            ..Default::default()
        };
        a.draft = a.saved.clone();
        a.draft.title = "Viernes de juegos con la comunidad".into();
    }
    pub fn channels_panel(&mut self, ui: &mut Ui) {
        if self.config.is_some() {
            muted(ui, "Cerrá Ajustes para editar tus canales.");
            return;
        }
        let panel = &mut self.channels;
        let targets = &mut self.p.settings.targets;
        let supported: Vec<_> = targets
            .iter()
            .enumerate()
            .filter(|(_, t)| Service::parse(&t.provider).is_some())
            .map(|(i, _)| i)
            .collect();
        let Some(&first) = supported.first() else {
            muted(ui, "Agregá Twitch, YouTube o Kick desde Destinos.");
            if ui.button("Abrir destinos").clicked() {
                self.open_settings(Tab::Destinations)
            }
            return;
        };
        if !supported.contains(&panel.index) {
            panel.index = first
        }
        let previous = panel.index;
        ui.spacing_mut().interact_size.y = 27.;
        let selected = &targets[panel.index];
        ComboBox::from_id_salt("account")
            .width(ui.available_width())
            .truncate()
            .selected_text(
                RichText::new(format!("●   {}", selected.name))
                    .font(bold(14.))
                    .color(platform(&selected.provider)),
            )
            .show_ui(ui, |ui| {
                for i in supported {
                    let t = &targets[i];
                    let status = if t.account.linked() {
                        format!("  ·  {}", t.account.name)
                    } else {
                        String::new()
                    };
                    ui.selectable_value(
                        &mut panel.index,
                        i,
                        RichText::new(format!("{}{}", t.name, status)).color(platform(&t.provider)),
                    );
                }
            });
        if previous != panel.index {
            panel.disconnect = false;
            panel.new_title.clear()
        }
        let index = panel.index;
        let copies: Vec<_> = targets
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                *i != index
                    && t.account.linked()
                    && !t.account.name.is_empty()
                    && (t.provider != "YouTube" || !t.account.visibility.is_empty())
            })
            .map(|(i, t)| (i, t.name.clone()))
            .collect();
        let mut copy = None;
        let same_client = targets
            .iter()
            .enumerate()
            .find(|(i, t)| {
                *i != index
                    && t.provider == targets[index].provider
                    && !t.account.client.id.is_empty()
            })
            .map(|(_, t)| t.account.client.clone());
        let t = &mut targets[index];
        let service = Service::parse(&t.provider).unwrap();
        let live = self
            .outputs
            .list
            .iter()
            .any(|o| o.kind == Kind::Stream && o.name == t.name);
        if let Some(p) = &panel.job {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                if matches!(p.job, Job::Login | Job::Renew | Job::EnableChat) {
                    ui.label("Esperando al navegador…");
                    if ui.small_button("Cancelar").clicked() {
                        p.cancel.store(true, Ordering::Relaxed)
                    }
                } else {
                    ui.label("Sincronizando…");
                }
            });
        }
        let mut job = None;
        let mut update = false;
        let height = ui.available_height() - if t.account.linked() { 39. } else { 0. };
        ScrollArea::vertical().max_height(height.max(40.)).id_salt(("channel",index)).auto_shrink([false,false]).show(ui,|ui|{
            ui.spacing_mut().item_spacing=vec2(6.,4.);
            ui.set_max_width((ui.available_width()-5.).max(100.));
            ui.add_enabled_ui(!panel.busy(),|ui|{
                let a=&mut t.account;
                if a.linked(){
                    Frame::new().fill(HEADER).corner_radius(6).inner_margin(8).show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().interact_size.y=19.;
                        ui.horizontal_wrapped(|ui|{
                            ui.colored_label(if a.ready(){TEAL}else{MUTED},"●");
                            ui.label(RichText::new(if a.name.is_empty(){"Cuenta vinculada"}else{&a.name}).font(bold(14.)));
                            if live{ui.colored_label(RED,"EN DIRECTO");}
                            else if !a.visibility.is_empty(){ui.label(&a.visibility);}
                        });
                        ui.horizontal_wrapped(|ui|{
                            ui.add_enabled_ui(a.ready() && !live,|ui|{
                                update|=ui.checkbox(&mut t.enabled,"Emitir").on_hover_text("Incluir este canal al pulsar Transmitir").changed();
                            });
                            ui.add_enabled_ui(!a.channel.is_empty(),|ui|{
                                update|=ui.checkbox(&mut t.chat,"Leer chat").changed();
                            });
                            if t.chat && service != Service::YouTube && !a.tokens.write_chat {
                                if ui.add_enabled(!live,Button::new("Habilitar envío")).on_hover_text("Autorizar escritura de chat en el navegador, con la emisión detenida").clicked(){job=Some(Job::EnableChat)}
                            } else if t.chat {ui.colored_label(TEAL,"Lectura y envío");}
                        });
                        if service == Service::Kick && t.chat && !a.tokens.write_chat {
                            ui.hyperlink_to("Revisar permiso chat:write en Kick",service.console());
                        }
                    });
                }
                if !a.status.is_empty(){
                    ui.colored_label(if a.failed{RED}else{TEAL},&a.status);
                }
                if a.linked(){
                    if service==Service::YouTube{youtube(ui,a,&mut panel.new_title,live,&mut job)}
                    if !a.name.is_empty() && (service!=Service::YouTube || !a.visibility.is_empty()){
                        editor(ui,service,a,&mut job);
                        if !copies.is_empty() && !a.draft.title.trim().is_empty(){
                            ui.menu_button("Copiar título a otro borrador",|ui|{
                                for (i,label) in &copies{
                                    if ui.button(label).clicked(){
                                        copy=Some((*i,a.draft.title.clone()));ui.close();
                                    }
                                }
                            });
                        }
                    }
                    ui.separator();
                    ui.add_enabled_ui(!live,|ui|{
                        ui.horizontal_wrapped(|ui|{
                            if ui.add_enabled(!a.dirty(),Button::new("Recargar")).on_hover_text("Actualizar datos y conexión desde el canal").clicked(){job=Some(Job::Read)}
                            if ui.button("Renovar").on_hover_text("Autorizar de nuevo esta cuenta sin perder el borrador").clicked(){job=Some(Job::Renew)}
                            if ui.button("Desvincular").clicked(){panel.disconnect=true}
                        });
                        if panel.disconnect{
                            ui.label("Se borrarán la sesión local y el borrador. Para revocar el permiso usá la configuración de la plataforma.");
                            ui.horizontal_wrapped(|ui|{
                                if ui.button("Cancelar").clicked(){panel.disconnect=false}
                                if ui.button(RichText::new("Desvincular").color(RED)).clicked(){
                                    *a=Account{client:std::mem::take(&mut a.client),..Default::default()};
                                    t.chat=false;
                                    t.enabled=false;
                                    panel.disconnect=false;
                                    panel.new_title.clear();
                                    update=true;
                                }
                            });
                        }
                    });
                }else if live{
                    muted(ui,"Detené esta salida antes de vincular la cuenta.")
                }else{
                    if a.client.id.is_empty(){
                        if let Some(client)=same_client{
                            if ui.button("Usar la misma aplicación que otro canal").clicked(){a.client=client}
                        }
                    }
                    login(ui,service,a,&mut job)
                }
            });
        });
        if t.account.linked() {
            ui.add_enabled_ui(!panel.busy(), |ui| {
                let a = &mut t.account;
                let valid = a.draft.validate(service).is_ok();
                let half = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.).floor();
                ui.horizontal(|ui| {
                    let width = vec2(half, 31.);
                    let label = if half >= 118. {
                        format!("Aplicar en {}", service.name())
                    } else {
                        "Aplicar".into()
                    };
                    ui.add_enabled_ui(a.dirty() && valid, |ui| {
                        if ui
                            .add_sized(
                                width,
                                Button::new(RichText::new(label).font(bold(13.)).color(BG))
                                    .fill(TEAL),
                            )
                            .clicked()
                        {
                            job = Some(Job::Save)
                        }
                    });
                    ui.add_enabled_ui(a.dirty(), |ui| {
                        if ui.add_sized(width, Button::new("Descartar")).clicked() {
                            a.draft = a.saved.clone();
                            a.status.clear()
                        }
                    });
                });
            });
        }
        if self.test {
            return;
        }
        if let Some(job) = job {
            panel.launch(index, t, job);
        } else if let Some((dest, title)) = copy {
            let other = &mut targets[dest];
            other.account.draft.title = title;
            other.account.status = "Título copiado al borrador. Revisalo antes de aplicar.".into();
            other.account.failed = false;
            panel.index = dest;
            panel.disconnect = false;
            panel.new_title.clear();
            self.save();
        } else if update {
            self.chat.configure(targets, false);
            self.save()
        }
    }
}
fn primary(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let width = ui.available_width();
    ui.add_enabled_ui(enabled, |ui| {
        ui.add_sized(
            [width, 31.],
            Button::new(RichText::new(label).font(bold(13.)).color(BG))
                .fill(TEAL)
                .corner_radius(5),
        )
    })
    .inner
    .clicked()
}
fn login(ui: &mut Ui, service: Service, a: &mut Account, job: &mut Option<Job>) {
    let name = service.name();
    ui.add_space(3.);
    ui.label(RichText::new("Conectá tu cuenta").font(bold(17.)));
    muted(ui,"Autorizá el acceso en el navegador para obtener la conexión de emisión y editar tu directo.");
    let env = crate::clients::configured(service).ready(service);
    let configured = a.client.ready(service) || env;
    if configured {
        ui.colored_label(TEAL, "●   Inicio de sesión disponible");
    }
    if primary(ui, &format!("Conectar con {name}"), configured) {
        *job = Some(Job::Login)
    }
    if !configured {
        muted(
            ui,
            if service == Service::YouTube {
                "Primera vez · Registrá la aplicación para habilitar el acceso."
            } else {
                "Primera vez · Activá la verificación en dos pasos y registrá la aplicación."
            },
        )
    }
    ui.separator();
    CollapsingHeader::new("Aplicación OAuth")
        .id_salt(("oauth", name))
        .default_open(!configured)
        .show(ui, |ui| {
            if env {
                ui.colored_label(TEAL, "Cliente configurado en Windows");
            }
            if service == Service::YouTube {
                muted(
                    ui,
                    "Activá YouTube Data API v3 y creá un cliente de escritorio.",
                );
                if ui.button("Importar JSON de Google…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Cliente OAuth", &["json"])
                        .pick_file()
                    {
                        match std::fs::read(path)
                            .map_err(|_| "No se pudo abrir el archivo".to_owned())
                            .and_then(|v| Client::google_json(&v))
                        {
                            Ok(client) => {
                                a.client = client;
                                a.failed = false;
                                a.status = "Cliente importado.".into()
                            }
                            Err(e) => {
                                a.failed = true;
                                a.status = e
                            }
                        }
                    }
                }
            } else {
                muted(
                    ui,
                    if service == Service::Twitch {
                        "Elegí cliente público. Registrá esta URL de redirección."
                    } else {
                        "Registrá esta URL de redirección en tu aplicación personal."
                    },
                );
                let url = service.redirect(0);
                ui.label(RichText::new(&url).monospace().size(11.5));
                if ui.small_button("Copiar URL").clicked() {
                    ui.ctx().copy_text(url)
                }
            }
            ui.hyperlink_to(format!("Consola de {name} ↗"), service.console());
            crate::settings::field(ui, "Client ID", &mut a.client.id, false);
            if service != Service::Twitch {
                crate::settings::field(ui, "Client secret", &mut a.client.secret, true)
            }
        });
    ui.separator();
    muted(ui,"También podés usar una clave manual en Destinos. Vincular una cuenta no inicia el directo.");
}
fn youtube(ui: &mut Ui, a: &Account, title: &mut String, live: bool, job: &mut Option<Job>) {
    ui.add_enabled_ui(!live && !a.dirty(),|ui|{
        ui.horizontal_wrapped(|ui|{
            ui.strong("Directo de YouTube");
            if ui.small_button("Actualizar").clicked(){*job=Some(Job::List)}
        });
        ComboBox::from_id_salt("events").width(ui.available_width()).truncate().selected_text(
            if a.event.is_empty(){"Seleccionar evento…"}else{&a.saved.title}).show_ui(ui,|ui|{
                for e in &a.events{
                    if ui.selectable_label(e.id==a.event,&e.name).clicked(){*job=Some(Job::Choose(e.id.clone()))}
                }
            });
        if !a.event.is_empty() && !a.bound && !a.visibility.is_empty() && ui.button("Crear y asociar entrada RTMPS").clicked(){*job=Some(Job::Bind)}
        CollapsingHeader::new("Nuevo directo privado").show(ui,|ui|{
            ui.add(TextEdit::singleline(title).hint_text("Título del directo").desired_width(f32::INFINITY));
            muted(ui,"Se programará en unos 5 minutos, sin inicio automático. Completá la audiencia y la visibilidad en YouTube Studio.");
            if ui.add_enabled(!title.trim().is_empty(),Button::new("Crear en YouTube")).clicked(){*job=Some(Job::Create(title.clone()))}
        });
    });
    ui.hyperlink_to("YouTube Studio ↗", "https://studio.youtube.com/");
}
fn editor(ui: &mut Ui, s: Service, a: &mut Account, job: &mut Option<Job>) {
    let max = limit(s);
    ui.horizontal(|ui| {
        ui.strong("Título");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let n = a.draft.title.chars().count();
            ui.colored_label(if n > max { RED } else { MUTED }, format!("{n} / {max}"));
        });
    });
    ui.add(TextEdit::singleline(&mut a.draft.title).desired_width(f32::INFINITY))
        .on_hover_text(&a.draft.title);
    if s == Service::YouTube {
        ui.strong("Categoría");
        ComboBox::from_id_salt("yt-category")
            .width(ui.available_width())
            .truncate()
            .selected_text(&a.draft.category.name)
            .show_ui(ui, |ui| {
                for c in &a.results {
                    ui.selectable_value(&mut a.draft.category, c.clone(), &c.name);
                }
            });
        if a.results.is_empty() && ui.button("Cargar categorías").clicked() {
            *job = Some(Job::Search)
        }
        ui.strong("Descripción");
        ui.add(
            TextEdit::multiline(&mut a.draft.description)
                .desired_width(f32::INFINITY)
                .desired_rows(3),
        );
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Categoría");
            ui.colored_label(BLUE, &a.draft.category.name);
        });
        ui.horizontal(|ui| {
            let response = ui.add(
                TextEdit::singleline(&mut a.query)
                    .hint_text("Buscar categoría…")
                    .desired_width((ui.available_width() - 72.).max(45.)),
            );
            if response.changed() {
                a.results.clear()
            }
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (ui
                .add_enabled(!a.query.trim().is_empty(), Button::new("Buscar"))
                .clicked()
                || enter)
                && !a.query.trim().is_empty()
            {
                *job = Some(Job::Search)
            }
        });
        if !a.results.is_empty() {
            let mut picked = false;
            ScrollArea::vertical()
                .id_salt("results")
                .max_height(145.)
                .show(ui, |ui| {
                    for c in &a.results {
                        picked |= ui
                            .selectable_value(&mut a.draft.category, c.clone(), &c.name)
                            .clicked();
                    }
                });
            if picked {
                a.query.clear();
                a.results.clear();
                a.status.clear();
            }
        }
    }
    if s == Service::Twitch {
        ui.horizontal(|ui| {
            ui.strong("Idioma");
            ui.add(
                TextEdit::singleline(&mut a.draft.language)
                    .desired_width(44.)
                    .char_limit(2),
            );
            muted(ui, "es, en, pt…");
        });
    }
    ui.strong("Etiquetas");
    ui.add(
        TextEdit::singleline(&mut a.draft.tags)
            .desired_width(f32::INFINITY)
            .hint_text("Separá con comas"),
    );
    if a.dirty() {
        let result = a.draft.validate(s);
        if let Err(e) = &result {
            ui.colored_label(RED, e);
        }
    } else {
        muted(ui, "Sin cambios pendientes.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_is_not_a_broadcast_and_failures_preserve_manual_settings() {
        let mut t = Target {
            key: "manual".into(),
            enabled: true,
            chat: true,
            ..Default::default()
        };
        finish(
            &mut t,
            &Job::Login,
            Account::default(),
            Err("denied".into()),
        );
        assert!(t.chat && t.enabled);
        let mut account = Account::default();
        account.tokens.access = "demo".into();
        account.key = "official".into();
        account.server = "rtmps://test.invalid/app".into();
        finish(&mut t, &Job::Login, account, Ok(String::new()));
        assert!(!t.chat && !t.enabled);
        assert_eq!(t.key, "manual");
        assert_eq!(t.connection().1, "official");
        t.enabled = true;
        let mut next = t.account.clone();
        next.event = "other".into();
        finish(
            &mut t,
            &Job::Choose("other".into()),
            next,
            Ok(String::new()),
        );
        assert!(!t.enabled);
    }
}
