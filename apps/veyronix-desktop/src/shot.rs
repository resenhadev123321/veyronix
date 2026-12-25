//! Automated screenshot helper used for visual QA.
//! Enabled only when `VEYRONIX_SHOT_DIR` is set; otherwise it has zero effect.

use eframe::egui;
use std::path::PathBuf;

pub struct Shots {
    pub dir: PathBuf,
    pub frame: u32,
}

impl Shots {
    pub fn from_env() -> Option<Self> {
        let dir = std::env::var("VEYRONIX_SHOT_DIR").ok()?;
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        Some(Self { dir, frame: 0 })
    }

    /// Saves any screenshot the backend delivered this frame.
    pub fn collect(&self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.raw.events.clone());
        for ev in events {
            if let egui::Event::Screenshot {
                image, user_data, ..
            } = ev
            {
                let name = user_data
                    .data
                    .as_ref()
                    .and_then(|d| d.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "shot".into());
                let path = self.dir.join(format!("{name}.png"));
                let _ = image::save_buffer(
                    &path,
                    image.as_raw(),
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                );
            }
        }
    }

    pub fn request(ctx: &egui::Context, name: &str) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
            name.to_string(),
        )));
    }
}
