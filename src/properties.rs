use crate::{engine::defaults, ffi::*, scene::Layer};
use eframe::egui::{self, Ui};
use serde_json::{json, Value};

pub struct Editor {
    properties: Handle,
    src: Handle,
    values: Value,
}
impl Editor {
    pub fn new(ptr: Ptr) -> Self {
        unsafe {
            let a = api();
            let src = Handle((a.obs_source_get_ref)(ptr), a.obs_source_release);
            let properties = Handle((a.obs_source_properties)(ptr), a.obs_properties_destroy);
            Self {
                properties,
                src,
                values: defaults(ptr),
            }
        }
    }
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Value) {
        if self.properties.0.is_null() {
            ui.label("Sin parámetros adicionales");
            return;
        }
        let changed = unsafe {
            draw_group(
                ui,
                self.properties.0,
                self.src.0,
                &mut self.values,
                settings,
            )
        };
        if changed {
            let data = Handle::data(settings);
            unsafe {
                let a = api();
                (a.obs_source_update)(self.src.0, data.0);
                let current = Handle((a.obs_source_get_settings)(self.src.0), a.obs_data_release);
                (a.obs_properties_apply_settings)(self.properties.0, current.0);
            }
        }
    }
}
unsafe fn draw_group(
    ui: &mut Ui,
    props: Ptr,
    src: Ptr,
    values: &mut Value,
    settings: &mut Value,
) -> bool {
    let a = api();
    let mut p = (a.obs_properties_first)(props);
    let mut changed = false;
    while !p.is_null() {
        if (a.obs_property_visible)(p) {
            let name = string((a.obs_property_name)(p));
            let label = string((a.obs_property_description)(p));
            let kind = (a.obs_property_get_type)(p);
            ui.push_id(&name, |ui| {
                ui.add_enabled_ui((a.obs_property_enabled)(p), |ui| {
                    if kind == 12 {
                        if (a.obs_property_group_type)(p) == 2 {
                            let mut on = values[&name].as_bool().unwrap_or(false);
                            if ui.checkbox(&mut on, &label).changed() {
                                values[&name] = json!(on);
                                settings[&name] = json!(on);
                                changed = true;
                            }
                            if !on {
                                return;
                            }
                        }
                        ui.collapsing(&label, |ui| {
                            changed |= draw_group(
                                ui,
                                (a.obs_property_group_content)(p),
                                src,
                                values,
                                settings,
                            );
                        });
                        return;
                    }
                    let mut value = values[&name].clone();
                    draw_value(ui, p, kind, &label, src, &mut value);
                    if value != values[&name] {
                        values[&name] = value.clone();
                        settings[&name] = value;
                        changed = true;
                    }
                });
            });
        }
        if !(a.obs_property_next)(&mut p) {
            break;
        }
    }
    changed
}
unsafe fn draw_value(ui: &mut Ui, p: Ptr, kind: i32, label: &str, src: Ptr, v: &mut Value) {
    let a = api();
    match kind {
        1 => {
            let mut b = v.as_bool().unwrap_or(false);
            if ui.checkbox(&mut b, label).changed() {
                *v = json!(b)
            }
        }
        2 | 3 => {
            let mut n = v.as_f64().unwrap_or_default();
            let (min, max, speed) = if kind == 2 {
                (
                    (a.obs_property_int_min)(p) as f64,
                    (a.obs_property_int_max)(p) as f64,
                    1.,
                )
            } else {
                (
                    (a.obs_property_float_min)(p),
                    (a.obs_property_float_max)(p),
                    0.01,
                )
            };
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut n).range(min..=max).speed(speed))
                    .changed()
                {
                    *v = if kind == 2 {
                        json!(n.round() as i64)
                    } else {
                        json!(n)
                    }
                }
                ui.label(label);
            });
        }
        4 | 5 => {
            ui.label(label);
            let ty = if kind == 4 {
                (a.obs_property_text_type)(p)
            } else {
                0
            };
            if ty == 3 {
                return;
            }
            let mut text = v.as_str().unwrap_or_default().to_owned();
            let edit = if ty == 2 {
                egui::TextEdit::multiline(&mut text).desired_rows(3)
            } else {
                egui::TextEdit::singleline(&mut text).password(ty == 1)
            };
            if ui.add(edit.desired_width(f32::INFINITY)).changed() {
                *v = json!(text)
            }
            if kind == 5 && ui.button("Explorar…").clicked() {
                let dialog = rfd::FileDialog::new();
                let selected = match (a.obs_property_path_type)(p) {
                    1 => dialog.save_file(),
                    2 => dialog.pick_folder(),
                    _ => dialog.pick_file(),
                };
                if let Some(path) = selected {
                    *v = json!(path)
                }
            }
        }
        6 => {
            ui.label(label);
            let format = (a.obs_property_list_format)(p);
            let options: Vec<_> = (0..(a.obs_property_list_item_count)(p))
                .map(|i| {
                    let name = string((a.obs_property_list_item_name)(p, i));
                    let item = match format {
                        1 => json!((a.obs_property_list_item_int)(p, i)),
                        2 => json!((a.obs_property_list_item_float)(p, i)),
                        3 => json!(string((a.obs_property_list_item_string)(p, i))),
                        _ => json!((a.obs_property_list_item_bool)(p, i)),
                    };
                    (name, item)
                })
                .collect();
            let current = options
                .iter()
                .find(|(_, value)| value == v)
                .map_or("Elegir…", |x| x.0.as_str());
            egui::ComboBox::from_id_salt("options")
                .width(ui.available_width())
                .selected_text(current)
                .truncate()
                .show_ui(ui, |ui| {
                    for (name, item) in options {
                        ui.selectable_value(v, item, name);
                    }
                });
        }
        7 | 13 => {
            let mut color = (v.as_i64().unwrap_or_default() as u32).to_le_bytes();
            if kind == 7 {
                color[3] = 255
            }
            ui.horizontal(|ui| {
                if ui
                    .color_edit_button_srgba_unmultiplied(&mut color)
                    .changed()
                {
                    if kind == 7 {
                        color[3] = 0
                    }
                    *v = json!(u32::from_le_bytes(color));
                }
                ui.label(label);
            });
        }
        8 => {
            if ui.button(label).clicked() {
                (a.obs_property_button_clicked)(p, src);
            }
        }
        9 => {
            ui.label(label);
            let mut face = v["face"].as_str().unwrap_or("Segoe UI").to_string();
            let mut size = v["size"].as_i64().unwrap_or(64);
            let mut bold = v["flags"].as_i64().unwrap_or(0) & 1 != 0;
            let mut changed = ui.text_edit_singleline(&mut face).changed();
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut size).range(6..=600).suffix(" px"))
                    .changed();
                changed |= ui.checkbox(&mut bold, "Negrita").changed();
            });
            if changed {
                *v = json!({"face":face,"size":size,"flags":i32::from(bold),"style":if bold{"Bold"}else{"Regular"}})
            }
        }
        10 => {
            ui.label(label);
            let mut items = v.as_array().cloned().unwrap_or_default();
            let mut changed = false;
            items.retain(|entry| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    if ui.small_button("×").clicked() {
                        keep = false;
                        changed = true
                    }
                    ui.label(entry["value"].as_str().unwrap_or_default());
                });
                keep
            });
            if ui.button("Agregar archivos…").clicked() {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    for file in files {
                        items.push(json!({"value":file,"selected":false,"hidden":false}));
                    }
                    changed = true;
                }
            }
            if changed {
                *v = json!(items)
            }
        }
        11 => {
            ui.label(label);
            for fps in [24, 25, 30, 50, 60] {
                if ui
                    .selectable_label(v["numerator"] == fps, format!("{fps} FPS"))
                    .clicked()
                {
                    *v = json!({"numerator":fps,"denominator":1})
                }
            }
        }
        _ => {}
    }
}

pub fn transform(ui: &mut Ui, layer: &mut Layer) {
    if !layer.video() {
        return;
    }
    ui.add_enabled_ui(!layer.locked, |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            for (label, mode) in [("Ajustar", 2), ("Rellenar", 3), ("Estirar", 1)] {
                if ui.button(label).clicked() {
                    layer.bounds = mode;
                    layer.pos = [0.; 2];
                    layer.size = [1.; 2];
                    layer.angle = 0.;
                    changed = true;
                }
            }
            if ui.button("Centrar").clicked() {
                layer.pos = layer.size.map(|s| (1. - s) / 2.);
                changed = true
            }
        });
        for (title, coords, min) in [
            ("Posición", &mut layer.pos, -2.),
            ("Tamaño", &mut layer.size, 0.01),
        ] {
            ui.horizontal(|ui| {
                ui.label(title);
                for v in coords {
                    let mut pct = *v * 100.;
                    if ui
                        .add(
                            egui::DragValue::new(&mut pct)
                                .speed(0.2)
                                .suffix("%")
                                .range(min * 100.0..=400.),
                        )
                        .changed()
                    {
                        *v = pct / 100.;
                        changed = true;
                    }
                }
            });
        }
        changed |= ui
            .add(egui::Slider::new(&mut layer.angle, -180.0..=180.).text("Rotación"))
            .changed();
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut layer.mirrored[0], "Espejo horizontal")
                .changed();
            changed |= ui.checkbox(&mut layer.mirrored[1], "Vertical").changed();
        });
        ui.label("Recorte · izquierda, arriba, derecha, abajo");
        ui.horizontal(|ui| {
            for px in &mut layer.crop {
                changed |= ui.add(egui::DragValue::new(px).range(0..=8192)).changed();
            }
        });
        let p = layer.ptr();
        unsafe {
            let a = api();
            let dims = [(a.obs_source_get_width)(p), (a.obs_source_get_height)(p)];
            ui.label(format!("Original · {} × {}", dims[0], dims[1]));
        }
        for (label, field, options) in [
            (
                "Escala",
                &mut layer.scale_filter,
                &[
                    "Predeterminada",
                    "Punto",
                    "Bicúbica",
                    "Bilineal",
                    "Lanczos",
                    "Área",
                ][..],
            ),
            (
                "Mezcla",
                &mut layer.blend,
                &[
                    "Normal",
                    "Aditiva",
                    "Restar",
                    "Trama",
                    "Multiplicar",
                    "Aclarar",
                    "Oscurecer",
                ][..],
            ),
            (
                "Desentrelazado",
                &mut layer.deinterlace,
                &[
                    "Desactivado",
                    "Descartar",
                    "Retro",
                    "Mezcla",
                    "Mezcla 2x",
                    "Lineal",
                    "Lineal 2x",
                    "Yadif",
                    "Yadif 2x",
                ][..],
            ),
        ] {
            if label == "Desentrelazado" && layer.flags & 4 == 0 {
                continue;
            }
            egui::ComboBox::from_label(label)
                .selected_text(options[*field as usize])
                .show_ui(ui, |ui| {
                    for (i, title) in options.iter().enumerate() {
                        changed |= ui.selectable_value(field, i as i32, *title).changed();
                    }
                });
        }
        if changed {
            layer.transform()
        }
    });
}
pub fn audio(ui: &mut Ui, layer: &mut Layer) {
    if !layer.audio() {
        return;
    }
    let mut changed = ui
        .add(egui::Slider::new(&mut layer.pan, 0.0..=1.0).text("Balance"))
        .changed();
    changed |= ui
        .add(
            egui::DragValue::new(&mut layer.sync)
                .range(-950..=20000)
                .prefix("Sincronía ")
                .suffix(" ms"),
        )
        .changed();
    ui.horizontal(|ui| {
        for (i, label) in ["Sin monitor", "Solo monitor", "Ambos"].iter().enumerate() {
            changed |= ui
                .selectable_value(&mut layer.monitor, i as i32, *label)
                .changed();
        }
    });
    changed |= ui.checkbox(&mut layer.mono, "Mezclar a mono").changed();
    ui.label("Pistas · la primera se usa en directo");
    ui.horizontal(|ui| {
        for i in 0..6 {
            if ui
                .selectable_label(layer.tracks & (1 << i) != 0, (i + 1).to_string())
                .clicked()
            {
                layer.tracks ^= 1 << i;
                changed = true
            }
        }
    });
    if changed {
        layer.mix()
    }
}
