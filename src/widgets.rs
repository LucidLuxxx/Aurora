use crate::theme::*;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Heart(bool),
    Speaker(bool), // muted?
    Plus,
    Shuffle,
    Repeat(bool), // repeat-one?
}

pub fn paint_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, col: Color32) {
    let h = s / 2.0;
    match icon {
        Icon::Play => {
            let pts = vec![pos2(c.x - h * 0.6, c.y - h), pos2(c.x - h * 0.6, c.y + h), pos2(c.x + h, c.y)];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        Icon::Pause => {
            let w = s * 0.28;
            p.rect_filled(Rect::from_center_size(pos2(c.x - w, c.y), vec2(w, s)), CornerRadius::same(2), col);
            p.rect_filled(Rect::from_center_size(pos2(c.x + w, c.y), vec2(w, s)), CornerRadius::same(2), col);
        }
        Icon::Next | Icon::Prev => {
            let d = if icon == Icon::Next { 1.0 } else { -1.0 };
            let tri = vec![
                pos2(c.x - d * h * 0.9, c.y - h * 0.9),
                pos2(c.x - d * h * 0.9, c.y + h * 0.9),
                pos2(c.x + d * h * 0.5, c.y),
            ];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            p.rect_filled(
                Rect::from_center_size(pos2(c.x + d * h * 0.8, c.y), vec2(s * 0.16, s * 0.9)),
                CornerRadius::same(1),
                col,
            );
        }
        Icon::Heart(filled) => {
            // parametric heart outline
            let pts: Vec<Pos2> = (0..48)
                .map(|i| {
                    let t = i as f32 / 48.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                    pos2(c.x + x / 17.0 * h, c.y - y / 17.0 * h + h * 0.1)
                })
                .collect();
            if filled {
                // fan triangulation from the centre is valid for this star-shaped outline
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(c, col);
                for pt in &pts {
                    mesh.colored_vertex(*pt, col);
                }
                let n = pts.len() as u32;
                for i in 0..n {
                    mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                p.add(Shape::mesh(mesh));
            }
            // per-segment drawing avoids miter spikes at the heart's sharp cusps
            let n = pts.len();
            for i in 0..n {
                p.line_segment([pts[i], pts[(i + 1) % n]], Stroke::new(1.6, col));
            }
        }
        Icon::Speaker(muted) => {
            // Everything is mirrored around c.y. The glyph spans x in [-h, +h].
            let cx = c.x - h * 0.15;
            // box
            p.rect_filled(
                Rect::from_min_max(pos2(cx - h * 0.85, c.y - h * 0.32), pos2(cx - h * 0.35, c.y + h * 0.32)),
                CornerRadius::same(1),
                col,
            );
            // cone (convex quad)
            let cone = vec![
                pos2(cx - h * 0.4, c.y - h * 0.32),
                pos2(cx + h * 0.2, c.y - h * 0.8),
                pos2(cx + h * 0.2, c.y + h * 0.8),
                pos2(cx - h * 0.4, c.y + h * 0.32),
            ];
            p.add(Shape::convex_polygon(cone, col, Stroke::NONE));
            if muted {
                let st = Stroke::new(1.6, col);
                let x0 = cx + h * 0.5;
                p.line_segment([pos2(x0, c.y - h * 0.4), pos2(x0 + h * 0.6, c.y + h * 0.4)], st);
                p.line_segment([pos2(x0, c.y + h * 0.4), pos2(x0 + h * 0.6, c.y - h * 0.4)], st);
            } else {
                for r in [0.45f32, 0.85] {
                    let pts: Vec<Pos2> = (0..=12)
                        .map(|i| {
                            let t = (i as f32 / 12.0 - 0.5) * 1.5; // -0.75..0.75 rad
                            pos2(cx + h * 0.2 + h * r * t.cos(), c.y + h * r * t.sin())
                        })
                        .collect();
                    p.add(Shape::line(pts, Stroke::new(1.6, col)));
                }
            }
        }
        Icon::Shuffle => {
            let st = Stroke::new(1.7, col);
            let (l, r) = (c.x - h * 0.85, c.x + h * 0.65);
            let (t, b) = (c.y - h * 0.5, c.y + h * 0.5);
            let m1 = c.x - h * 0.2;
            let m2 = c.x + h * 0.2;
            p.add(Shape::line(vec![pos2(l, t), pos2(m1, t), pos2(m2, b), pos2(r, b)], st));
            p.add(Shape::line(vec![pos2(l, b), pos2(m1, b), pos2(m2, t), pos2(r, t)], st));
            for y in [t, b] {
                let tri = vec![pos2(r + h * 0.3, y), pos2(r - h * 0.1, y - h * 0.3), pos2(r - h * 0.1, y + h * 0.3)];
                p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            }
        }
        Icon::Repeat(one) => {
            let st = Stroke::new(1.7, col);
            let (l, r) = (c.x - h * 0.85, c.x + h * 0.85);
            let (t, b) = (c.y - h * 0.5, c.y + h * 0.5);
            // top: left side up, across to the right, arrow pointing right
            p.add(Shape::line(vec![pos2(l, c.y + h * 0.1), pos2(l, t), pos2(r - h * 0.25, t)], st));
            let tri = vec![pos2(r + h * 0.15, t), pos2(r - h * 0.25, t - h * 0.3), pos2(r - h * 0.25, t + h * 0.3)];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            // bottom: the same shape rotated 180 degrees
            p.add(Shape::line(vec![pos2(r, c.y - h * 0.1), pos2(r, b), pos2(l + h * 0.25, b)], st));
            let tri = vec![pos2(l - h * 0.15, b), pos2(l + h * 0.25, b - h * 0.3), pos2(l + h * 0.25, b + h * 0.3)];
            p.add(Shape::convex_polygon(tri, col, Stroke::NONE));
            if one {
                p.text(c, egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(h * 0.95), col);
            }
        }
        Icon::Plus => {
            let st = Stroke::new(2.0, col);
            p.line_segment([pos2(c.x - h * 0.7, c.y), pos2(c.x + h * 0.7, c.y)], st);
            p.line_segment([pos2(c.x, c.y - h * 0.7), pos2(c.x, c.y + h * 0.7)], st);
        }
    }
}

/// Round, hover-aware icon button.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, icon_size: f32, color: Color32, filled_bg: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    if let Some(bg) = filled_bg {
        let bg = if hovered { bg.gamma_multiply(1.12) } else { bg };
        ui.painter().circle_filled(rect.center(), size / 2.0, bg);
    } else if hovered {
        ui.painter().circle_filled(rect.center(), size / 2.0, SURFACE_HI);
    }
    paint_icon(ui.painter(), icon, rect.center(), icon_size, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Slim slider used for seeking and volume. `value` and the return value are in 0..=1.
/// Returns (new_value, dragging, committed) where committed is true on release/click.
pub fn slim_slider(ui: &mut Ui, width: f32, value: f32) -> (f32, bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let mut v = value;
    let mut committed = false;
    if resp.dragged() || resp.clicked() || resp.drag_stopped() {
        if let Some(pos) = resp.interact_pointer_pos() {
            v = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        committed = true;
    }
    let active = resp.hovered() || resp.dragged();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), if active { 6.0 } else { 4.0 }));
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(3), SURFACE_HI);
    let mut fill = track;
    fill.set_right(track.left() + track.width() * v);
    painter.rect_filled(fill, CornerRadius::same(3), if active { ACCENT } else { TEXT });
    if active {
        painter.circle_filled(pos2(fill.right(), rect.center().y), 6.0, Color32::WHITE);
    }
    (v, resp.dragged(), committed)
}

/// Deterministic gradient-ish placeholder art for a name.
pub fn placeholder_art(ui: &mut Ui, size: f32, seed: &str, radius: u8) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    paint_placeholder(ui.painter(), rect, seed, radius);
    resp
}

pub fn paint_placeholder(p: &Painter, rect: Rect, seed: &str, radius: u8) {
    let mut h: u32 = 2166136261;
    for b in seed.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    let hue = (h % 360) as f32 / 360.0;
    let top: Color32 = egui::ecolor::Hsva::new(hue, 0.55, 0.62, 1.0).into();
    let bot: Color32 = egui::ecolor::Hsva::new((hue + 0.12) % 1.0, 0.65, 0.28, 1.0).into();
    let r = CornerRadius::same(radius);
    p.rect_filled(rect, r, bot);
    let mut upper = rect;
    upper.set_bottom(rect.center().y);
    p.rect_filled(upper, CornerRadius { nw: radius, ne: radius, sw: 0, se: 0 }, top.gamma_multiply(0.55));
    let initial = seed.chars().find(|c| c.is_alphanumeric()).unwrap_or('♪').to_uppercase().to_string();
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(rect.width() * 0.42),
        Color32::from_white_alpha(200),
    );
}

pub fn fmt_time(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
