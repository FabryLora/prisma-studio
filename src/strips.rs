use crate::{app::*, output::Kind, scene::Layer, ui::*};
use eframe::egui::*;

fn toolbar(ui: &mut Ui, enabled: bool, s: &str, tip: &str) -> bool {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(s).size(15.)).min_size(vec2(29., 28.)),
    )
    .on_hover_text(tip)
    .clicked()
}
fn footer(ui: &mut Ui, body: impl FnOnce(&mut Ui), buttons: impl FnOnce(&mut Ui)) {
    let mut b = ui.max_rect();
    let mut f = b;
    f.min.y = (f.bottom() - 30.).max(f.top());
    b.max.y = f.top() - 9.;
    if b.is_positive() {
        ui.scope_builder(UiBuilder::new().max_rect(b), |ui| {
            ui.set_clip_rect(b.intersect(ui.clip_rect()));
            body(ui);
        });
    }
    ui.painter()
        .hline(f.x_range(), f.top() - 5., Stroke::new(1., LINE));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(f)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            buttons(ui)
        },
    );
}
struct SceneDrag(String);
struct LayerDrag(String, usize);
enum Act {
    Choose(usize),
    Rename(usize),
    Select(usize),
    Edit(usize),
    Reorder(usize, usize),
    Remove,
    Filter,
}
impl App {
    pub fn scene_panel(&mut self, ui: &mut Ui, list: bool) {
        let mut act = None;
        let n = self.p.scenes.len();
        let selected = self.selected;
        let mut add = false;
        let mut shift = None;
        let mut reorder = None;
        let mut menu = false;
        let mut duplicate = false;
        let mut delete = false;
        if list {
            self.thumbs = Default::default()
        }
        footer(
            ui,
            |ui| {
                let w = ui.available_width();
                let cols = if list {
                    1
                } else {
                    ((w + 6.) / 121.).floor().max(1.) as usize
                };
                let gap = 5.;
                let width = ((w + gap) / cols as f32 - gap - 2.).floor().max(16.);
                let height = if list {
                    32.
                } else {
                    (width * 0.56 + 23.)
                        .min((ui.available_height() - gap - 1.) / 2.)
                        .clamp(60., 136.)
                        .floor()
                };
                ScrollArea::vertical()
                    .id_salt(("sc", list))
                    .auto_shrink([false, false])
                    .show_rows(ui, height, n.div_ceil(cols), |ui, rows| {
                        let offset = rows.start * cols;
                        if !list {
                            let end = n.min(rows.end * cols);
                            let size = self.engine.pixels().size.map(|d| d / 5);
                            if let Err(e) =
                                self.thumbs
                                    .refresh(ui.ctx(), &self.p.scenes[offset..end], size)
                            {
                                self.error(e)
                            }
                        }
                        for row in rows {
                            ui.horizontal(|ui| {
                                for i in row * cols..n.min(row * cols + cols) {
                                    let (r, hit) = ui.allocate_exact_size(
                                        vec2(width, height),
                                        Sense::click_and_drag(),
                                    );
                                    let active = self.p.active == i;
                                    let custom = self.p.settings.custom_covers;
                                    let accent = self.p.scenes[i]
                                        .accent
                                        .filter(|_| custom)
                                        .map(|[r, g, b]| Color32::from_rgb(r, g, b));
                                    let border = if active && self.studio.is_some() {
                                        RED
                                    } else if i == selected {
                                        TEAL
                                    } else if hit.hovered() {
                                        BLUE
                                    } else {
                                        accent.unwrap_or(LINE)
                                    };
                                    let p = ui.painter_at(r);
                                    p.rect_filled(
                                        r,
                                        5,
                                        if i == selected {
                                            Color32::from_rgb(29, 65, 70)
                                        } else {
                                            SURFACE
                                        },
                                    );
                                    if !list {
                                        if let Some(tile) = self.thumbs.tiles.get(i - offset) {
                                            let a = Rect::from_min_max(
                                                r.min + vec2(2., 2.),
                                                r.right_bottom() - vec2(2., 24.),
                                            );
                                            let cover = if custom {
                                                self.p.scenes[i].cover_image(ui.ctx())
                                            } else {
                                                None
                                            };
                                            if let Some(t) = cover.or(tile.texture.as_ref()) {
                                                let ratio = t.aspect_ratio() / a.aspect_ratio();
                                                let uv = Rect::from_center_size(
                                                    pos2(0.5, 0.5),
                                                    vec2(ratio.recip().min(1.), ratio.min(1.)),
                                                );
                                                if cover.is_some() || t.aspect_ratio() >= 1. {
                                                    p.image(t.id(), a, uv, Color32::WHITE);
                                                } else {
                                                    display(ui, a, &tile.texture);
                                                }
                                            }
                                        }
                                        let b = Rect::from_min_size(
                                            r.min + vec2(6., 6.),
                                            vec2(21., 18.),
                                        );
                                        p.rect_filled(b, 4, Color32::from_black_alpha(190));
                                        p.text(
                                            b.center(),
                                            Align2::CENTER_CENTER,
                                            i + 1,
                                            bold(11.),
                                            TEXT,
                                        );
                                    }
                                    let y = if list { r.center().y } else { r.bottom() - 12. };
                                    if active || i == selected {
                                        p.circle_filled(pos2(r.left() + 11., y), 3., border);
                                    }
                                    let name = &self.p.scenes[i].name;
                                    p.text(
                                        pos2(r.left() + 20., y),
                                        Align2::LEFT_CENTER,
                                        name,
                                        bold(13.),
                                        if active || i == selected {
                                            border
                                        } else {
                                            TEXT
                                        },
                                    );
                                    p.rect_stroke(
                                        r,
                                        5,
                                        Stroke::new(
                                            if active || i == selected || accent.is_some() {
                                                2.
                                            } else {
                                                1.
                                            },
                                            border,
                                        ),
                                        StrokeKind::Inside,
                                    );
                                    let id = &self.p.scenes[i].id;
                                    if hit.drag_started() {
                                        hit.dnd_set_drag_payload(SceneDrag(id.clone()))
                                    }
                                    if hit
                                        .dnd_hover_payload::<SceneDrag>()
                                        .is_some_and(|v| v.0 != *id)
                                    {
                                        p.rect_stroke(
                                            r.shrink(2.),
                                            4,
                                            Stroke::new(2., BLUE),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if let Some(from) = hit.dnd_release_payload::<SceneDrag>() {
                                        if let Some(j) =
                                            self.p.scenes.iter().position(|s| s.id == from.0)
                                        {
                                            reorder = Some((j, i))
                                        }
                                    }
                                    if hit.clicked() {
                                        act = Some(Act::Choose(i))
                                    }
                                    if hit.double_clicked() {
                                        act = Some(Act::Rename(i))
                                    }
                                    hit.on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(name);
                                }
                            });
                        }
                    });
            },
            |ui| {
                add = toolbar(ui, true, "+", "Crear escena");
                if toolbar(ui, selected > 0, "↑", "Subir escena") {
                    shift = Some(selected - 1)
                }
                if toolbar(ui, selected + 1 < n, "↓", "Bajar escena") {
                    shift = Some(selected + 1)
                }
                ui.menu_button("···", |ui| {
                    if ui.button("Renombrar").clicked() {
                        menu = true;
                        ui.close()
                    }
                    if ui.button("Duplicar").clicked() {
                        duplicate = true;
                        ui.close()
                    }
                    if ui.add_enabled(n > 1, Button::new("Eliminar")).clicked() {
                        delete = true;
                        ui.close()
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    muted(ui, format!("{n}"))
                });
            },
        );
        if let Some((from, to)) = reorder {
            let active = self.p.scenes[self.p.active].id.clone();
            let current = self.p.scenes[self.selected].id.clone();
            let scene = self.p.scenes.remove(from);
            self.p.scenes.insert(to, scene);
            self.selected = self.p.scenes.iter().position(|s| s.id == current).unwrap();
            self.p.active = self.p.scenes.iter().position(|s| s.id == active).unwrap();
        }
        if let Some(i) = shift {
            self.move_scene(i)
        }
        if add {
            self.add_scene(false)
        }
        if menu {
            self.rename = Some(self.p.scenes[self.selected].name.clone())
        }
        if duplicate {
            self.add_scene(true)
        }
        if delete {
            self.confirm_remove = true
        }
        match act {
            Some(Act::Choose(i)) => self.choose_scene(i),
            Some(Act::Rename(i)) => {
                self.choose_scene(i);
                self.rename = Some(self.p.scenes[i].name.clone())
            }
            _ => (),
        }
    }
    fn source_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(185.);
        if self.selection.is_some() && ui.button("Copiar fuente    Ctrl+C").clicked() {
            self.copy_layer();
            ui.close();
        }
        if self.clipboard.is_some() && ui.button("Pegar copia    Ctrl+V").clicked() {
            self.paste_layer(false);
            ui.close();
        }
        if self.removed.is_some() && ui.button("Restaurar fuente eliminada").clicked() {
            self.paste_layer(true);
            ui.close();
        }
        ui.menu_button("Escena existente", |ui| {
            for i in 0..self.p.scenes.len() {
                if i != self.selected && ui.button(&self.p.scenes[i].name).clicked() {
                    self.nest(i);
                    ui.close();
                }
            }
        });
        for (id, name) in self.engine.catalog.sources.clone() {
            if ui.button(&name).clicked() {
                self.add(&id, &name);
                ui.close();
            }
        }
    }
    pub fn source_panel(&mut self, ui: &mut Ui) {
        let mut act = None;
        let mut cmd = None;
        let scene_id = self.p.scenes[self.selected].id.clone();
        let mut add = None;
        let i = if let Some(Selection::Layer(i)) = self.selection {
            Some(i)
        } else {
            None
        };
        let n = self.p.scenes[self.selected].layers.len();
        footer(
            ui,
            |ui| {
                ScrollArea::vertical()
                    .id_salt("layers")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        if n == 0 {
                            muted(ui, "Usá + para agregar una fuente.")
                        }
                        for (idx, l) in self.p.scenes[self.selected]
                            .layers
                            .iter_mut()
                            .enumerate()
                            .rev()
                        {
                            let w = ui.available_width();
                            let (r, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
                            let row = Rect::from_min_max(r.min, r.max - vec2(59., 0.));
                            let hit = ui.interact(row, ui.id().with(idx), Sense::click_and_drag());
                            if hit.drag_started() {
                                hit.dnd_set_drag_payload(LayerDrag(scene_id.clone(), idx))
                            }
                            if let Some(item) = hit.dnd_hover_payload::<LayerDrag>() {
                                if item.0 == scene_id && item.1 != idx {
                                    let y = if item.1 < idx { r.top() } else { r.bottom() };
                                    ui.painter().hline(r.x_range(), y, Stroke::new(2., TEAL));
                                }
                            }
                            if let Some(item) = hit.dnd_release_payload::<LayerDrag>() {
                                if item.0 == scene_id && item.1 != idx && item.1 < n {
                                    act = Some(Act::Reorder(item.1, idx))
                                }
                            }
                            let selected = Some(idx) == i;
                            let p = ui.painter_at(row);
                            if selected || hit.hovered() {
                                ui.painter().rect_filled(
                                    r,
                                    4,
                                    if selected {
                                        Color32::from_rgb(32, 65, 73)
                                    } else {
                                        SURFACE
                                    },
                                );
                            }
                            let (symbol, color) = match l.kind.as_str() {
                                "image_source" => ("▧", BLUE),
                                "text_gdiplus" | "text_ft2_source" => ("T", TEAL),
                                "dshow_input" => ("◉", Color32::LIGHT_RED),
                                "scene" => ("▦", BLUE),
                                "browser_source" => ("◎", TEAL),
                                "ffmpeg_source" => ("▶", Color32::LIGHT_YELLOW),
                                "game_capture" => ("✥", BLUE),
                                _ => ("▣", MUTED),
                            };
                            p.text(
                                pos2(r.left() + 14., r.center().y),
                                Align2::CENTER_CENTER,
                                symbol,
                                bold(16.),
                                if l.visible { color } else { MUTED },
                            );
                            p.text(
                                pos2(r.left() + 31., r.center().y),
                                Align2::LEFT_CENTER,
                                &l.name,
                                FontId::proportional(14.),
                                if l.visible { TEXT } else { MUTED },
                            );
                            if hit.clicked() {
                                act = Some(Act::Select(idx))
                            }
                            if hit.double_clicked() {
                                act = Some(Act::Edit(idx))
                            }
                            hit.on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(&l.name);
                            ui.scope_builder(
                                UiBuilder::new()
                                    .max_rect(Rect::from_min_max(r.min + vec2(w - 56., 0.), r.max))
                                    .layout(Layout::left_to_right(Align::Center)),
                                |ui| {
                                    if layer_button(ui, l.visible, true)
                                        .on_hover_text("Mostrar u ocultar")
                                        .clicked()
                                    {
                                        l.visible = !l.visible;
                                        l.transform()
                                    }
                                    if layer_button(ui, l.locked, false)
                                        .on_hover_text("Bloquear posición")
                                        .clicked()
                                    {
                                        l.locked = !l.locked
                                    }
                                },
                            );
                        }
                    });
            },
            |ui| {
                add = Some(
                    ui.add_sized([30., 29.], Button::new("+"))
                        .on_hover_text("Agregar fuente"),
                );
                if toolbar(ui, i.is_some(), "−", "Quitar fuente") {
                    cmd = Some(Act::Remove)
                }
                if toolbar(ui, i.is_some_and(|x| x + 1 < n), "↑", "Subir fuente") {
                    let j = i.unwrap();
                    cmd = Some(Act::Reorder(j, j + 1))
                }
                if toolbar(ui, i.is_some_and(|x| x > 0), "↓", "Bajar fuente") {
                    let j = i.unwrap();
                    cmd = Some(Act::Reorder(j, j - 1))
                }
                if let Some(idx) = i {
                    if ui.available_width() > 54. && ui.button("Editar").clicked() {
                        cmd = Some(Act::Edit(idx))
                    }
                    if ui.available_width() > 38. && toolbar(ui, true, "fx", "Filtros") {
                        cmd = Some(Act::Filter)
                    }
                }
            },
        );
        if let Some(button) = add {
            Popup::menu(&button).show(|ui| {
                ScrollArea::vertical()
                    .max_height(410.)
                    .show(ui, |ui| self.source_menu(ui));
            });
        }
        match act.or(cmd) {
            Some(Act::Select(i)) => self.select(Some(Selection::Layer(i))),
            Some(Act::Edit(i)) => {
                self.select(Some(Selection::Layer(i)));
                self.inspect(Inspector::Source)
            }
            Some(Act::Reorder(i, j)) => {
                self.p.scenes[self.selected].reorder(i, j);
                self.select(Some(Selection::Layer(j)))
            }
            Some(Act::Remove) => self.remove_layer(),
            Some(Act::Filter) => self.inspect(Inspector::Filters),
            _ => (),
        }
    }

    pub fn mixer_panel(&mut self, ui: &mut Ui) {
        let mut edit = None;
        let mut add = None;
        let mut shortcut = None;
        let mut mute = None;
        let selected = self.selected;
        let total = self
            .p
            .global
            .layers
            .iter()
            .chain(&self.p.scenes[selected].layers)
            .filter(|l| l.audio())
            .count();
        let muted_all = self
            .p
            .global
            .layers
            .iter()
            .chain(&self.p.scenes[selected].layers)
            .filter(|l| l.audio())
            .all(|l| l.muted);
        footer(
            ui,
            |ui| {
                ScrollArea::vertical()
                    .id_salt("audio-strip")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let globals = self
                            .p
                            .global
                            .layers
                            .iter_mut()
                            .enumerate()
                            .map(|(i, l)| (Selection::Global(i), l));
                        let local = self.p.scenes[selected]
                            .layers
                            .iter_mut()
                            .enumerate()
                            .map(|(i, l)| (Selection::Layer(i), l));
                        for (sel, l) in globals.chain(local).filter(|(_, l)| l.audio()) {
                            ui.push_id(l.ptr() as usize, |ui| {
                                if channel(ui, l, matches!(sel, Selection::Global(_))) {
                                    edit = Some(sel)
                                }
                            });
                        }
                        if total == 0 {
                            ui.spacing_mut().item_spacing.y = 2.;
                            for (kind, name) in [
                                ("wasapi_input_capture", "Micrófono"),
                                ("wasapi_output_capture", "Escritorio"),
                            ] {
                                let w = ui.available_width();
                                ui.horizontal(|ui| {
                                    let (label, _) = ui.allocate_exact_size(
                                        vec2((w - 111.).max(48.), 28.),
                                        Sense::hover(),
                                    );
                                    ui.painter_at(label).text(
                                        label.left_center(),
                                        Align2::LEFT_CENTER,
                                        name,
                                        bold(13.5),
                                        TEXT,
                                    );
                                    if ui
                                        .add_sized([104., 28.], Button::new("+  Agregar"))
                                        .clicked()
                                    {
                                        shortcut = Some((kind, name))
                                    }
                                });
                                meter(ui, [0., 0.], false);
                                ui.separator();
                            }
                        }
                    });
            },
            |ui| {
                ui.menu_button("+ Audio", |ui| {
                    for (kind, name) in [
                        ("wasapi_input_capture", "Micrófono"),
                        ("wasapi_output_capture", "Escritorio"),
                        ("wasapi_process_output_capture", "Audio de aplicación"),
                    ] {
                        if ui.button(name).clicked() {
                            add = Some((kind, name));
                            ui.close()
                        }
                    }
                });
                if total > 0 {
                    if ui
                        .button(if muted_all {
                            "Activar todos"
                        } else {
                            "Silenciar todos"
                        })
                        .clicked()
                    {
                        mute = Some(!muted_all)
                    }
                } else if ui.available_width() > 140. {
                    muted(ui, "Sin entradas activas")
                }
            },
        );
        if let Some(mute) = mute {
            for l in self
                .p
                .global
                .layers
                .iter_mut()
                .chain(&mut self.p.scenes[selected].layers)
                .filter(|l| l.audio())
            {
                l.muted = mute;
                l.mix()
            }
        }
        if let Some((kind, name)) = add.or(shortcut) {
            self.add(kind, name)
        }
        if let Some(s) = edit {
            self.select(Some(s));
            self.inspect(Inspector::Audio)
        }
    }
    pub fn controls_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let replay = self.outputs.has(Kind::Replay);
                let camera = self.outputs.has(Kind::Camera);
                let count = if replay { 7. } else { 6. };
                let size = ((ui.available_height() + 4.) / count - 4.)
                    .clamp(24., 34.)
                    .floor();
                ui.spacing_mut().interact_size.y = size;
                ui.spacing_mut().button_padding.y = 2.;
                ui.spacing_mut().item_spacing.y = 4.;
                let mut control = |title: &str, active: bool| {
                    ui.add_sized(
                        [ui.available_width(), size],
                        Button::new(RichText::new(title).color(if active { TEAL } else { TEXT }))
                            .truncate(),
                    )
                    .on_hover_text(title)
                    .clicked()
                };
                if control(
                    if replay {
                        "Detener búfer"
                    } else {
                        "Iniciar búfer"
                    },
                    replay,
                ) {
                    self.toggle(Kind::Replay)
                }
                if replay && control("Guardar clip", false) {
                    self.clip()
                }
                if control(
                    if camera {
                        "Detener cámara virtual"
                    } else {
                        "Cámara virtual"
                    },
                    camera,
                ) {
                    self.toggle(Kind::Camera)
                }
                if control("Capturar programa", false) {
                    self.engine.request_snapshot()
                }
                if control("Abrir grabaciones", false) {
                    let path = &self.p.settings.folder;
                    if let Err(e) = std::fs::create_dir_all(path)
                        .and_then(|_| std::process::Command::new("explorer.exe").arg(path).spawn())
                    {
                        self.error(e.to_string())
                    }
                }
                if control("Automatización", false) {
                    self.open_rules = true
                }
                if control("Notas de escena", false) {
                    self.open_notes = true
                }
            });
    }
}
fn channel(ui: &mut Ui, l: &mut Layer, global: bool) -> bool {
    let w = ui.available_width();
    ui.spacing_mut().interact_size.y = 22.;
    let mut edit = false;
    ui.spacing_mut().item_spacing = vec2(5., 2.);
    ui.horizontal(|ui| {
        let extra = if w > 265. { 60. } else { 0. };
        let (rect, resp) =
            ui.allocate_exact_size(vec2((w - 81. - extra).max(36.), 22.), Sense::click());
        ui.painter_at(rect).text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            &l.name,
            bold(13.5),
            if l.muted { MUTED } else { TEXT },
        );
        if resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Propiedades de audio")
            .clicked()
        {
            edit = true
        }
        if extra > 0. {
            ui.label(
                RichText::new(if global { "Global" } else { "Escena" })
                    .size(11.5)
                    .color(BLUE),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            muted(
                ui,
                if l.volume > 0. {
                    format!("{:+.1} dB", 20. * l.volume.log10())
                } else {
                    "−∞ dB".to_owned()
                },
            );
        });
    });
    ui.horizontal(|ui| {
        let mut changed = false;
        let (r, hit) = ui.allocate_exact_size(vec2(25., 24.), Sense::click());
        let p = ui.painter();
        let c = r.center();
        let color = if l.muted {
            RED
        } else if hit.hovered() {
            TEAL
        } else {
            TEXT
        };
        let stroke = Stroke::new(1.6, color);
        p.add(Shape::convex_polygon(
            [
                (-9., -3.),
                (-6., -3.),
                (-1., -7.),
                (-1., 7.),
                (-6., 3.),
                (-9., 3.),
            ]
            .map(|(x, y)| c + vec2(x, y))
            .to_vec(),
            color,
            Stroke::NONE,
        ));
        if l.muted {
            for d in [-1., 1.] {
                p.line_segment([c + vec2(3., d * 3.), c + vec2(9., -d * 3.)], stroke);
            }
        } else {
            for radius in [5., 8.] {
                p.add(Shape::line(
                    (0..=10)
                        .map(|i| {
                            let a = i as f32 * 0.16 - 0.8;
                            c + vec2(radius * a.cos(), radius * a.sin())
                        })
                        .collect(),
                    stroke,
                ));
            }
        }
        if hit
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Silenciar o activar")
            .clicked()
        {
            l.muted = !l.muted;
            changed = true
        }
        let (rail, hit) =
            ui.allocate_exact_size(vec2((w - 70.).max(20.), 24.), Sense::click_and_drag());
        if hit.dragged() || hit.clicked() {
            if let Some(pos) = hit.interact_pointer_pos() {
                let x = ((pos.x - rail.left()) / rail.width()).clamp(0., 1.);
                l.volume = if x <= 0.001 {
                    0.
                } else {
                    10f32.powf((66. * x - 60.) / 20.)
                };
                changed = true
            }
        }
        if hit.double_clicked() {
            l.volume = 1.;
            changed = true
        }
        hit.on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text("Volumen · Doble clic para 0 dB");
        let x = ((60. + 20. * l.volume.max(0.001).log10()) / 66.).clamp(0., 1.);
        let cx = rail.left() + rail.width() * x;
        let y = rail.center().y;
        let p = ui.painter();
        p.hline(rail.x_range(), y, Stroke::new(4., LINE));
        p.hline(
            rail.left()..=cx,
            y,
            Stroke::new(4., if l.muted { MUTED } else { BLUE }),
        );
        p.rect_filled(Rect::from_center_size(pos2(cx, y), vec2(14., 9.)), 3, TEXT);
        if ui
            .add_sized([29., 25.], Button::new("♫").selected(l.monitor != 0))
            .on_hover_text("Monitorizar en auriculares y salida")
            .clicked()
        {
            l.monitor = if l.monitor == 0 { 2 } else { 0 };
            changed = true
        }
        if changed {
            l.mix()
        }
    });
    let levels = l.meter();
    meter(ui, levels, l.muted);
    ui.separator();
    edit
}
fn meter(ui: &mut Ui, levels: [f32; 2], muted: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 27.), Sense::hover());
    let p = ui.painter_at(r);
    let w = r.width();
    for (i, level) in levels.iter().enumerate() {
        let y = r.top() + i as f32 * 6.;
        for (left, right, color) in [
            (0., 0.70, Color32::from_rgb(57, 214, 145)),
            (0.70, 0.90, Color32::from_rgb(255, 194, 70)),
            (0.90, 1., RED),
        ] {
            let x = r.left() + w * left;
            let bar =
                |end: f32| Rect::from_min_max(pos2(x, y), pos2(r.left() + w * end - 0.8, y + 5.));
            p.rect_filled(bar(right), 1, color.gamma_multiply(0.29));
            if !muted && *level > left {
                p.rect_filled(bar(level.min(right)), 1, color);
            }
        }
    }
    for db in (0..=60).step_by(if w > 300. { 6 } else { 12 }) {
        let x = r.left() + w * (1. - db as f32 / 60.);
        let align = if db == 60 {
            Align2::LEFT_TOP
        } else if db == 0 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        p.vline(x, r.top()..=r.top() + 12., Stroke::new(1., PANEL));
        p.text(
            pos2(x, r.top() + 12.),
            align,
            format!("{}", -db),
            FontId::proportional(10.),
            MUTED,
        );
    }
}
