//! Split tree in the main viewport. Detached docks are native windows.
//! Only identifiers and geometry live here. Media stays owned by App.
use crate::{app::App, ui::*};
use eframe::egui::{Frame, *};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub enum Pane {
    Program,
    Scenes,
    Sources,
    Mixer,
    Chat,
    Channels,
    Media,
    Controls,
    Outputs,
    Notes,
    Rules,
    Grid,
    Web1,
    Web2,
    Portrait,
}
use Pane::*;
const ALL: [Pane; 15] = [
    Program, Scenes, Sources, Mixer, Chat, Controls, Outputs, Notes, Rules, Grid, Web1, Web2,
    Channels, Media, Portrait,
];
impl Pane {
    fn name(self) -> &'static str {
        match self {
            Program => "Monitor",
            Scenes => "Escenas",
            Sources => "Fuentes",
            Mixer => "Mezclador de audio",
            Chat => "Chat combinado",
            Channels => "Canales",
            Media => "Multimedia",
            Controls => "Controles",
            Outputs => "Salidas",
            Notes => "Notas de escena",
            Rules => "Automatización",
            Grid => "Vista múltiple",
            Web1 => "Panel web 1",
            Web2 => "Panel web 2",
            Portrait => "Monitor vertical",
        }
    }
    fn size(self) -> [f32; 2] {
        match self {
            Program | Grid => [820., 540.],
            Mixer => [580., 360.],
            Chat => [345., 595.],
            Portrait => [365., 715.],
            Channels => [384., 660.],
            Scenes | Sources | Controls => [350., 400.],
            _ => [460., 440.],
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
enum Node {
    #[default]
    Empty,
    Stack(Vec<Pane>, Pane),
    Split {
        across: bool,
        ratio: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
enum Side {
    Left,
    Right,
    Above,
    Below,
    Tab,
}
use Side::*;
impl Node {
    fn leaf(p: Pane) -> Self {
        Self::Stack(vec![p], p)
    }
    fn split(across: bool, ratio: f32, a: Self, b: Self) -> Self {
        Self::Split {
            across,
            ratio,
            first: Box::new(a),
            second: Box::new(b),
        }
    }
    fn find(&mut self, p: Pane) -> Option<&mut Node> {
        match self {
            Self::Split { first, second, .. } => first.find(p).or_else(|| second.find(p)),
            Self::Stack(v, _) if v.contains(&p) => Some(self),
            _ => None,
        }
    }
    fn members(&self) -> Vec<Pane> {
        match self {
            Self::Empty => Vec::new(),
            Self::Stack(v, _) => v.clone(),
            Self::Split { first, second, .. } => {
                let mut v = first.members();
                v.extend(second.members());
                v
            }
        }
    }
    fn location(&self, p: Pane) -> Option<(Vec<Pane>, Side, f32)> {
        match self {
            Self::Stack(v, _) if v.contains(&p) && v.len() > 1 => {
                Some((v.iter().copied().filter(|q| *q != p).collect(), Tab, 0.5))
            }
            Self::Split {
                across,
                ratio,
                first,
                second,
            } => {
                if matches!(&**first,Self::Stack(v,_) if v==&[p]) {
                    Some((second.members(), if *across { Left } else { Above }, *ratio))
                } else if matches!(&**second,Self::Stack(v,_) if v==&[p]) {
                    Some((first.members(), if *across { Right } else { Below }, *ratio))
                } else {
                    first.location(p).or_else(|| second.location(p))
                }
            }
            _ => None,
        }
    }
    fn group(&mut self, ids: &[Pane]) -> Option<&mut Self> {
        let members = self.members();
        if !members.is_empty() && members.iter().all(|p| ids.contains(p)) {
            return Some(self);
        }
        match self {
            Self::Split { first, second, .. } => first.group(ids).or_else(|| second.group(ids)),
            Self::Stack(v, _) if v.iter().any(|p| ids.contains(p)) => Some(self),
            _ => None,
        }
    }
    fn check(&self, seen: &mut HashSet<Pane>) -> bool {
        match self {
            Self::Empty => true,
            Self::Stack(v, p) => v.contains(p) && v.iter().all(|t| seen.insert(*t)),
            Self::Split {
                first,
                second,
                ratio,
                ..
            } => {
                (0.0..1.0).contains(ratio)
                    && !matches!(**first, Self::Empty)
                    && !matches!(**second, Self::Empty)
                    && first.check(seen)
                    && second.check(seen)
            }
        }
    }
    fn remove(&mut self, p: Pane) {
        match self {
            Self::Empty => {}
            Self::Stack(v, active) => {
                v.retain(|t| *t != p);
                if v.is_empty() {
                    *self = Self::Empty
                } else if *active == p {
                    *active = v[0]
                }
            }
            Self::Split { first, second, .. } => {
                first.remove(p);
                second.remove(p);
                if matches!(**first, Self::Empty) {
                    *self = std::mem::take(second)
                } else if matches!(**second, Self::Empty) {
                    *self = std::mem::take(first)
                }
            }
        }
    }
    fn insert(&mut self, p: Pane, side: Side) {
        if matches!(self, Self::Empty) {
            *self = Self::leaf(p);
            return;
        }
        if let (Tab, Self::Stack(v, active)) = (side, &mut *self) {
            v.push(p);
            *active = p;
            return;
        }
        let (a, b) = if matches!(side, Left | Above) {
            (Self::leaf(p), std::mem::take(self))
        } else {
            (std::mem::take(self), Self::leaf(p))
        };
        let ratio = if p == Portrait && side == Right {
            0.72
        } else {
            0.5
        };
        *self = Self::split(matches!(side, Left | Right | Tab), ratio, a, b)
    }
    fn min_size(&self) -> Vec2 {
        match self {
            Self::Split {
                across,
                first,
                second,
                ..
            } => {
                let a = first.min_size();
                let b = second.min_size();
                if *across {
                    vec2(a.x + b.x + 6., a.y.max(b.y))
                } else {
                    vec2(a.x.max(b.x), a.y + b.y + 6.)
                }
            }
            Self::Stack(_, Program) => vec2(345., 200.),
            Self::Stack(_, Mixer) => vec2(237., 150.),
            Self::Stack(_, Chat) => vec2(205., 160.),
            Self::Stack(_, Controls) => vec2(168., 142.),
            _ => vec2(170., 144.),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Pop {
    pane: Pane,
    pos: [f32; 2],
    size: [f32; 2],
    #[serde(skip)]
    initial: Option<([f32; 2], [f32; 2])>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct LayoutState {
    root: Node,
    floating: Vec<Pop>,
    #[serde(default)]
    homes: std::collections::HashMap<Pane, (Vec<Pane>, Side, f32)>,
    locked: bool,
    pub list: bool,
}
impl Default for LayoutState {
    fn default() -> Self {
        let n = Node::leaf;
        let bottom = Node::split(
            true,
            0.258,
            n(Scenes),
            Node::split(
                true,
                0.28,
                n(Sources),
                Node::split(true, 0.695, n(Mixer), n(Controls)),
            ),
        );
        Self {
            root: Node::split(
                false,
                0.61,
                Node::split(true, 0.765, n(Program), n(Chat)),
                bottom,
            ),
            floating: vec![],
            homes: Default::default(),
            locked: false,
            list: false,
        }
    }
}
impl LayoutState {
    fn valid(&self) -> bool {
        let mut seen = HashSet::new();
        self.root.check(&mut seen)
            && self
                .floating
                .iter()
                .all(|p| seen.insert(p.pane) && p.size.iter().all(|n| *n >= 100. && *n <= 32000.))
    }
    fn remove(&mut self, p: Pane) {
        if let Some(home) = self.root.location(p) {
            self.homes.insert(p, home);
        }
        self.root.remove(p);
        self.floating.retain(|f| f.pane != p);
    }
    fn detach(&mut self, p: Pane, pos: Pos2) {
        self.remove(p);
        self.floating.push(Pop {
            pane: p,
            pos: pos.into(),
            size: p.size(),
            initial: None,
        });
    }
    fn dock(&mut self, p: Pane, target: Pane, side: Side) {
        if p == target && self.root.find(p).is_some() {
            return;
        }
        self.remove(p);
        self.homes.remove(&p);
        if let Some(slot) = self.root.find(target) {
            slot.insert(p, side)
        } else {
            self.root.insert(p, Right)
        }
    }
    pub fn show(&mut self, p: Pane) {
        if let Some(Node::Stack(_, active)) = self.root.find(p) {
            *active = p;
            return;
        }
        self.remove(p);
        if let Some((ids, side, fraction)) = self.homes.remove(&p) {
            if let Some(node) = self.root.group(&ids) {
                node.insert(p, side);
                if let Node::Split { ratio, .. } = node {
                    *ratio = fraction
                }
                return;
            }
        }
        let dest = match p {
            Scenes => (Sources, Left),
            Sources => (Scenes, Right),
            Mixer => (Controls, Left),
            Controls => (Mixer, Right),
            Chat => (Program, Right),
            Program => (Chat, Left),
            Grid => (Program, Tab),
            Portrait => (Program, Right),
            Notes => (Chat, Tab),
            Rules => (Chat, Tab),
            Outputs | Web1 | Web2 | Channels | Media => (Chat, Tab),
        };
        self.dock(p, dest.0, dest.1)
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Workspace {
    pub current: LayoutState,
    saved: Option<LayoutState>,
    #[serde(skip)]
    dragging: Option<Pane>,
    #[serde(skip)]
    last: Vec<u8>,
}
impl Workspace {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path.with_file_name("Paneles.json"))
            .ok()
            .and_then(|data| serde_json::from_slice::<Self>(&data).ok())
            .filter(|s| s.current.valid() && s.saved.as_ref().is_none_or(LayoutState::valid))
            .unwrap_or_default()
    }
    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec(self)?;
        if self.last != data {
            let tmp = path.with_file_name("Paneles.tmp");
            std::fs::write(&tmp, &data)?;
            std::fs::rename(tmp, path.with_file_name("Paneles.json"))?;
            self.last = data;
        }
        Ok(())
    }
    pub fn toggle(&mut self, p: Pane) {
        if matches!(self.current.root.find(p),Some(Node::Stack(_,a)) if *a==p)
            || self.current.floating.iter().any(|f| f.pane == p)
        {
            self.current.remove(p)
        } else {
            self.current.show(p)
        }
    }
    pub fn menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Paneles", |ui| {
            ui.set_min_width(224.);
            ui.checkbox(&mut self.current.locked, "Bloquear distribución");
            ui.separator();
            for p in ALL {
                let mut visible = self.current.root.find(p).is_some()
                    || self.current.floating.iter().any(|f| f.pane == p);
                if ui.checkbox(&mut visible, p.name()).changed() {
                    if visible {
                        self.current.show(p)
                    } else {
                        self.current.remove(p)
                    }
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Acoplar ventanas sueltas").clicked() {
                for f in std::mem::take(&mut self.current.floating) {
                    self.current.show(f.pane)
                }
                ui.close()
            }
            if ui.button("Guardar mi distribución").clicked() {
                self.saved = Some(self.current.clone());
                ui.close()
            }
            if ui
                .add_enabled(self.saved.is_some(), Button::new("Cargar mi distribución"))
                .clicked()
            {
                self.current = self.saved.clone().unwrap();
                ui.close()
            }
            if ui.button("Restablecer paneles").clicked() {
                self.current = Default::default();
                ui.close()
            }
        });
    }
}
enum Cmd {
    Hide(Pane),
    Float(Pane, Pos2),
    Return(Pane),
    Dock(Pane, Pane, Side),
    Reset,
}
#[derive(Default)]
struct Paint {
    boxes: Vec<(Pane, Rect)>,
    command: Option<Cmd>,
    dragging: Option<Pane>,
    locked: bool,
    list: bool,
    released: bool,
    origin: Pos2,
}

fn target_side(r: Rect, pos: Pos2) -> (Side, Rect) {
    let p = (pos - r.min) / r.size();
    let mut result = (Tab, r);
    let mut best = 0.26;
    for (d, side, half) in [
        (p.x, Left, r.split_left_right_at_fraction(0.5).0),
        (1. - p.x, Right, r.split_left_right_at_fraction(0.5).1),
        (p.y, Above, r.split_top_bottom_at_fraction(0.5).0),
        (1. - p.y, Below, r.split_top_bottom_at_fraction(0.5).1),
    ] {
        if d < best {
            best = d;
            result = (side, half)
        }
    }
    result
}
impl Paint {
    fn draw(&mut self, app: &mut App, ui: &mut Ui, rect: Rect, node: &mut Node, id: Id) {
        match node {
            Node::Empty => {
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.centered_and_justified(|ui| {
                        if ui.button("Restablecer paneles").clicked() {
                            self.command = Some(Cmd::Reset)
                        }
                    });
                });
            }
            Node::Split {
                across,
                ratio,
                first,
                second,
            } => {
                let axis = usize::from(!*across);
                let total = rect.size()[axis].max(1.);
                let mut min = (first.min_size()[axis] + 3.) / total;
                let mut max = 1. - (second.min_size()[axis] + 3.) / total;
                if min > max {
                    min = 0.12;
                    max = 0.88
                }
                let mut a = rect;
                let mut b = rect;
                let mut gap = rect;
                let v = (rect.min[axis] + total * ratio.clamp(min, max)).round();
                a.max[axis] = v - 3.;
                b.min[axis] = v + 3.;
                gap.min[axis] = v - 3.;
                gap.max[axis] = v + 3.;
                if !self.locked {
                    let r = ui
                        .interact(gap, id.with("split"), Sense::click_and_drag())
                        .on_hover_cursor(if *across {
                            CursorIcon::ResizeHorizontal
                        } else {
                            CursorIcon::ResizeVertical
                        });
                    if r.hovered() || r.dragged() {
                        ui.painter().rect_filled(gap.shrink(1.), 2, TEAL);
                    }
                    if r.double_clicked() {
                        *ratio = 0.5
                    }
                    if r.dragged() {
                        if let Some(p) = r.interact_pointer_pos() {
                            *ratio = ((p[axis] - rect.min[axis]) / total).clamp(min, max)
                        }
                    }
                }
                self.draw(app, ui, a, first, id.with(0));
                self.draw(app, ui, b, second, id.with(1))
            }
            Node::Stack(v, active) => {
                self.boxes.push((*active, rect));
                self.draw_pane(app, ui, rect, v, active, false);
            }
        }
    }
    fn draw_pane(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        rect: Rect,
        tabs: &[Pane],
        active: &mut Pane,
        floating: bool,
    ) {
        if rect.width() < 20. || rect.height() < 40. {
            return;
        }
        let id = ui.id().with(("dock", tabs[0]));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6, PANEL);
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), 33.));
        painter.rect_filled(
            head,
            CornerRadius {
                nw: 6,
                ne: 6,
                ..Default::default()
            },
            HEADER,
        );
        painter.hline(head.x_range(), head.bottom(), Stroke::new(1., LINE));
        let mut end = head.right() - 3.;
        let mut tool = |label: &str, hint: &str| -> bool {
            let b = Rect::from_center_size(pos2(end - 13., head.center().y), vec2(25., 25.));
            end -= 27.;
            let r = ui
                .interact(b, id.with(hint), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(hint);
            if r.hovered() {
                painter.rect_filled(b, 4, SURFACE);
            }
            painter.text(
                b.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(16.),
                if r.hovered() { TEAL } else { MUTED },
            );
            r.clicked()
        };
        if !self.locked {
            if tool("×", "Ocultar panel") {
                self.command = Some(Cmd::Hide(*active))
            }
            if floating {
                if tool("↙", "Volver al estudio") {
                    self.command = Some(Cmd::Return(*active))
                }
            } else if tool("↗", "Separar en una ventana") {
                self.command = Some(Cmd::Float(
                    *active,
                    self.origin + head.min.to_vec2() + vec2(25., 5.),
                ))
            }
        }
        if *active == Scenes
            && tool(
                if self.list { "▦" } else { "☰" },
                "Cambiar entre grilla y lista",
            )
        {
            self.list = !self.list
        }
        let avail = (end - head.left()).max(12.);
        let overflow = tabs.len() > 1 && avail / (tabs.len() as f32) < 88.;
        if overflow {
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        pos2(end - 32., head.top() + 2.),
                        vec2(30., 29.),
                    ))
                    .id_salt(id),
                |ui| {
                    ui.menu_button("▾", |ui| {
                        for p in tabs {
                            if ui.selectable_value(active, *p, p.name()).clicked() {
                                ui.close()
                            }
                        }
                    });
                },
            );
        }
        let width = if overflow {
            (avail - 33.).max(12.)
        } else {
            avail / tabs.len() as f32
        };
        let mut x = head.left();
        for &p in tabs {
            if overflow && p != *active {
                continue;
            }
            let area = Rect::from_min_size(pos2(x, head.top()), vec2(width, head.height()));
            let r = ui.interact(
                area,
                id.with(p),
                if self.locked {
                    Sense::click()
                } else {
                    Sense::click_and_drag()
                },
            );
            if r.clicked() {
                *active = p
            }
            if !self.locked {
                if r.drag_started() {
                    self.dragging = Some(p)
                }
                if r.drag_stopped() {
                    self.released = true
                }
                if r.double_clicked() {
                    self.command = Some(if floating {
                        Cmd::Return(p)
                    } else {
                        Cmd::Float(p, self.origin + head.min.to_vec2())
                    })
                }
                r.on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text(format!("{} · Arrastrá para acoplar o separar", p.name()));
            }
            let pen = painter.with_clip_rect(area.shrink(2.));
            if tabs.len() > 1 && *active == p {
                pen.hline(area.x_range(), area.bottom() - 2., Stroke::new(2., TEAL));
            }
            if !self.locked {
                for dx in [8., 12.] {
                    for dy in [-4., 0., 4.] {
                        pen.circle_filled(
                            pos2(x + dx, head.center().y + dy),
                            1.,
                            Color32::from_rgb(100, 114, 141),
                        );
                    }
                }
            }
            let label = if p == Mixer && width < 158. {
                "Mezclador"
            } else if p == Chat && width < 142. {
                "Chat"
            } else {
                p.name()
            };
            pen.text(
                pos2(x + if self.locked { 10. } else { 21. }, head.center().y),
                Align2::LEFT_CENTER,
                label,
                bold(13.5),
                if *active == p { TEXT } else { MUTED },
            );
            x += width;
        }
        let body = Rect::from_min_max(pos2(rect.left(), head.bottom() + 1.), rect.max).shrink(7.);
        if body.is_positive() {
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(body)
                    .id_salt(("body", *active))
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(body.intersect(ui.clip_rect()));
                    ui.spacing_mut().item_spacing = vec2(5., 5.);
                    match *active {
                        Program => app.monitor_panel(ui),
                        Portrait => app.vertical_panel(ui),
                        Chat => app.chat_panel(ui),
                        Channels => app.channels_panel(ui),
                        Media => app.media_panel(ui),
                        Mixer => app.mixer_panel(ui),
                        Scenes => app.scene_panel(ui, self.list),
                        Sources => app.source_panel(ui),
                        Controls => app.controls_panel(ui),
                        Outputs => app.output_panel(ui),
                        Notes => app.notes_panel(ui),
                        Rules => app.rules_panel(ui),
                        Grid => app.grid_panel(ui),
                        Web1 => app.web_panel(ui, 0),
                        Web2 => app.web_panel(ui, 1),
                    }
                },
            );
        }
        painter.rect_stroke(rect, 6, Stroke::new(1., LINE), StrokeKind::Inside);
    }
    fn drop_zone(&mut self, ctx: &Context) {
        let Some(pane) = self.dragging else { return };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dragging = None;
            return;
        }
        let mut point = windows_sys::Win32::Foundation::POINT::default();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point);
        }
        let screen = pos2(point.x as f32, point.y as f32) / ctx.pixels_per_point();
        let cursor = if self.boxes.iter().any(|(p, _)| *p == pane) {
            ctx.input(|i| i.pointer.interact_pos())
                .unwrap_or(screen - self.origin.to_vec2())
        } else {
            screen - self.origin.to_vec2()
        };
        let screen = self.origin + cursor.to_vec2();
        let target = self
            .boxes
            .iter()
            .find(|(_, r)| r.expand(3.).contains(cursor));
        if let Some((p, r)) = target {
            if *p != pane {
                let (side, area) = target_side(*r, cursor);
                let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("drop")));
                painter.rect(
                    area.shrink(3.),
                    6,
                    Color32::from_rgba_unmultiplied(38, 203, 179, 62),
                    Stroke::new(2., TEAL),
                    StrokeKind::Inside,
                );
                let tip = if side == Tab {
                    "Agrupar en pestañas"
                } else {
                    "Acoplar aquí"
                };
                let b = Rect::from_center_size(area.center(), vec2(158., 30.));
                painter.rect_filled(b, 6, BG);
                painter.text(b.center(), Align2::CENTER_CENTER, tip, bold(13.), TEAL);
                if self.released {
                    self.command = Some(Cmd::Dock(pane, *p, side))
                }
            }
        } else if self.released {
            self.command = Some(Cmd::Float(pane, screen - vec2(90., 16.)))
        }
        if self.released {
            self.dragging = None
        }
        ctx.request_repaint();
    }
}

impl App {
    pub fn docks(&mut self, ctx: &Context) {
        if self.open_notes {
            self.desk.current.show(Notes);
            self.open_notes = false
        }
        if self.open_rules {
            self.desk.current.show(Rules);
            self.open_rules = false
        }
        let mut desk = std::mem::take(&mut self.desk);
        let layout = &mut desk.current;
        if self.show_outputs {
            if !layout.floating.iter().any(|f| f.pane == Outputs) {
                layout.show(Outputs)
            }
            self.show_outputs = false;
        }
        let mut paint = Paint {
            origin: ctx.input(|i| i.viewport().inner_rect.map(|r| r.min).unwrap_or_default()),
            locked: layout.locked,
            list: layout.list,
            dragging: desk.dragging,
            ..Default::default()
        };
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(6))
            .show(ctx, |ui| {
                paint.draw(self, ui, ui.max_rect(), &mut layout.root, Id::new("tree"));
            });
        for pop in &mut layout.floating {
            let p = pop.pane;
            let (pos, size) = *pop.initial.get_or_insert((pop.pos, pop.size));
            let id = ViewportId::from_hash_of(("prisma", p));
            ctx.show_viewport_immediate(
                id,
                ViewportBuilder::default()
                    .with_title(format!("{} · Prisma Studio", p.name()))
                    .with_position(pos)
                    .with_inner_size(size)
                    .with_min_inner_size([225., 170.]),
                |child, _| {
                    child.input(|i| {
                        let v = i.viewport();
                        if v.close_requested() {
                            paint.command = Some(Cmd::Return(p))
                        }
                        if !v.minimized.unwrap_or(false) && !v.maximized.unwrap_or(false) {
                            if let Some(rect) = v.outer_rect {
                                pop.pos = rect.min.into()
                            }
                            if let Some(rect) = v.inner_rect {
                                if rect.is_positive() {
                                    pop.size = rect.size().into()
                                }
                            }
                        }
                    });
                    CentralPanel::default()
                        .frame(Frame::new().fill(BG))
                        .show(child, |ui| {
                            let mut active = p;
                            paint.draw_pane(self, ui, ui.max_rect(), &[p], &mut active, true)
                        });
                },
            );
        }
        paint.drop_zone(ctx);
        layout.list = paint.list;
        desk.dragging = paint.dragging;
        match paint.command {
            Some(Cmd::Float(p, pt)) => layout.detach(p, pt),
            Some(Cmd::Dock(p, target, side)) => layout.dock(p, target, side),
            Some(Cmd::Return(p)) => layout.show(p),
            Some(Cmd::Hide(p)) => layout.remove(p),
            Some(Cmd::Reset) => *layout = LayoutState::default(),
            None => (),
        }
        if !matches!(layout.root.find(Grid), Some(Node::Stack(_, Grid)))
            && !layout.floating.iter().any(|f| f.pane == Grid)
        {
            self.multiview = None
        }
        if !matches!(layout.root.find(Scenes), Some(Node::Stack(_, Scenes)))
            && !layout.floating.iter().any(|f| f.pane == Scenes)
        {
            self.thumbs = Default::default()
        }
        for (index, p) in [Web1, Web2].iter().enumerate() {
            if layout.root.find(*p).is_none() && !layout.floating.iter().any(|f| f.pane == *p) {
                self.web[index] = Default::default()
            }
        }
        self.desk = desk;
    }
    pub fn verify_test_layout(&mut self) {
        let layout = &mut self.desk.current;
        assert!(layout.valid());
        if std::env::args().any(|s| s == "--canvas-drag") {
            let l = &self.p.scenes[0].layers[1];
            assert!((l.pos[1] - 0.41).abs() < 0.002, "Posición {:?}", l.pos);
        }
        if std::env::args().any(|s| s == "--layer-drag") {
            assert_eq!(self.p.scenes[0].layers[0].name, "Título")
        }
        if std::env::args().any(|s| s == "--scene-drag") {
            assert_eq!(self.p.active, 3);
            assert_eq!(self.selected, 3);
            assert_eq!(self.p.scenes[3].name, "Inicio")
        }
        if std::env::args().any(|s| s == "--tool") {
            assert!(
                matches!(self.config, Some((crate::app::Tab::General, _))),
                "Falta el modal de Ajustes"
            );
        }
        if std::env::args().any(|s| s == "--float") {
            assert!(self.test_detached && layout.floating.is_empty());
            assert_eq!(layout.root.members(), LayoutState::default().root.members())
        }
        if std::env::args().any(|s| s == "--drag") {
            assert!(
                matches!(layout.root.find(Sources),Some(Node::Stack(v,Chat)) if v.contains(&Chat))
            );
        }
        if std::env::args().any(|s| s == "--split") {
            assert!(matches!(layout.root.location(Chat),Some((v,Left,_))if v.contains(&Sources)));
        }
    }
    pub fn test_layout(&mut self, ctx: &Context) {
        if std::env::args().any(|a| a == "--float") {
            if !self.test_detached && self.started.elapsed().as_millis() > 1400 {
                assert!(
                    self.desk.current.floating.iter().any(|f| f.pane == Chat),
                    "El arrastre no creó una ventana"
                );
                self.desk.current.detach(Mixer, pos2(430., 140.));
                self.test_detached = true;
            }
            if self.started.elapsed().as_millis() > 2850 && !self.desk.current.floating.is_empty() {
                for pop in &self.desk.current.floating {
                    let name = format!("{} · Prisma Studio", pop.pane.name());
                    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
                    let hwnd = unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
                            std::ptr::null(),
                            wide.as_ptr(),
                        )
                    };
                    assert!(!hwnd.is_null(), "Falta ventana {name}");
                    println!("Ventana nativa {name} {:?}", pop.size);
                }
                self.desk.current.show(Chat);
                self.desk.current.show(Mixer);
                ctx.request_repaint()
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_tab_float_return_and_restore() {
        let mut s = LayoutState::default();
        s.dock(Mixer, Chat, Tab);
        assert!(matches!(s.root.find(Chat),Some(Node::Stack(v,Mixer)) if v.len()==2));
        s.detach(Mixer, pos2(-800., 50.));
        assert!(s.valid() && s.root.find(Mixer).is_none());
        let mut s: LayoutState = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        s.show(Mixer);
        assert!(s.valid() && s.floating.is_empty());
        for pane in ALL {
            s.remove(pane);
            assert!(s.valid())
        }
        for pane in ALL {
            s.show(pane);
            assert!(s.valid())
        }
        for (i, pane) in ALL.iter().enumerate() {
            for target in ALL {
                s.dock(*pane, target, [Left, Above, Below, Right, Tab][i % 5]);
                assert!(s.valid());
                for p in ALL {
                    assert!(s.root.find(p).is_some())
                }
            }
        }
    }
    #[test]
    fn restores_split_ratios_after_two_native_windows() {
        let mut layout = LayoutState::default();
        let before = serde_json::to_string(&layout.root).unwrap();
        layout.detach(Chat, pos2(20., 140.));
        layout.detach(Mixer, pos2(220., 240.));
        layout.show(Mixer);
        layout.show(Chat);
        assert_eq!(before, serde_json::to_string(&layout.root).unwrap());
    }
    #[test]
    fn custom_layout_persists_and_invalid_state_falls_back() {
        let dir = std::env::temp_dir().join(format!("prisma-layout-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.prisma");
        let mut desk = Workspace::default();
        desk.current.dock(Sources, Chat, Tab);
        desk.current.detach(Mixer, pos2(-100., 80.));
        desk.current.list = true;
        desk.saved = Some(desk.current.clone());
        desk.save(&path).unwrap();
        let copy = Workspace::load(&path);
        assert!(copy.current.list && copy.saved.is_some());
        assert_eq!(copy.current.floating[0].pos, [-100., 80.]);
        desk.current.root = Node::Stack(vec![Mixer], Mixer);
        desk.save(&path).unwrap();
        assert!(Workspace::load(&path).current.floating.is_empty());
    }
    #[test]
    fn edges_and_center() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(300., 220.));
        for (pos, side) in [
            (rect.center(), Tab),
            (rect.left_center(), Left),
            (rect.right_center(), Right),
            (rect.center_top(), Above),
            (rect.center_bottom(), Below),
        ] {
            assert_eq!(target_side(rect, pos).0, side)
        }
    }
}
