//! Writing is opt-in per account, and independent from the read filter.
use super::{art::logo, Feed};
use crate::{
    accounts::{Account, Api},
    config::Target,
    oauth::Service,
    ui::{MUTED, RED, TEAL},
};
use eframe::egui::*;
use std::sync::mpsc::{Receiver, TryRecvError};

struct Delivery {
    name: String,
    reply: Receiver<Result<(), String>>,
    outcome: Option<Result<(), String>>,
}
#[derive(Default)]
pub struct Composer {
    pub draft: String,
    sent: String,
    jobs: Vec<Delivery>,
    pub open: bool,
}

fn target<'a>(feed: &Feed, targets: &'a [Target]) -> Result<(Service, &'a Target), &'static str> {
    let service = Service::parse(&feed.provider).ok_or("Solo lectura")?;
    let t = targets
        .iter()
        .find(|t| {
            t.chat
                && t.provider == feed.provider
                && t.name == feed.name
                && t.account.linked()
                && t.account.channel == feed.channel
        })
        .ok_or("Vinculá tu cuenta en Canales")?;
    if service != Service::YouTube && !t.account.tokens.write_chat {
        return Err("Canales → Habilitar envío");
    }
    if feed.status != "Conectado"
        || (service == Service::YouTube
            && (feed.room_id.is_empty() || t.account.event != feed.channel))
    {
        return Err("Esperá a que se conecte el chat");
    }
    if service != Service::YouTube && !feed.room_id.is_empty() && feed.room_id != t.account.owner {
        return Err("La sala no coincide con tu cuenta");
    }
    Ok((service, t))
}

type Destination = (Service, Account, String, String);
fn selected_destinations(
    feeds: &[Feed],
    targets: &[Target],
) -> Result<Vec<Destination>, &'static str> {
    let mut batch = vec![];
    let mut unique = std::collections::HashSet::new();
    for f in feeds.iter().filter(|f| f.selected) {
        let (service, t) = target(f, targets)?;
        if !unique.insert((
            t.provider.clone(),
            t.account.owner.clone(),
            f.channel.clone(),
        )) {
            continue;
        }
        let mut a = Account {
            owner: t.account.owner.clone(),
            ..Default::default()
        };
        a.client.id = t.account.client.id.clone();
        a.tokens.access = t.account.tokens.access.clone();
        a.tokens.write_chat = t.account.tokens.write_chat;
        batch.push((service, a, f.name.clone(), f.room_id.clone()));
    }
    if batch.is_empty() {
        return Err("Elegí al menos un canal");
    }
    Ok(batch)
}
impl Composer {
    fn send(&mut self, feeds: &[Feed], targets: &[Target]) {
        if self.draft.trim().is_empty() || self.jobs.iter().any(|job| job.outcome.is_none()) {
            return;
        }
        let Ok(batch) = selected_destinations(feeds, targets) else {
            return;
        };
        self.jobs.clear();
        self.sent = std::mem::take(&mut self.draft);
        for (service, account, name, room) in batch {
            let (tx, reply) = std::sync::mpsc::channel();
            let body = self.sent.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Api::new(service).post_chat(&account, &room, &body));
            });
            self.jobs.push(Delivery {
                name,
                reply,
                outcome: None,
            });
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        feeds: &mut [Feed],
        targets: &[Target],
        demo: bool,
        art: &mut super::art::Art,
    ) -> bool {
        let mut channels = false;
        for job in self.jobs.iter_mut().filter(|j| j.outcome.is_none()) {
            job.outcome = match job.reply.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(_) => Some(Err("Sin confirmación".into())),
            };
        }
        let pending = self.jobs.iter().any(|j| j.outcome.is_none());
        ui.separator();
        if !self.open {
            ui.horizontal(|ui| {
                if ui.button("Escribir mensaje").clicked() {
                    self.open = true;
                }
                if ui.small_button("Canales").clicked() {
                    channels = true;
                }
            });
            return channels;
        }
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        let mut available = 0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 18.;
            ui.spacing_mut().item_spacing.x = 4.;
            ui.label(RichText::new("Enviar a").color(MUTED).size(12.));
            for f in feeds.iter_mut() {
                let state = target(f, targets);
                let active =
                    state.is_ok() || demo && matches!(f.brand(), "Twitch" | "Kick" | "YouTube");
                if active {
                    available += 1;
                }
                let hint = match state {
                    Ok((_, t)) => format!("{} · {}", f.name, t.account.name),
                    Err(e) => format!("{} · {e}", f.name),
                };
                let response = Frame::new()
                    .inner_margin(4)
                    .corner_radius(5)
                    .fill(if f.selected {
                        Color32::from_rgb(28, 69, 70)
                    } else {
                        crate::ui::SURFACE
                    })
                    .stroke(Stroke::new(
                        1.,
                        if f.selected { TEAL } else { crate::ui::LINE },
                    ))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            logo(ui, f.brand(), 15.);
                            if f.name != f.brand() {
                                ui.label(RichText::new(&f.name).size(11.));
                            }
                            ui.label(
                                RichText::new(if f.selected {
                                    "✓"
                                } else if active {
                                    "+"
                                } else {
                                    "−"
                                })
                                .color(if f.selected {
                                    TEAL
                                } else {
                                    MUTED
                                }),
                            );
                        });
                    });
                let click = response
                    .response
                    .interact(Sense::click())
                    .on_hover_text(hint);
                if !pending && click.clicked() {
                    if active || f.selected {
                        f.selected = !f.selected
                    } else {
                        channels = true
                    }
                }
            }
            if ui
                .small_button("−")
                .on_hover_text("Ocultar redacción")
                .clicked()
            {
                self.open = false
            }
        });
        let selected: Vec<_> = feeds.iter().filter(|f| f.selected).collect();
        let max = if selected.iter().any(|f| f.provider == "YouTube") {
            200
        } else {
            500
        };
        let valid = !selected.is_empty() && selected.iter().all(|f| target(f, targets).is_ok());
        if available == 0 && !demo && ui.link("Habilitar envío en Canales").clicked() {
            channels = true
        }
        let mut submit = false;
        ui.horizontal(|ui| {
            if art.extra {
                art.picker(ui, feeds, &mut self.draft);
            }
            let width = (ui.available_width() - 74.).max(50.);
            let edit = ui.add(
                TextEdit::singleline(&mut self.draft)
                    .desired_width(width)
                    .hint_text("Mensaje…"),
            );
            let n = self.draft.trim().chars().count();
            let ready = !demo && valid && !pending && n > 0 && n <= max;
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let send = ui
                .add_enabled(ready, Button::new(RichText::new("Enviar").color(TEAL)))
                .on_hover_text(format!("{n}/{max} · Solo destinos marcados"));
            if ready && (send.clicked() || enter) {
                submit = true;
                edit.request_focus()
            }
        });
        if self.draft.trim().chars().count() > max {
            ui.colored_label(RED, format!("Máximo {max} caracteres"));
        }
        if submit {
            self.send(feeds, targets);
        }
        if !self.jobs.is_empty() {
            let mut dismiss = false;
            ui.horizontal_wrapped(|ui| {
                for job in &self.jobs {
                    let (color, status) = match &job.outcome {
                        Some(Ok(())) => (TEAL, "Enviado"),
                        Some(Err(e)) => (RED, e.as_str()),
                        None => (MUTED, "Enviando…"),
                    };
                    if let Some(f) = feeds.iter().find(|f| f.name == job.name) {
                        logo(ui, f.brand(), 13.).on_hover_text(&job.name);
                    } else {
                        ui.label(&job.name);
                    }
                    ui.label(RichText::new(status).color(color).size(12.));
                }
                if !pending && !submit {
                    if self.jobs.iter().any(|j| matches!(j.outcome, Some(Err(_))))
                        && ui.small_button("Copiar texto").clicked()
                    {
                        ui.ctx().copy_text(self.sent.clone());
                    }
                    dismiss = ui.small_button("×").clicked();
                }
            });
            if dismiss {
                self.jobs.clear();
                self.sent.clear();
            }
        }
        channels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Chat;

    #[test]
    fn only_marked_accounts_receive_one_copy_and_invalid_batches_stop() {
        // Simulate connected feeds without launching any external client.
        let mut targets = vec![];
        for name in ["Twitch", "Kick", "YouTube", "Otro Twitch"] {
            let mut t = Target::new(name, "");
            t.provider = "WebSocket".into();
            t.chat = true;
            t.channel = "local".into();
            targets.push(t);
        }
        let mut chat = Chat::start(&targets);
        for (feed, t) in chat.feeds.iter_mut().zip(&mut targets) {
            t.provider = if t.name == "Otro Twitch" {
                "Twitch".into()
            } else {
                t.name.clone()
            };
            t.account.owner = "42".into();
            t.account.channel = "local".into();
            t.account.event = "local".into();
            t.account.tokens.access = "demo".into();
            t.account.tokens.write_chat = true;
            feed.provider = t.provider.clone();
            feed.status = "Conectado".into();
            feed.room_id = if t.provider == "YouTube" {
                "event-chat".into()
            } else {
                "42".into()
            };
        }
        assert!(selected_destinations(&chat.feeds, &targets).is_err());
        for i in [0, 2, 3] {
            chat.feeds[i].selected = true;
        }
        let batch = selected_destinations(&chat.feeds, &targets).unwrap();
        assert_eq!(batch.len(), 2);
        assert!(batch[0].0 == Service::Twitch && batch[1].0 == Service::YouTube);
        assert_eq!(batch[1].3, "event-chat");
        chat.feeds[1].selected = true;
        assert_eq!(
            selected_destinations(&chat.feeds, &targets).unwrap().len(),
            3
        );
        targets[1].account.tokens.write_chat = false;
        assert!(selected_destinations(&chat.feeds, &targets).is_err());
        chat.feeds[1].selected = false;
        chat.feeds[2].room_id.clear();
        assert!(selected_destinations(&chat.feeds, &targets).is_err());
    }
}
