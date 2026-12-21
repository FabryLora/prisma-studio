use crate::{
    config::Project,
    scene::{Layer, Scene},
};
use image::{Rgb, RgbImage};
use serde_json::json;
use std::path::Path;

// Draw the waiting screen at full canvas resolution. Its title is a
// separate GDI+ source so the user can replace or reposition it live.
fn backdrop(file: &Path) -> Result<(), String> {
    if file.exists() {
        return Ok(());
    }
    let mut seed = 9u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let mut img = RgbImage::new(1920, 1080);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let u = x as f32 / 1920.;
        let v = y as f32 / 1080.;
        let glow = |x: f32, y: f32, s: f32| (-s * ((u - x).powi(2) + 0.44 * (v - y).powi(2))).exp();
        let blue = glow(0.8, 0.95, 12.);
        let cyan = glow(0.04, 0.83, 18.);
        let sky = glow(0.35, -0.3, 9.);
        let grain = noise() * 3. + if noise() > 0.9995 { noise() * 140. } else { 0. };
        let mut rgb = [
            8. + blue * 33. + sky * 14.,
            13. + blue * 36. + cyan * 62. + sky * 27.,
            29. + blue * 102. + cyan * 75. + sky * 55.,
        ];
        for (layer, offset) in [0., 0.14, 0.28].into_iter().enumerate() {
            let ridge = 0.76
                + offset
                + 0.12 * (u * 6.2 - 1.1 + offset * 6.).sin()
                + 0.056 * (u * 11. + offset * 5.).cos()
                - 0.11 * u;
            let d = v - ridge;
            let line = (d * 165. / (1.4 + d.abs() * 3.)).sin().abs().powi(14);
            let strength =
                (-d.abs() * 9.).exp() * (0.32 + 0.68 * line) + 0.55 * (-d.abs() * 135.).exp();
            let t = (u + offset).clamp(0., 1.);
            let tint = [20. + 118. * t, 221. - 145. * t, 245.];
            for i in 0..3 {
                if d > 0. {
                    rgb[i] *= if layer == 0 { 0.65 } else { 0.45 }
                }
                rgb[i] += tint[i] * strength;
            }
        }
        *px = Rgb(rgb.map(|v| (v + grain) as u8));
    }
    img.save(file).map_err(|e| e.to_string())
}
pub fn create(dir: &Path) -> Result<Project, String> {
    let path = dir.join("Ondas.png");
    backdrop(&path)?;
    let mut p = Project::default();
    for (name, title) in [
        ("Inicio", "Ya empezamos"),
        ("En vivo", ""),
        ("Pausa", "Ya volvemos"),
        ("Cierre", "Gracias por estar"),
    ] {
        let mut scene = Scene::new(name);
        let mut bg = Layer::new("image_source", "Ondas", json!({"file":path}));
        bg.locked = true;
        bg.bounds = 3;
        scene.layers.push(bg);
        if !title.is_empty() {
            let mut text = Layer::new(
                "text_gdiplus",
                "Título",
                json!({"text":title,"font":{"face":"Segoe UI","size":138,"flags":1,"style":"Bold"}}),
            );
            text.pos = [0.13, 0.31];
            text.size = [0.74, 0.18];
            scene.layers.push(text);
        }
        p.scenes.push(scene);
    }
    Ok(p)
}
