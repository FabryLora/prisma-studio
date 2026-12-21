//! Remote media is decoded outside the UI. No account tokens are sent to CDNs.
use eframe::egui::{self, ColorImage, TextureHandle};
use image::{AnimationDecoder, ImageFormat, ImageReader};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::Cursor,
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const MAX_BYTES: usize = 32 * 1024 * 1024;
type Frames = Vec<(ColorImage, u64)>;
struct Sprite {
    frames: Frames,
    duration: u64,
    texture: Option<(usize, TextureHandle)>,
    bytes: usize,
}
impl Sprite {
    fn decode(data: &[u8]) -> Option<Self> {
        let reader = || {
            ImageReader::new(Cursor::new(data))
                .with_guessed_format()
                .ok()
        };
        let (w, h) = reader()?.into_dimensions().ok()?;
        if w == 0 || h == 0 || w > 512 || h > 512 {
            return None;
        }
        let mut frames = vec![];
        let mut bytes = 0;
        let mut duration = 0;
        let mut add = |rgba: image::RgbaImage, ms: u64| {
            let small = if rgba.width() > 96 || rgba.height() > 96 {
                image::DynamicImage::from(rgba)
                    .thumbnail(96, 96)
                    .into_rgba8()
            } else {
                rgba
            };
            duration += ms.clamp(20, 10000);
            bytes += small.len();
            frames.push((
                ColorImage::from_rgba_unmultiplied(
                    [small.width() as usize, small.height() as usize],
                    &small,
                ),
                duration,
            ));
            bytes < 1_500_000
        };
        let animation = match reader()?.format()? {
            ImageFormat::Gif => Some(
                image::codecs::gif::GifDecoder::new(Cursor::new(data))
                    .ok()?
                    .into_frames(),
            ),
            ImageFormat::WebP => {
                let webp = image::codecs::webp::WebPDecoder::new(Cursor::new(data)).ok()?;
                webp.has_animation().then(|| webp.into_frames())
            }
            _ => None,
        };
        if let Some(anim) = animation {
            for f in anim.take(96) {
                let f = f.ok()?;
                let (n, d) = f.delay().numer_denom_ms();
                if !add(f.into_buffer(), (n / d.max(1)) as u64) {
                    break;
                }
            }
        } else {
            add(reader()?.decode().ok()?.into_rgba8(), 1000);
        }
        if frames.is_empty() {
            return None;
        }
        Some(Self {
            frames,
            duration,
            bytes,
            texture: None,
        })
    }
    fn show(&mut self, ui: &mut egui::Ui, height: f32, title: &str, animate: bool) {
        let now = if animate && self.frames.len() > 1 {
            ui.ctx().request_repaint_after(Duration::from_millis(32));
            (ui.input(|i| i.time) * 1000.) as u64 % self.duration
        } else {
            0
        };
        let idx = self.frames.partition_point(|(_, end)| *end <= now);
        let img = &self.frames[idx].0;
        let (current, tex) = self.texture.get_or_insert_with(|| {
            (
                idx,
                ui.ctx()
                    .load_texture("chat", img.clone(), Default::default()),
            )
        });
        if idx != *current {
            tex.set(img.clone(), Default::default());
            *current = idx
        }
        let size = tex.size_vec2();
        ui.image((tex.id(), size * (height / size.y).min(100. / size.x)))
            .on_hover_text(title);
    }
}

fn trusted(url: &str) -> bool {
    [
        "https://cdn.7tv.app/emote/",
        "https://cdn.betterttv.net/emote/",
        "https://cdn.betterttv.net/frankerfacez_emote/",
        "https://static-cdn.jtvnw.net/emoticons/",
        "https://static-cdn.jtvnw.net/badges/",
        "https://files.kick.com/emotes/",
        "https://files.kick.com/channel_subscriber_badges/",
    ]
    .iter()
    .any(|prefix| url.starts_with(prefix))
}
pub(super) struct Images {
    tx: SyncSender<String>,
    rx: Receiver<(String, Option<Sprite>)>,
    pending: HashSet<String>,
    ready: HashMap<String, Sprite>,
    order: VecDeque<String>,
    failures: HashMap<String, Instant>,
    bytes: usize,
}
impl Default for Images {
    fn default() -> Self {
        let (tx, jobs) = sync_channel::<String>(64);
        let jobs = Arc::new(Mutex::new(jobs));
        let (result, rx) = sync_channel(8);
        for _ in 0..3 {
            let queue = jobs.clone();
            let out = result.clone();
            std::thread::spawn(move || {
                let agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(7)))
                    .max_redirects(0)
                    .build()
                    .new_agent();
                loop {
                    let job = queue.lock().unwrap().recv();
                    let Ok(url) = job else { break };
                    let sprite = agent
                        .get(&url)
                        .call()
                        .ok()
                        .and_then(|mut r| {
                            r.body_mut()
                                .with_config()
                                .limit(2_500_000)
                                .read_to_vec()
                                .ok()
                        })
                        .and_then(|data| Sprite::decode(&data));
                    if out.send((url, sprite)).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            tx,
            rx,
            pending: Default::default(),
            ready: Default::default(),
            order: Default::default(),
            failures: Default::default(),
            bytes: 0,
        }
    }
}
impl Images {
    #[cfg(test)]
    pub(super) fn check_url(&mut self, url: &str) -> bool {
        if !trusted(url) {
            return false;
        }
        self.tx.send(url.into()).unwrap();
        let (_, sprite) = self.rx.recv_timeout(Duration::from_secs(12)).unwrap();
        if let Some(sprite) = sprite {
            println!("{} cuadro(s)", sprite.frames.len());
            true
        } else {
            false
        }
    }
    pub(super) fn poll(&mut self) {
        for (url, sprite) in self.rx.try_iter().take(8) {
            self.pending.remove(&url);
            if let Some(sprite) = sprite {
                while self.ready.len() >= 350 || self.bytes + sprite.bytes > MAX_BYTES {
                    let Some(first) = self.order.pop_front() else {
                        break;
                    };
                    if let Some(old) = self.ready.remove(&first) {
                        self.bytes -= old.bytes
                    }
                }
                self.bytes += sprite.bytes;
                self.order.push_back(url.clone());
                self.ready.insert(url, sprite);
            } else {
                if self.failures.len() > 500 {
                    self.failures.clear()
                }
                self.failures.insert(url, Instant::now());
            }
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        url: &str,
        size: f32,
        title: &str,
        animate: bool,
    ) -> bool {
        if let Some(sprite) = self.ready.get_mut(url) {
            sprite.show(ui, size, title, animate);
            return true;
        }
        if trusted(url)
            && !self.pending.contains(url)
            && self
                .failures
                .get(url)
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(120))
            && self.tx.try_send(url.into()).is_ok()
        {
            self.pending.insert(url.into());
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn images_are_limited_to_known_cdn_paths() {
        assert!(!trusted(
            "https://files.kick.com.bad.test/emotes/3/fullsize"
        ));
        assert!(!trusted("http://localhost/"));
        assert!(trusted("https://cdn.7tv.app/emote/123/2x.webp"));
        assert!(Sprite::decode(include_bytes!("icons/kick.png")).is_some());
        assert!(Sprite::decode(&[1, 2, 3]).is_none());
    }
}
