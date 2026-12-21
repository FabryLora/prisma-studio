//! Monitor previews use small graphics surfaces, never encoders or audio outputs.
use crate::{app::App, scene::Scene, studio::Studio, ui::*};
use eframe::egui::*;
use std::time::{Duration, Instant};

const PER_PAGE: usize = 9;
pub struct Tile {
    scene_id: String,
    view: Studio,
    pub texture: Option<TextureHandle>,
    updated: Option<Instant>,
}
#[derive(Default)]
pub struct Multiview {
    page: usize,
    pub tiles: Vec<Tile>,
}
impl Multiview {
    pub fn refresh(
        &mut self,
        ctx: &Context,
        scenes: &[Scene],
        size: [usize; 2],
    ) -> Result<(), String> {
        if self.tiles.len() != scenes.len()
            || self
                .tiles
                .iter()
                .zip(scenes)
                .any(|(tile, scene)| tile.scene_id != scene.id || tile.view.pixels().size != size)
        {
            self.tiles.clear();
            for scene in scenes {
                self.tiles.push(Tile {
                    scene_id: scene.id.clone(),
                    view: Studio::new(scene.source(), size)?,
                    texture: None,
                    updated: None,
                });
            }
        }
        // The render callback skips occupied surfaces. Throttle GPU readbacks
        // by taking frames only as often as the thumbnails need updating.
        for tile in &mut self.tiles {
            if tile
                .updated
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(160))
            {
                texture(ctx, &tile.scene_id, tile.view.pixels(), &mut tile.texture);
                if tile.texture.is_some() {
                    tile.updated = Some(Instant::now())
                }
            }
        }
        Ok(())
    }
}
impl App {
    pub fn grid_panel(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        let mut grid = self.multiview.take().unwrap_or_default();
        let mut choice = None;
        let pages = self.p.scenes.len().div_ceil(PER_PAGE);
        grid.page = grid.page.min(pages - 1);
        let mut failure = None;
        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if pages > 1 {
                    if ui.add_enabled(grid.page > 0, Button::new("←")).clicked() {
                        grid.page -= 1
                    }
                    ui.label(format!("{} / {pages}", grid.page + 1));
                    if ui
                        .add_enabled(grid.page + 1 < pages, Button::new("→"))
                        .clicked()
                    {
                        grid.page += 1
                    }
                }
                if self.studio.is_some() {
                    muted(ui, "Clic para previsualizar");
                    if ui.button("Pasar a programa").clicked() {
                        self.take(false)
                    }
                    if ui.button("Corte").clicked() {
                        self.take(true)
                    }
                } else {
                    muted(ui, "Un clic cambia el programa.");
                    if ui.button("Activar modo estudio").clicked() {
                        self.toggle_studio()
                    }
                }
            });
            let offset = grid.page * PER_PAGE;
            let end = (offset + PER_PAGE).min(self.p.scenes.len());
            let scenes = &self.p.scenes[offset..end];
            let size = self.engine.pixels().size.map(|d| d / 3);
            if let Err(e) = grid.refresh(ctx, scenes, size) {
                failure = Some(e);
                return;
            }
            let cols = if scenes.len() <= 4 { 2 } else { 3 };
            let gap = ui.spacing().item_spacing.x;
            let w = ((ui.available_width() + gap) / cols as f32 - gap).floor();
            let h = (w * size[1] as f32 / size[0] as f32)
                .min((ui.available_height() - 90.).max(190.) / scenes.len().div_ceil(cols) as f32)
                .min(280.);
            for (row, chunk) in grid.tiles.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    for (col, tile) in chunk.iter().enumerate() {
                        let i = offset + row * cols + col;
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(w, h + 25.), Sense::click());
                        let (accent, tag) = if i == self.p.active {
                            (RED, "PGM")
                        } else if self.studio.is_some() && i == self.selected {
                            (TEAL, "PRE")
                        } else {
                            (MUTED, "")
                        };
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 3, BG);
                        display(ui, Rect::from_min_size(rect.min, vec2(w, h)), &tile.texture);
                        let color = if response.hovered() {
                            Color32::WHITE
                        } else {
                            accent
                        };
                        p.rect_stroke(
                            rect,
                            3,
                            Stroke::new(if tag.is_empty() { 1. } else { 2. }, color),
                            StrokeKind::Inside,
                        );
                        let y = rect.bottom() - 13.;
                        let label = Rect::from_min_max(
                            rect.min,
                            rect.max - vec2(if tag.is_empty() { 6. } else { 45. }, 0.),
                        );
                        p.with_clip_rect(label).text(
                            pos2(rect.left() + 8., y),
                            Align2::LEFT_CENTER,
                            &self.p.scenes[i].name,
                            FontId::proportional(14.),
                            TEXT,
                        );
                        p.text(
                            pos2(rect.right() - 8., y),
                            Align2::RIGHT_CENTER,
                            tag,
                            FontId::monospace(13.),
                            accent,
                        );
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            choice = Some(i)
                        }
                    }
                });
            }
        });
        if let Some(e) = failure {
            self.error(e);
            return;
        }
        if let Some(i) = choice {
            self.choose_scene(i)
        }
        self.multiview = Some(grid);
    }
}
