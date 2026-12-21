//! One auxiliary libobs video mix for all portrait outputs.
use crate::{config::Settings, ffi::*};

pub struct Portrait {
    view: Handle,
    scene: Handle,
    pub video: Ptr,
    item: Ptr,
    source: Ptr,
    scale: f32,
    pos: [f32; 2],
}

impl Settings {
    pub fn portrait_layout(&self) -> ([u32; 2], f32, [f32; 2]) {
        let [w, h] = self.dimensions().map(|v| v as f32);
        let height = if self.vertical_height == 1920 {
            1920
        } else {
            1280
        };
        let width = height * 9 / 16;
        let (x, y) = (width as f32, height as f32);
        let scale = if self.vertical_fit {
            (x / w).min(y / h)
        } else {
            (x / w).max(y / h)
        };
        let pos = [
            (x - w * scale) * self.vertical_focus.min(100) as f32 / 100.,
            (y - h * scale) * 0.5,
        ];
        ([width, height], scale, pos)
    }
}
impl Portrait {
    pub fn reframe(&mut self, settings: &Settings) {
        let (_, scale, pos) = settings.portrait_layout();
        self.scale = scale;
        self.pos = pos;
        unsafe {
            (api().obs_sceneitem_set_scale)(self.item, [scale; 2].as_ptr());
            (api().obs_sceneitem_set_pos)(self.item, pos.as_ptr());
        }
    }
    pub fn new(settings: &Settings) -> Result<Self, String> {
        let a = api();
        unsafe {
            let mut info = std::mem::MaybeUninit::<VideoInfo>::uninit();
            if !(a.obs_get_video_info)(info.as_mut_ptr()) {
                return Err("Falta el programa".into());
            }
            let mut info = info.assume_init();
            let ([w, h], scale, pos) = settings.portrait_layout();
            info.width = w;
            info.height = h;
            info.output_width = w;
            info.output_height = h;
            let view =
                Handle((a.obs_view_create)(), a.obs_view_destroy).checked("vista vertical")?;
            let scene = Handle(
                (a.obs_scene_create_private)(c"Prisma vertical".as_ptr()),
                a.obs_scene_release,
            )
            .checked("composición vertical")?;
            let mut result = Self {
                view,
                scene,
                video: NIL,
                source: NIL,
                item: NIL,
                scale,
                pos,
            };
            if !result.sync() {
                return Err("No se pudo encuadrar el programa".into());
            }
            (a.obs_view_set_source)(result.view.0, 0, (a.obs_scene_get_source)(result.scene.0));
            result.video = (a.obs_view_add2)(result.view.0, &mut info);
            if result.video.is_null() {
                return Err("Falló la salida vertical".into());
            }
            Ok(result)
        }
    }
    // A transition type change replaces channel zero, even during a broadcast.
    pub fn sync(&mut self) -> bool {
        let a = api();
        unsafe {
            let source = Handle((a.obs_get_output_source)(0), a.obs_source_release);
            if source.0.is_null() {
                return false;
            }
            if self.source == source.0 {
                return true;
            }
            let item = (a.obs_scene_add)(self.scene.0, source.0);
            if item.is_null() {
                return false;
            }
            (a.obs_sceneitem_set_scale)(item, [self.scale; 2].as_ptr());
            (a.obs_sceneitem_set_pos)(item, self.pos.as_ptr());
            if !self.item.is_null() {
                (a.obs_sceneitem_remove)(self.item)
            }
            self.item = item;
            self.source = source.0;
            true
        }
    }
}
impl Drop for Portrait {
    fn drop(&mut self) {
        unsafe {
            if !self.video.is_null() {
                (api().obs_view_remove)(self.view.0)
            }
            (api().obs_view_set_source)(self.view.0, 0, NIL);
        }
    }
}

impl crate::app::App {
    pub fn vertical_panel(&mut self, ui: &mut eframe::egui::Ui) {
        use crate::ui::{MUTED, RED, TEAL};
        use eframe::egui::*;
        let s = &mut self.p.settings;
        let native = s.aspect == crate::config::Aspect::Portrait;
        let ([w, h], scale, pos) = if native {
            (s.dimensions(), 1., [0., 0.])
        } else {
            s.portrait_layout()
        };
        let sending = self.outputs.list.iter().any(|o| {
            o.kind == crate::output::Kind::Stream && (native || o.vertical) && o.connected
        });
        let guides = ui.id().with("safe-portrait");
        let mut safe = ui.data(|d| d.get_temp::<bool>(guides)).unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                if sending { RED } else { TEAL },
                if sending { "● EN VIVO" } else { "9:16" },
            );
            ui.label(RichText::new(format!("{w} × {h}")).color(MUTED));
            if ui
                .checkbox(&mut safe, "Guías")
                .on_hover_text("Márgenes y tercios, solo en el monitor")
                .changed()
            {
                ui.data_mut(|d| d.insert_temp(guides, safe));
            }
        });
        let reserve = if native { 42. } else { 110. };
        let size = vec2(w as f32, h as f32);
        let (area, _) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - reserve).max(60.),
            ),
            Sense::hover(),
        );
        let zoom = (area.width() / size.x).min(area.height() / size.y);
        let canvas = Rect::from_center_size(area.center(), size * zoom);
        let source = vec2(s.dimensions()[0] as f32, s.dimensions()[1] as f32) * scale;
        let painter = ui.painter_at(canvas);
        painter.rect_filled(canvas, 0, Color32::BLACK);
        if let Some(texture) = &self.live {
            painter.image(
                texture.id(),
                Rect::from_min_size(canvas.min + vec2(pos[0], pos[1]) * zoom, source * zoom),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        if safe {
            let stroke = Stroke::new(1., Color32::from_white_alpha(125));
            painter.rect_stroke(
                canvas.shrink2(canvas.size() * 0.1),
                0,
                stroke,
                StrokeKind::Inside,
            );
            for i in [1. / 3., 2. / 3.] {
                painter.vline(canvas.left() + i * canvas.width(), canvas.y_range(), stroke);
                painter.hline(canvas.x_range(), canvas.top() + i * canvas.height(), stroke);
            }
        }
        let old = (s.vertical_fit, s.vertical_focus);
        if !native {
            ui.add_enabled_ui(self.config.is_none(), |ui| {
                if !s.vertical_fit && source.x > size.x {
                    let drag = ui
                        .interact(canvas, ui.id().with("reframe"), Sense::drag())
                        .on_hover_cursor(CursorIcon::Grab);
                    if drag.dragged() {
                        let delta = drag.drag_delta().x / ((source.x - size.x) * zoom) * 100.;
                        s.vertical_focus =
                            (s.vertical_focus as f32 - delta).round().clamp(0., 100.) as u32;
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut s.vertical_fit, false, "Rellenar");
                    ui.selectable_value(&mut s.vertical_fit, true, "Ajustar");
                    if ui.small_button("Centrar").clicked() {
                        s.vertical_focus = 50;
                    }
                });
                ui.add_enabled(
                    !s.vertical_fit,
                    Slider::new(&mut s.vertical_focus, 0..=100)
                        .text("Encuadre")
                        .suffix("%"),
                );
            });
            if old != (s.vertical_fit, s.vertical_focus) {
                self.outputs.reframe(s);
            }
        }
        if ui.button("Configurar destinos").clicked() {
            self.open_settings(crate::app::Tab::Destinations)
        }
    }
}

#[test]
fn portrait_fits_or_crops_without_stretching() {
    let mut s = Settings::default();
    let (size, scale, pos) = s.portrait_layout();
    assert_eq!(size, [720, 1280]);
    assert!(pos[0] < 0. && pos[1].abs() < 0.01);
    assert!((scale * 1920. + pos[0] * 2. - 720.).abs() < 0.01);
    s.vertical_fit = true;
    let (_, _, pos) = s.portrait_layout();
    assert_eq!(pos, [0., 437.5]);
}
