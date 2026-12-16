use crate::audio::AudioEngine;
use crate::library::{self, ScanMsg, Track};
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Modifiers,
    RichText, ScrollArea, Sense, TextureHandle, TextureOptions, Ui, UiBuilder,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone)]
struct Playlist {
    name: String,
    tracks: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    tracks: Vec<Track>,
    folders: Vec<PathBuf>,
    playlists: Vec<Playlist>,
    favorites: HashSet<PathBuf>,
    volume: f32,
    shuffle: bool,
    repeat: Repeat,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            tracks: vec![],
            folders: vec![],
            playlists: vec![],
            favorites: HashSet::new(),
            volume: 0.8,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }
}

#[derive(Clone, PartialEq)]
enum View {
    Songs,
    Albums,
    Artists,
    Favorites,
    Queue,
    Playlist(usize),
    Album(String),
    Artist(String),
}

#[derive(Clone, Copy, PartialEq)]
enum ListKind {
    Library,
    Queue,
    Playlist(usize),
}

enum Act {
    PlayList(Vec<usize>, usize),
    JumpTo(usize),
    PlayNext(usize),
    Enqueue(usize),
    Fav(usize),
    ToPlaylist(usize, usize),
    RemoveFromPlaylist(usize, usize),
    RemoveFromQueue(usize),
    Nav(View),
    CreatePlaylist(String),
    DeletePlaylist(usize),
    ClearQueue,
    AddFolder,
    AddFiles,
    Rescan,
    ShuffleAll(Vec<usize>),
}

pub struct Aurora {
    saved: Saved,
    index: HashMap<PathBuf, usize>,
    audio: AudioEngine,
    queue: Vec<usize>,
    cur: Option<usize>,
    history: Vec<usize>,
    view: View,
    search: String,
    pending: Vec<Act>,

    scan_rx: Option<Receiver<ScanMsg>>,
    scan_buf: Vec<Track>,
    scan_replace: bool,

    art: Option<(PathBuf, TextureHandle)>,
    art_tx: Sender<(PathBuf, Option<egui::ColorImage>)>,
    art_rx: Receiver<(PathBuf, Option<egui::ColorImage>)>,

    seeking: Option<f32>,
    pre_mute: Option<f32>,
    new_playlist: Option<String>,
    status: Option<(String, Instant)>,
    dirty: bool,
    last_save: Instant,
}

fn state_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("Aurora").join("state.json"))
}

impl Aurora {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let saved: Saved = state_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let (art_tx, art_rx) = channel();
        let mut app = Self {
            audio: AudioEngine::new(saved.volume),
            saved,
            index: HashMap::new(),
            queue: vec![],
            cur: None,
            history: vec![],
            view: View::Songs,
            search: String::new(),
            pending: vec![],
            scan_rx: None,
            scan_buf: vec![],
            scan_replace: false,
            art: None,
            art_tx,
            art_rx,
            seeking: None,
            pre_mute: None,
            new_playlist: None,
            status: None,
            dirty: false,
            last_save: Instant::now(),
        };
        app.reindex();
        if let Some(e) = app.audio.error.clone() {
            app.toast(e);
        }
        app
    }

    // ───────────────────────── state helpers ─────────────────────────
    fn toast(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()));
    }

    fn reindex(&mut self) {
        self.index = self.saved.tracks.iter().enumerate().map(|(i, t)| (t.path.clone(), i)).collect();
    }

    fn save(&mut self) {
        if let Some(p) = state_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_vec(&self.saved) {
                let _ = std::fs::write(p, json);
            }
        }
        self.dirty = false;
        self.last_save = Instant::now();
    }

    fn start_scan(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, replace: bool) {
        if self.scan_rx.is_some() || paths.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        self.scan_rx = Some(rx);
        self.scan_buf.clear();
        self.scan_replace = replace;
        library::scan(paths, tx, ctx.clone());
    }

    fn finish_scan(&mut self) {
        let current: Option<PathBuf> = self.current_track().map(|t| t.path.clone());
        let queue_paths: Vec<PathBuf> = self.queue.iter().filter_map(|&i| self.saved.tracks.get(i)).map(|t| t.path.clone()).collect();
        let mut tracks = if self.scan_replace { vec![] } else { std::mem::take(&mut self.saved.tracks) };
        let mut seen: HashSet<PathBuf> = tracks.iter().map(|t| t.path.clone()).collect();
        for t in self.scan_buf.drain(..) {
            if seen.insert(t.path.clone()) {
                tracks.push(t);
            }
        }
        tracks.sort_by(|a, b| {
            (a.artist.to_lowercase(), a.album.to_lowercase(), a.track_no, a.title.to_lowercase())
                .cmp(&(b.artist.to_lowercase(), b.album.to_lowercase(), b.track_no, b.title.to_lowercase()))
        });
        self.saved.tracks = tracks;
        self.reindex();
        // remap the queue by path
        let old_cur = self.cur;
        self.queue = queue_paths.iter().filter_map(|p| self.index.get(p).copied()).collect();
        self.cur = match (old_cur, current) {
            (Some(_), Some(p)) => self.queue.iter().position(|&i| self.saved.tracks[i].path == p),
            _ => None,
        };
        self.dirty = true;
        let n = self.saved.tracks.len();
        self.toast(format!("Library updated · {n} songs"));
    }

    fn current_track(&self) -> Option<&Track> {
        self.cur.and_then(|p| self.queue.get(p)).and_then(|&i| self.saved.tracks.get(i))
    }

    fn is_fav(&self, idx: usize) -> bool {
        self.saved.tracks.get(idx).map(|t| self.saved.favorites.contains(&t.path)).unwrap_or(false)
    }

    fn matches(&self, idx: usize, q: &str) -> bool {
        if q.is_empty() {
            return true;
        }
        let t = &self.saved.tracks[idx];
        t.title.to_lowercase().contains(q) || t.artist.to_lowercase().contains(q) || t.album.to_lowercase().contains(q)
    }

    // ───────────────────────── playback ─────────────────────────
    fn play_list(&mut self, ids: Vec<usize>, start: usize) {
        self.queue = ids;
        self.history.clear();
        self.play_at(start);
    }

    fn play_at(&mut self, pos: usize) {
        let Some(&idx) = self.queue.get(pos) else { return };
        let path = self.saved.tracks[idx].path.clone();
        self.cur = Some(pos);
        self.art = None;
        match self.audio.load(&path) {
            Ok(()) => {
                let tx = self.art_tx.clone();
                std::thread::spawn(move || {
                    let img = library::load_art(&path);
                    let _ = tx.send((path, img));
                });
            }
            Err(e) => {
                self.audio.stop();
                let name = self.saved.tracks[idx].title.clone();
                self.toast(format!("Can't play “{name}”: {e}"));
            }
        }
    }

    fn next(&mut self, auto: bool) {
        let Some(cur) = self.cur else { return };
        let len = self.queue.len();
        if len == 0 {
            return;
        }
        if auto && self.saved.repeat == Repeat::One {
            self.play_at(cur);
            return;
        }
        self.history.push(cur);
        if self.saved.shuffle && len > 1 {
            let mut n = rand::random_range(0..len);
            if n == cur {
                n = (n + 1) % len;
            }
            self.play_at(n);
        } else if cur + 1 < len {
            self.play_at(cur + 1);
        } else if self.saved.repeat == Repeat::All || !auto {
            self.play_at(0);
        } else {
            // end of queue
            self.audio.stop();
            self.cur = None;
            self.art = None;
        }
    }

    fn prev(&mut self) {
        let Some(cur) = self.cur else { return };
        if self.audio.position() > 3.0 {
            self.audio.seek(0.0);
        } else if let Some(p) = self.history.pop() {
            self.play_at(p);
        } else if cur > 0 {
            self.play_at(cur - 1);
        } else {
            self.audio.seek(0.0);
        }
    }

    fn toggle_play(&mut self) {
        if self.audio.has_track() {
            self.audio.toggle();
        } else if self.cur.is_none() && !self.queue.is_empty() {
            self.play_at(0);
        } else if !self.saved.tracks.is_empty() {
            let ids: Vec<usize> = (0..self.saved.tracks.len()).collect();
            self.play_list(ids, 0);
        }
    }

    fn set_volume(&mut self, v: f32) {
        self.audio.set_volume(v);
        self.saved.volume = self.audio.volume;
        self.dirty = true;
    }

    fn toggle_mute(&mut self) {
        match self.pre_mute.take() {
            Some(v) => self.set_volume(v),
            None => {
                self.pre_mute = Some(self.audio.volume.max(0.05));
                self.set_volume(0.0);
            }
        }
    }

    fn remove_from_queue(&mut self, pos: usize) {
        if pos >= self.queue.len() {
            return;
        }
        self.queue.remove(pos);
        self.history.clear();
        match self.cur {
            Some(c) if c == pos => {
                if pos < self.queue.len() {
                    self.play_at(pos);
                } else {
                    self.audio.stop();
                    self.cur = None;
                    self.art = None;
                }
            }
            Some(c) if c > pos => self.cur = Some(c - 1),
            _ => {}
        }
    }

    fn apply(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::PlayList(ids, i) => self.play_list(ids, i),
            Act::JumpTo(p) => self.play_at(p),
            Act::PlayNext(idx) => {
                let at = self.cur.map(|c| c + 1).unwrap_or(self.queue.len());
                self.queue.insert(at.min(self.queue.len()), idx);
                if self.cur.is_none() {
                    self.play_at(0);
                } else {
                    self.toast("Playing next");
                }
            }
            Act::Enqueue(idx) => {
                self.queue.push(idx);
                if self.cur.is_none() {
                    let p = self.queue.len() - 1;
                    self.play_at(p);
                } else {
                    self.toast("Added to queue");
                }
            }
            Act::Fav(idx) => {
                let p = self.saved.tracks[idx].path.clone();
                if !self.saved.favorites.remove(&p) {
                    self.saved.favorites.insert(p);
                }
                self.dirty = true;
            }
            Act::ToPlaylist(pl, idx) => {
                let p = self.saved.tracks[idx].path.clone();
                if let Some(list) = self.saved.playlists.get_mut(pl) {
                    if !list.tracks.contains(&p) {
                        list.tracks.push(p);
                        let n = list.name.clone();
                        self.toast(format!("Added to {n}"));
                    }
                }
                self.dirty = true;
            }
            Act::RemoveFromPlaylist(pl, pos) => {
                if let Some(list) = self.saved.playlists.get_mut(pl) {
                    if pos < list.tracks.len() {
                        list.tracks.remove(pos);
                    }
                }
                self.dirty = true;
            }
            Act::RemoveFromQueue(p) => self.remove_from_queue(p),
            Act::Nav(v) => {
                self.view = v;
            }
            Act::CreatePlaylist(name) => {
                self.saved.playlists.push(Playlist { name, tracks: vec![] });
                self.view = View::Playlist(self.saved.playlists.len() - 1);
                self.dirty = true;
            }
            Act::DeletePlaylist(i) => {
                if i < self.saved.playlists.len() {
                    self.saved.playlists.remove(i);
                }
                self.view = View::Songs;
                self.dirty = true;
            }
            Act::ClearQueue => {
                self.queue.clear();
                self.history.clear();
                self.cur = None;
                self.audio.stop();
                self.art = None;
            }
            Act::AddFolder => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Add music folder").pick_folder() {
                    if !self.saved.folders.contains(&dir) {
                        self.saved.folders.push(dir.clone());
                    }
                    self.start_scan(ctx, vec![dir], false);
                }
            }
            Act::AddFiles => {
                if let Some(files) = rfd::FileDialog::new()
                    .set_title("Add music files")
                    .add_filter("Audio", library::EXTENSIONS)
                    .pick_files()
                {
                    self.saved.folders.extend(files.iter().cloned());
                    self.start_scan(ctx, files, false);
                }
            }
            Act::Rescan => {
                let folders = self.saved.folders.clone();
                self.start_scan(ctx, folders, true);
            }
            Act::ShuffleAll(ids) => {
                if ids.is_empty() {
                    return;
                }
                self.saved.shuffle = true;
                self.dirty = true;
                let start = rand::random_range(0..ids.len());
                self.play_list(ids, start);
            }
        }
    }

    // ───────────────────────── per-frame logic ─────────────────────────
    fn tick(&mut self, ctx: &egui::Context) {
        // scan results
        let mut done = false;
        if let Some(rx) = &self.scan_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ScanMsg::Batch(b) => self.scan_buf.extend(b),
                    ScanMsg::Done => done = true,
                }
            }
        }
        if done {
            self.scan_rx = None;
            self.finish_scan();
        }

        // album art
        while let Ok((path, img)) = self.art_rx.try_recv() {
            if self.current_track().map(|t| t.path == path).unwrap_or(false) {
                self.art = img.map(|i| (path, ctx.load_texture("cover", i, TextureOptions::LINEAR)));
            }
        }

        // auto-advance
        if self.cur.is_some() && self.audio.finished() {
            self.next(true);
        }

        // drag & drop
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.saved.folders.extend(dropped.iter().cloned());
            self.start_scan(ctx, dropped, false);
        }

        // keyboard shortcuts
        if !ctx.egui_wants_keyboard_input() {
            let (space, left, right, cleft, cright, up, down, m) = ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::Space),
                    i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                    i.consume_key(Modifiers::NONE, Key::ArrowRight),
                    i.consume_key(Modifiers::COMMAND, Key::ArrowLeft),
                    i.consume_key(Modifiers::COMMAND, Key::ArrowRight),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::M),
                )
            });
            if space {
                self.toggle_play();
            }
            if right {
                self.audio.seek(self.audio.position() + 5.0);
            }
            if left {
                self.audio.seek((self.audio.position() - 5.0).max(0.0));
            }
            if cright {
                self.next(false);
            }
            if cleft {
                self.prev();
            }
            if up {
                let v = self.audio.volume + 0.05;
                self.set_volume(v);
            }
            if down {
                let v = self.audio.volume - 0.05;
                self.set_volume(v);
            }
            if m {
                self.toggle_mute();
            }
        }

        // repaint while something is moving
        // When maximized/fullscreen, G-Sync (VRR) can lock the display's refresh rate to our
        // present rate. Redrawing every frame (paced by vsync) keeps it at full refresh even
        // while the mouse is over the title bar or taskbar, where we get no input events.
        let big = ctx.input(|i| {
            let v = i.viewport();
            v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false)
        });
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if !focused {
            // Not the active window (e.g. you're in a game): redraw only ~4x/second so the
            // progress bar stays current, using almost no GPU/CPU.
            if self.audio.has_track() && !self.audio.is_paused() {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        } else if big {
            ctx.request_repaint();
        } else if (self.audio.has_track() && !self.audio.is_paused()) || self.scan_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        if self.status.as_ref().map(|(_, t)| t.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
            self.status = None;
        }
        if self.dirty && self.last_save.elapsed() > Duration::from_secs(2) {
            self.save();
        }
    }

    // ───────────────────────── UI: sidebar ─────────────────────────
    fn nav_item(&mut self, ui: &mut Ui, label: &str, target: View, badge: Option<usize>) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let selected = self.view == target;
        if selected {
            ui.painter().rect_filled(rect, CornerRadius::same(8), SURFACE_HI);
            let bar = egui::Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, 20.0));
            ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(8), SURFACE);
        }
        let col = if selected { TEXT } else { TEXT_DIM };
        ui.painter().text(rect.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(14.5), col);
        if let Some(n) = badge {
            ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(12.0), TEXT_DIM);
        }
        if resp.clicked() {
            self.pending.push(Act::Nav(target));
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            paint_placeholder(ui.painter(), r, "A", 8);
            ui.label(RichText::new("Aurora").size(20.0).strong());
        });
        ui.add_space(14.0);
        ui.label(RichText::new("LIBRARY").size(11.0).color(TEXT_DIM));
        self.nav_item(ui, "Songs", View::Songs, Some(self.saved.tracks.len()));
        self.nav_item(ui, "Albums", View::Albums, None);
        self.nav_item(ui, "Artists", View::Artists, None);
        self.nav_item(ui, "Favorites", View::Favorites, Some(self.saved.favorites.len()));
        self.nav_item(ui, "Queue", View::Queue, Some(self.queue.len()));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("PLAYLISTS").size(11.0).color(TEXT_DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Plus, 24.0, 12.0, TEXT_DIM, None).on_hover_text("New playlist").clicked() {
                    self.new_playlist = Some(String::new());
                }
            });
        });
        if let Some(name) = &mut self.new_playlist {
            let r = ui.add(egui::TextEdit::singleline(name).hint_text("Playlist name").desired_width(f32::INFINITY));
            r.request_focus();
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            if enter && !name.trim().is_empty() {
                let n = name.trim().to_string();
                self.new_playlist = None;
                self.pending.push(Act::CreatePlaylist(n));
            } else if esc || (r.lost_focus() && !enter) {
                self.new_playlist = None;
            }
        }
        let names: Vec<(usize, String, usize)> =
            self.saved.playlists.iter().enumerate().map(|(i, p)| (i, p.name.clone(), p.tracks.len())).collect();
        ScrollArea::vertical().id_salt("pl_scroll").max_height((ui.available_height() - 150.0).max(40.0)).show(ui, |ui| {
            for (i, name, n) in names {
                self.nav_item(ui, &name, View::Playlist(i), Some(n));
            }
        });

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(4.0);
            if self.scan_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Scanning… {}", self.scan_buf.len())).color(TEXT_DIM));
                });
            } else if ui.add(egui::Button::new("Rescan library").min_size(vec2(ui.available_width(), 30.0))).clicked() {
                self.pending.push(Act::Rescan);
            }
            if ui.add(egui::Button::new("Add files").min_size(vec2(ui.available_width(), 30.0))).clicked() {
                self.pending.push(Act::AddFiles);
            }
            if ui.add(egui::Button::new("Add folder").fill(ACCENT_DIM).min_size(vec2(ui.available_width(), 34.0))).clicked() {
                self.pending.push(Act::AddFolder);
            }
        });
    }

    // ───────────────────────── UI: player bar ─────────────────────────
    fn player_bar(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let w = full.width();
        let left_r = egui::Rect::from_min_size(full.min, vec2(w * 0.28, full.height()));
        let mid_r = egui::Rect::from_min_size(pos2(full.left() + w * 0.28, full.top()), vec2(w * 0.44, full.height()));
        let right_r = egui::Rect::from_min_size(pos2(full.left() + w * 0.72, full.top()), vec2(w * 0.28, full.height()));

        // left: art + title
        ui.scope_builder(UiBuilder::new().max_rect(left_r).layout(Layout::left_to_right(Align::Center)), |ui| {
            let info = self.current_track().map(|t| (t.title.clone(), t.artist.clone(), t.album.clone(), t.path.clone()));
            let cur_idx = self.cur.and_then(|c| self.queue.get(c)).copied();
            let (rect, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
            match (&self.art, &info) {
                (Some((p, tex)), Some((.., path))) if p == path => {
                    egui::Image::new(tex).corner_radius(CornerRadius::same(8)).paint_at(ui, rect);
                }
                (_, Some((title, _, album, _))) => paint_placeholder(ui.painter(), rect, if album == "Unknown Album" { title } else { album }, 8),
                _ => {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), SURFACE);
                }
            }
            ui.vertical(|ui| {
                ui.set_max_width(left_r.width() - 120.0);
                ui.add_space(10.0);
                match &info {
                    Some((t, a, ..)) => {
                        ui.add(egui::Label::new(RichText::new(t).size(15.0).strong()).truncate());
                        ui.add(egui::Label::new(RichText::new(a).size(12.5).color(TEXT_DIM)).truncate());
                    }
                    None => {
                        ui.label(RichText::new("Nothing playing").color(TEXT_DIM));
                    }
                }
            });
            if let Some(idx) = cur_idx {
                let fav = self.is_fav(idx);
                let col = if fav { ACCENT } else { TEXT_DIM };
                if icon_button(ui, Icon::Heart(fav), 30.0, 16.0, col, None).clicked() {
                    self.pending.push(Act::Fav(idx));
                }
            }
        });

        // middle: transport + seek
        ui.scope_builder(UiBuilder::new().max_rect(mid_r), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                let playing = self.audio.has_track() && !self.audio.is_paused();
                ui.horizontal(|ui| {
                    // 5 equal-spaced buttons: 36 + 40 + 48 + 40 + 36 = 200, plus 4 gaps of 10
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let total = 200.0 + 4.0 * 10.0;
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    let shuf = self.saved.shuffle;
                    let r = icon_button(ui, Icon::Shuffle, 36.0, 17.0, if shuf { ACCENT } else { TEXT_DIM }, None)
                        .on_hover_text(if shuf { "Shuffle: on" } else { "Shuffle: off" });
                    if shuf {
                        ui.painter().circle_filled(pos2(r.rect.center().x, r.rect.bottom() - 1.0), 1.8, ACCENT);
                    }
                    if r.clicked() {
                        self.saved.shuffle = !self.saved.shuffle;
                        self.dirty = true;
                    }
                    if icon_button(ui, Icon::Prev, 40.0, 16.0, TEXT, None).clicked() {
                        self.prev();
                    }
                    let icon = if playing { Icon::Pause } else { Icon::Play };
                    if icon_button(ui, icon, 48.0, 18.0, Color32::BLACK, Some(TEXT)).clicked() {
                        self.toggle_play();
                    }
                    if icon_button(ui, Icon::Next, 40.0, 16.0, TEXT, None).clicked() {
                        self.next(false);
                    }
                    let rep = self.saved.repeat;
                    let (col, tip) = match rep {
                        Repeat::Off => (TEXT_DIM, "Repeat: off"),
                        Repeat::All => (ACCENT, "Repeat: all"),
                        Repeat::One => (ACCENT, "Repeat: one"),
                    };
                    let r = icon_button(ui, Icon::Repeat(rep == Repeat::One), 36.0, 17.0, col, None).on_hover_text(tip);
                    if rep != Repeat::Off {
                        ui.painter().circle_filled(pos2(r.rect.center().x, r.rect.bottom() - 1.0), 1.8, ACCENT);
                    }
                    if r.clicked() {
                        self.saved.repeat = match rep {
                            Repeat::Off => Repeat::All,
                            Repeat::All => Repeat::One,
                            Repeat::One => Repeat::Off,
                        };
                        self.dirty = true;
                    }
                });
                let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0).max(0.01);
                let pos = self.audio.position().min(dur);
                let frac = self.seeking.unwrap_or(pos / dur);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let bar_w = (ui.available_width() - 100.0).max(60.0);
                    ui.add_space(0.0);
                    ui.label(RichText::new(fmt_time(frac * dur)).size(11.5).color(TEXT_DIM).monospace());
                    let (v, dragging, committed) = slim_slider(ui, bar_w, frac);
                    ui.label(RichText::new(fmt_time(dur)).size(11.5).color(TEXT_DIM).monospace());
                    if committed {
                        self.audio.seek(v * dur);
                        self.seeking = None;
                    } else if dragging {
                        self.seeking = Some(v);
                    }
                });
            });
        });

        // right: volume
        ui.scope_builder(UiBuilder::new().max_rect(right_r).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.add_space(8.0);
            let (v, _, _) = slim_slider(ui, 110.0, self.audio.volume);
            if (v - self.audio.volume).abs() > 0.001 {
                self.pre_mute = None;
                self.set_volume(v);
            }
            let muted = self.audio.volume <= 0.001;
            if icon_button(ui, Icon::Speaker(muted), 30.0, 16.0, TEXT_DIM, None).on_hover_text("Mute (M)").clicked() {
                self.toggle_mute();
            }
        });
    }

    // ───────────────────────── UI: content ─────────────────────────
    fn header(&mut self, ui: &mut Ui, title: &str, subtitle: Option<String>) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(28.0).strong());
                if let Some(s) = subtitle {
                    ui.label(RichText::new(s).color(TEXT_DIM));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search songs, artists, albums")
                        .desired_width(260.0)
                        .margin(Margin::symmetric(12, 8)),
                );
                if let Some((msg, _)) = &self.status {
                    ui.label(RichText::new(msg).color(ACCENT));
                }
            });
        });
        ui.add_space(10.0);
    }

    fn track_list(&mut self, ui: &mut Ui, ids: &[usize], kind: ListKind) {
        const ROW_H: f32 = 48.0;
        if ids.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Nothing here yet").size(18.0).color(TEXT_DIM));
                if self.saved.tracks.is_empty() {
                    ui.label(RichText::new("Add a folder, or drop music onto this window.").color(TEXT_DIM));
                }
            });
            return;
        }
        let playing_path = self.current_track().map(|t| t.path.clone());
        let playlists: Vec<(usize, String)> = self.saved.playlists.iter().enumerate().map(|(i, p)| (i, p.name.clone())).collect();
        ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, ids.len(), |ui, range| {
            for row in range {
                let idx = ids[row];
                let (title, artist, album, dur, path) = {
                    let t = &self.saved.tracks[idx];
                    (t.title.clone(), t.artist.clone(), t.album.clone(), t.duration, t.path.clone())
                };
                let is_cur = playing_path.as_ref() == Some(&path) && (kind != ListKind::Queue || self.cur == Some(row));
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(8), SURFACE);
                }
                let p = ui.painter();
                let tcol = if is_cur { ACCENT } else { TEXT };
                // index / playing marker
                let num_c = pos2(rect.left() + 24.0, rect.center().y);
                if is_cur {
                    paint_icon(p, Icon::Play, num_c, 10.0, ACCENT);
                } else {
                    p.text(num_c, Align2::CENTER_CENTER, (row + 1).to_string(), FontId::proportional(12.5), TEXT_DIM);
                }
                let art_r = egui::Rect::from_center_size(pos2(rect.left() + 68.0, rect.center().y), vec2(34.0, 34.0));
                paint_placeholder(p, art_r, if album == "Unknown Album" { &title } else { &album }, 6);
                let right_cols = 150.0 + 70.0 + 50.0;
                let text_w = (rect.width() - 100.0 - right_cols).max(120.0);
                let clip = egui::Rect::from_min_size(pos2(rect.left() + 96.0, rect.top()), vec2(text_w * 0.55, ROW_H));
                p.with_clip_rect(clip).text(pos2(clip.left(), rect.center().y - 9.0), Align2::LEFT_CENTER, &title, FontId::proportional(14.5), tcol);
                p.with_clip_rect(clip).text(pos2(clip.left(), rect.center().y + 9.0), Align2::LEFT_CENTER, &artist, FontId::proportional(12.5), TEXT_DIM);
                let album_clip = egui::Rect::from_min_size(pos2(clip.right() + 16.0, rect.top()), vec2(rect.right() - clip.right() - 16.0 - right_cols, ROW_H));
                if album_clip.width() > 40.0 {
                    p.with_clip_rect(album_clip).text(album_clip.left_center(), Align2::LEFT_CENTER, &album, FontId::proportional(13.0), TEXT_DIM);
                }
                p.text(pos2(rect.right() - 20.0, rect.center().y), Align2::RIGHT_CENTER, fmt_time(dur), FontId::proportional(13.0), TEXT_DIM);

                // heart
                let heart_r = egui::Rect::from_center_size(pos2(rect.right() - 80.0, rect.center().y), vec2(28.0, 28.0));
                let fav = self.is_fav(idx);
                let hr = ui.interact(heart_r, resp.id.with("heart"), Sense::click());
                if fav || resp.hovered() || hr.hovered() {
                    paint_icon(ui.painter(), Icon::Heart(fav), heart_r.center(), 17.0, if fav { ACCENT } else { TEXT_DIM });
                }
                if hr.clicked() {
                    self.pending.push(Act::Fav(idx));
                } else if resp.double_clicked() {
                    match kind {
                        ListKind::Queue => self.pending.push(Act::JumpTo(row)),
                        _ => self.pending.push(Act::PlayList(ids.to_vec(), row)),
                    }
                }

                resp.context_menu(|ui| {
                    if ui.button("Play").clicked() {
                        match kind {
                            ListKind::Queue => self.pending.push(Act::JumpTo(row)),
                            _ => self.pending.push(Act::PlayList(ids.to_vec(), row)),
                        }
                        ui.close();
                    }
                    if ui.button("Play next").clicked() {
                        self.pending.push(Act::PlayNext(idx));
                        ui.close();
                    }
                    if ui.button("Add to queue").clicked() {
                        self.pending.push(Act::Enqueue(idx));
                        ui.close();
                    }
                    if ui.button(if fav { "Remove from favorites" } else { "Add to favorites" }).clicked() {
                        self.pending.push(Act::Fav(idx));
                        ui.close();
                    }
                    if !playlists.is_empty() {
                        ui.menu_button("Add to playlist", |ui| {
                            for (pi, name) in &playlists {
                                if ui.button(name).clicked() {
                                    self.pending.push(Act::ToPlaylist(*pi, idx));
                                    ui.close();
                                }
                            }
                        });
                    }
                    match kind {
                        ListKind::Queue => {
                            if ui.button("Remove from queue").clicked() {
                                self.pending.push(Act::RemoveFromQueue(row));
                                ui.close();
                            }
                        }
                        ListKind::Playlist(pl) => {
                            if ui.button("Remove from playlist").clicked() {
                                // `row` is the position in the *unfiltered* playlist only when no search is active
                                if let Some(pos) = self.saved.playlists[pl].tracks.iter().position(|p| *p == path) {
                                    self.pending.push(Act::RemoveFromPlaylist(pl, pos));
                                }
                                ui.close();
                            }
                        }
                        ListKind::Library => {}
                    }
                });
            }
        });
    }

    fn collection_header(&mut self, ui: &mut Ui, title: &str, subtitle: String, seed: &str, ids: &[usize]) {
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("← Back").frame(false)).clicked() {
                let back = match &self.view {
                    View::Album(_) => View::Albums,
                    View::Artist(_) => View::Artists,
                    _ => View::Songs,
                };
                self.pending.push(Act::Nav(back));
            }
        });
        ui.horizontal(|ui| {
            placeholder_art(ui, 120.0, seed, 14);
            ui.vertical(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(title).size(30.0).strong());
                ui.label(RichText::new(subtitle).color(TEXT_DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Play").color(Color32::BLACK).strong()).fill(TEXT).min_size(vec2(90.0, 34.0)).corner_radius(17)).clicked() && !ids.is_empty() {
                        self.pending.push(Act::PlayList(ids.to_vec(), 0));
                    }
                    if ui.add(egui::Button::new("Shuffle").min_size(vec2(90.0, 34.0)).corner_radius(17)).clicked() {
                        self.pending.push(Act::ShuffleAll(ids.to_vec()));
                    }
                });
            });
        });
        ui.add_space(12.0);
    }

    fn grid(&mut self, ui: &mut Ui, cards: Vec<(String, String, View, u8)>) {
        const W: f32 = 168.0;
        let cols = ((ui.available_width() / (W + 18.0)) as usize).max(1);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for chunk in cards.chunks(cols) {
                ui.horizontal_top(|ui| {
                    for (title, sub, target, radius) in chunk {
                        ui.allocate_ui(vec2(W, W + 52.0), |ui| {
                            ui.set_width(W);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let r = placeholder_art(ui, W, title, *radius).on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
                            ui.add(egui::Label::new(RichText::new(sub).size(12.5).color(TEXT_DIM)).truncate());
                            if r.clicked() {
                                self.pending.push(Act::Nav(target.clone()));
                            }
                        });
                    }
                });
                ui.add_space(8.0);
            }
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        let q = self.search.trim().to_lowercase();
        let all: Vec<usize> = (0..self.saved.tracks.len()).filter(|&i| self.matches(i, &q)).collect();
        match self.view.clone() {
            View::Songs => {
                let total: f32 = all.iter().map(|&i| self.saved.tracks[i].duration).sum();
                self.header(ui, "Songs", Some(format!("{} songs · {}", all.len(), human_len(total))));
                self.track_list(ui, &all, ListKind::Library);
            }
            View::Favorites => {
                let ids: Vec<usize> = all.into_iter().filter(|&i| self.is_fav(i)).collect();
                self.header(ui, "Favorites", Some(format!("{} songs", ids.len())));
                self.track_list(ui, &ids, ListKind::Library);
            }
            View::Queue => {
                self.header(ui, "Queue", Some(format!("{} songs", self.queue.len())));
                if !self.queue.is_empty() && ui.button("Clear queue").clicked() {
                    self.pending.push(Act::ClearQueue);
                }
                let ids = self.queue.clone();
                self.track_list(ui, &ids, ListKind::Queue);
            }
            View::Albums => {
                let mut map: BTreeMap<String, String> = BTreeMap::new();
                for &i in &all {
                    let t = &self.saved.tracks[i];
                    map.entry(t.album.clone()).or_insert_with(|| t.artist.clone());
                }
                self.header(ui, "Albums", Some(format!("{} albums", map.len())));
                let cards = map.into_iter().map(|(a, ar)| (a.clone(), ar, View::Album(a), 14u8)).collect();
                self.grid(ui, cards);
            }
            View::Artists => {
                let mut map: BTreeMap<String, usize> = BTreeMap::new();
                for &i in &all {
                    *map.entry(self.saved.tracks[i].artist.clone()).or_default() += 1;
                }
                self.header(ui, "Artists", Some(format!("{} artists", map.len())));
                let cards = map.into_iter().map(|(a, n)| (a.clone(), format!("{n} songs"), View::Artist(a), 84u8)).collect();
                self.grid(ui, cards);
            }
            View::Album(name) => {
                let ids: Vec<usize> = (0..self.saved.tracks.len()).filter(|&i| self.saved.tracks[i].album == name && self.matches(i, &q)).collect();
                let artist = ids.first().map(|&i| self.saved.tracks[i].artist.clone()).unwrap_or_default();
                let total: f32 = ids.iter().map(|&i| self.saved.tracks[i].duration).sum();
                self.collection_header(ui, &name, format!("{artist} · {} songs · {}", ids.len(), human_len(total)), &name, &ids);
                self.track_list(ui, &ids, ListKind::Library);
            }
            View::Artist(name) => {
                let ids: Vec<usize> = (0..self.saved.tracks.len()).filter(|&i| self.saved.tracks[i].artist == name && self.matches(i, &q)).collect();
                self.collection_header(ui, &name, format!("{} songs", ids.len()), &name, &ids);
                self.track_list(ui, &ids, ListKind::Library);
            }
            View::Playlist(pi) => {
                let Some(pl) = self.saved.playlists.get(pi).cloned() else {
                    self.view = View::Songs;
                    return;
                };
                let ids: Vec<usize> = pl.tracks.iter().filter_map(|p| self.index.get(p).copied()).filter(|&i| self.matches(i, &q)).collect();
                self.header(ui, &pl.name, Some(format!("{} songs", ids.len())));
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Play").color(Color32::BLACK).strong()).fill(TEXT).min_size(vec2(90.0, 34.0)).corner_radius(17)).clicked() && !ids.is_empty() {
                        self.pending.push(Act::PlayList(ids.clone(), 0));
                    }
                    if ui.add(egui::Button::new("Shuffle").min_size(vec2(90.0, 34.0)).corner_radius(17)).clicked() {
                        self.pending.push(Act::ShuffleAll(ids.clone()));
                    }
                    if ui.add(egui::Button::new("Delete playlist").min_size(vec2(0.0, 34.0)).corner_radius(17)).clicked() {
                        self.pending.push(Act::DeletePlaylist(pi));
                    }
                });
                ui.add_space(6.0);
                self.track_list(ui, &ids, ListKind::Playlist(pi));
            }
        }
    }
}

fn human_len(secs: f32) -> String {
    let m = (secs / 60.0) as u32;
    if m >= 60 {
        format!("{} hr {} min", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

impl eframe::App for Aurora {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        egui::Panel::bottom("player")
            .exact_size(104.0)
            .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin::symmetric(16, 12)))
            .show(ui, |ui| self.player_bar(ui));

        egui::Panel::left("sidebar")
            .exact_size(232.0)
            .resizable(false)
            .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin::symmetric(14, 12)))
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(28, 22)))
            .show(ui, |ui| self.content(ui));

        // drop overlay
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ctx.content_rect();
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(190));
            p.text(r.center(), Align2::CENTER_CENTER, "Drop music or folders to add them", FontId::proportional(26.0), TEXT);
        }

        for act in std::mem::take(&mut self.pending) {
            self.apply(&ctx, act);
        }
    }

    fn on_exit(&mut self) {
        self.save();
    }
}
