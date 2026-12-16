use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use walkdir::WalkDir;

pub const EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "wav", "m4a", "aac", "mp4"];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: u32,
    pub year: u32,
    pub duration: f32,
}

pub enum ScanMsg {
    Batch(Vec<Track>),
    Done,
}

pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn read_track(path: &Path) -> Track {
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_string();
    let mut t = Track {
        path: path.to_path_buf(),
        title: fallback_title,
        artist: "Unknown Artist".into(),
        album: "Unknown Album".into(),
        track_no: 0,
        year: 0,
        duration: 0.0,
    };
    if let Ok(tagged) = lofty::read_from_path(path) {
        t.duration = tagged.properties().duration().as_secs_f32();
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(v) = tag.title() {
                if !v.trim().is_empty() {
                    t.title = v.to_string();
                }
            }
            if let Some(v) = tag.artist() {
                if !v.trim().is_empty() {
                    t.artist = v.to_string();
                }
            }
            if let Some(v) = tag.album() {
                if !v.trim().is_empty() {
                    t.album = v.to_string();
                }
            }
            t.track_no = tag.track().unwrap_or(0);
            t.year = tag.date().map(|d| d.year as u32).unwrap_or(0);
        }
    }
    t
}

/// Walk folders/files on a background thread and stream tracks back in batches.
pub fn scan(paths: Vec<PathBuf>, tx: Sender<ScanMsg>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let mut batch = Vec::new();
        for root in paths {
            for entry in WalkDir::new(&root).follow_links(true).into_iter().flatten() {
                let p = entry.path();
                if entry.file_type().is_file() && is_audio(p) {
                    batch.push(read_track(p));
                    if batch.len() >= 50 {
                        let _ = tx.send(ScanMsg::Batch(std::mem::take(&mut batch)));
                        ctx.request_repaint();
                    }
                }
            }
        }
        if !batch.is_empty() {
            let _ = tx.send(ScanMsg::Batch(batch));
        }
        let _ = tx.send(ScanMsg::Done);
        ctx.request_repaint();
    });
}

/// Extract embedded cover art, downscaled, as an egui image.
pub fn load_art(path: &Path) -> Option<eframe::egui::ColorImage> {
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let pic = tag.pictures().first()?;
    let img = image::load_from_memory(pic.data()).ok()?;
    let img = img.thumbnail(512, 512).to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(eframe::egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}
