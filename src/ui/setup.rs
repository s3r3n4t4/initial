//! Initial Setup: los monitores a escala, con cada programa en su lugar.
use super::pages::{dotted, rule, section};
use super::parts::*;
use super::rows::setting;
use super::theme::*;
use super::{App, band};
use crate::engine::{Cmd, Snapshot};
use crate::setup::{self, Area, Installed, Monitor, Place, RunState, Show, Sides, StartApp, Target};
use eframe::egui::style::StyleModifier;
use eframe::egui::*;
use std::collections::HashMap;

/// Qué tan cerca de una orilla hay que tomarla para cambiar el tamaño.
const GRIP: f32 = 9.0;
/// Cuadrados de las esquinas de la ventana elegida.
const HANDLE: f32 = 12.0;
/// Marco de cada monitor en el dibujo.
const BEZEL: f32 = 2.0;
/// Aire del lienzo alrededor de los monitores. Arriba cabe el nombre de cada uno.
const PAD_TOP: Vec2 = vec2(24.0, 36.0);
const PAD_BOTTOM: Vec2 = vec2(24.0, 20.0);

struct Grab {
    id: u32,
    sides: Sides,
    start: Area,
}

/// Lo que recuerda la pantalla de acomodo entre un cuadro y otro.
#[derive(Default)]
pub struct Desk {
    selected: Option<u32>,
    grab: Option<Grab>,
    /// Lugar que todavía no confirma el motor, para que nada brinque al soltar.
    pending: Option<(u32, Place, f64)>,
    picker: bool,
    query: String,
    confirm_replace: bool,
    confirm_clear: bool,
    /// Lo último que se eliminó, con su lugar en la lista y cómo nombrarlo.
    removed: Option<(String, Vec<(usize, StartApp)>)>,
    asked: bool,
    icons: HashMap<String, TextureHandle>,
}

/// Paso de pixeles reales a puntos del dibujo.
#[derive(Clone, Copy)]
struct Scale {
    k: f32,
    from: Vec2,
}

/// Rectángulo que encierra a todos los monitores, en pixeles reales.
fn bounds(monitors: &[Monitor]) -> Rect {
    monitors.iter().map(|m| Rect::from_min_max(pos2(m.area.x as f32, m.area.y as f32), pos2(m.area.right() as f32, m.area.bottom() as f32))).fold(Rect::NOTHING, Rect::union)
}

/// Alto del lienzo: el que piden los monitores a todo lo ancho, sin pasar de `most`.
fn canvas_height(monitors: &[Monitor], width: f32, most: f32) -> f32 {
    if monitors.is_empty() {
        return 160.0;
    }
    let all = bounds(monitors);
    ((width - PAD_TOP.x - PAD_BOTTOM.x) * all.height() / all.width() + PAD_TOP.y + PAD_BOTTOM.y).min(most)
}

impl Scale {
    fn fit(monitors: &[Monitor], into: Rect) -> Scale {
        let all = bounds(monitors);
        let k = (into.width() / all.width()).min(into.height() / all.height());
        Scale { k, from: into.min.to_vec2() + (into.size() - all.size() * k) / 2.0 - all.min.to_vec2() * k }
    }
    fn rect(&self, a: &Area) -> Rect {
        Rect::from_min_size(pos2(a.x as f32, a.y as f32) * self.k + self.from, vec2(a.w as f32, a.h as f32) * self.k)
    }
    fn real(&self, v: Vec2) -> (i32, i32) {
        ((v.x / self.k).round() as i32, (v.y / self.k).round() as i32)
    }
    fn point(&self, p: Pos2) -> (i32, i32) {
        self.real(p.to_vec2() - self.from)
    }
}

/// Lados que toca un punto cerca de la orilla. En el centro, todos: se mueve completa.
fn sides_at(r: Rect, p: Pos2, fixed: bool) -> Sides {
    let (gx, gy) = (GRIP.min(r.width() / 4.0), GRIP.min(r.height() / 4.0));
    let s = [p.x < r.left() + gx, p.y < r.top() + gy, p.x > r.right() - gx, p.y > r.bottom() - gy];
    if fixed || s == [false; 4] { [true; 4] } else { s }
}

fn cursor(s: Sides) -> CursorIcon {
    match s {
        [true, true, true, true] => CursorIcon::Grab,
        [true, true, ..] | [_, _, true, true] => CursorIcon::ResizeNwSe,
        [true, _, _, true] | [_, true, true, _] => CursorIcon::ResizeNeSw,
        [true, ..] | [_, _, true, _] => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::ResizeVertical,
    }
}

fn run_label(r: RunState) -> (&'static str, Color32) {
    match r {
        RunState::Waiting => ("En espera", MUTED),
        RunState::Opening => ("Abriendo…", INK),
        RunState::Done => ("En su lugar", ACCENT),
        RunState::NoWindow => ("No abrió su ventana", DANGER),
        RunState::Denied => ("Es de administrador", DANGER),
        RunState::Moved => ("Se movió por su cuenta", DANGER),
    }
}

fn size_label(a: &StartApp, r: &Area) -> String {
    match (a.place.show, a.fixed) {
        (Show::Max, _) => "Maximizada".into(),
        (Show::Min, _) => "Minimizada".into(),
        (_, Some(true)) => "Tamaño fijo".into(),
        _ => format!("{} × {}", r.w, r.h),
    }
}

/// Monitor en miniatura con la parte que ocuparía la ventana.
fn preset_button(ui: &mut Ui, name: &str, m: &Monitor, a: &Area, on: bool) -> bool {
    let k = (34.0 / m.work.w as f32).min(24.0 / m.work.h as f32);
    let (rect, r) = ui.allocate_exact_size(vec2(44.0, 34.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    let p = ui.painter();
    p.rect(rect, 8, if r.hovered() { SURFACE } else { BG }, Stroke::new(1.0, if on { ACCENT } else { LINE }), StrokeKind::Inside);
    let full = Rect::from_center_size(rect.center(), vec2(m.work.w as f32, m.work.h as f32) * k);
    let part = Rect::from_min_size(full.min + vec2((a.x - m.work.x) as f32, (a.y - m.work.y) as f32) * k, vec2(a.w as f32, a.h as f32) * k);
    p.rect_filled(part, 1, if on { ACCENT } else { INK });
    p.rect_stroke(full, 2, Stroke::new(1.0, MUTED), StrokeKind::Outside);
    focus_ring(ui, &r, rect, 8);
    r.on_hover_text(name).on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl Desk {
    /// Lugar que se dibuja: el que se está moviendo o el guardado.
    fn place<'a>(&'a self, a: &'a StartApp) -> &'a Place {
        self.pending.as_ref().filter(|p| p.0 == a.id).map_or(&a.place, |p| &p.1)
    }

    fn icon(&mut self, ctx: &Context, s: &Snapshot, t: &Target) -> Option<(TextureId, bool)> {
        let i = s.installed.as_ref()?.iter().find(|i| i.target == *t)?.icon.clone()?;
        let tex = self.icons.entry(t.id().to_string()).or_insert_with(|| {
            let img = ColorImage::from_rgba_premultiplied(i.size, &i.rgba);
            ctx.load_texture(t.id(), img, TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)))
        });
        Some((tex.id(), i.pale))
    }

    /// Ícono del programa, o su inicial mientras no se conoce.
    fn paint_icon(&mut self, ui: &Ui, s: &Snapshot, t: &Target, name: &str, rect: Rect) {
        match self.icon(ui.ctx(), s, t) {
            Some((id, pale)) => {
                if pale {
                    ui.painter().rect_filled(rect.expand(1.0), 4, INK);
                }
                ui.painter().image(id, rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                ui.painter().rect_filled(rect, 5, SURFACE);
                let first: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, first, font(W::Semi, rect.height() * 0.55), MUTED);
            }
        }
    }
}

impl App {
    fn set_place(&mut self, ui: &Ui, id: u32, p: Place) {
        self.desk.pending = Some((id, p.clone(), ui.input(|i| i.time)));
        self.engine.edit(move |c| {
            if let Some(a) = c.setup.get_mut(id) {
                a.place = p;
            }
        });
    }

    fn remove_app(&mut self, s: &Snapshot, a: &StartApp) {
        let Some(i) = s.config.setup.apps.iter().position(|o| o.id == a.id) else { return };
        // El guardado, no el que se dibuja: puede traer un movimiento sin confirmar.
        let saved = s.config.setup.apps[i].clone();
        self.desk.removed = Some((format!("Eliminaste {} del acomodo.", s.config.setup.title(a)), vec![(i, saved)]));
        if self.desk.selected == Some(a.id) {
            self.desk.selected = None;
        }
        let id = a.id;
        self.engine.edit(move |c| c.setup.apps.retain(|a| a.id != id));
    }

    fn remove_all(&mut self, s: &Snapshot) {
        let all: Vec<(usize, StartApp)> = s.config.setup.apps.iter().cloned().enumerate().collect();
        let what = if all.len() == 1 { "Eliminaste 1 programa del acomodo.".into() } else { format!("Eliminaste {} programas del acomodo.", all.len()) };
        self.desk.removed = Some((what, all));
        self.desk.selected = None;
        self.engine.edit(|c| c.setup.apps.clear());
    }

    /// Renglón entre el lienzo y la lista: a la izquierda, la salida para un clic
    /// equivocado; a la derecha, vaciar la lista.
    fn under_canvas(&mut self, ui: &mut Ui, count: usize) {
        if count == 0 && self.desk.removed.is_none() {
            return;
        }
        let mut back = false;
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::left_to_right(Align::Center), |ui| {
            if let Some((what, _)) = &self.desk.removed {
                muted(ui, what.as_str());
                back = secondary(ui, "Deshacer").clicked();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if count == 0 {
                    return;
                }
                // Con uno solo basta el bote de su fila.
                ui.add_enabled_ui(count > 1, |ui| {
                    if danger(ui, "Eliminar todos").on_disabled_hover_text("Solo hay un programa. Elimínalo con el bote de su fila.").clicked() {
                        self.desk.confirm_clear = true;
                    }
                });
            });
        });
        ui.add_space(14.0);
        if back && let Some((_, apps)) = self.desk.removed.take() {
            self.engine.edit(move |c| c.setup.restore(apps));
        }
    }

    pub(super) fn desk(&mut self, ui: &mut Ui, s: &Snapshot) {
        if !self.desk.asked {
            self.desk.asked = true;
            self.engine.send(Cmd::LoadApps);
        }
        let now = ui.input(|i| i.time);
        if let Some((id, p, t)) = &self.desk.pending
            && self.desk.grab.is_none()
            && (now - t > 2.0 || s.config.setup.get(*id).is_none_or(|a| a.place == *p))
        {
            self.desk.pending = None;
        }
        let apps = &s.config.setup.apps;
        dotted(ui, 30.0, |ui| {
            section(ui, "Tu Setup inicial de sistema", "Arrastra cada programa a su lugar y usa sus orillas para cambiar el tamaño.");
            ui.horizontal(|ui| {
                if primary(ui, "Agregar programa").clicked() {
                    self.desk.picker = true;
                    self.desk.query.clear();
                }
                ui.add_enabled_ui(s.installed.is_some(), |ui| {
                    if secondary(ui, "Usar lo que tengo abierto").on_disabled_hover_text("Leyendo tus programas…").clicked() {
                        if apps.is_empty() {
                            self.engine.send(Cmd::Capture);
                        } else {
                            self.desk.confirm_replace = true;
                        }
                    }
                });
                if !apps.is_empty() {
                    ui.add_enabled_ui(!s.running, |ui| {
                        let label = if s.running { "Acomodando…" } else { "Probar ahora" };
                        if secondary(ui, label).on_hover_text("Abre los que falten y mueve sus ventanas").clicked() {
                            self.engine.send(Cmd::RunSetup);
                        }
                    });
                }
            });
        });
        band(ui, BG, 0.0, |ui| {
            self.canvas(ui, s);
            ui.add_space(14.0);
            self.under_canvas(ui, apps.len());
            if apps.is_empty() {
                muted(ui, "Todavía no hay programas. Agrega uno, o copia lo que ya tienes abierto y ajústalo.");
                return;
            }
            rule(ui);
            for a in apps {
                self.app_row(ui, s, a);
            }
        });
        self.picker(ui, s);
        self.replace_dialog(ui);
        self.clear_dialog(ui, s);
    }

    fn canvas(&mut self, ui: &mut Ui, s: &Snapshot) {
        // Solo un poco más grande que los monitores, y deja a la vista el principio de la lista.
        let most = (ui.ctx().content_rect().height() * 0.54).clamp(340.0, 760.0);
        let high = canvas_height(&s.monitors, ui.available_width(), most);
        let (rect, back) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click());
        canvas(ui.painter(), rect);
        if s.monitors.is_empty() {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Windows no reporta ningún monitor.", font(W::Regular, 15.0), MUTED);
            return;
        }
        if back.clicked() {
            self.desk.selected = None;
        }
        let into = Rect::from_min_max(rect.min + PAD_TOP, rect.max - PAD_BOTTOM);
        let k = Scale::fit(&s.monitors, into);
        for m in &s.monitors {
            let r = k.rect(&m.area);
            let p = ui.painter();
            p.rect_filled(r, 5, INK);
            p.rect_filled(r.shrink(BEZEL), 3, SURFACE);
            p.rect_filled(k.rect(&m.work).intersect(r.shrink(BEZEL)), 3, BG);
            let label = format!("{}{}", m.name, if m.primary { ", principal" } else { "" });
            let g = line(p, &label, font(W::Medium, 12.5), INK, 0.0, r.width());
            // Con fondo, para que los puntos no crucen el nombre.
            let at = pos2(r.left(), r.top() - 22.0);
            p.rect_filled(Rect::from_min_size(at, g.size()).expand2(vec2(4.0, 1.0)), 3, SURFACE);
            put(p, at, g);
        }

        // La elegida se dibuja al final para que quede encima.
        let mut order: Vec<&StartApp> = s.config.setup.apps.iter().collect();
        order.sort_by_key(|a| self.desk.selected == Some(a.id));
        for a in order {
            self.app_box(ui, s, a, k);
        }
    }

    fn app_box(&mut self, ui: &mut Ui, s: &Snapshot, a: &StartApp, k: Scale) {
        let place = self.desk.place(a).clone();
        let Some(m) = place.monitor(&s.monitors) else { return };
        let real = place.real(m, a.is_fixed());
        let shown = if place.show == Show::Max { m.work } else { real };
        let r = k.rect(&shown);
        let id = Id::unique(("ventana", a.id));
        let on = self.desk.selected == Some(a.id);
        let locked = a.is_fixed() || place.show != Show::Normal;
        // Los cuadrados salen de la ventana: también se toman por fuera.
        let e = ui.interact(if on && !locked { r.expand(HANDLE / 2.0) } else { r }, id, Sense::click_and_drag());
        e.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("{} en {}, {}", a.name, m.name, size_label(a, &real))));

        let title = s.config.setup.title(a);
        let (name, account) = s.config.setup.lines(a);
        if e.clicked() || e.drag_started() {
            self.desk.selected = Some(a.id);
        }
        if e.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            let mut start = real;
            if place.show == Show::Max {
                // Al sacarla de maximizada, sigue bajo el puntero.
                let (x, y) = k.point(p);
                (start.x, start.y) = (x - start.w / 2, y - start.h / 8);
            }
            self.desk.grab = Some(Grab { id: a.id, sides: sides_at(r, p, locked), start });
        }
        let mut done = None;
        if let Some(g) = self.desk.grab.as_ref().filter(|g| g.id == a.id) {
            let by = ui.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos())).map(|(a, b)| k.real(b - a));
            if let Some(by) = by.filter(|_| e.dragged()) {
                let others: Vec<Area> = s
                    .config
                    .setup
                    .apps
                    .iter()
                    .filter(|o| o.id != a.id && o.place.show == Show::Normal)
                    .filter_map(|o| Some(o.place.real(o.place.monitor(&s.monitors)?, o.is_fixed())))
                    .collect();
                let to = setup::drag(g.start, by, g.sides, &s.monitors, &others, (8.0 / k.k) as i32);
                if let Some(m) = setup::monitor_of(&s.monitors, &to) {
                    let show = if place.show == Show::Min { Show::Min } else { Show::Normal };
                    self.desk.pending = Some((a.id, Place::new(m, to, show), f64::MAX));
                }
            }
            ui.ctx().set_cursor_icon(if g.sides == [true; 4] { CursorIcon::Grabbing } else { cursor(g.sides) });
            if e.drag_stopped() {
                self.desk.grab = None;
                done = self.desk.pending.take().map(|p| p.1);
            }
        } else if let Some(p) = e.hover_pos() {
            ui.ctx().set_cursor_icon(cursor(sides_at(r, p, locked)));
        }
        if e.has_focus() {
            done = done.or(self.nudge(ui, s, a, id, real));
        }
        if let Some(p) = done {
            self.set_place(ui, a.id, p);
        }

        let hot = on || e.hovered();
        // La elegida se dibuja completa, encima del marco del monitor.
        let p = ui.painter().with_clip_rect(if on { ui.clip_rect() } else { k.rect(&m.area).shrink(BEZEL) });
        let faint = place.show == Show::Min;
        p.rect(r, 4, if faint { SURFACE } else { BG }, Stroke::new(if on { 2.0 } else { 1.0 }, if on { ACCENT } else if hot { INK } else { Color32::from_rgb(0xa9, 0xae, 0xba) }), StrokeKind::Inside);
        // El ícono se reduce en ventanas pequeñas y el nombre solo sale si cabe.
        let size = 26.0f32.min(r.height() - 8.0).min(r.width() - 8.0).max(8.0);
        let named = r.width() > 56.0 && r.height() > size + 26.0;
        let account = account.filter(|_| named && r.height() > size + 42.0);
        let c = r.center() - vec2(0.0, if account.is_some() { 17.0 } else if named { 9.0 } else { 0.0 });
        self.desk.paint_icon(ui, s, &a.target, &a.name, Rect::from_center_size(c, Vec2::splat(size)));
        if named {
            let mut y = c.y + size / 2.0 + 4.0;
            let ink = if faint { MUTED } else { INK };
            for (t, f, ink) in [Some((name, font(W::Medium, 12.0), ink)), account.map(|t| (t, font(W::Regular, 11.5), MUTED))].into_iter().flatten() {
                let g = line(&p, &t, f, ink, 0.0, r.width() - 12.0);
                let h = g.size().y;
                put(&p, pos2(c.x - g.size().x / 2.0, y), g);
                y += h;
            }
        }
        if on && !locked {
            for at in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                ui.painter().rect(Rect::from_center_size(at, Vec2::splat(HANDLE)), 3, BG, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            }
        }
        focus_ring(ui, &e, r, 4);
        if self.desk.grab.is_none() {
            e.on_hover_text(format!("{title}\n{}", size_label(a, &real)));
        }
    }

    /// Mueve con las flechas la ventana enfocada; Supr la quita.
    fn nudge(&mut self, ui: &Ui, s: &Snapshot, a: &StartApp, id: Id, real: Area) -> Option<Place> {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        let (dx, dy, gone) = ui.input(|i| {
            let n = |k: Key| i.num_presses(k) as i32 * 20;
            (n(Key::ArrowRight) - n(Key::ArrowLeft), n(Key::ArrowDown) - n(Key::ArrowUp), i.key_pressed(Key::Delete))
        });
        if gone {
            self.remove_app(s, a);
            return None;
        }
        if (dx, dy) == (0, 0) || self.desk.place(a).show == Show::Max {
            return None;
        }
        let to = setup::drag(real, (dx, dy), [true; 4], &s.monitors, &[], 0);
        setup::monitor_of(&s.monitors, &to).map(|m| Place::new(m, to, self.desk.place(a).show))
    }

    fn app_row(&mut self, ui: &mut Ui, s: &Snapshot, a: &StartApp) {
        let place = self.desk.place(a).clone();
        let Some(m) = place.monitor(&s.monitors) else { return };
        let real = place.real(m, a.is_fixed());
        let open = self.desk.selected == Some(a.id);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        let a = &StartApp { place, ..a.clone() };
        let title = s.config.setup.title(a);
        let (name, account) = s.config.setup.lines(a);
        let missing = m.key != a.place.monitor;
        let (state, color) = match s.run.get(&a.id) {
            Some(st) => run_label(*st),
            None if a.fixed.is_none() => ("Sin abrir todavía", MUTED),
            None => ("Listo", MUTED),
        };
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &title));
        let c = rect.center().y;
        self.desk.paint_icon(ui, s, &a.target, &a.name, Rect::from_center_size(pos2(rect.left() + 15.0, c), Vec2::splat(26.0)));
        let p = ui.painter();
        let (x, right) = (rect.left() + 42.0, rect.right() - STATE_W - TOOL.x);
        let mid = (rect.left() + NAME_X + right) / 2.0;
        row_name(p, x, c, &name, account.as_deref(), INK, mid - x - 14.0);
        let sub = if missing { format!("{}, su monitor no está conectado", m.name) } else { format!("{}, {}", m.name, size_label(a, &real)) };
        let t = line(p, &sub, font(W::Regular, 14.0), MUTED, 0.0, right - mid - 14.0);
        put(p, pos2(mid, c - t.size().y / 2.0), t);
        let t = line(p, state, font(W::Medium, 14.0), color, 0.0, STATE_W - 44.0);
        put(p, pos2(right, c - t.size().y / 2.0), t);
        sliders(p, Rect::from_center_size(pos2(rect.right() - 15.0, c), TOOL), open, r.hovered());
        let bin = Rect::from_center_size(pos2(rect.right() - 21.0 - TOOL.x, c), TOOL);
        if trash(ui, bin, Id::unique(("eliminar", a.id)), &format!("Eliminar {title}"), "Eliminar del acomodo. El programa sigue instalado.") {
            self.remove_app(s, a);
        }
        focus_ring(ui, &r, rect.expand2(vec2(7.0, -4.0)), 8);
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.desk.selected = (!open).then_some(a.id);
        }
        if open {
            ui.push_id(("programa", a.id), |ui| {
                Frame::new().inner_margin(Margin { left: 42, right: 0, top: 12, bottom: 18 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.spacing_mut().interact_size.y = 28.0;
                    self.app_details(ui, s, a, m, real);
                });
            });
        }
        ui.painter().hline(rect.x_range(), ui.min_rect().bottom(), Stroke::new(1.0, LINE));
    }

    fn app_details(&mut self, ui: &mut Ui, s: &Snapshot, a: &StartApp, m: &Monitor, real: Area) {
        let mut to = None;
        self.account(ui, s, a);
        if s.monitors.len() > 1 {
            setting(ui, "Monitor", |ui| {
                let mut pick = m.key.clone();
                ComboBox::from_id_salt("monitor").selected_text(&m.name).width(240.0).show_ui(ui, |ui| {
                    for o in &s.monitors {
                        ui.selectable_value(&mut pick, o.key.clone(), &o.name);
                    }
                });
                if let Some(o) = s.monitors.iter().find(|o| o.key == pick && o.key != m.key) {
                    let moved = Area { x: real.x - m.work.x + o.work.x, y: real.y - m.work.y + o.work.y, ..real };
                    to = Some(Place::new(o, moved.inside(&o.work), a.place.show));
                }
            });
        }
        setting(ui, "Al abrir", |ui| {
            let (names, shows): (&[&str], &[Show]) = if a.is_fixed() {
                (&["Normal", "Minimizada"], &[Show::Normal, Show::Min])
            } else {
                (&["Normal", "Maximizada", "Minimizada"], &[Show::Normal, Show::Max, Show::Min])
            };
            let on = shows.iter().position(|x| *x == a.place.show).unwrap_or(0);
            if let Some(i) = tabs(ui, names, on, 34.0, 108.0 * names.len() as f32) {
                to = Some(Place { show: shows[i], ..a.place.clone() });
            }
        });
        if !a.is_fixed() {
            setting(ui, "Acomodo rápido", |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (name, area) in setup::presets(&m.work) {
                    let on = a.place.show == Show::Normal && real == area;
                    if preset_button(ui, name, m, &area, on) {
                        to = Some(Place::new(m, area, Show::Normal));
                    }
                }
            });
        }
        if a.place.show != Show::Max {
            setting(ui, "Posición", |ui| {
                let (mut x, mut y) = (real.x - m.work.x, real.y - m.work.y);
                let r = ui.add(DragValue::new(&mut x).prefix("X ").range(0..=(m.work.w - real.w).max(0)).speed(4));
                let r = r | ui.add(DragValue::new(&mut y).prefix("Y ").range(0..=(m.work.h - real.h).max(0)).speed(4));
                if r.changed() {
                    to = Some(Place::new(m, Area { x: x + m.work.x, y: y + m.work.y, ..real }, a.place.show));
                }
            });
            setting(ui, "Tamaño", |ui| {
                if a.is_fixed() {
                    muted(ui, "Este programa no deja cambiarlo. Solo eliges dónde aparece.");
                    return;
                }
                let (mut w, mut h) = (real.w, real.h);
                let r = ui.add(DragValue::new(&mut w).prefix("Ancho ").range(setup::MIN.0..=m.work.w).speed(4));
                let r = r | ui.add(DragValue::new(&mut h).prefix("Alto ").range(setup::MIN.1..=m.work.h).speed(4));
                if r.changed() {
                    to = Some(Place::new(m, Area { w, h, ..real }.inside(&m.work), a.place.show));
                }
                if a.fixed.is_none() {
                    text(ui, "Si no deja cambiarlo, lo sabré al abrirlo.", W::Regular, 14.0, MUTED);
                }
            });
        }
        if let Some(p) = to {
            self.set_place(ui, a.id, p);
        }
    }

    /// Con qué cuenta abre un navegador.
    fn account(&mut self, ui: &mut Ui, s: &Snapshot, a: &StartApp) {
        let all = s.installed.iter().flat_map(|l| l.iter()).find(|i| i.target == a.target).map_or(&[][..], |i| &i.profiles[..]);
        if all.is_empty() {
            return;
        }
        const ANY: &str = "La que elija el navegador";
        setting(ui, "Cuenta", |ui| {
            let now = a.account.as_ref();
            let known = now.is_none_or(|c| all.iter().any(|p| p.account.dir == c.dir));
            let mut pick = now.map(|c| c.dir.clone());
            ComboBox::from_id_salt("cuenta").selected_text(now.map_or(ANY, |c| &c.name)).width(240.0).height(520.0).popup_style(StyleModifier::new(long_menu)).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, ANY);
                for p in all {
                    let name = &p.account.name;
                    let label = if p.mail.is_empty() || name.contains(&p.mail) { name.clone() } else { format!("{name} ({})", p.mail) };
                    ui.selectable_value(&mut pick, Some(p.account.dir.clone()), label);
                }
            });
            if !known {
                text(ui, "Ya no está en el navegador. Elige otra.", W::Regular, 14.0, DANGER);
            }
            if pick.as_ref() != now.map(|c| &c.dir) {
                let (id, new) = (a.id, all.iter().find(|p| Some(&p.account.dir) == pick.as_ref()).map(|p| p.account.clone()));
                self.engine.edit(move |c| {
                    if let Some(a) = c.setup.get_mut(id) {
                        a.account = new;
                    }
                });
            }
        });
    }

    fn picker(&mut self, ui: &mut Ui, s: &Snapshot) {
        if !self.desk.picker {
            return;
        }
        let mut chosen = None;
        let r = Modal::new(Id::unique("programas")).frame(Frame::window(ui.style()).inner_margin(24.0)).show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                heading(ui, "Agregar programa", 24.0, INK);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "Cerrar").clicked() {
                        self.desk.picker = false;
                    }
                });
            });
            // Con borde aunque no tenga el foco, para que se note que ahí se escribe.
            let box_at = ui.painter().add(Shape::Noop);
            let e = ui.add(TextEdit::singleline(&mut self.desk.query).hint_text("Buscar").desired_width(f32::INFINITY).margin(vec2(12.0, 8.0)));
            let border = Stroke::new(1.0, if e.has_focus() { ACCENT } else { LINE });
            ui.painter().set(box_at, Shape::rect_stroke(e.rect, 8, border, StrokeKind::Outside));
            if ui.memory(|m| m.focused().is_none()) {
                e.request_focus();
            }
            let Some(all) = &s.installed else {
                ui.set_height(360.0);
                muted(ui, "Leyendo tus programas…");
                return;
            };
            let q = self.desk.query.trim().to_lowercase();
            let found: Vec<&Installed> = all.iter().filter(|i| i.name.to_lowercase().contains(&q)).collect();
            if found.is_empty() {
                ui.set_height(360.0);
                muted(ui, "Ningún programa del menú Inicio se llama así. Si está abierto, usa \"Usar lo que tengo abierto\".");
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            scroll_style(ui);
            ScrollArea::vertical().max_height(360.0).auto_shrink(false).show_rows(ui, 40.0, found.len(), |ui, range| {
                for i in &found[range] {
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width() - 20.0, 40.0), Sense::click());
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &i.name));
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 8, SURFACE);
                    }
                    self.desk.paint_icon(ui, s, &i.target, &i.name, Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), Vec2::splat(24.0)));
                    let g = line(ui.painter(), &i.name, font(W::Medium, 15.0), INK, 0.0, rect.width() - 60.0);
                    put(ui.painter(), pos2(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g);
                    focus_ring(ui, &r, rect.shrink(4.0), 6);
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        chosen = Some(i.target.clone());
                    }
                }
            });
        });
        if let Some(t) = chosen {
            self.engine.send(Cmd::AddApp(t));
            self.desk.selected = Some(s.config.setup.next_id());
            self.desk.picker = false;
        }
        if r.should_close() {
            self.desk.picker = false;
        }
    }

    fn replace_dialog(&mut self, ui: &mut Ui) {
        if !self.desk.confirm_replace {
            return;
        }
        let r = Modal::new(Id::unique("reemplazar")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            heading(ui, "¿Reemplazar tu acomodo?", 26.0, INK);
            text(ui, "Se quitan los programas de tu lista y se ponen los que tienes abiertos, con su lugar y tamaño actuales.", W::Regular, 15.0, BODY);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary(ui, "Reemplazar").clicked() {
                    self.engine.send(Cmd::Capture);
                    self.desk.selected = None;
                    self.desk.confirm_replace = false;
                }
                if secondary(ui, "Cancelar").clicked() {
                    self.desk.confirm_replace = false;
                }
            });
        });
        if r.should_close() {
            self.desk.confirm_replace = false;
        }
    }

    fn clear_dialog(&mut self, ui: &mut Ui, s: &Snapshot) {
        if !self.desk.confirm_clear {
            return;
        }
        let r = Modal::new(Id::unique("eliminar todos")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            heading(ui, "¿Eliminar todos?", 26.0, INK);
            text(ui, "Se vacía tu acomodo y nada se abrirá al iniciar. Los programas siguen instalados en tu PC.", W::Regular, 15.0, BODY);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if danger(ui, "Sí, eliminar todos").clicked() {
                    self.remove_all(s);
                    self.desk.confirm_clear = false;
                }
                if secondary(ui, "Cancelar").clicked() {
                    self.desk.confirm_clear = false;
                }
            });
        });
        if r.should_close() {
            self.desk.confirm_clear = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(x: i32, y: i32, w: i32, h: i32) -> Monitor {
        let area = Area::new(x, y, w, h);
        Monitor { key: String::new(), name: String::new(), primary: false, area, work: area }
    }

    #[test]
    fn the_canvas_hugs_the_monitors() {
        let two = [monitor(0, 1900, 5120, 1440), monitor(5120, 0, 2160, 3840)];
        let high = canvas_height(&two, 852.0, 760.0);
        let k = Scale::fit(&two, Rect::from_min_max(PAD_TOP.to_pos2(), pos2(852.0, high) - PAD_BOTTOM));
        let (a, b) = (k.rect(&two[0].area), k.rect(&two[1].area));
        assert!((a.left() - PAD_TOP.x).abs() < 0.1 && (b.right() - (852.0 - PAD_BOTTOM.x)).abs() < 0.1);
        assert!((b.top() - PAD_TOP.y).abs() < 0.1 && (b.bottom() - (high - PAD_BOTTOM.y)).abs() < 0.1);
    }

    #[test]
    fn a_tall_monitor_does_not_push_the_list_away() {
        assert_eq!(canvas_height(&[monitor(0, 0, 1080, 1920)], 852.0, 400.0), 400.0);
    }
}
