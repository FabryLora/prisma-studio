use crate::{app::*, engine::Pixels, ffi::api, output::Kind, scene::Layer};
use eframe::egui::{Frame, *};
use std::time::Duration;

pub const BG: Color32 = Color32::from_rgb(13, 16, 24);
pub const PANEL: Color32 = Color32::from_rgb(23, 28, 40);
pub const SURFACE: Color32 = Color32::from_rgb(42, 51, 69);
pub const LINE: Color32 = Color32::from_rgb(46, 53, 70);
pub const MUTED: Color32 = Color32::from_rgb(154, 168, 191);
pub const TEXT: Color32 = Color32::from_rgb(230, 236, 249);
pub const TEAL: Color32 = Color32::from_rgb(95, 233, 206);
pub const RED: Color32 = Color32::from_rgb(255, 100, 122);
pub const HEADER: Color32 = Color32::from_rgb(32, 38, 53);
pub const BLUE: Color32 = Color32::from_rgb(127, 157, 255);

pub fn icon() -> IconData {
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let color = if y > 4 && y < 57 && (x - 32i32).abs() * 2 < y {
                if x > 32 && y > 35 {
                    BLUE
                } else if x + 8 < 32 && y > 44 {
                    Color32::from_rgb(74, 165, 209)
                } else {
                    TEAL
                }
            } else {
                PANEL
            };
            rgba.extend_from_slice(&color.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
pub fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\seguiemj.ttf") {
        fonts
            .font_data
            .insert("emoji".into(), FontData::from_owned(data).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .push("emoji".into());
    }
    for (name, file) in [("symbols", "seguisym.ttf"), ("interface", "segoeui.ttf")] {
        if let Ok(data) = std::fs::read(std::path::Path::new(r"C:\Windows\Fonts").join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(data).into());
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, name.into());
        }
    }
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts
            .font_data
            .insert("semibold".into(), FontData::from_owned(data).into());
        let mut family = fonts.families[&FontFamily::Proportional].clone();
        family.insert(0, "semibold".into());
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), family);
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    let mut visuals = Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.widgets.noninteractive.bg_fill = HEADER;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.corner_radius = 5.into()
    }
    visuals.faint_bg_color = SURFACE;
    visuals.extreme_bg_color = BG;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(33, 75, 79);
    visuals.selection.stroke = Stroke::new(1., TEAL);
    visuals.window_stroke = Stroke::new(1., LINE);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., LINE);
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(50, 60, 80);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1., BLUE);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(44, 67, 81);
    visuals.slider_trailing_fill = true;
    style.visuals = visuals;
    style.spacing.item_spacing = vec2(7., 7.);
    style.spacing.button_padding = vec2(9., 4.);
    style.spacing.interact_size.y = 29.;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    ctx.set_style(style);
}
pub fn bold(pt: f32) -> FontId {
    FontId::new(pt, FontFamily::Name("semibold".into()))
}
pub fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(MUTED).size(13.));
}
fn action(ui: &mut Ui, title: &str, on: bool) -> Response {
    ui.add(
        Button::new(RichText::new(title).color(if on { TEAL } else { TEXT })).fill(if on {
            Color32::from_rgb(28, 62, 67)
        } else {
            SURFACE
        }),
    )
}
pub(crate) fn texture(
    ctx: &Context,
    name: &str,
    pixels: &Pixels,
    handle: &mut Option<TextureHandle>,
) {
    if let Some(frame) = pixels.take() {
        let data = ColorImage::from_rgba_unmultiplied(pixels.size, &frame);
        if let Some(t) = handle {
            t.set(data, TextureOptions::LINEAR)
        } else {
            *handle = Some(ctx.load_texture(name, data, TextureOptions::LINEAR))
        }
    }
}
pub(crate) fn display(ui: &mut Ui, area: Rect, handle: &Option<TextureHandle>) -> Rect {
    let ratio = handle.as_ref().map_or(16. / 9., |t| t.aspect_ratio());
    let w = area.width().min(area.height() * ratio).max(1.);
    let rect = Rect::from_center_size(area.center(), vec2(w, w / ratio));
    ui.painter().rect_filled(rect, 0, Color32::BLACK);
    if let Some(t) = handle {
        ui.painter().image(
            t.id(),
            rect,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    rect
}
pub(crate) fn platform(name: &str) -> Color32 {
    match name {
        "Twitch" => Color32::from_rgb(181, 140, 255),
        "YouTube" => RED,
        "Kick" => Color32::from_rgb(124, 239, 85),
        _ => BLUE,
    }
}
pub(crate) fn layer_button(ui: &mut Ui, on: bool, visibility: bool) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(24., 26.), Sense::click());
    let p = ui.painter();
    let center = r.center();
    let color = if response.hovered() {
        TEAL
    } else if on {
        TEXT
    } else {
        MUTED
    };
    let stroke = Stroke::new(1.4, color);
    if response.hovered() {
        p.rect_filled(r, 5, SURFACE);
    }
    if visibility {
        for sign in [-1., 1.] {
            let points = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.;
                    center
                        + vec2(
                            (t - 0.5) * 17.,
                            sign * (t * std::f32::consts::PI).sin() * 5.5,
                        )
                })
                .collect();
            p.add(Shape::line(points, stroke));
        }
        p.circle_filled(center, 2.5, color);
        if !on {
            p.line_segment([center - vec2(7., 7.), center + vec2(7., 7.)], stroke);
        }
    } else {
        let body = Rect::from_center_size(center + vec2(0., 3.), vec2(12., 9.));
        p.rect_stroke(body, 2, stroke, StrokeKind::Inside);
        let arch = (0..=12)
            .map(|i| {
                let angle = std::f32::consts::PI * i as f32 / 12.;
                center
                    + vec2(
                        4. * angle.cos() + if on { 0. } else { 4. },
                        -2. - 4.8 * angle.sin(),
                    )
            })
            .collect();
        p.add(Shape::line(arch, stroke));
        if on {
            p.circle_filled(center + vec2(0., 3.), 1., color);
        }
    }
    response
}
impl App {
    fn top(&mut self, ctx: &Context) {
        TopBottomPanel::top("title")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (logo, _) = ui.allocate_exact_size(vec2(31., 32.), Sense::hover());
                    let p = logo.min;
                    let tri = |pts: [(f32, f32); 3], color| {
                        ui.painter().add(Shape::convex_polygon(
                            pts.map(|(x, y)| p + vec2(x, y)).to_vec(),
                            color,
                            Stroke::NONE,
                        ))
                    };
                    tri([(15., 1.), (30., 29.), (15., 21.)], BLUE);
                    tri([(15., 1.), (15., 21.), (0., 29.)], TEAL);
                    tri(
                        [(15., 24.), (25., 30.), (5., 30.)],
                        Color32::from_rgb(72, 167, 230),
                    );
                    ui.label(RichText::new("Prisma").font(bold(21.)));
                    ui.label(RichText::new("Studio").size(22.).color(MUTED));
                    ui.add_space(14.);
                    ui.spacing_mut().interact_size.y = 33.;
                    self.file_menu(ui);
                    self.desk.menu(ui);
                    if ui.button("⚙  Ajustes").clicked() {
                        self.open_settings(Tab::General)
                    }
                    if ui.button("Canales").clicked() {
                        self.desk.current.show(crate::dock::Pane::Channels)
                    }
                    if ui.available_width() > 535. && ui.button("Salidas").clicked() {
                        self.desk.toggle(crate::dock::Pane::Outputs)
                    }
                    if ui.available_width() > 610. && ui.button("Vista múltiple").clicked() {
                        self.desk.toggle(crate::dock::Pane::Grid)
                    }
                    if ui.available_width() > 575.
                        && ui
                            .button("Vertical")
                            .on_hover_text("Monitor y encuadre 9:16")
                            .clicked()
                    {
                        self.desk.toggle(crate::dock::Pane::Portrait)
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let live = self.outputs.has(Kind::Stream);
                        let rec = self.outputs.has(Kind::Record);
                        let text = if live {
                            "■  Detener directo"
                        } else {
                            "▶  Transmitir"
                        };
                        if ui
                            .add_sized(
                                [147., 33.],
                                Button::new(RichText::new(text).font(bold(14.)).color(BG))
                                    .fill(if live { RED } else { TEAL })
                                    .corner_radius(5),
                            )
                            .clicked()
                        {
                            self.toggle(Kind::Stream)
                        }
                        let label = if rec {
                            "■  Detener grab."
                        } else {
                            "●  Grabar"
                        };
                        if ui
                            .add_sized([147., 33.], Button::new(RichText::new(label).color(RED)))
                            .clicked()
                        {
                            self.toggle(Kind::Record);
                            if !rec {
                                self.show_outputs = true
                            }
                        }
                        let n = self.p.settings.targets.iter().filter(|t| t.enabled).count();
                        if ui
                            .add_sized([147., 33.], Button::new(format!("Destinos  ·  {n}")))
                            .clicked()
                        {
                            self.open_settings(Tab::Destinations)
                        }
                    });
                });
            });
    }
    fn status(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let active = self
                        .outputs
                        .list
                        .iter()
                        .find(|o| o.kind == Kind::Stream)
                        .or_else(|| self.outputs.list.first());
                    if let Some(o) = active {
                        ui.colored_label(
                            if o.kind == Kind::Record { RED } else { TEAL },
                            format!("●  {}", o.name),
                        );
                        muted(ui, o.stats());
                    } else {
                        ui.colored_label(MUTED, "●  Fuera del aire");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let s = &self.p.settings;
                        let (fps, lag) = unsafe {
                            (
                                (api().obs_get_active_fps)(),
                                (api().obs_get_lagged_frames)(),
                            )
                        };
                        muted(ui, format!("{fps:.1} FPS   ·   {lag} retrasados"));
                        ui.separator();
                        muted(
                            ui,
                            format!(
                                "{} × {}   ·   {} kb/s",
                                self.engine.size[0], self.engine.size[1], s.bitrate
                            ),
                        );
                        if let Some((_, name)) = self
                            .engine
                            .catalog
                            .encoders
                            .iter()
                            .find(|e| e.0 == s.encoder)
                        {
                            muted(ui, name);
                        }
                    });
                });
            });
    }
    pub fn chat_panel(&mut self, ui: &mut Ui) {
        self.chat
            .art
            .update(&self.chat.feeds, &self.p.settings.targets, self.test);
        ui.horizontal(|ui| {
            muted(
                ui,
                format!(
                    "{}/{} en línea  ·  {} mensajes",
                    self.chat
                        .feeds
                        .iter()
                        .filter(|feed| feed.status == "Conectado")
                        .count(),
                    self.chat.feeds.len(),
                    self.chat.lines.len()
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("···", |ui| {
                    ui.checkbox(&mut self.chat.art.compact, "Vista compacta");
                    ui.checkbox(&mut self.chat.art.show_time, "Mostrar hora");
                    ui.checkbox(&mut self.chat.art.show_badges, "Emblemas");
                    ui.checkbox(&mut self.chat.art.animate, "Animaciones");
                    ui.checkbox(&mut self.chat.art.extra, "7TV, BetterTTV y FFZ");
                    if ui.button("Actualizar emotes").clicked() {
                        self.chat.art.refresh();
                        ui.close()
                    }
                    ui.separator();
                    if ui.button("Conectar canales").clicked() {
                        self.open_settings(Tab::Destinations);
                        ui.close();
                    }
                    if ui.button("Reconectar todos").clicked() {
                        for i in 0..self.chat.feeds.len() {
                            self.chat.reconnect(i);
                        }
                        ui.close();
                    }
                    if ui.button("Limpiar mensajes").clicked() {
                        self.chat.lines.clear();
                        ui.close();
                    }
                });
            });
        });
        if self.chat.feeds.is_empty() {
            ui.add_space((ui.available_height() * 0.21).max(5.));
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(65., 55.), Sense::hover());
                let p = ui.painter();
                for (offset, col) in [(vec2(18., 11.), BLUE), (vec2(0., 0.), TEAL)] {
                    let r = Rect::from_min_size(rect.min + offset, vec2(46., 34.));
                    p.rect(r, 9, PANEL, Stroke::new(2., col), StrokeKind::Inside);
                    for x in [14., 23., 32.] {
                        p.circle_filled(r.min + vec2(x, 17.), 2., col);
                    }
                    p.line_segment(
                        [r.min + vec2(13., 33.), r.min + vec2(9., 40.)],
                        Stroke::new(2., col),
                    );
                }
                ui.strong("Conectá tus canales");
                muted(ui, "Leé los mensajes de tus directos en un solo lugar.");
                ui.add_space(8.);
                if ui.button("Configurar chat").clicked() {
                    self.open_settings(Tab::Destinations)
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                ui.spacing_mut().button_padding.x = 6.;
                ui.selectable_value(&mut self.chat_filter, String::new(), "Todos");
                for feed in &self.chat.feeds {
                    let active = self.chat_filter == feed.name;
                    let rect = Frame::new()
                        .fill(if active { SURFACE } else { PANEL })
                        .corner_radius(5)
                        .inner_margin(6)
                        .show(ui, |ui| {
                            crate::chat::art::logo(ui, feed.brand(), 16.);
                        })
                        .response;
                    ui.painter().circle_filled(
                        rect.rect.right_bottom() - vec2(3., 4.),
                        2.5,
                        if feed.status == "Conectado" {
                            TEAL
                        } else {
                            RED
                        },
                    );
                    if rect
                        .interact(Sense::click())
                        .on_hover_text(format!("{} · {}", feed.name, feed.status))
                        .clicked()
                    {
                        self.chat_filter = if active {
                            String::new()
                        } else {
                            feed.name.clone()
                        };
                    }
                }
            });
            let mut retry = None;
            for (index, feed) in self.chat.feeds.iter().enumerate() {
                if feed.status != "Conectado"
                    && (self.chat_filter.is_empty() || self.chat_filter == feed.name)
                {
                    ui.push_id(("chat_status", index), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6., 2.);
                            crate::chat::art::logo(ui, feed.brand(), 16.).on_hover_text(&feed.name);
                            if let Some(at) = feed.retry_at {
                                let seconds = at
                                    .saturating_duration_since(std::time::Instant::now())
                                    .as_secs_f32()
                                    .ceil() as u64;
                                muted(ui, format!("Reintento · {seconds} s"));
                            }
                            if feed.status != "Conectando…"
                                && ui
                                    .small_button(if feed.retry_at.is_some() {
                                        "Ahora"
                                    } else {
                                        "Reintentar"
                                    })
                                    .on_hover_text(format!("Reconectar solo {}", feed.name))
                                    .clicked()
                            {
                                retry = Some(index);
                            }
                        });
                        muted(ui, &feed.status);
                    });
                }
            }
            if let Some(index) = retry {
                self.chat.reconnect(index);
            }
            ui.horizontal(|ui| {
                let searching = !self.chat.query.is_empty();
                let width = (ui.available_width() - if searching { 36. } else { 0. }).max(50.);
                ui.add(
                    TextEdit::singleline(&mut self.chat.query)
                        .hint_text("Buscar autor o mensaje")
                        .desired_width(width),
                );
                if searching && ui.button("×").on_hover_text("Quitar búsqueda").clicked() {
                    self.chat.query.clear();
                }
            });
            let query = self.chat.query.trim().to_lowercase();
            let composer_id = ui.id().with("chat-compose");
            let height = ui.data(|d| d.get_temp::<f32>(composer_id)).unwrap_or(84.);
            let available = ui.available_height();
            let bottom = ui.max_rect().bottom();
            let mut footer = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(
                            ui.min_rect().left(),
                            (bottom - height).max(ui.cursor().top()),
                        ),
                        ui.max_rect().max,
                    ))
                    .layout(Layout::top_down(Align::Min)),
            );
            if self.chat.compose.ui(
                &mut footer,
                &mut self.chat.feeds,
                &self.p.settings.targets,
                self.test,
                &mut self.chat.art,
            ) {
                self.desk.current.show(crate::dock::Pane::Channels);
            }
            let measured = footer.min_rect().height().ceil();
            if (height - measured).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(composer_id, measured));
                ui.ctx().request_repaint();
            }
            ui.separator();
            ScrollArea::vertical()
                .min_scrolled_height(0.)
                .max_height((available - height - 14.).max(0.))
                .id_salt(("mensajes", &self.chat_filter))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut shown = false;
                    for line in &self.chat.lines {
                        if !query.is_empty() && !line.matches_query(&query) {
                            continue;
                        }
                        if !self.chat_filter.is_empty() && self.chat_filter != line.source {
                            continue;
                        }
                        shown = true;
                        if let Some(feed) = self.chat.feeds.iter().find(|f| f.name == line.source) {
                            if let Some(q) = self.chat.art.row(ui, feed, line) {
                                self.chat.query = q;
                            }
                        }
                    }
                    if !shown {
                        muted(
                            ui,
                            if !query.is_empty() {
                                "Sin coincidencias"
                            } else {
                                "Esperando mensajes…"
                            },
                        );
                    }
                });
        }
    }
    pub fn monitor_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let name = if self.studio.is_some() {
                format!("Previa  ·  {}", self.p.scenes[self.selected].name)
            } else {
                format!("Programa  ·  {}", self.p.scenes[self.p.active].name)
            };
            let (label, _) = ui.allocate_exact_size(
                vec2((ui.available_width() - 315.).max(36.), 29.),
                Sense::hover(),
            );
            ui.painter_at(label).text(
                label.left_center() + vec2(5., 0.),
                Align2::LEFT_CENTER,
                name,
                bold(13.),
                MUTED,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Proyector").clicked() {
                    self.projector = true
                }
                if action(ui, "Modo estudio", self.studio.is_some()).clicked() {
                    self.toggle_studio()
                }
                self.canvas_menu(ui);
            });
        });
        let w = ui.available_width();
        let h = (ui.available_height()
            - if w < 480. || self.studio.is_some() && w < 575. {
                70.
            } else {
                35.
            })
        .max(35.);
        let (area, click) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        ui.painter()
            .rect_filled(area, 4, Color32::from_rgb(12, 15, 23));
        let editable = if self.studio.is_some() {
            let halves = area.split_left_right_at_fraction(0.5);
            for (r, label, col) in [(halves.0, "PREVIA", TEAL), (halves.1, "PROGRAMA", RED)] {
                ui.painter().text(
                    r.center_top(),
                    Align2::CENTER_TOP,
                    label,
                    FontId::monospace(12.),
                    col,
                );
            }
            let margin = Margin {
                top: 24,
                bottom: 4,
                left: 5,
                right: 5,
            };
            display(ui, halves.1 - margin, &self.live);
            display(ui, halves.0 - margin, &self.preview)
        } else {
            display(ui, area, &self.live)
        };
        if click.clicked() && !self.p.guides.locked {
            if let Some(pos) = click
                .interact_pointer_pos()
                .filter(|p| editable.contains(*p))
            {
                let uv = (pos - editable.min) / editable.size();
                let layer = self.p.scenes[self.selected].layers.iter().rposition(|l| {
                    l.visible
                        && l.video()
                        && !l.locked
                        && uv.x >= l.pos[0]
                        && uv.y >= l.pos[1]
                        && uv.x <= l.pos[0] + l.size[0]
                        && uv.y <= l.pos[1] + l.size[1]
                });
                self.select(layer.map(Selection::Layer));
            }
        }
        self.canvas_editor(ui, editable);
        ui.horizontal_wrapped(|ui| {
            let current = &self.p.settings.transition;
            let name = self
                .engine
                .catalog
                .transitions
                .iter()
                .find(|p| &p.0 == current)
                .map(|p| p.1.as_str())
                .unwrap_or("Transición");
            let mut id = current.clone();
            ComboBox::from_id_salt("transition")
                .width(143.)
                .selected_text(name)
                .truncate()
                .show_ui(ui, |ui| {
                    for (key, title) in &self.engine.catalog.transitions {
                        ui.selectable_value(&mut id, key.clone(), title);
                    }
                });
            if id != *current {
                self.change_transition(id)
            }
            if ui
                .button("···")
                .on_hover_text("Propiedades de transición")
                .clicked()
            {
                self.transition_editor = Some(crate::properties::Editor::new(self.program.ptr()))
            }
            ui.add(
                DragValue::new(&mut self.p.settings.duration)
                    .suffix(" ms")
                    .range(0..=10000)
                    .speed(10.),
            );
            if self.studio.is_some() {
                ui.checkbox(&mut self.p.settings.swap_preview, "Intercambiar")
                    .on_hover_text(
                        "Después del cambio, dejar el programa anterior en la vista previa",
                    );
                if ui.button("Corte").clicked() {
                    self.take(true)
                }
                if ui
                    .add(Button::new(
                        RichText::new("Pasar a programa  →").color(TEAL),
                    ))
                    .clicked()
                {
                    self.take(false)
                }
            } else if self.selection.is_some() && ui.button("Propiedades").clicked() {
                self.inspect(Inspector::Source)
            }
        });
    }
}
impl eframe::App for App {
    // Inject pointer events into the isolated test viewport only. No desktop input.
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        if !self.test
            || raw.viewport_id != ViewportId::ROOT
            || self.started.elapsed().as_millis() < 400
        {
            return;
        }
        let Some(mode) = std::env::args().find(|s| {
            matches!(
                s.as_str(),
                "--canvas-drag"
                    | "--drag"
                    | "--float"
                    | "--split"
                    | "--scene-drag"
                    | "--layer-drag"
            )
        }) else {
            return;
        };
        let step = ctx.data_mut(|data| {
            let key = Id::new("pointer-test");
            let frame = data.get_temp::<u32>(key).unwrap_or_default();
            data.insert_temp(key, frame + 1);
            frame
        });
        if step > 7 {
            return;
        }
        let (start, end) = match mode.as_str() {
            "--canvas-drag" => {
                if step == 0 {
                    self.select(Some(Selection::Layer(1)))
                }
                (pos2(528., 265.), pos2(528., 298.))
            }
            "--scene-drag" => (pos2(109., 598.), pos2(275., 695.)),
            "--layer-drag" => (pos2(449., 567.), pos2(449., 599.)),
            "--split" => (pos2(1110., 75.), pos2(380., 647.)),
            "--float" => (pos2(1110., 75.), pos2(1400., 210.)),
            _ => (pos2(1110., 75.), pos2(500., 645.)),
        };
        let pos = start.lerp(end, ((step as f32 - 1.) / 5.).clamp(0., 1.));
        raw.events.push(Event::PointerMoved(pos));
        if step == 1 || step == 7 {
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: step == 1,
                modifiers: Modifiers::NONE,
            })
        }
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
        texture(ctx, "program", self.engine.pixels(), &mut self.live);
        if let Some(view) = &self.studio {
            texture(ctx, "preview", view.pixels(), &mut self.preview);
        }
        if self.projector && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true))
        }
        if self.projector {
            CentralPanel::default()
                .frame(Frame::new().fill(Color32::BLACK))
                .show(ctx, |ui| {
                    display(ui, ui.max_rect(), &self.live);
                });
            if ctx.input(|i| i.key_pressed(Key::Escape) || i.pointer.primary_clicked()) {
                self.projector = false;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false))
            }
        } else {
            self.top(ctx);
            self.status(ctx);
            if self.test {
                self.test_layout(ctx)
            }
            self.docks(ctx);
        }
        self.windows(ctx);
        if self.test {
            self.test_ui(ctx)
        }
    }
}
impl App {
    fn test_ui(&mut self, ctx: &Context) {
        if self.started.elapsed() > Duration::from_millis(800)
            && self.started.elapsed() < Duration::from_millis(1100)
        {
            if std::env::args().any(|a| a == "--portrait")
                && self.engine.size[0] > self.engine.size[1]
            {
                let mut draft = self.p.settings.clone();
                draft.aspect = crate::config::Aspect::Portrait;
                self.apply(draft).unwrap();
            }
            if std::env::args().any(|a| a == "--grid") && self.multiview.is_none() {
                self.desk.current.show(crate::dock::Pane::Grid)
            }
            if std::env::args().any(|a| a == "--dual-ui") {
                self.p.settings.vertical_fit = true;
                self.desk.current.show(crate::dock::Pane::Portrait);
            }
            if std::env::args().any(|a| matches!(a.as_str(), "--chat" | "--chat-drop"))
                && self.chat.feeds.is_empty()
            {
                self.chat = crate::smoke::local_chats();
                self.chat.compose.open = !std::env::args().any(|a| a == "--small");
                for feed in &mut self.chat.feeds {
                    feed.selected = matches!(feed.brand(), "Twitch" | "Kick");
                }
            }
            if std::env::args().any(|a| a == "--remote") {
                self.remote_open = true;
            }
            if std::env::args().any(|a| a == "--settings") {
                self.open_settings(Tab::Destinations)
            }
            if std::env::args().any(|a| a == "--tool") {
                self.open_settings(Tab::General);
            }
            if std::env::args().any(|a| a == "--lienzo") {
                self.p.guides.safe = true;
                self.p.guides.thirds = true;
                self.select(Some(Selection::Layer(1)));
            }
            if std::env::args().any(|a| a == "--youtube") {
                self.desk.current.show(crate::dock::Pane::Channels);
                self.channels.index = 1;
            }
            if std::env::args().any(|a| a == "--canales" || a == "--cuentas") {
                self.desk.current.show(crate::dock::Pane::Channels);
                if std::env::args().any(|a| a == "--canales") {
                    self.demo_channel()
                }
            }
            if std::env::args().any(|a| a == "--web-panel") {
                self.desk.current.show(crate::dock::Pane::Web1)
            }
            if std::env::args().any(|a| a == "--demo-profile") {
                let s = &mut self.p.settings;
                s.folder = std::path::PathBuf::from(r"D:\VODs");
                s.extension = "mp4".into();
                s.hybrid = true;
                s.record_encoder = "obs_nvenc_h264_tex".into();
                s.record_options = serde_json::json!({"rate_control":"CQP","cqp":21,"preset":"p5","keyint_sec":2,"lookahead":false});
                s.filename = "%CCYY-%MM-%DD %hh-%mm-%ss".into();
                s.record_mask = 6;
                s.replay_seconds = 20;
                s.replay_mb = 512;
                s.audio = 320;
                s.twitch_title = true;
                s.vod_track = 6;
                s.track_rates = [320; 6];
            }
            for (flag, tab) in [
                ("--recording", Tab::Recording),
                ("--general", Tab::General),
                ("--audio", Tab::Audio),
                ("--output", Tab::Output),
            ] {
                if std::env::args().any(|a| a == flag) {
                    self.open_settings(tab)
                }
            }
            if std::env::args().any(|a| a == "--video") {
                self.open_settings(Tab::Video)
            }
            if std::env::args().any(|a| a == "--timers") {
                self.show_outputs = true
            }
            if std::env::args().any(|a| a == "--studio") && self.studio.is_none() {
                self.toggle_studio();
                self.choose_scene(2);
            }
            if std::env::args().any(|a| a == "--media") {
                self.desk.current.show(crate::dock::Pane::Media)
            }
            if std::env::args().any(|a| a == "--rules") {
                self.open_rules = true
            }
            if std::env::args().any(|a| a == "--notes") {
                self.open_notes = true
            }
            if std::env::args().any(|a| a == "--motion") && self.inspector.is_none() {
                self.select(Some(Selection::Layer(1)));
                self.inspect(Inspector::Transform)
            }
            if std::env::args().any(|a| a == "--channels") && self.p.global.layers.is_empty() {
                for (name, gain) in [("Audio de prueba", 1.), ("Música de prueba", 0.32)] {
                    let wav = std::env::temp_dir().join("prisma-test/prueba.wav");
                    let mut l = Layer::new(
                        "ffmpeg_source",
                        name,
                        serde_json::json!({"local_file":wav,"is_local_file":true,"looping":true}),
                    );
                    l.volume = gain;
                    self.p.global.add(l).unwrap();
                }
            }
            if std::env::args().any(|a| a == "--mix") && self.outputs.list.is_empty() {
                let wav = std::env::temp_dir().join("prisma-test/prueba.wav");
                let mut media = Layer::new(
                    "ffmpeg_source",
                    "Prueba",
                    serde_json::json!({"local_file":wav,"is_local_file":true,"looping":true}),
                );
                media.tracks = 3;
                self.p.scenes[self.selected].add(media).unwrap();
                self.p.settings.folder = std::env::temp_dir().join("prisma-test");
                self.toggle(Kind::Record);
                self.toggle(Kind::Replay);
            }
            if std::env::args().any(|a| a == "--source") && self.inspector.is_none() {
                self.select(Some(Selection::Layer(1)));
                self.inspect(Inspector::Source);
            }
        }
        if self.started.elapsed()
            > Duration::from_millis(if std::env::args().any(|s| s == "--float") {
                3600
            } else {
                2000
            })
        {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let events = ctx.input(|i| i.events.clone());
        for event in &events {
            if let Event::Screenshot { image, .. } = event {
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                let name = std::env::args()
                    .nth(2)
                    .filter(|s| s.chars().all(|c| c.is_ascii_alphabetic() || c == '-'))
                    .unwrap_or("interfaz".into());
                let file = self
                    .path
                    .with_file_name(format!("{}.png", name.trim_start_matches('-')));
                image::save_buffer(
                    file,
                    &bytes,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                self.verify_test_layout();
                self.confirm_exit = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if self.started.elapsed() > Duration::from_secs(8) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
