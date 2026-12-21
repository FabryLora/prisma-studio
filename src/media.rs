use crate::{app::App, ffi::api, scene::Layer, ui::*};
use eframe::egui::{Frame, *};

pub const ENDED: i32 = 6;
const PLAYING: i32 = 1;
const PAUSED: i32 = 4;

fn time(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

impl App {
    pub fn media_panel(&self, ui: &mut Ui) {
        let current = &self.p.scenes[self.p.active];
        ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
            let mut count=0;
            for (label,scene) in [("Programa",current),("Global",&self.p.global)]{
                for (i,l) in scene.layers.iter().enumerate().filter(|(_,l)|l.flags & 8192!=0 && !l.ptr().is_null()){
                    ui.push_id((label,i),|ui|{
                        Frame::new().fill(HEADER).corner_radius(6).inner_margin(8).show(ui,|ui|{
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_wrapped(|ui|{
                                ui.label(RichText::new(&l.name).font(bold(14.)));
                                muted(ui,label);
                            });
                            controls(ui,l);
                        });
                    });
                    count+=1;
                }
            }
            if count==0{
                ui.label(RichText::new("Sin archivos en programa").font(bold(15.)));
                muted(ui,"Agregá un video o audio a la escena en programa. También podés arrastrar un archivo al estudio.");
            }
        });
    }
}
pub fn controls(ui: &mut Ui, layer: &Layer) {
    let a = api();
    let p = layer.ptr();
    if p.is_null() {
        return;
    }
    let (state, total, position) = unsafe {
        (
            (a.obs_source_media_get_state)(p),
            (a.obs_source_media_get_duration)(p),
            (a.obs_source_media_get_time)(p),
        )
    };
    let label = match state {
        PLAYING => "En curso",
        2 | 3 => "Cargando",
        PAUSED => "En pausa",
        5 => "Detenido",
        ENDED => "Finalizado",
        7 => "Error",
        _ => "Inactivo",
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(if state == PLAYING { TEAL } else { MUTED }, label);
        if total > 0 {
            ui.label(
                RichText::new(format!("{} / {}", time(position), time(total)))
                    .monospace()
                    .size(12.),
            );
        }
    });
    if total > 0 {
        let mut pos = position.clamp(0, total);
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            if ui
                .add(Slider::new(&mut pos, 0..=total).show_value(false))
                .on_hover_text(time(pos))
                .changed()
            {
                unsafe { (a.obs_source_media_set_time)(p, pos) }
            }
        });
    }
    let gap = ui.spacing().item_spacing.x;
    let cols = if ui.available_width() > 223. { 3. } else { 1. };
    let size = vec2(((ui.available_width() + gap) / cols - gap).floor(), 28.);
    ui.horizontal_wrapped(|ui| unsafe {
        let text = match state {
            PLAYING => "Pausa",
            PAUSED => "Seguir",
            _ => "Iniciar",
        };
        if ui.add_sized(size, Button::new(text)).clicked() {
            if state == PLAYING || state == PAUSED {
                (a.obs_source_media_play_pause)(p, state == PLAYING)
            } else {
                (a.obs_source_media_restart)(p)
            }
        }
        if ui.add_sized(size, Button::new("Reiniciar")).clicked() {
            (a.obs_source_media_restart)(p)
        }
        if ui.add_sized(size, Button::new("Detener")).clicked() {
            (a.obs_source_media_stop)(p)
        }
    });
}
#[test]
fn media_times() {
    assert_eq!(time(-1), "00:00");
    assert_eq!(time(59999), "00:59");
    assert_eq!(time(3781000), "1:03:01");
}
