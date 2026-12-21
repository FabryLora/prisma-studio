//! Preview overlays are egui-only. libobs receives the final transform in canvas units.
use crate::{
    app::{App, Selection},
    scene::Layer,
    ui::*,
};
use eframe::egui::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    pub locked: bool,
    pub thirds: bool,
    pub safe: bool,
    pub snap: bool,
    pub center: bool,
    pub neighbors: bool,
}
impl Default for Guides {
    fn default() -> Self {
        Self {
            locked: false,
            thirds: false,
            safe: false,
            snap: true,
            center: true,
            neighbors: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pos: [f32; 2],
    size: [f32; 2],
    angle: f32,
    crop: [i32; 4],
    mirrored: [bool; 2],
    bounds: i32,
    scale_filter: i32,
    blend: i32,
    deinterlace: i32,
}
impl Transform {
    pub fn read(l: &Layer) -> Self {
        Self {
            pos: l.pos,
            size: l.size,
            angle: l.angle,
            crop: l.crop,
            mirrored: l.mirrored,
            bounds: l.bounds,
            scale_filter: l.scale_filter,
            blend: l.blend,
            deinterlace: l.deinterlace,
        }
    }
    fn apply(self, l: &mut Layer) {
        l.pos = self.pos;
        l.size = self.size;
        l.angle = self.angle;
        l.crop = self.crop;
        l.mirrored = self.mirrored;
        l.bounds = self.bounds;
        l.scale_filter = self.scale_filter;
        l.blend = self.blend;
        l.deinterlace = self.deinterlace;
        l.transform()
    }
    fn rect(self, canvas: Rect) -> Rect {
        Rect::from_min_size(
            canvas.min + canvas.size() * Vec2::from(self.pos),
            canvas.size() * Vec2::from(self.size),
        )
    }
}
#[derive(Default)]
pub struct History {
    undo: Vec<Transform>,
    redo: Vec<Transform>,
    property_drag: Option<Transform>,
}
impl Layer {
    fn remember(&mut self, before: Transform) {
        if before == Transform::read(self) {
            return;
        }
        let h = &mut self.history;
        if h.undo.len() >= 100 {
            h.undo.remove(0);
        }
        h.undo.push(before);
        h.redo.clear();
    }
    pub fn record_inspector(&mut self, before: Transform, pressed: bool) {
        if pressed {
            if before != Transform::read(self) {
                self.history.property_drag.get_or_insert(before);
            }
        } else {
            let start = self.history.property_drag.take().unwrap_or(before);
            self.remember(start)
        }
    }
    fn restore_transform(&mut self, redo: bool) {
        if self.locked {
            return;
        }
        let now = Transform::read(self);
        let h = &mut self.history;
        let (from, to) = if redo {
            (&mut h.redo, &mut h.undo)
        } else {
            (&mut h.undo, &mut h.redo)
        };
        if let Some(past) = from.pop() {
            to.push(now);
            past.apply(self);
        }
    }
}
fn guides(ui: &Ui, canvas: Rect, g: &Guides) {
    let p = ui.painter().with_clip_rect(canvas);
    let white = Color32::from_white_alpha(104);
    if g.thirds {
        for d in [1. / 3., 2. / 3.] {
            p.vline(
                canvas.left() + d * canvas.width(),
                canvas.y_range(),
                (1., white),
            );
            p.hline(
                canvas.x_range(),
                canvas.top() + d * canvas.height(),
                (1., white),
            );
        }
    }
    if g.safe {
        for d in [0.05, 0.1] {
            p.rect_stroke(
                canvas.shrink2(canvas.size() * d),
                0,
                Stroke::new(1., white),
                StrokeKind::Inside,
            );
        }
    }
}

fn nearest(values: &[f32], targets: &[f32]) -> Option<(f32, f32)> {
    values
        .iter()
        .flat_map(|v| targets.iter().map(move |t| (t - v, *t)))
        .filter(|(d, _)| d.abs() <= 6.)
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}
fn resized(r: Rect, delta: Vec2, edge: [i8; 2], limit: Vec2, aspect: bool) -> Rect {
    let mut size = r.size();
    for axis in 0..2 {
        size[axis] = (size[axis] + delta[axis] * edge[axis] as f32)
            .clamp(limit[axis] * 0.01, limit[axis] * 4.);
    }
    if aspect && !edge.contains(&0) && r.width() > 0. && r.height() > 0. {
        let scale = size / r.size();
        let factor = if (scale.x - 1.).abs() > (scale.y - 1.).abs() {
            scale.x
        } else {
            scale.y
        };
        let range = limit / r.size();
        let min = range.max_elem() * 0.01;
        let max = range.min_elem() * 4.;
        if min <= max {
            size = r.size() * factor.clamp(min, max)
        }
    }
    let mut min = r.min;
    for axis in 0..2 {
        if edge[axis] < 0 {
            min[axis] = r.max[axis] - size[axis]
        }
    }
    Rect::from_min_size(min, size)
}
fn edit(ui: &mut Ui, canvas: Rect, layer: &mut Layer, targets: [Vec<f32>; 2]) {
    let geometry = Transform::read(layer);
    let rect = geometry.rect(canvas);
    let id = ui.id().with(("layer-geometry", layer.ptr() as usize));
    let painter = ui
        .painter()
        .with_clip_rect(canvas.expand(6.).intersect(ui.clip_rect()));
    let move_hit = ui
        .interact(rect.intersect(canvas), id.with("move"), Sense::drag())
        .on_hover_cursor(CursorIcon::Grab);
    let mut drag = move_hit;
    let mut edge = [0_i8, 0];
    painter.rect_stroke(rect, 0, Stroke::new(1.5, TEAL), StrokeKind::Outside);
    for sides in [
        [-1, -1],
        [1, -1],
        [-1, 1],
        [1, 1],
        [0, -1],
        [0, 1],
        [-1, 0],
        [1, 0],
    ] {
        let [x, y] = sides;
        if x == 0 && rect.width() < 36. || y == 0 && rect.height() < 36. {
            continue;
        }
        let at = rect.center() + rect.size() * vec2(x as f32, y as f32) * 0.5;
        if !canvas.expand(1.).contains(at) {
            continue;
        }
        let cursor = match (x, y) {
            (0, _) => CursorIcon::ResizeVertical,
            (_, 0) => CursorIcon::ResizeHorizontal,
            _ if x == y => CursorIcon::ResizeNwSe,
            _ => CursorIcon::ResizeNeSw,
        };
        let handle = Rect::from_center_size(at, vec2(13., 13.));
        let hit = ui
            .interact(handle, id.with(sides), Sense::drag())
            .on_hover_cursor(cursor);
        painter.rect_filled(
            handle.shrink(2.),
            2,
            if hit.hovered() || hit.dragged() {
                Color32::WHITE
            } else {
                TEAL
            },
        );
        if hit.dragged() || hit.drag_stopped() {
            drag = hit;
            edge = sides;
        }
    }
    if !drag.dragged() && !drag.drag_stopped() {
        return;
    }
    let key = id.with("original");
    if drag.drag_started() {
        ui.data_mut(|d| d.insert_temp(key, geometry));
    }
    let Some(start) = ui.data(|d| d.get_temp::<Transform>(key)) else {
        return;
    };
    let delta = ui.input(|i| {
        i.pointer
            .interact_pos()
            .zip(i.pointer.press_origin())
            .map(|(p, o)| p - o)
    });
    let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift));
    if let Some(mut delta) = delta {
        let original = start.rect(canvas);
        if !ctrl && (!shift || edge.contains(&0)) {
            for axis in 0..2 {
                let mut values = vec![];
                if edge == [0, 0] {
                    values.extend([
                        original.min[axis],
                        original.center()[axis],
                        original.max[axis],
                    ]);
                } else if edge[axis] != 0 {
                    values.push(if edge[axis] < 0 {
                        original.min[axis]
                    } else {
                        original.max[axis]
                    });
                }
                for v in &mut values {
                    *v += delta[axis];
                }
                if let Some((diff, line)) = nearest(&values, &targets[axis]) {
                    delta[axis] += diff;
                    if axis == 0 {
                        painter.vline(line, canvas.y_range(), (1., BLUE))
                    } else {
                        painter.hline(canvas.x_range(), line, (1., BLUE))
                    };
                }
            }
        }
        let next = if edge == [0, 0] {
            original.translate(delta)
        } else {
            resized(original, delta, edge, canvas.size(), shift)
        };
        layer.pos = ((next.min - canvas.min) / canvas.size()).into();
        layer.size = (next.size() / canvas.size()).into();
        for axis in 0..2 {
            layer.pos[axis] = layer.pos[axis].clamp(-layer.size[axis] + 0.01, 0.99)
        }
        layer.transform();
    }
    if drag.drag_stopped() {
        ui.data_mut(|d| d.remove::<Transform>(key));
        layer.remember(start);
    }
}
impl App {
    pub fn canvas_menu(&mut self, ui: &mut Ui) {
        let locked = self.p.guides.locked;
        ui.menu_button(if locked { "Bloqueado" } else { "Lienzo" }, |ui| {
            let g = &mut self.p.guides;
            ui.checkbox(&mut g.locked, "Bloquear edición en el monitor");
            ui.checkbox(&mut g.thirds, "Regla de tercios");
            ui.checkbox(&mut g.safe, "Márgenes seguros");
            ui.checkbox(&mut g.snap, "Ajustar a bordes");
            ui.checkbox(&mut g.center, "Ajustar al centro");
            ui.checkbox(&mut g.neighbors, "Alinear con otras fuentes");
            ui.separator();
            if let Some(l) = self
                .selected_layer()
                .filter(|l| l.video() && !l.locked && !locked)
            {
                if ui
                    .add_enabled(
                        !l.history.undo.is_empty(),
                        Button::new("Deshacer transformación  ·  Ctrl+Z"),
                    )
                    .clicked()
                {
                    l.restore_transform(false);
                    ui.close()
                }
                if ui
                    .add_enabled(
                        !l.history.redo.is_empty(),
                        Button::new("Rehacer transformación  ·  Ctrl+Y"),
                    )
                    .clicked()
                {
                    l.restore_transform(true);
                    ui.close()
                }
            }
            muted(ui, "Flechas para mover 1 px · Mayús para 10 px");
            muted(
                ui,
                "Ctrl evita el ajuste · Mayús mantiene la proporción al arrastrar una esquina",
            );
        });
    }
    pub fn canvas_editor(&mut self, ui: &mut Ui, area: Rect) {
        let g = &self.p.guides;
        if area.width() < 1. || area.height() < 1. {
            return;
        }
        guides(ui, area, g);
        if g.locked {
            return;
        }
        let Some(Selection::Layer(index)) = self.selection else {
            return;
        };
        let scene = &mut self.p.scenes[self.selected];
        let mut targets = [vec![], vec![]];
        for (axis, lines) in targets.iter_mut().enumerate() {
            if g.snap {
                lines.extend([area.min[axis], area.max[axis]]);
            }
            if g.center {
                lines.push(area.center()[axis]);
            }
            if g.neighbors {
                for (i, l) in scene.layers.iter().enumerate() {
                    if index == i || !l.visible || !l.video() || l.angle != 0. {
                        continue;
                    }
                    let b = Transform::read(l).rect(area);
                    if b.contains_rect(area) {
                        continue;
                    }
                    lines.extend([b.min[axis], b.center()[axis], b.max[axis]]);
                }
            }
        }
        if let Some(l) = scene
            .layers
            .get_mut(index)
            .filter(|l| l.visible && l.video() && !l.locked)
        {
            edit(ui, area, l, targets)
        }
    }
    pub fn canvas_keys(&mut self, ctx: &Context) {
        if self.p.guides.locked
            || self.rename.is_some()
            || self.projector
            || self.inspector.is_some()
        {
            return;
        }
        let Some(Selection::Layer(index)) = self.selection else {
            return;
        };
        let Some(l) = self.p.scenes[self.selected]
            .layers
            .get_mut(index)
            .filter(|l| l.visible && l.video() && !l.locked)
        else {
            return;
        };
        let (modifiers, z, y, xstep, ystep) = ctx.input(|i| {
            let d = |a, b| i.key_pressed(a) as i32 - i.key_pressed(b) as i32;
            (
                i.modifiers,
                i.key_pressed(Key::Z),
                i.key_pressed(Key::Y),
                d(Key::ArrowRight, Key::ArrowLeft),
                d(Key::ArrowDown, Key::ArrowUp),
            )
        });
        if modifiers.command && (z || y) {
            l.restore_transform(y || modifiers.shift);
            return;
        }
        if modifiers.command || modifiers.alt || (xstep == 0 && ystep == 0) {
            return;
        }
        let prev = Transform::read(l);
        let dims = self.p.settings.dimensions();
        for (a, step) in [xstep, ystep].into_iter().enumerate() {
            l.pos[a] = (l.pos[a]
                + step as f32 * if modifiers.shift { 10. } else { 1. } / dims[a].max(1) as f32)
                .clamp(-l.size[a] + 0.01, 0.99);
        }
        l.transform();
        l.remember(prev);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_keeps_opposite_corner_and_ratio() {
        let area = vec2(1000., 600.);
        let r = Rect::from_min_size(pos2(100., 120.), vec2(200., 100.));
        let n = resized(r, vec2(-50., -10.), [-1, -1], area, true);
        assert_eq!(n.max, r.max);
        assert_eq!(n.size(), vec2(250., 125.));
        assert_eq!(
            resized(r, vec2(999., 0.), [-1, 0], area, false).width(),
            10.
        );
        assert_eq!(nearest(&[50., 145.], &[100., 148.]), Some((3., 148.)));
        assert!(nearest(&[50.], &[57.]).is_none());
    }
    #[test]
    fn history_is_local_and_skips_serialization() {
        let mut layer = Layer::default();
        let before = Transform::read(&layer);
        layer.angle = 45.;
        layer.remember(before);
        layer.restore_transform(false);
        assert_eq!(layer.angle, 0.);
        layer.restore_transform(true);
        assert_eq!(layer.angle, 45.);
        let serialized = serde_json::to_value(&layer).unwrap();
        assert!(serialized.get("history").is_none());
    }
}
