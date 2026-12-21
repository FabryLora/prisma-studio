use crate::{
    app::*,
    ffi::{api, c},
    output::Kind,
    properties::{self, Editor},
    settings,
    ui::*,
};
use eframe::egui::*;
use std::time::Duration;

impl App {
    pub fn output_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            let render = unsafe { (api().obs_get_average_frame_time_ns)() } as f64 / 1e6;
            muted(ui, format!("Renderizado medio · {render:.2} ms por cuadro"));
            if self.outputs.list.is_empty() {
                muted(ui, "Sin salidas activas")
            }
            let can_pause = !self.outputs.has(Kind::Replay) && !self.outputs.has(Kind::Stream);
            let mut failure = None;
            for output in &mut self.outputs.list {
                ui.strong(&output.name);
                if output.vertical {
                    ui.colored_label(TEAL, "9:16");
                }
                muted(ui, output.stats());
                if output.stopping {
                    ui.separator();
                    continue;
                }
                if matches!(output.kind, Kind::Stream | Kind::Record) {
                    ui.push_id((output.kind as u8, &output.name), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if let Some(deadline) = output.deadline {
                                let remaining = deadline
                                    .saturating_duration_since(std::time::Instant::now())
                                    .as_secs();
                                ui.colored_label(
                                    TEAL,
                                    format!(
                                        "Se detiene en {:02}:{:02}:{:02}",
                                        remaining / 3600,
                                        remaining / 60 % 60,
                                        remaining % 60
                                    ),
                                );
                                if ui.small_button("Cancelar temporizador").clicked() {
                                    output.deadline = None
                                }
                            } else {
                                ui.label("Detener en");
                                ui.add(
                                    DragValue::new(&mut output.timer_minutes)
                                        .range(1..=1440)
                                        .suffix(" min"),
                                );
                                if ui.small_button("Iniciar temporizador").clicked() {
                                    output.deadline = Some(
                                        std::time::Instant::now()
                                            + Duration::from_secs(
                                                u64::from(output.timer_minutes) * 60,
                                            ),
                                    )
                                }
                            }
                        });
                    });
                }
                if output.kind != Kind::Camera {
                    muted(
                        ui,
                        format!("{:.0} kb/s   ·   {} cuadros", output.kbps, output.frames()),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if output.kind == Kind::Record {
                        let paused = output.paused();
                        if ui
                            .add_enabled(
                                can_pause,
                                Button::new(if paused { "Reanudar" } else { "Pausar" }),
                            )
                            .on_disabled_hover_text(
                                "El directo o el búfer usa el mismo codificador",
                            )
                            .clicked()
                            && !output.pause(!paused)
                        {
                            failure = Some("No se pudo cambiar la pausa".to_owned())
                        }
                        if ui.button("Dividir archivo").clicked() && !output.command("split_file") {
                            failure = Some("Falló la división de archivo".to_owned())
                        }
                    }
                    if ui.button("Detener").clicked() {
                        output.stop()
                    }
                });
                ui.separator();
            }
            if let Some(e) = failure {
                self.error(e)
            }
            let active = self.outputs.has(Kind::Stream);
            let mut add = None;
            for t in self.p.settings.targets.iter().filter(|t| t.enabled) {
                if active
                    && !self.channels.changing_route()
                    && !self
                        .outputs
                        .list
                        .iter()
                        .any(|o| o.kind == Kind::Stream && o.name == t.name)
                    && ui.button(format!("Conectar {}", t.name)).clicked()
                {
                    add = Some(t.clone())
                }
            }
            if let Some(target) = add {
                if let Err(e) = self
                    .outputs
                    .start(Kind::Stream, &self.p.settings, Some(&target))
                {
                    self.error(e)
                }
            }
        });
    }
    pub fn windows(&mut self, ctx: &Context) {
        self.remote_window(ctx);
        if let Some(mut name) = self.rename.take() {
            let mut keep = true;
            let mut done = false;
            Window::new("Nombre de escena")
                .collapsible(false)
                .resizable(false)
                .open(&mut keep)
                .show(ctx, |ui| {
                    let response = ui.text_edit_singleline(&mut name);
                    response.request_focus();
                    if (ui.button("Guardar").clicked() || ui.input(|i| i.key_pressed(Key::Enter)))
                        && !name.trim().is_empty()
                    {
                        self.p.scenes[self.selected].name = name.trim().to_owned();
                        done = true;
                    }
                });
            if keep && !done {
                self.rename = Some(name)
            }
        }
        if self.confirm_remove {
            Modal::new(Id::new("remove")).show(ctx, |ui| {
                ui.heading("¿Eliminar esta escena y sus fuentes?");
                ui.label(&self.p.scenes[self.selected].name);
                ui.label("También se quitarán sus referencias en otras escenas.");
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        self.confirm_remove = false
                    }
                    if ui.button("Eliminar").clicked() {
                        self.remove_scene();
                        self.confirm_remove = false
                    }
                });
            });
        }
        if self.confirm_exit {
            Modal::new(Id::new("exit")).show(ctx, |ui| {
                ui.heading("Hay salidas activas");
                if ui.button("Detener todo y salir").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close)
                }
                if ui.button("Volver al estudio").clicked() {
                    self.confirm_exit = false
                }
            });
        }

        if let Some((mut tab, mut draft)) = self.config.take() {
            let mut keep = true;
            let mut apply = false;
            let mut accept = false;
            let mut channels = false;
            let entries = [
                (Tab::General, "General"),
                (Tab::Destinations, "Emisión y chat"),
                (Tab::Output, "Salida"),
                (Tab::Recording, "Grabación"),
                (Tab::Audio, "Audio"),
                (Tab::Video, "Video"),
                (Tab::Vertical, "Vertical"),
                (Tab::Controls, "Atajos"),
                (Tab::Advanced, "Avanzado"),
            ];
            let rect = ctx.screen_rect();
            let width = (rect.width() - 84.).clamp(650., 898.);
            let height = (rect.height() - 206.).clamp(285., 512.);
            let modal = Modal::new(Id::new("settings-modal"))
                .frame(
                    Frame::new()
                        .fill(PANEL)
                        .inner_margin(20.)
                        .stroke(Stroke::new(1., LINE))
                        .corner_radius(14.),
                )
                .show(ctx, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(9., 8.);
                    ui.spacing_mut().interact_size.y = 27.;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Configuración").font(bold(21.)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_sized([30., 28.], Button::new("✕").frame(false))
                                .on_hover_text("Cancelar y cerrar")
                                .clicked()
                            {
                                keep = false
                            }
                        });
                    });
                    ui.separator();
                    ui.horizontal_top(|ui| {
                        ui.set_height(height);
                        ui.vertical(|ui| {
                            ui.set_width(163.);
                            ui.spacing_mut().item_spacing.y = 4.;
                            for (key, name) in entries {
                                let active = tab == key;
                                let rect = ui.allocate_space(vec2(163., 37.)).1;
                                let response = ui
                                    .interact(rect, ui.id().with(name), Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if active || response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        7.,
                                        if active {
                                            Color32::from_rgb(27, 62, 65)
                                        } else {
                                            SURFACE
                                        },
                                    );
                                }
                                if active {
                                    ui.painter().rect_filled(
                                        Rect::from_center_size(
                                            rect.left_center() + vec2(2., 0.),
                                            vec2(3., 19.),
                                        ),
                                        2.,
                                        TEAL,
                                    );
                                }
                                ui.painter().text(
                                    rect.left_center() + vec2(16., 0.),
                                    Align2::LEFT_CENTER,
                                    name,
                                    if active {
                                        bold(15.)
                                    } else {
                                        FontId::proportional(15.)
                                    },
                                    if active { TEAL } else { TEXT },
                                );
                                if response.clicked() {
                                    tab = key;
                                    self.settings_message = None;
                                }
                            }
                        });
                        ui.separator();
                        ui.add_space(4.);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            let title = entries.iter().find(|e| e.0 == tab).unwrap().1;
                            ui.label(RichText::new(title).font(bold(18.)).color(TEAL));
                            let locked = !self.outputs.list.is_empty()
                                && !matches!(tab, Tab::General | Tab::Controls | Tab::Destinations);
                            if locked {
                                muted(ui, "Detené las salidas para editar esta sección.");
                            }
                            let space = ui.available_height().min(height - 32.);
                            ScrollArea::vertical()
                                .id_salt(("settings", title))
                                .max_height(space)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width() - 14.);
                                    let cat = &self.engine.catalog;
                                    ui.add_enabled_ui(!locked, |ui| match tab {
                                        Tab::General => {
                                            settings::general(ui, &mut draft);
                                            settings::missing_panel(ui, &mut self.missing_files)
                                        }
                                        Tab::Destinations => {
                                            if ui.button("Guardar y abrir Canales").clicked() {
                                                accept = true;
                                                channels = true;
                                            }
                                            settings::destinations(ui, &mut draft)
                                        }
                                        Tab::Video => settings::video(ui, &mut draft),
                                        Tab::Vertical => settings::vertical(ui, &mut draft),
                                        Tab::Output => settings::stream(ui, &mut draft, cat),
                                        Tab::Recording => settings::recording(ui, &mut draft, cat),
                                        Tab::Audio => settings::audio(ui, &mut draft, cat),
                                        Tab::Advanced => settings::advanced(ui, &mut draft, cat),
                                        Tab::Controls => settings::controls(ui, &mut draft),
                                    });
                                });
                        });
                    });
                    ui.separator();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let size = [104., 34.];
                        accept |= ui
                            .add_sized(
                                size,
                                Button::new(RichText::new("Aceptar").font(bold(14.)).color(BG))
                                    .fill(TEAL),
                            )
                            .clicked();
                        apply = ui.add_sized(size, Button::new("Aplicar")).clicked();
                        if ui.add_sized(size, Button::new("Cancelar")).clicked() {
                            keep = false;
                        }
                        if let Some((ok, msg)) = &self.settings_message {
                            ui.add(
                                Label::new(RichText::new(msg).color(if *ok { TEAL } else { RED }))
                                    .truncate(),
                            )
                            .on_hover_text(msg);
                        }
                    });
                });
            if modal.should_close() {
                keep = false;
            }
            if apply || accept {
                match self.apply_modal(draft.clone()) {
                    Ok(()) => {
                        keep = !accept;
                        self.settings_message = Some((true, "Cambios guardados".into()));
                        if channels {
                            self.desk.current.show(crate::dock::Pane::Channels)
                        }
                    }
                    Err(e) => {
                        self.settings_message = Some((false, e));
                        keep = true;
                    }
                }
            }
            if keep {
                self.config = Some((tab, draft))
            }
        }
        if let Some(editor) = &mut self.transition_editor {
            let mut keep = true;
            tool_window(
                ctx,
                "Propiedades de transición",
                &mut keep,
                [436., 555.],
                |ui| {
                    let settings = &mut self.p.settings;
                    let data = settings
                        .transitions
                        .entry(settings.transition.clone())
                        .or_insert(serde_json::json!({}));
                    ScrollArea::vertical()
                        .max_height(425.)
                        .show(ui, |ui| editor.show(ui, data));
                },
            );
            if !keep {
                self.transition_editor = None
            }
        }
        if self.inspector.is_some() {
            self.inspector_window(ctx)
        }
        if !self.errors.is_empty() {
            Window::new("Avisos")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .show(ctx, |ui| {
                    for e in &self.errors {
                        ui.colored_label(RED, e);
                    }
                    if ui.button("Entendido").clicked() {
                        self.errors.clear()
                    }
                });
        }
        if let Some((msg, when)) = &self.notice {
            if when.elapsed() < Duration::from_secs(4) {
                Area::new(Id::new("notice"))
                    .anchor(Align2::CENTER_BOTTOM, [0., -48.])
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(SURFACE)
                            .inner_margin(10)
                            .corner_radius(7)
                            .show(ui, |ui| {
                                ui.colored_label(TEAL, msg);
                            });
                    });
            }
        }
    }
    fn inspector_window(&mut self, ctx: &Context) {
        let mut tab = self.inspector.unwrap();
        let mut open = true;
        let mut editor = self.editor.take();
        let mut filter = self.filter;
        let filters = self.engine.catalog.filters.clone();
        let mut error = None;
        let mut remove = false;
        let Some(layer) = self.selected_layer() else {
            return;
        };
        tool_window(
            ctx,
            "Propiedades de fuente",
            &mut open,
            [470., 625.],
            |ui| {
                ui.text_edit_singleline(&mut layer.name);
                let old = tab;
                ui.horizontal_wrapped(|ui| {
                    if layer.kind != "scene" {
                        ui.selectable_value(&mut tab, Inspector::Source, "Fuente");
                    }
                    if layer.video() {
                        ui.selectable_value(&mut tab, Inspector::Transform, "Transformar");
                    }
                    if layer.audio() {
                        ui.selectable_value(&mut tab, Inspector::Audio, "Audio");
                    }
                    if layer.kind != "scene" {
                        ui.selectable_value(&mut tab, Inspector::Filters, "Filtros");
                    }
                });
                if tab != old {
                    filter = None;
                    editor = if tab == Inspector::Source && !layer.ptr().is_null() {
                        Some(Editor::new(layer.ptr()))
                    } else {
                        None
                    };
                }
                ui.separator();
                ScrollArea::vertical()
                    .max_height((ui.ctx().screen_rect().height() - 255.).max(170.))
                    .show(ui, |ui| {
                        ui.set_min_width(355.);
                        if layer.ptr().is_null() {
                            ui.label("Módulo no disponible");
                            return;
                        }
                        match tab {
                            Inspector::Source => {
                                if layer.flags & 8192 != 0 {
                                    crate::media::controls(ui, layer);
                                }
                                if let Some(e) = &mut editor {
                                    e.show(ui, &mut layer.settings)
                                }
                            }
                            Inspector::Transform => {
                                layer.motion_controls(ui);
                                let before = crate::canvas::Transform::read(layer);
                                properties::transform(ui, layer);
                                layer.record_inspector(
                                    before,
                                    ui.input(|i| i.pointer.primary_down()),
                                );
                            }
                            Inspector::Audio => properties::audio(ui, layer),
                            Inspector::Filters => {
                                ui.menu_button("＋ Agregar filtro", |ui| {
                                    ScrollArea::vertical().max_height(325.).show(ui, |ui| {
                                        for (kind, title) in &filters {
                                            let flags = unsafe {
                                                (api().obs_get_source_output_flags)(
                                                    c(kind).as_ptr(),
                                                )
                                            };
                                            if flags & 3 != 0 && (flags & layer.flags & 3) == 0 {
                                                continue;
                                            }
                                            if ui.button(title).clicked() {
                                                match layer.add_filter(kind) {
                                                    Ok(()) => {
                                                        filter = Some(layer.filters.len() - 1);
                                                        editor = Some(Editor::new(
                                                            layer
                                                                .filters
                                                                .last()
                                                                .unwrap()
                                                                .handle
                                                                .as_ref()
                                                                .unwrap()
                                                                .0,
                                                        ));
                                                    }
                                                    Err(e) => error = Some(e),
                                                }
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                                let mut delete = None;
                                for (i, f) in layer.filters.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        let label = filters
                                            .iter()
                                            .find(|p| p.0 == f.kind)
                                            .map_or(&f.kind, |p| &p.1);
                                        if let Some(h) = &f.handle {
                                            if ui.checkbox(&mut f.enabled, "").changed() {
                                                unsafe {
                                                    (api().obs_source_set_enabled)(h.0, f.enabled)
                                                }
                                            }
                                            if ui
                                                .selectable_label(filter == Some(i), label)
                                                .clicked()
                                            {
                                                filter = Some(i);
                                                editor = Some(Editor::new(h.0))
                                            }
                                        }
                                        if ui.small_button("Quitar").clicked() {
                                            delete = Some(i)
                                        }
                                    });
                                }
                                if let Some(i) = delete {
                                    editor = None;
                                    filter = None;
                                    layer.remove_filter(i)
                                }
                                if let (Some(i), Some(e)) = (filter, &mut editor) {
                                    ui.separator();
                                    e.show(ui, &mut layer.filters[i].settings)
                                }
                            }
                        }
                    });
                ui.separator();
                if ui.small_button("Quitar fuente").clicked() {
                    remove = true
                }
            },
        );
        if !layer.shared_id.is_empty() && !layer.ptr().is_null() {
            let ptr = layer.ptr();
            let name = layer.name.clone();
            let settings = layer.settings.clone();
            let filters = layer
                .filters
                .iter()
                .map(|f| f.shared_copy())
                .collect::<Vec<_>>();
            for l in self
                .p
                .scenes
                .iter_mut()
                .flat_map(|s| &mut s.layers)
                .filter(|l| l.ptr() == ptr)
            {
                l.name.clone_from(&name);
                l.settings.clone_from(&settings);
                if l.filters.len() != filters.len()
                    || l.filters.iter().zip(&filters).any(|(a, b)| {
                        a.enabled != b.enabled
                            || a.settings != b.settings
                            || a.handle.as_ref().map(|h| h.0) != b.handle.as_ref().map(|h| h.0)
                    })
                {
                    l.filters = filters.iter().map(|f| f.shared_copy()).collect();
                }
            }
        }
        self.editor = if open { editor } else { None };
        self.filter = filter;
        self.inspector = open.then_some(tab);
        if let Some(e) = error {
            self.error(e)
        }
        if remove {
            self.remove_layer()
        }
    }
}
pub fn tool_window(
    ctx: &Context,
    title: &str,
    open: &mut bool,
    size: [f32; 2],
    mut body: impl FnMut(&mut Ui),
) {
    let key = Id::new(("auxiliary", title));
    let mut external = ctx.data_mut(|d| d.get_temp::<Pos2>(key));
    if let Some(pos) = external {
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of(key),
            ViewportBuilder::default()
                .with_title(format!("{title} · Prisma Studio"))
                .with_position(pos)
                .with_min_inner_size([425., size[1].min(420.)])
                .with_inner_size(size),
            |child, _| {
                if child.input(|i| i.viewport().close_requested()) {
                    *open = false
                }
                CentralPanel::default()
                    .frame(Frame::new().fill(PANEL).inner_margin(12))
                    .show(child, |ui| {
                        if ui.button("↙  Volver al estudio").clicked() {
                            external = None
                        }
                        ui.separator();
                        ScrollArea::vertical()
                            .id_salt("tool")
                            .show(ui, |ui| body(ui));
                    });
            },
        );
    } else {
        let origin = ctx.input(|i| i.viewport().inner_rect.map(|r| r.min).unwrap_or_default());
        let window = Window::new(title)
            .open(open)
            .default_width(size[0] - 24.)
            .collapsible(false)
            .show(ctx, |ui| {
                if ui.button("↗  Separar ventana").clicked() {
                    external = Some(origin + ui.min_rect().min.to_vec2() - vec2(0., 25.))
                }
                ui.separator();
                body(ui)
            });
        if let Some(window) = window {
            if window.response.drag_stopped() {
                if let Some(at) = ctx
                    .pointer_interact_pos()
                    .filter(|p| !ctx.screen_rect().contains(*p))
                {
                    external = Some(origin + at.to_vec2() - vec2(90., 14.))
                }
            }
        }
    }
    ctx.data_mut(|d| {
        if let Some(pos) = external.filter(|_| *open) {
            d.insert_temp(key, pos)
        } else {
            d.remove::<Pos2>(key)
        }
    });
}
