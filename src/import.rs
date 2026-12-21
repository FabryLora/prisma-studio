//! Import a selected OBS collection as additional scenes. Only source
//! types registered by the running engine can be instantiated.
use crate::{
    app::App,
    engine::Catalog,
    scene::{Filter, Layer, Scene},
};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

fn scalar(v: &Value, default: f32) -> f32 {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}
fn settings(v: &Value) -> Value {
    if v["settings"].is_object() {
        v["settings"].clone()
    } else {
        json!({})
    }
}
fn apply_source(l: &mut Layer, data: &Value, catalog: &Catalog, skipped: &mut Vec<String>) {
    let name = &l.name;
    l.muted = data["muted"].as_bool().unwrap_or(false);
    l.volume = scalar(&data["volume"], 1.).clamp(0., 20.);
    l.pan = scalar(&data["balance"], 0.5).clamp(0., 1.);
    l.sync = data["sync"].as_i64().unwrap_or_default() / 1_000_000;
    l.tracks = (data["mixers"].as_u64().unwrap_or(1) & 63) as u32;

    l.monitor = data["monitoring_type"].as_u64().unwrap_or(0).min(2) as i32;
    l.mono = data["flags"].as_u64().unwrap_or(0) & 2 != 0;
    l.deinterlace = data["deinterlace_mode"].as_i64().unwrap_or(0) as i32;
    for f in data["filters"].as_array().into_iter().flatten() {
        let id = f["versioned_id"]
            .as_str()
            .or_else(|| f["id"].as_str())
            .unwrap_or_default();
        if catalog.filters.iter().any(|(key, _)| key == id) {
            l.filters.push(Filter {
                kind: id.into(),
                settings: settings(f),
                enabled: f["enabled"].as_bool().unwrap_or(true),
                handle: None,
            });
        } else {
            skipped.push(format!("Filtro omitido en {name}: {id}"))
        }
    }
}

pub(crate) fn globals(root: &Value, catalog: &Catalog, issues: &mut Vec<String>) -> Scene {
    let mut scene = Scene::new("Mezclador");
    for k in [
        "DesktopAudioDevice1",
        "DesktopAudioDevice2",
        "AuxAudioDevice1",
        "AuxAudioDevice2",
        "AuxAudioDevice3",
        "AuxAudioDevice4",
    ] {
        let data = &root[k];
        if let Some(id) = data["id"].as_str() {
            let mut l = Layer::new(id, data["name"].as_str().unwrap_or(k), settings(data));
            if !catalog.sources.iter().any(|(kind, _)| kind == id) {
                issues.push(format!("Falta el módulo {id}"));
            }
            apply_source(&mut l, data, catalog, issues);
            scene.layers.push(l);
        }
    }
    scene
}
pub(crate) fn build(
    root: &Value,
    catalog: &Catalog,
    size: [u32; 2],
) -> Result<(Vec<Scene>, Vec<String>), String> {
    let sources = root["sources"]
        .as_array()
        .ok_or("El JSON no contiene fuentes de OBS")?;
    let map: HashMap<_, _> = sources
        .iter()
        .filter_map(|v| Some((v["name"].as_str()?, v)))
        .collect();
    let mut scenes: Vec<_> = sources
        .iter()
        .filter(|v| v["id"] == "scene")
        .map(|v| Scene::new(v["name"].as_str().unwrap_or("Importada")))
        .collect();
    if scenes.is_empty() {
        return Err("La colección no contiene escenas".into());
    }
    if let Some(order) = root["scene_order"].as_array() {
        scenes.sort_by_key(|s| {
            order
                .iter()
                .position(|v| v["name"] == s.name)
                .unwrap_or(usize::MAX)
        });
    }
    let refs: HashMap<_, _> = scenes
        .iter()
        .map(|s| (s.name.clone(), s.id.clone()))
        .collect();
    let mut skipped = vec![];
    for scene in &mut scenes {
        let Some(src) = map.get(scene.name.as_str()) else {
            continue;
        };
        let private = &src["private_settings"];
        scene.accent = private["scene_button_custom_background_v1"]
            .as_str()
            .and_then(|v| v.strip_prefix('#'))
            .filter(|v| v.len() == 6)
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        scene.notes = src["settings"]["notes"].as_str().unwrap_or_default().into();
        let Some(items) = src["settings"]["items"].as_array() else {
            continue;
        };
        for item in items {
            let name = item["name"].as_str().unwrap_or_default();
            let Some(data) = map.get(name) else {
                skipped.push(format!("Falta la fuente {name}"));
                continue;
            };
            let kind = data["id"].as_str().unwrap_or_default();
            if kind == "group" {
                skipped.push(format!("Grupo no compatible: {name}"));
                continue;
            }
            let mut l = if let Some(id) = refs.get(name) {
                Layer::new("scene", name, json!({"scene":id}))
            } else {
                if !catalog.sources.iter().any(|(id, _)| id == kind) {
                    skipped.push(format!("Fuente omitida: {name} ({kind})"));
                    continue;
                }
                Layer::new(kind, name, settings(data))
            };
            l.visible = item["visible"].as_bool().unwrap_or(true);
            l.locked = item["locked"].as_bool().unwrap_or(false);
            apply_source(&mut l, data, catalog, &mut skipped);
            if kind != "scene" {
                l.shared_id = data["uuid"].as_str().unwrap_or_default().to_owned();
            }
            l.angle = scalar(&item["rot"], 0.);
            l.crop = ["crop_left", "crop_top", "crop_right", "crop_bottom"]
                .map(|key| item[key].as_i64().unwrap_or_default().clamp(0, 16384) as i32);
            // OBS saves pos and bounds in collection canvas pixels. scale_ref
            // may refer to the original resolution at creation time.
            let dims = [
                scalar(&root["resolution"]["x"], size[0] as f32).max(1.),
                scalar(&root["resolution"]["y"], size[1] as f32).max(1.),
            ];
            let has_bounds = item["bounds_type"].as_i64().unwrap_or_default() != 0;
            l.bounds = if has_bounds {
                item["bounds_type"].as_i64().unwrap_or(2).clamp(1, 6) as i32
            } else {
                1
            };
            for (axis, key) in ["x", "y"].iter().enumerate() {
                let scale = scalar(&item["scale"][*key], 1.);
                l.mirrored[axis] = scale < 0.;
                l.pos[axis] = scalar(&item["pos"][*key], 0.) / dims[axis];
                let amount = if has_bounds {
                    scalar(&item["bounds"][*key], dims[axis]) / dims[axis]
                } else {
                    scale.abs()
                };
                l.size[axis] = amount.clamp(0.001, 10.);
            }
            if !has_bounds && kind != "scene" {
                l.import_size = Some(dims)
            }
            scene.layers.push(l);
        }
    }
    Ok((scenes, skipped))
}
impl App {
    pub fn import_obs(&mut self, path: &Path) -> Result<(), String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let data: Value =
            serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let (mut scenes, mut issues) = build(&data, &self.engine.catalog, self.engine.size)?;
        // An additional JSON import is independent from the existing collection.
        let namespace = scenes[0].id.clone();
        for l in scenes
            .iter_mut()
            .flat_map(|s| &mut s.layers)
            .filter(|l| !l.shared_id.is_empty())
        {
            l.shared_id = format!("{namespace}/{}", l.shared_id);
        }
        let mut shared = HashMap::new();
        for scene in &mut scenes {
            issues.extend(scene.open_shared(&mut shared)?);
        }
        let refs = scenes.iter().map(|s| (s.id.clone(), s.source())).collect();
        for scene in &mut scenes {
            issues.extend(scene.resolve(&refs))
        }
        let n = scenes.len();
        self.p.scenes.extend(scenes);
        self.errors.extend(issues);
        self.inform(format!(
            "Se agregaron {n} escenas. Revisá tamaños, grupos y dispositivos."
        ));
        self.save();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_references_order_and_audio() {
        let input = json!({"resolution":{"x":1920,"y":1080},"scene_order":[{"name":"B"},{"name":"A"}],
            "sources":[{"id":"scene","name":"A","settings":{"items":[{"name":"Cam","scale":{"x":0.5,"y":0.5},"scale_ref":{"x":2560,"y":1440},"pos":{"x":960}}]}},
            {"id":"scene","name":"B","settings":{"items":[{"name":"Cam","locked":true,"bounds_type":1,"bounds":{"x":960,"y":540}}]}},
            {"id":"camera","uuid":"only","name":"Cam","mixers":59,"monitoring_type":2,"volume":0.4}],
            "AuxAudioDevice1":{"id":"mic","name":"Mic","mixers":61,"filters":[{"id":"compressor","enabled":false}]}
        });
        let cat = Catalog {
            sources: vec![
                ("mic".into(), "Mic".into()),
                ("camera".into(), "Cam".into()),
            ],
            filters: vec![("compressor".into(), "Compressor".into())],
            ..Default::default()
        };
        let (scenes, mut issues) = build(&input, &cat, [1280, 720]).unwrap();
        let global = globals(&input, &cat, &mut issues);
        assert!(issues.is_empty());
        assert_eq!(scenes[0].name, "B");
        let b = &scenes[0].layers[0];
        let a = &scenes[1].layers[0];
        assert!(b.locked && !a.locked);
        assert_eq!(a.shared_id, b.shared_id);
        assert_eq!(a.shared_id, "only");
        assert_eq!(a.pos[0], 0.5);
        assert_eq!(a.import_size, Some([1920., 1080.]));
        assert_eq!(b.size, [0.5, 0.5]);
        assert_eq!((a.tracks, b.monitor), (59, 2));
        assert_eq!(global.layers[0].tracks, 61);
        assert!(!global.layers[0].filters[0].enabled);
    }
    #[test]
    fn imports_nested_scenes_and_transforms() {
        let input = json!({"sources":[
            {"id":"scene","name":"Base","settings":{"items":[{"name":"Título","visible":false,"pos":{"x":640,"y":360}}]}},
            {"id":"text_gdiplus","name":"Título","settings":{"text":"Prueba"}},
            {"id":"scene","name":"B","settings":{"items":[{"name":"Base"}]}}
        ]});
        let cat = Catalog {
            sources: vec![("text_gdiplus".into(), "Texto".into())],
            ..Default::default()
        };
        let (scenes, errors) = build(&input, &cat, [1280, 720]).unwrap();
        assert!(errors.is_empty());
        assert_eq!(scenes[1].layers[0].settings["scene"], scenes[0].id);
        assert_eq!(scenes[0].layers[0].pos, [0.5, 0.5]);
        assert!(!scenes[0].layers[0].visible);
    }
}
