use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(13, 14, 19);
pub const SIDEBAR: Color32 = Color32::from_rgb(18, 19, 26);
pub const SURFACE: Color32 = Color32::from_rgb(26, 28, 38);
pub const SURFACE_HI: Color32 = Color32::from_rgb(36, 39, 53);
pub const ACCENT: Color32 = Color32::from_rgb(139, 108, 255);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(70, 56, 130);
pub const TEXT: Color32 = Color32::from_rgb(236, 237, 244);
pub const TEXT_DIM: Color32 = Color32::from_rgb(138, 142, 163);

pub fn apply(ctx: &egui::Context) {
    // Use Segoe UI on Windows for a native look; fall back to egui's bundled fonts.
    let mut fonts = FontDefinitions::default();
    for path in [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\segoeuib.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            let name = path.rsplit('\\').next().unwrap_or("segoe").to_string();
            fonts.font_data.insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
            if name == "segoeui.ttf" {
                fonts.families.entry(FontFamily::Proportional).or_default().insert(0, name);
            }
        }
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = SURFACE;
    v.faint_bg_color = Color32::from_rgb(20, 22, 30);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.window_stroke = Stroke::new(1.0, SURFACE_HI);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    let r = CornerRadius::same(8);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, SURFACE_HI);
    v.widgets.inactive.bg_fill = SURFACE;
    v.widgets.inactive.weak_bg_fill = SURFACE;
    v.widgets.hovered.bg_fill = SURFACE_HI;
    v.widgets.hovered.weak_bg_fill = SURFACE_HI;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.active.bg_fill = ACCENT_DIM;
    v.widgets.active.weak_bg_fill = ACCENT_DIM;
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.scroll.bar_width = 8.0;
    });
}
