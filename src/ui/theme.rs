//! Colores, tipografía y medidas tomados de salazarparis.com.
use eframe::egui::{self, *};
use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x12);
pub const BODY: Color32 = Color32::from_rgb(0x2b, 0x30, 0x3b);
pub const MUTED: Color32 = Color32::from_rgb(0x59, 0x60, 0x70);
pub const LINE: Color32 = Color32::from_rgb(0xe3, 0xe5, 0xea);
pub const SURFACE: Color32 = Color32::from_rgb(0xf3, 0xf4, 0xf6);
pub const ACCENT: Color32 = Color32::from_rgb(0x24, 0x48, 0xff);
pub const DANGER: Color32 = Color32::from_rgb(0xd9, 0x2d, 0x20);
pub const DANGER_OVER: Color32 = Color32::from_rgb(0xb4, 0x23, 0x18);
pub const BG: Color32 = Color32::WHITE;

pub const WRAP: f32 = 980.0;
pub const SIDE_W: f32 = 248.0;
/// Alto de un accesorio en su lista.
pub const ROW: f32 = 44.0;
/// Dónde empieza el nombre, después del orden y el ícono.
pub const NAME_X: f32 = 106.0;
/// Ancho reservado a la derecha para el estado.
pub const STATE_W: f32 = 210.0;

#[derive(Clone, Copy)]
pub enum W {
    Regular,
    Medium,
    Semi,
}

pub fn font(w: W, size: f32) -> FontId {
    let family = match w {
        W::Regular => FontFamily::Proportional,
        W::Medium => FontFamily::Name("medium".into()),
        W::Semi => FontFamily::Name("semi".into()),
    };
    FontId::new(size, family)
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    for (name, bytes) in [
        ("regular", &include_bytes!("../../assets/Geist-Regular.ttf")[..]),
        ("medium", &include_bytes!("../../assets/Geist-Medium.ttf")[..]),
        ("semi", &include_bytes!("../../assets/Geist-SemiBold.ttf")[..]),
    ] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    f.families.insert(FontFamily::Proportional, vec!["regular".into()]);
    f.families.insert(FontFamily::Monospace, vec!["regular".into()]);
    f.families.insert(FontFamily::Name("medium".into()), vec!["medium".into()]);
    f.families.insert(FontFamily::Name("semi".into()), vec!["semi".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Light);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, font(W::Semi, 40.0)),
            (TextStyle::Body, font(W::Regular, 15.0)),
            (TextStyle::Button, font(W::Medium, 15.0)),
            (TextStyle::Small, font(W::Regular, 13.0)),
            (TextStyle::Monospace, font(W::Regular, 14.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(12.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.spacing.slider_width = 180.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        *v = Visuals::light();
        v.panel_fill = BG;
        v.window_fill = BG;
        v.extreme_bg_color = BG;
        v.override_text_color = None;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, BG);
        v.slider_trailing_fill = true;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(14);
        let r = CornerRadius::same(8);
        for (w, bg, line, fg) in [
            (&mut v.widgets.noninteractive, BG, LINE, BODY),
            (&mut v.widgets.inactive, BG, LINE, INK),
            (&mut v.widgets.hovered, SURFACE, LINE, INK),
            (&mut v.widgets.active, SURFACE, INK, INK),
            (&mut v.widgets.open, SURFACE, LINE, INK),
        ] {
            w.bg_fill = if bg == BG { LINE } else { bg };
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.5, fg);
            w.corner_radius = r;
            w.expansion = 0.0;
        }
    });
}
