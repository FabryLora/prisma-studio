//! Interactive, private browser views. A panel has no scene item and does
//! not attach to the program, the recording or any audio track.
use crate::{app::App, engine, ffi::*, studio::Studio, ui::*};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(Default, Serialize, Deserialize)]
pub struct WebConfig {
    title: String,
    url: String,
}
#[derive(Default)]
pub struct Panel {
    page: Option<Page>,
    edit: bool,
    message: String,
}
pub struct Page {
    view: Studio,
    source: Handle,
    texture: Option<TextureHandle>,
    updated: Instant,
}
fn allowed(input: &str) -> bool {
    let Ok(url) = url::Url::parse(input) else {
        return false;
    };
    url.username().is_empty()
        && url.password().is_none()
        && url.host().is_some()
        && (url.scheme() == "https"
            || (url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
}
impl Page {
    fn open(input: &str, [width, height]: [usize; 2]) -> Result<Self, String> {
        if !allowed(input) {
            return Err("Usá una URL HTTPS o HTTP local sin usuario ni contraseña.".into());
        }
        let source = engine::source(
            "browser_source",
            "Panel web",
            &json!({
                "url":input,"width":width,"height":height,"reroute_audio":true,
                "is_local_file":false,"shutdown":false,"webpage_control_level":0,"css":""
            }),
            true,
        )?;
        unsafe {
            (api().obs_source_set_audio_mixers)(source.0, 0);
            (api().obs_source_set_muted)(source.0, true);
        }
        let view = Studio::browser(source.0, [width, height])?;
        Ok(Self {
            view,
            source,
            texture: None,
            updated: Instant::now(),
        })
    }
    fn click(&self, mouse: &MouseEvent, up: bool) {
        unsafe { (api().obs_source_send_mouse_click)(self.source.0, mouse, 0, up, 1) }
    }
    fn key(&self, text: &str, key: u32) {
        let c = c(text);
        let event = KeyEvent {
            modifiers: 0,
            text: c.as_ptr(),
            native_modifiers: 0,
            scancode: 0,
            key,
        };
        unsafe {
            for up in [false, true] {
                (api().obs_source_send_key_click)(self.source.0, &event, up)
            }
        }
    }
    fn paint(&mut self, ui: &mut Ui) {
        if self.updated.elapsed() > Duration::from_millis(42) {
            texture(ui.ctx(), "web", self.view.pixels(), &mut self.texture);
            self.updated = Instant::now()
        }
        let area = display(ui, ui.available_rect_before_wrap(), &self.texture);
        let hit = ui.interact(area, ui.id().with("web-area"), Sense::click_and_drag());
        let [w, h] = self.view.pixels().size;
        if let Some(pos) = hit.interact_pointer_pos().or_else(|| hit.hover_pos()) {
            let unit = (pos - area.min) / area.size();
            let down = hit.is_pointer_button_down_on();
            let e = MouseEvent {
                modifiers: if down { 16 } else { 0 },
                x: (w as f32 * unit.x) as i32,
                y: (h as f32 * unit.y) as i32,
            };
            unsafe {
                (api().obs_source_send_mouse_move)(self.source.0, &e, false);
                let scroll = ui.input(|i| i.raw_scroll_delta);
                if scroll != Vec2::ZERO && hit.hovered() {
                    (api().obs_source_send_mouse_wheel)(
                        self.source.0,
                        &e,
                        scroll.x as i32,
                        scroll.y as i32,
                    )
                }
            }
            if down && ui.input(|i| i.pointer.primary_pressed()) {
                hit.request_focus();
                unsafe { (api().obs_source_send_focus)(self.source.0, true) }
                self.click(&e, false);
            }
            if hit.clicked() || hit.drag_stopped() {
                self.click(&e, true)
            }
        }
        if hit.lost_focus() {
            unsafe { (api().obs_source_send_focus)(self.source.0, false) }
        }
        if hit.has_focus() {
            for event in ui.input(|i| i.events.clone()) {
                match event {
                    Event::Text(t) | Event::Paste(t) => {
                        for ch in t.chars().take(2048) {
                            self.key(&ch.to_string(), ch.to_ascii_uppercase() as u32)
                        }
                    }
                    Event::Key {
                        key, pressed: true, ..
                    } => match key {
                        Key::Enter => self.key("\r", 13),
                        Key::Backspace => self.key("", 8),
                        Key::Delete => self.key("", 46),
                        Key::ArrowLeft => self.key("", 37),
                        Key::ArrowRight => self.key("", 39),
                        Key::Escape => hit.surrender_focus(),
                        _ => (),
                    },
                    _ => (),
                }
            }
        }
    }
}
impl App {
    pub fn web_panel(&mut self, ui: &mut Ui, index: usize) {
        let cfg = &mut self.p.web[index];
        let panel = &mut self.web[index];
        let mut load = false;
        let size = ui.available_size() - vec2(0., 34.);
        if panel.page.is_none() || panel.edit {
            ScrollArea::vertical().show(ui,|ui|{
                ui.label("Nombre");
                ui.add(TextEdit::singleline(&mut cfg.title).desired_width(f32::INFINITY));
                ui.label("Dirección del panel");
                ui.add(TextEdit::singleline(&mut cfg.url).hint_text("https://…").password(true).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui|{
                    load=ui.button("Abrir panel").clicked();
                    if panel.page.is_some() && ui.button("Volver").clicked(){panel.edit=false}
                });
                if !panel.message.is_empty(){ui.colored_label(RED,&panel.message);}
                muted(ui,"Solo para el operador. Usá sitios de confianza. La dirección se guarda en el estudio cifrado. No se abre automáticamente.");
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Editar").clicked() {
                    panel.edit = true
                }
                load = ui.button("Recargar").clicked();
                if ui.button("Cerrar").clicked() {
                    panel.page = None
                }
                if !cfg.title.is_empty() {
                    ui.add(Label::new(&cfg.title).truncate());
                }
            });
            if let Some(page) = &mut panel.page {
                page.paint(ui)
            }
        }
        if load {
            let scale = (360. / size.x.max(1.)).max(1.);
            let resolution = [
                (size.x * scale).clamp(320., 1600.) as usize,
                (size.y * scale).clamp(160., 1440.) as usize,
            ];
            match Page::open(cfg.url.trim(), resolution) {
                Ok(page) => {
                    panel.page = Some(page);
                    panel.edit = false;
                    panel.message.clear()
                }
                Err(e) => {
                    panel.message = e;
                    panel.edit = true
                }
            }
        }
    }
}

pub fn smoke() -> Result<(), String> {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let server = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let url = format!("http://{}/", server.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut client, _)) = server.accept() else {
            return;
        };
        let mut buf = [0u8; 2048];
        let _ = client.read(&mut buf);
        let html="<body style='background:#ff0000' onclick='document.body.style.backgroundColor=\"#00ff00\"'>Panel local</body>";
        let _=write!(client,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",html.len());
    });
    let page = Page::open(&url, [400, 500])?;
    let wait_color = |channel: usize| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) {
            if let Some(frame) = page.view.pixels().take() {
                let i = (400 * 240 + 220) * 4;
                if frame[i + channel] > 200 && frame[i + 1 - channel] < 60 {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(70))
        }
        Err(format!("Panel web sin color esperado {channel}"))
    };
    wait_color(0)?;
    let event = MouseEvent {
        modifiers: 0,
        x: 220,
        y: 240,
    };
    page.click(&event, false);
    page.click(&event, true);
    wait_color(1)?;
    println!("Panel web local interactivo verificado");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_links() {
        assert!(allowed("https://example.org/page"));
        assert!(allowed("http://127.0.0.1:5123"));
        for bad in [
            "file:///C:/",
            "javascript:alert(1)",
            "http://example.com",
            "https://user:pass@example.org",
        ] {
            assert!(!allowed(bad))
        }
    }
}
