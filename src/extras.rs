use crate::{app::App, output::Kind, scene::Layer, ui::*};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
pub enum Trigger {
    #[default]
    Elapsed,
    Record,
    Stream,
    Ended,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub enabled: bool,
    when: Trigger,
    media: String,
    delay: u32,
    pub target: String,
    cut: bool,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            enabled: false,
            when: Trigger::Elapsed,
            media: String::new(),
            delay: 30,
            target: String::new(),
            cut: false,
        }
    }
}
#[derive(Default)]
pub struct Cues {
    scene: String,
    since: Option<Instant>,
    done: bool,
    armed: bool,
    motion_scene: String,
    reader: Reader,
}
#[derive(Default)]
struct Reader {
    scene: String,
    enabled: bool,
    running: bool,
    speed: f32,
    size: f32,
    offset: f32,
}
impl Reader {
    fn draw(&mut self, ui: &mut Ui, id: &str, text: &str) {
        if self.size == 0. {
            self.size = 25.;
            self.speed = 32.;
        }
        if self.scene != id {
            self.scene = id.into();
            self.running = false;
            self.offset = 0.
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if self.running { "Pausar" } else { "Reproducir" })
                .clicked()
            {
                self.running = !self.running
            }
            if ui.button("Inicio").clicked() {
                self.offset = 0.;
                self.running = false;
            }
            ui.add(
                DragValue::new(&mut self.speed)
                    .range(5.0..=180.0)
                    .suffix(" px/s"),
            );
            ui.add(
                DragValue::new(&mut self.size)
                    .range(16.0..=64.0)
                    .suffix(" pt"),
            );
        });
        if self.running {
            self.offset += self.speed * ui.input(|i| i.stable_dt.min(0.1));
            ui.ctx().request_repaint();
        }
        let height = ui.available_height();
        let view = ScrollArea::vertical()
            .id_salt(("read", id))
            .vertical_scroll_offset(self.offset)
            .show(ui, |ui| {
                ui.label(RichText::new(text).size(self.size).color(TEXT));
                ui.add_space(height * 0.55);
            });
        self.offset = view.state.offset.y;
        if self.offset + view.inner_rect.height() >= view.content_size.y - 0.5 {
            self.running = false;
        }
    }
}
impl Cues {
    fn due(&mut self, id: &str, matched: bool, delay: u32, now: Instant) -> bool {
        if !self.armed || !matched || self.scene != id {
            self.since = None;
            self.done = false;
            self.scene = id.into();
        }
        if !self.armed || !matched || self.done {
            return false;
        }
        let start = *self.since.get_or_insert(now);
        if now.duration_since(start) < Duration::from_secs(delay.into()) {
            return false;
        }
        self.done = true;
        true
    }
}
impl App {
    pub fn notes_panel(&mut self, ui: &mut Ui) {
        let s = &mut self.p.scenes[self.selected];
        ui.label(RichText::new(&s.name).font(bold(15.)));
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.cues.reader.enabled, false, "Editar");
            ui.selectable_value(&mut self.cues.reader.enabled, true, "Teleprónter");
        });
        if self.cues.reader.enabled {
            self.cues.reader.draw(ui, &s.id, &s.notes);
            return;
        }
        self.cues.reader.running = false;
        muted(ui, "Solo para vos · Fuera del programa");
        ScrollArea::vertical().id_salt(&s.id).show(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut s.notes)
                    .id_salt(("note", &s.id))
                    .desired_rows(14)
                    .desired_width(f32::INFINITY)
                    .hint_text("Guion, enlaces y recordatorios para esta escena…"),
            );
        });
    }
    pub fn rules_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui,|ui|{
            if ui.checkbox(&mut self.cues.armed,"Activar reglas de esta sesión").changed(){self.cues.since=None;self.cues.done=false}
            let active=self.p.active;
            let choices:Vec<_>=self.p.scenes.iter().enumerate().filter(|(i,_)|*i!=self.selected)
                .map(|(_,s)|(s.id.clone(),s.name.clone())).collect();
            let s=&mut self.p.scenes[self.selected];
            ui.separator();
            ui.label(RichText::new(&s.name).font(bold(15.)));
            let rule=&mut s.rule;
            let mut changed=ui.checkbox(&mut rule.enabled,"Cambiar de escena automáticamente").changed();
            ui.label("Cuando esta escena esté en programa");
            for (t,label) in [(Trigger::Elapsed,"Siempre"),(Trigger::Record,"Mientras se graba"),(Trigger::Stream,"Con un directo conectado"),(Trigger::Ended,"Al terminar un archivo multimedia")]{
                changed|=ui.radio_value(&mut rule.when,t,label).changed();
            }
            if rule.when==Trigger::Ended{
                let sources:Vec<_>=s.layers.iter().filter(|l|l.flags & 8192!=0).map(|l|&l.name).collect();
                if !sources.contains(&&rule.media){muted(ui,"Elegí un video o audio sin repetición.")}
                ComboBox::from_id_salt("media").selected_text(if rule.media.is_empty(){"Elegir fuente"}else{&rule.media}).width(ui.available_width()).show_ui(ui,|ui|{
                    for name in sources{changed|=ui.selectable_value(&mut rule.media,name.clone(),name).changed();}
                });
            }
            ui.horizontal_wrapped(|ui|{
                ui.label("Esperar");
                changed|=ui.add(DragValue::new(&mut rule.delay).range(if rule.when==Trigger::Ended{0..=86400}else{1..=86400}).suffix(" s")).changed();
            });
            ui.label("Ir a");
            let name=choices.iter().find(|(id,_)|*id==rule.target).map_or("Elegir escena",|(_,n)|n.as_str());
            ComboBox::from_id_salt("dest").selected_text(name).width(ui.available_width()).show_ui(ui,|ui|{
                for (id,name) in &choices{
                    changed|=ui.selectable_value(&mut rule.target,id.clone(),name).changed();
                }
            });
            changed|=ui.checkbox(&mut rule.cut,"Usar corte directo").changed();
            if changed && active==self.selected{self.cues.since=None;self.cues.done=false}
            if rule.enabled && !choices.iter().any(|(id,_)|*id==rule.target){ui.colored_label(RED,"Elegí una escena de destino.");}
            if let Some(t)=self.cues.since.filter(|_|self.cues.armed && active==self.selected && !self.cues.done){
                let remaining=u64::from(rule.delay).saturating_sub(t.elapsed().as_secs());
                ui.colored_label(TEAL,format!("Cambio en {remaining} s"));
            }
            ui.separator();
            muted(ui,"Se guarda una regla por escena. Al abrir el estudio las reglas quedan en pausa.");
            ui.strong("Movimiento de fuentes");
            muted(ui,"Elegí una fuente y abrí Editar → Transformar para guardar dos encuadres y animar el paso entre ambos.");
        });
    }
    pub fn run_cues(&mut self) {
        let active = &self.p.scenes[self.p.active].id;
        let entered = self.cues.motion_scene != *active;
        if entered {
            self.cues.motion_scene = active.clone();
        }
        for scene in &mut self.p.scenes {
            for l in &mut scene.layers {
                if entered && scene.id == self.cues.motion_scene && l.motion.on_enter {
                    l.play_motion()
                }
                l.advance_motion()
            }
        }
        let current = &self.p.scenes[self.p.active];
        let rule = &current.rule;
        let matched = rule.enabled
            && match rule.when {
                Trigger::Elapsed => true,
                Trigger::Ended => current.layers.iter().any(|l| {
                    l.name == rule.media
                        && l.visible
                        && l.flags & 8192 != 0
                        && !l.ptr().is_null()
                        && unsafe {
                            (crate::ffi::api().obs_source_media_get_state)(l.ptr())
                                == crate::media::ENDED
                        }
                }),
                Trigger::Record => self
                    .outputs
                    .list
                    .iter()
                    .any(|o| o.kind == Kind::Record && !o.stopping && !o.paused()),
                Trigger::Stream => self.outputs.list.iter().any(|o| {
                    o.kind == Kind::Stream && o.connected && !o.stopping && !o.reconnecting()
                }),
            };
        if self.confirm_exit || self.rename.is_some() || self.confirm_remove {
            return;
        }
        if self.cues.due(
            &current.id,
            matched,
            if rule.when == Trigger::Ended {
                rule.delay
            } else {
                rule.delay.max(1)
            },
            Instant::now(),
        ) {
            if let Some(next) = self
                .p
                .scenes
                .iter()
                .position(|s| s.id == rule.target && s.id != current.id)
            {
                self.program.take(
                    &self.p.scenes[next],
                    if rule.cut {
                        0
                    } else {
                        self.p.settings.duration
                    },
                );
                self.p.active = next;
                if self.studio.is_none() {
                    self.selected = next;
                    self.select(None)
                }
                self.inform(format!("Programa · {}", self.p.scenes[next].name));
            } else {
                self.error(format!("Revisá el destino de la regla de {}", current.name))
            }
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Pose {
    pos: [f32; 2],
    size: [f32; 2],
    angle: f32,
}
impl Pose {
    fn read(l: &Layer) -> Self {
        Self {
            pos: l.pos,
            size: l.size,
            angle: l.angle,
        }
    }
    fn between(self, to: Self, t: f32) -> Self {
        let t = t.clamp(0., 1.);
        let s = t;
        let pair = |a: [f32; 2], b: [f32; 2]| [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
        Self {
            pos: pair(self.pos, to.pos),
            size: pair(self.size, to.size),
            angle: self.angle + (to.angle - self.angle) * s,
        }
    }
}
#[derive(Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
enum Easing {
    #[default]
    Smooth,
    Linear,
    In,
    Out,
}
impl Easing {
    fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Smooth => t * t * (3. - 2. * t),
            Self::Linear => t,
            Self::In => t * t,
            Self::Out => 1. - (1. - t) * (1. - t),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    on_enter: bool,
    reverse: bool,
    easing: Easing,
    #[serde(skip)]
    returning: bool,
    points: [Option<Pose>; 2],
    ms: u32,
    #[serde(skip)]
    flight: Option<(Pose, Pose, Instant)>,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            points: [None, None],
            ms: 650,
            easing: Default::default(),
            on_enter: false,
            reverse: false,
            returning: false,
            flight: None,
        }
    }
}
impl Layer {
    pub fn motion_controls(&mut self, ui: &mut Ui) {
        if !self.video() {
            return;
        }
        ui.separator();
        ui.strong("Movimiento entre encuadres");
        ui.add_enabled_ui(!self.locked, |ui| {
            ui.horizontal(|ui| {
                ui.label("Duración");
                ui.add(
                    DragValue::new(&mut self.motion.ms)
                        .range(100..=30000)
                        .suffix(" ms")
                        .speed(10.),
                );
            });
            ui.horizontal_wrapped(|ui| {
                for (ease, label) in [
                    (Easing::Smooth, "Suave"),
                    (Easing::Linear, "Lineal"),
                    (Easing::In, "Acelerar"),
                    (Easing::Out, "Frenar"),
                ] {
                    ui.selectable_value(&mut self.motion.easing, ease, label);
                }
            });
            for (i, label) in ["A", "B"].into_iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([120., 28.], Button::new(format!("Guardar {label}")))
                        .on_hover_text("Guardar posición, tamaño y giro actuales")
                        .clicked()
                    {
                        self.motion.points[i] = Some(Pose::read(self))
                    }
                    if ui
                        .add_enabled(
                            self.motion.points[i].is_some(),
                            Button::new(format!("Mover a {label}")).min_size(vec2(120., 28.)),
                        )
                        .clicked()
                    {
                        self.motion.returning = false;
                        self.motion.flight = Some((
                            Pose::read(self),
                            self.motion.points[i].unwrap(),
                            Instant::now(),
                        ))
                    }
                });
            }
            let ready = self.motion.points.iter().all(Option::is_some);
            ui.add_enabled_ui(ready, |ui| {
                ui.checkbox(
                    &mut self.motion.on_enter,
                    "Animar A → B al entrar en programa",
                );
                ui.checkbox(&mut self.motion.reverse, "Volver a A al terminar");
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(ready, Button::new("Reproducir A → B"))
                    .clicked()
                {
                    self.play_motion()
                }
                if ui
                    .add_enabled(self.motion.flight.is_some(), Button::new("Detener"))
                    .clicked()
                {
                    self.motion.flight = None
                }
            });
        });
    }
    fn play_motion(&mut self) {
        if self.locked {
            return;
        }
        if let [Some(a), Some(b)] = self.motion.points {
            self.motion.returning = self.motion.reverse;
            self.motion.flight = Some((a, b, Instant::now()));
        }
    }
    fn advance_motion(&mut self) {
        let Some((start, end, at)) = self.motion.flight else {
            return;
        };
        if self.locked {
            self.motion.flight = None;
            return;
        }
        let t = at.elapsed().as_secs_f32() * 1000. / self.motion.ms.max(1) as f32;
        let pose = if t >= 1. {
            self.motion.flight = if std::mem::take(&mut self.motion.returning) {
                Some((end, start, Instant::now()))
            } else {
                None
            };
            end
        } else {
            start.between(end, self.motion.easing.sample(t))
        };
        self.pos = pose.pos;
        self.size = pose.size;
        self.angle = pose.angle;
        self.transform();
    }
}
#[cfg(test)]
pub fn media_and_studio(app: &mut App) {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("prisma-media-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("silencio.wav");
    let bytes = 48000u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(bytes + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend_from_slice(&48000u32.to_le_bytes());
    wav.extend_from_slice(&96000u32.to_le_bytes());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    wav.resize(44 + bytes as usize, 0);
    std::fs::write(&path, wav).unwrap();
    if app.studio.is_some() {
        app.toggle_studio()
    }
    app.choose_scene(0);
    app.take(true);
    app.toggle_studio();
    app.p.settings.swap_preview = true;
    app.choose_scene(1);
    app.take(true);
    assert_eq!((app.p.active, app.selected), (1, 0));
    app.toggle_studio();
    app.p.scenes[1].rule = Rule {
        enabled: true,
        when: Trigger::Ended,
        media: "Cortina".into(),
        delay: 0,
        target: app.p.scenes[2].id.clone(),
        cut: true,
    };
    app.cues.armed = true;
    app.p.scenes[1]
        .add(Layer::new(
            "ffmpeg_source",
            "Cortina",
            json!({"local_file":path,"is_local_file":true,"looping":false}),
        ))
        .unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(6) && app.p.active == 1 {
        app.run_cues();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(start.elapsed() >= Duration::from_millis(250));
    assert_eq!((app.p.active, app.selected), (2, 2));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_require_arming_and_continuous_condition() {
        let mut s = Cues::default();
        let now = Instant::now();
        let later = |n| now + Duration::from_secs(n);
        assert!(!s.due("a", true, 2, now));
        s.armed = true;
        assert!(!s.due("a", true, 2, later(1)));
        assert!(!s.due("a", false, 2, later(2)));
        assert!(!s.due("a", true, 2, later(3)));
        assert!(s.due("a", true, 2, later(5)));
        assert!(!s.due("a", true, 2, later(6)));
        assert!(!s.due("b", true, 2, later(7)));
        assert!(s.due("b", true, 2, later(9)));
    }
    #[test]
    fn layer_moves_and_retains_positions_without_restarting() {
        let mut l = Layer::default();
        let start = Pose::read(&l);
        let end = Pose {
            pos: [0.25, 0.75],
            size: [0.25, 0.25],
            angle: 15.,
        };
        l.motion.points = [Some(start), Some(end)];
        l.motion.flight = Some((start, end, Instant::now() - Duration::from_secs(1)));
        let restored: Layer = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(restored.motion.points[1], Some(end));
        assert!(restored.motion.flight.is_none());
        l.advance_motion();
        assert_eq!(Pose::read(&l), end);
        assert!(l.motion.flight.is_none());
    }
    #[test]
    fn motion_returns_and_respects_locks() {
        let mut l = Layer::default();
        let a = Pose::read(&l);
        let b = Pose { angle: 90., ..a };
        l.motion.points = [Some(a), Some(b)];
        l.motion.reverse = true;
        l.play_motion();
        for expected in [b, a] {
            l.motion.flight.as_mut().unwrap().2 = Instant::now() - Duration::from_secs(1);
            l.advance_motion();
            assert_eq!(Pose::read(&l), expected);
        }
        assert!(l.motion.flight.is_none());
        l.locked = true;
        l.play_motion();
        assert!(l.motion.flight.is_none());
        assert_eq!(Easing::In.sample(0.5), 0.25);
        assert_eq!(Easing::Out.sample(0.5), 0.75);
        assert_eq!(Easing::Smooth.sample(0.5), 0.5);
    }
    #[test]
    fn motion_clamps_and_interpolates() {
        let a = Pose {
            pos: [0., 0.],
            size: [1., 1.],
            angle: 0.,
        };
        let b = Pose {
            pos: [1., 1.],
            size: [0.5, 0.5],
            angle: 90.,
        };
        assert_eq!(a.between(b, -1.), a);
        assert_eq!(a.between(b, 0.5).size, [0.75, 0.75]);
        assert_eq!(a.between(b, 2.), b);
    }
}
