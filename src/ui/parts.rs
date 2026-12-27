//! Piezas reutilizables de la interfaz.
use super::theme::*;
use crate::model::Kind;
use eframe::egui::{self, text::LayoutJob, *};
use std::sync::Arc;

/// Una línea de texto que se corta con "…" si no cabe.
pub fn line(p: &Painter, text: &str, f: FontId, color: Color32, spacing: f32, max: f32) -> Arc<Galley> {
    let mut j = LayoutJob::single_section(text.into(), TextFormat { font_id: f, color, extra_letter_spacing: spacing, ..Default::default() });
    j.wrap.max_width = max.max(10.0);
    j.wrap.max_rows = 1;
    j.wrap.break_anywhere = true;
    p.layout_job(j)
}

/// Nombre de una fila, centrado en `c`. Con `under`, un segundo renglón gris aclara qué es.
/// Devuelve si algo no cupo.
pub fn row_name(p: &Painter, x: f32, c: f32, name: &str, under: Option<&str>, ink: Color32, wide: f32) -> bool {
    let t = line(p, name, font(W::Semi, if under.is_some() { 14.0 } else { 14.5 }), ink, -0.3, wide);
    let u = under.map(|u| line(p, u, font(W::Regular, 12.5), MUTED, 0.0, wide));
    let cut = t.elided || u.as_ref().is_some_and(|u| u.elided);
    let high = t.size().y;
    let top = c - (high + u.as_ref().map_or(0.0, |u| u.size().y)) / 2.0;
    put(p, pos2(x, top), t);
    if let Some(u) = u {
        put(p, pos2(x, top + high), u);
    }
    cut
}

pub fn put(p: &Painter, pos: Pos2, g: Arc<Galley>) -> f32 {
    let w = g.size().x;
    p.galley(pos, g, INK);
    w
}

pub fn text(ui: &mut Ui, s: impl Into<String>, w: W, size: f32, color: Color32) -> Response {
    ui.add(Label::new(RichText::new(s).font(font(w, size)).color(color)).wrap())
}

pub fn muted(ui: &mut Ui, s: impl Into<String>) -> Response {
    text(ui, s, W::Regular, 15.0, MUTED)
}

pub fn heading(ui: &mut Ui, s: &str, size: f32, color: Color32) {
    ui.add(Label::new(RichText::new(s).font(font(W::Semi, size)).color(color).extra_letter_spacing(-size * 0.04).line_height(Some(size * 1.08))).wrap());
}

fn button_like(ui: &mut Ui, label: &str, fill: Color32, over: Color32, ink: Color32, border: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(label.into(), font(W::Medium, 15.0), ink);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 32.0, ui.spacing().interact_size.y + 4.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let bg = if r.hovered() { over } else { fill };
    ui.painter().rect(rect, 10, bg, Stroke::new(1.0, border), StrokeKind::Inside);
    focus_ring(ui, &r, rect, 10);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, ink);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary(ui: &mut Ui, label: &str) -> Response {
    button_like(ui, label, INK, BODY, BG, INK)
}

/// El azul de la marca, para lo que falta activar: resalta sobre el aviso gris.
pub fn accent(ui: &mut Ui, label: &str) -> Response {
    button_like(ui, label, ACCENT, Color32::from_rgb(0x1a, 0x38, 0xd6), BG, ACCENT)
}

pub fn secondary(ui: &mut Ui, label: &str) -> Response {
    button_like(ui, label, BG, SURFACE, INK, LINE)
}

/// Ocupa el lugar de "Guardar" un momento, para confirmar que sí se guardó.
pub fn saved_mark(ui: &mut Ui) {
    button_like(ui, t!("Guardado"), BG, BG, ACCENT, ACCENT).on_hover_cursor(CursorIcon::Default);
}

/// Para eliminar o desinstalar: rojo con letras blancas, un poco más oscuro al pasar el mouse.
pub fn danger(ui: &mut Ui, label: &str) -> Response {
    if !ui.is_enabled() {
        // En gris: un rojo apagado todavía parece que se puede usar.
        return button_like(ui, label, LINE, LINE, INK, Color32::TRANSPARENT);
    }
    button_like(ui, label, DANGER, DANGER_OVER, BG, Color32::TRANSPARENT)
}

/// Marca visible al moverse con el teclado.
pub fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(3.0), radius + 3, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
    }
}

/// Botones al final de una fila ya dibujada. No mueven lo que sigue, haya botones o no.
pub fn row_buttons(ui: &mut Ui, row: Rect, wide: f32, add: impl FnOnce(&mut Ui)) {
    let right = Rect::from_min_max(pos2(row.right() - wide, row.top()), row.max);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.spacing_mut().interact_size.y = 26.0;
    add(&mut ui);
}

/// Ícono de la app, dibujado para que salga nítido a cualquier escala.
/// Son las medidas de `assets/icon.png`, en una cuadrícula de 256.
pub fn logo(p: &Painter, at: Pos2, size: f32) {
    let k = size / 256.0;
    let part = |w: f32, h: f32, r: f32, c: Color32| {
        p.rect_filled(Rect::from_center_size(at + Vec2::splat(size / 2.0), vec2(w, h) * k), r * k, c);
    };
    part(256.0, 256.0, 58.0, INK);
    part(192.0, 108.0, 54.0, BG);
    part(150.0, 66.0, 33.0, INK);
    part(104.0, 24.0, 12.0, Color32::from_rgb(0x5b, 0x76, 0xff));
}

/// Lo último que se movió una barra de scroll.
#[derive(Clone, Copy)]
struct Moved {
    offset: f32,
    at: f64,
    pass: u64,
}

/// Cuánto se queda la barra después de moverse y cuánto tarda en irse, en segundos.
const BAR_STAYS: f32 = 1.0;
const BAR_FADES: f32 = 0.3;

/// Contenido con una barra gruesa y su carril, que se ve al abrirlo, mientras se mueve y al
/// acercarle el mouse. Quieta, desaparece.
/// El carril toma el color de fondo de los campos: dentro del contenido hay que regresarlo a blanco.
pub fn scrolling<R>(ui: &mut Ui, name: impl std::hash::Hash + std::fmt::Debug, show: impl FnOnce(&mut Ui) -> scroll_area::ScrollAreaOutput<R>) -> R {
    let id = Id::unique(("barra", name));
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    let before = ui.data(|d| d.get_temp::<Moved>(id));
    let at = before.filter(|m| pass <= m.pass + 1).map_or(now, |m| m.at);
    let idle = (now - at) as f32;
    let seen = 1.0 - ((idle - BAR_STAYS) / BAR_FADES).clamp(0.0, 1.0);
    show_scroll(ui.style_mut(), seen);
    let out = show(ui);
    let offset = out.state.clamped_offset().y;
    let moved = before.is_some_and(|m| m.offset != offset);
    if moved || seen > 0.0 {
        let wait = if moved { 0.0 } else { (BAR_STAYS - idle).max(0.0) };
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(wait));
    }
    ui.data_mut(|d| d.insert_temp(id, Moved { offset, at: if moved { now } else { at }, pass }));
    out.inner
}

/// `seen`: qué tan visible está mientras nadie la toca, de 0 a 1.
fn show_scroll(s: &mut Style, seen: f32) {
    s.spacing.scroll = style::ScrollStyle {
        bar_width: 12.0,
        floating_width: 10.0,
        bar_outer_margin: 4.0,
        handle_min_length: 48.0,
        dormant_background_opacity: seen,
        active_background_opacity: seen,
        interact_background_opacity: 1.0,
        dormant_handle_opacity: 0.5 * seen,
        active_handle_opacity: 0.5 * seen,
        interact_handle_opacity: 0.8,
        ..style::ScrollStyle::floating()
    };
    s.visuals.extreme_bg_color = LINE;
}

/// Lista desplegable larga: con la misma barra a un lado del texto, a la vista mientras está abierta.
pub fn long_menu(s: &mut Style) {
    show_scroll(s, 1.0);
    s.spacing.scroll.floating_allocated_width = 18.0;
}

/// Selector de una sola opción, con la elegida en blanco sobre gris.
pub fn tabs(ui: &mut Ui, names: &[&str], on: usize, high: f32, width: f32) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, high), Sense::hover());
    ui.painter().rect_filled(rect, 10, SURFACE);
    let (inner, w) = (rect.shrink(3.0), (width - 6.0) / names.len() as f32);
    let mut out = None;
    for (i, name) in names.iter().enumerate() {
        let r = Rect::from_min_size(inner.min + vec2(w * i as f32, 0.0), vec2(w, inner.height()));
        let e = ui.interact(r, ui.scope_id().with(("tab", names[0], i)), Sense::click());
        e.widget_info(|| WidgetInfo::selected(Role::Tab, true, i == on, *name));
        if i == on {
            ui.painter().rect(r, 8, BG, Stroke::new(1.0, LINE), StrokeKind::Inside);
        }
        let ink = if i == on || e.hovered() { INK } else { MUTED };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, name, font(W::Medium, 14.0), ink);
        focus_ring(ui, &e, r, 8);
        if e.on_hover_cursor(CursorIcon::PointingHand).clicked() && i != on {
            out = Some(i);
        }
    }
    out
}

/// Botón de sección en la barra lateral.
pub fn side_item(ui: &mut Ui, label: &str, on: bool, badge: usize) -> bool {
    let (rect, r) = side_row(ui, label, on, 15.0, 20.0, badge);
    r.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, label));
    focus_ring(ui, &r, rect, 8);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Sección que está dentro de un grupo. La línea de la izquierda las une con su título.
pub fn side_child(ui: &mut Ui, label: &str, on: bool, badge: usize) -> bool {
    let gap = ui.spacing().item_spacing.y;
    let from = ui.cursor().min + vec2(18.0, 0.0);
    ui.painter().vline(from.x, from.y..=from.y + SIDE_ROW + gap, Stroke::new(1.0, LINE));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(24.0);
        let (rect, r) = side_row(ui, label, on, 14.0, 20.0, badge);
        r.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, label));
        focus_ring(ui, &r, rect, 8);
        r.on_hover_cursor(CursorIcon::PointingHand).clicked()
    })
    .inner
}

/// Título de un grupo que se abre y se cierra. `open` va de 0 a 1 mientras se mueve.
pub fn side_group(ui: &mut Ui, label: &str, on: bool, open: f32, badge: usize) -> bool {
    let (rect, r) = side_row(ui, label, on, 15.0, 44.0, badge);
    // Como encendido o apagado: con "desplegado", un lector de pantalla no podría presionarlo.
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, open > 0.5, label));
    // La punta mira a la derecha cerrado y hacia abajo abierto.
    let c = rect.right_center() - vec2(20.0, 0.0);
    let turn = emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
    let tip = [vec2(-2.2, -4.4), vec2(2.2, 0.0), vec2(-2.2, 4.4)].map(|v| c + turn * v);
    let ink = if on { BG } else if r.hovered() { INK } else { MUTED };
    ui.painter().add(Shape::line(tip.to_vec(), Stroke::new(1.7, ink)));
    focus_ring(ui, &r, rect, 8);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

const SIDE_ROW: f32 = 36.0;

/// Fondo, nombre y avisos de un renglón del menú. `end`: a qué distancia de la orilla van los avisos.
fn side_row(ui: &mut Ui, label: &str, on: bool, size: f32, end: f32, badge: usize) -> (Rect, Response) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), SIDE_ROW), Sense::click());
    let p = ui.painter();
    let (bg, ink) = match (on, r.hovered()) {
        (true, _) => (INK, BG),
        (_, true) => (SURFACE, INK),
        _ => (Color32::TRANSPARENT, MUTED),
    };
    p.rect_filled(rect, 8, bg);
    let g = line(p, label, font(W::Medium, size), ink, 0.0, rect.width() - 14.0 - if badge > 0 { end + 14.0 } else { 6.0 });
    put(p, rect.left_center() + vec2(14.0, -g.size().y / 2.0), g);
    if badge > 0 {
        let c = rect.right_center() - vec2(end, 0.0);
        p.circle_filled(c, 10.0, ACCENT);
        p.text(c, Align2::CENTER_CENTER, badge.to_string(), font(W::Semi, 12.0), BG);
    }
    (rect, r)
}

/// Fila de Configuración: título, explicación y espacio a la derecha para su control.
pub fn setting_row(ui: &mut Ui, title: &str, help: &str, side: f32, sense: Sense) -> (Rect, Response) {
    let w = ui.available_width();
    let h = ui.painter().layout(help.into(), font(W::Regular, 14.0), MUTED, w - side);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 34.0 + h.size().y + 22.0), sense);
    let p = ui.painter();
    p.text(rect.left_top() + vec2(0.0, 14.0), Align2::LEFT_TOP, title, font(W::Semi, 17.0), INK);
    p.galley(rect.left_top() + vec2(0.0, 40.0), h, MUTED);
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, LINE));
    (rect, r)
}

/// La "i" que explica un ajuste. Se queda abierta mientras el mouse está encima, aunque se le dé clic.
pub fn info(ui: &Ui, at: Pos2, name: &str, help: &str) {
    let r = ui.interact(Rect::from_center_size(at, vec2(22.0, 28.0)), ui.scope_id().with(("info", name)), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("Qué es {0}. {1}", name, help)));
    let on = r.hovered() || r.has_focus();
    let ink = if on { ACCENT } else { MUTED };
    let p = ui.painter();
    p.circle_stroke(at, 7.5, Stroke::new(1.3, ink));
    p.circle_filled(at - vec2(0.0, 3.4), 1.1, ink);
    p.line_segment([at - vec2(0.0, 0.8), at + vec2(0.0, 3.9)], Stroke::new(1.6, ink));
    let mut t = Tooltip::for_widget(&r);
    t.popup = t.popup.open(on);
    t.show(|ui| {
        ui.set_max_width(320.0);
        text(ui, help, W::Regular, 14.0, BODY);
    });
}

/// Interruptor con título y explicación.
pub fn switch(ui: &mut Ui, title: &str, help: &str, on: bool) -> bool {
    let (rect, r) = setting_row(ui, title, help, 80.0, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, title));
    let t = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), vec2(44.0, 26.0));
    knob(ui, t, r.id, on);
    focus_ring(ui, &r, t, 13);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Dos decisiones lado a lado, cada una en una tarjeta grande que se presiona completa:
/// nombre, explicación y si está encendida. Las letras son las de `setting_row`: lo que resalta
/// es el recuadro. Devuelve si se presionó cada una.
pub fn big_switches(ui: &mut Ui, all: [(&str, &str, bool); 2]) -> [bool; 2] {
    const PAD: f32 = 20.0;
    const GAP: f32 = 16.0;
    let wide = (ui.available_width() - GAP) / 2.0;
    let help = all.map(|a| ui.painter().layout(a.1.into(), font(W::Regular, 14.0), MUTED, wide - PAD * 2.0));
    // Del mismo alto, aunque una explicación sea más larga.
    let high = PAD * 2.0 + 26.0 + 8.0 + help.iter().map(|h| h.size().y).fold(0.0, f32::max) + 14.0 + 18.0;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    let mut hit = [false; 2];
    for (i, ((title, _, on), help)) in all.into_iter().zip(help).enumerate() {
        let rect = Rect::from_min_size(area.min + vec2((wide + GAP) * i as f32, 0.0), vec2(wide, high));
        let r = ui.interact(rect, ui.scope_id().with(("decision", i)), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, title));
        let p = ui.painter();
        let border = if on { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, if r.hovered() { INK } else { LINE }) };
        p.rect(rect, 12, if r.hovered() { SURFACE } else { BG }, border, StrokeKind::Inside);
        let at = rect.min + Vec2::splat(PAD);
        let name = line(p, title, font(W::Semi, 17.0), INK, 0.0, wide - PAD * 2.0 - 56.0);
        put(p, pos2(at.x, at.y + 13.0 - name.size().y / 2.0), name);
        put(p, at + vec2(0.0, 34.0), help);
        let c = pos2(at.x, rect.bottom() - PAD - 9.0);
        let (state, ink) = if on { (t!("Activado"), ACCENT) } else { (t!("Apagado"), MUTED) };
        p.circle_filled(c + vec2(3.5, 0.0), 3.5, ink);
        p.text(c + vec2(14.0, 0.0), Align2::LEFT_CENTER, state, font(W::Medium, 14.0), ink);
        knob(ui, Rect::from_center_size(pos2(rect.right() - PAD - 22.0, at.y + 13.0), vec2(44.0, 26.0)), r.id, on);
        focus_ring(ui, &r, rect, 12);
        hit[i] = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    hit
}

fn knob(ui: &Ui, t: Rect, id: Id, on: bool) {
    let (k, r) = (ui.ctx().animate_bool(id, on), t.height() / 2.0);
    ui.painter().rect_filled(t, r, LINE.lerp_to_gamma(ACCENT, k));
    ui.painter().circle_filled(pos2(egui::lerp(t.left() + r..=t.right() - r, k), t.center().y), r - 3.0, BG);
}

/// Retícula de puntos con un velo azul, como la portada del sitio.
pub fn dots(rect: Rect) -> Shape {
    let mut out = vec![];
    const STEP: f32 = 26.0;
    let glow = [(rect.left_top() + vec2(rect.width() * 0.62, 30.0), 240.0), (rect.left_bottom() + vec2(rect.width() * 0.92, -20.0), 200.0)];
    let base = Color32::from_rgb(0xdc, 0xdf, 0xe8);
    let mut y = rect.top() + 13.0;
    while y < rect.bottom() {
        // Se desvanece hacia abajo para no competir con el contenido.
        let fade = 1.0 - ((y - rect.top()) / rect.height()).powi(3);
        let mut x = rect.left() + 13.0;
        while x < rect.right() {
            let at = pos2(x, y);
            let k = glow.iter().map(|(c, r)| (1.0 - c.distance(at) / r).max(0.0)).fold(0.0, f32::max);
            out.push(Shape::circle_filled(at, 1.0 + k, base.lerp_to_gamma(ACCENT, k * 0.75).gamma_multiply(fade)));
            x += STEP;
        }
        y += STEP;
    }
    Shape::Vec(out)
}

/// Fondo de lienzo: gris claro con una retícula pareja de puntos.
pub fn canvas(p: &Painter, rect: Rect) {
    const STEP: f32 = 20.0;
    p.rect(rect, 14, SURFACE, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let dot = Color32::from_rgb(0xcb, 0xcf, 0xd8);
    // Centrada, para que el margen sea igual a los dos lados.
    let n = ((rect.size() - Vec2::splat(STEP)) / STEP).floor();
    let from = rect.center() - n * STEP / 2.0;
    for i in 0..=n.x as usize {
        for j in 0..=n.y as usize {
            p.circle_filled(from + vec2(i as f32, j as f32) * STEP, 1.1, dot);
        }
    }
}

/// Ícono de línea dentro de un recuadro.
pub fn icon(p: &Painter, rect: Rect, kind: Kind, dim: bool) {
    p.rect(rect, 8, BG, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let s = Stroke::new(1.7, if dim { Color32::from_rgb(0xa9, 0xae, 0xba) } else { INK });
    let c = rect.center();
    let at = |x: f32, y: f32| c + vec2(x, y);
    let boxed = |a: Pos2, b: Pos2, r: u8| {
        p.rect_stroke(Rect::from_two_pos(a, b), r, s, StrokeKind::Middle);
    };
    let arc = |o: Pos2, r: f32, from: f32, to: f32| {
        let pts = (0..=16).map(|i| egui::lerp(from..=to, i as f32 / 16.0).to_radians()).map(|a| o + r * vec2(a.cos(), a.sin())).collect();
        p.add(Shape::line(pts, s));
    };
    match kind {
        Kind::Headphones => {
            arc(at(0.0, 1.0), 8.5, 180.0, 360.0);
            boxed(at(-10.0, 1.0), at(-6.0, 8.5), 2);
            boxed(at(6.0, 1.0), at(10.0, 8.5), 2);
        }
        Kind::Speakers => {
            boxed(at(-6.5, -10.0), at(6.5, 10.0), 3);
            p.circle_stroke(at(0.0, 3.5), 3.5, s);
            p.circle_filled(at(0.0, -5.0), 1.5, s.color);
        }
        Kind::MonitorAudio => {
            boxed(at(-10.0, -7.0), at(3.0, 4.0), 2);
            p.line_segment([at(-6.5, 8.0), at(-0.5, 8.0)], s);
            arc(at(4.0, -1.5), 3.5, -50.0, 50.0);
            arc(at(4.0, -1.5), 7.0, -50.0, 50.0);
        }
        Kind::Microphone => {
            boxed(at(-3.5, -10.0), at(3.5, 2.0), 4);
            arc(at(0.0, -1.5), 7.0, 0.0, 180.0);
            p.line_segment([at(0.0, 5.5), at(0.0, 9.5)], s);
        }
        Kind::Display => {
            boxed(at(-10.0, -8.0), at(10.0, 5.0), 2);
            p.line_segment([at(-4.0, 9.0), at(4.0, 9.0)], s);
        }
        Kind::Webcam => {
            p.circle_stroke(at(0.0, -2.0), 7.5, s);
            p.circle_stroke(at(0.0, -2.0), 2.5, s);
            p.line_segment([at(-5.0, 9.0), at(5.0, 9.0)], s);
        }
        Kind::Mouse => {
            boxed(at(-6.0, -9.5), at(6.0, 9.5), 6);
            p.line_segment([at(0.0, -5.5), at(0.0, -2.0)], s);
        }
        Kind::Keyboard => {
            boxed(at(-10.5, -6.5), at(10.5, 6.5), 3);
            for x in [-6.0, -2.0, 2.0, 6.0] {
                p.circle_filled(at(x, -2.0), 1.1, s.color);
            }
            p.line_segment([at(-4.0, 2.5), at(4.0, 2.5)], s);
        }
    }
}

/// Flecha para mover una fila un lugar. Ocupa media fila, así es fácil de acertar.
pub fn arrow(ui: &Ui, rect: Rect, id: Id, up: bool, on: bool, name: &str, tip: &str) -> bool {
    // La flecha apagada también recibe el clic: si no, se abriría la fila que está debajo.
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let hot = on && (r.hovered() || r.has_focus());
    let p = ui.painter();
    if hot {
        p.rect_filled(rect.shrink(1.0), 5, SURFACE);
    }
    let color = match (on, hot) {
        (false, _) => LINE,
        (_, true) => ACCENT,
        _ => MUTED,
    };
    // Las dos puntas quedan juntas, a los lados del centro de la fila.
    let c = if up { rect.center_bottom() - vec2(0.0, 8.0) } else { rect.center_top() + vec2(0.0, 8.0) };
    let d = if up { 2.2 } else { -2.2 };
    p.add(Shape::line(vec![c + vec2(-4.4, d), c + vec2(0.0, -d), c + vec2(4.4, d)], Stroke::new(1.7, color)));
    on && r.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Recuadro de los botones al final de una fila.
pub const TOOL: Vec2 = vec2(28.0, 28.0);

/// Configuración: dos controles deslizantes. En negro mientras sus ajustes están abiertos.
pub fn sliders(p: &Painter, rect: Rect, open: bool, hover: bool) {
    let (bg, ink) = if open { (INK, BG) } else { (if hover { SURFACE } else { BG }, INK) };
    p.rect(rect, 8, bg, Stroke::new(1.0, if open { INK } else { LINE }), StrokeKind::Inside);
    let (c, s) = (rect.center(), Stroke::new(1.5, ink));
    for (y, x) in [(-4.0, 3.5), (4.0, -3.5)] {
        p.line_segment([c + vec2(-7.0, y), c + vec2(7.0, y)], s);
        p.circle(c + vec2(x, y), 2.7, bg, s);
    }
}

/// Botón pequeño dentro de una tarjeta, con su orilla derecha en `right`. `off`: por qué no se puede usar.
pub fn mini(ui: &Ui, right: Pos2, id: Id, label: &str, off: Option<&str>) -> bool {
    let ink = if off.is_some() { MUTED } else { INK };
    let g = ui.painter().layout_no_wrap(label.into(), font(W::Medium, 14.0), ink);
    let size = vec2(g.size().x + 24.0, 28.0);
    let rect = Rect::from_min_size(right - vec2(size.x, size.y / 2.0), size);
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, off.is_none(), label));
    let hot = off.is_none() && r.hovered();
    ui.painter().rect(rect, 8, if hot || off.is_some() { SURFACE } else { BG }, Stroke::new(1.0, if hot { INK } else { LINE }), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, ink);
    focus_ring(ui, &r, rect, 8);
    match off {
        Some(why) => {
            r.on_hover_text(why);
            false
        }
        None => r.on_hover_cursor(CursorIcon::PointingHand).clicked(),
    }
}

/// Una opción de una lista donde solo se elige una.
pub fn choice(ui: &mut Ui, label: &str, on: bool, usable: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, usable, on, label));
    let p = ui.painter();
    p.rect(rect, 8, if r.hovered() && usable { SURFACE } else { BG }, Stroke::new(if on { 2.0 } else { 1.0 }, if on { ACCENT } else { LINE }), StrokeKind::Inside);
    let c = pos2(rect.left() + 20.0, rect.center().y);
    p.circle_stroke(c, 7.0, Stroke::new(1.5, if on { ACCENT } else { MUTED }));
    if on {
        p.circle_filled(c, 3.8, ACCENT);
    }
    let g = line(p, label, font(W::Medium, 15.0), if usable { INK } else { MUTED }, 0.0, rect.width() - 50.0);
    put(p, pos2(rect.left() + 38.0, c.y - g.size().y / 2.0), g);
    focus_ring(ui, &r, rect, 8);
    usable && r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Lápiz para cambiar un nombre. Va encima de una tarjeta que también recibe clics.
pub fn pencil(ui: &Ui, rect: Rect, id: Id, name: &str, tip: &str) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let hot = r.hovered() || r.has_focus();
    let p = ui.painter();
    p.rect(rect, 8, if hot { SURFACE } else { BG }, Stroke::new(1.0, if hot { INK } else { LINE }), StrokeKind::Inside);
    let s = Stroke::new(1.4, INK);
    let at = |x: f32, y: f32| rect.center() + vec2(x, y);
    p.add(Shape::closed_line(vec![at(-6.0, 6.0), at(-5.2, 2.4), at(3.4, -6.2), at(6.2, -3.4), at(-2.4, 5.2)], s));
    p.line_segment([at(1.0, -3.8), at(3.8, -1.0)], s);
    focus_ring(ui, &r, rect, 8);
    r.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Bote de basura. Va encima de una fila que también recibe clics. Apagado, `tip` dice por qué.
pub fn trash(ui: &Ui, rect: Rect, id: Id, on: bool, name: &str, tip: &str) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
    let hot = on && (r.hovered() || r.has_focus());
    let p = ui.painter();
    p.rect(rect, 8, if hot { SURFACE } else { BG }, Stroke::new(1.0, if hot { DANGER } else { LINE }), StrokeKind::Inside);
    let s = Stroke::new(1.4, if hot { DANGER } else if on { INK } else { Color32::from_rgb(0xc4, 0xc8, 0xd2) });
    let at = |x: f32, y: f32| rect.center() + vec2(x, y);
    p.line_segment([at(-6.5, -4.5), at(6.5, -4.5)], s);
    p.add(Shape::line(vec![at(-2.5, -4.5), at(-2.5, -7.0), at(2.5, -7.0), at(2.5, -4.5)], s));
    p.add(Shape::line(vec![at(-5.0, -4.5), at(-4.2, 7.0), at(4.2, 7.0), at(5.0, -4.5)], s));
    p.line_segment([at(-1.6, -1.5), at(-1.6, 4.0)], s);
    p.line_segment([at(1.6, -1.5), at(1.6, 4.0)], s);
    focus_ring(ui, &r, rect, 8);
    let r = r.on_hover_text(tip);
    on && r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
