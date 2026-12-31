//! Lista de prioridad: filas que se arrastran y se abren.
use super::parts::*;
use super::theme::*;
use super::{App, Page};
use crate::engine::{Cmd, Snapshot, SoundTest};
use crate::logic;
use crate::model::*;
use crate::win::local_day;
use eframe::egui::*;

/// Lo que ordena una fila: puntos para arrastrarla, su número y las flechas.
/// Devuelve cuántos lugares la mueven las flechas y la zona de donde se arrastra.
pub(super) struct Turn<'a> {
    pub id: Id,
    pub i: usize,
    pub total: usize,
    pub name: &'a str,
    pub moving: bool,
    pub ink: Color32,
}

pub(super) fn order_tools(ui: &Ui, rect: Rect, t: Turn) -> (isize, Response) {
    let grip = Rect::from_min_size(rect.min, vec2(36.0, ROW));
    let g = ui.interact(grip, t.id.with("mover"), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
    if g.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    let mut by = 0;
    if t.total > 1 {
        let half = vec2(24.0, ROW / 2.0);
        let above = pos2(rect.left() + 36.0, rect.top());
        if arrow(ui, Rect::from_min_size(above, half), t.id.with("subir"), true, t.i > 0, &t!("Subir {0}", t.name), &t!("Subir al lugar {0}", t.i)) {
            by = -1;
        }
        let below = above + vec2(0.0, half.y);
        if arrow(ui, Rect::from_min_size(below, half), t.id.with("bajar"), false, t.i + 1 < t.total, &t!("Bajar {0}", t.name), &t!("Bajar al lugar {0}", t.i + 2)) {
            by = 1;
        }
    }
    let (p, c) = (ui.painter(), rect.center().y);
    let dot = if g.hovered() || t.moving { INK } else { Color32::from_rgb(0xc4, 0xc8, 0xd2) };
    for y in [-5.0, 0.0, 5.0] {
        for x in [5.0, 10.0] {
            p.circle_filled(pos2(rect.left() + x, c + y), 1.3, dot);
        }
    }
    p.text(pos2(rect.left() + 29.0, c), Align2::CENTER_CENTER, (t.i + 1).to_string(), font(W::Semi, 14.0), t.ink);
    (by, g)
}

/// Línea azul donde caerá la fila que se arrastra. Devuelve ese lugar.
pub(super) fn drop_line(ui: &Ui, heads: &[Rect], p: Pos2) -> usize {
    let at = heads.iter().position(|r| p.y < r.center().y).unwrap_or(heads.len());
    let y = heads.get(at).map(|r| r.top()).unwrap_or_else(|| ui.min_rect().bottom());
    ui.painter().hline(heads[0].x_range(), y, Stroke::new(3.0, ACCENT));
    at
}

impl App {
    /// Filas de una lista, en orden de prioridad.
    pub(super) fn list(&mut self, ui: &mut Ui, s: &Snapshot, l: List) {
        let keys = s.config.list(l).clone();
        if keys.is_empty() {
            ui.add_space(16.0);
            muted(ui, t!("Todavía no hay accesorios de este tipo. Conecta uno y aparecerá aquí."));
            return;
        }
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, LINE));
        let mut heads: Vec<Rect> = vec![];
        let mut released = None;
        for (i, key) in keys.iter().enumerate() {
            let (rect, drop) = self.row(ui, s, l, i, key, keys.len());
            heads.push(rect);
            released = released.or(drop.then(|| key.clone()));
        }
        let dragged = self.drag.clone().filter(|k| keys.contains(k));
        if let (Some(key), Some(p)) = (dragged, ui.ctx().pointer_latest_pos()) {
            let at = drop_line(ui, &heads, p);
            if released.is_some() {
                let before = keys.get(at).cloned();
                self.drag = None;
                self.edit_seen(move |c| logic::move_to(c.list_mut(l), &key, before.as_deref()));
            }
        }
        if released.is_some() {
            self.drag = None;
        }
    }

    fn row(&mut self, ui: &mut Ui, s: &Snapshot, l: List, i: usize, key: &str, total: usize) -> (Rect, bool) {
        let Some(saved) = s.config.devices.get(key) else { return (Rect::NOTHING, false) };
        let live = s.device(key);
        // En un setup que no está activo nada está en uso todavía.
        let in_use = self.live
            && match l {
                List::Output => s.current[0].as_deref() == Some(key),
                List::Input => s.current[1].as_deref() == Some(key),
                List::Display => s.current[2].as_deref() == Some(key),
                _ => false,
            };
        let open = self.open.as_deref() == Some(key);
        let id = ui.scope_id().with(("fila", key));

        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, saved.title()));
        let moving = self.drag.as_deref() == Some(key);
        if moving {
            ui.painter().rect_filled(rect, 0, SURFACE);
        }
        let dim = live.is_none();
        let ink = if dim { MUTED } else { INK };
        let (by, g) = order_tools(ui, rect, Turn { id, i, total, name: saved.title(), moving, ink });
        if by != 0 {
            self.edit_seen(shift(l, key.to_string(), by));
        }
        if g.drag_started() {
            self.drag = Some(key.to_string());
        }
        let p = ui.painter();
        let c = rect.center().y;
        icon(p, Rect::from_center_size(pos2(rect.left() + 79.0, c), vec2(30.0, 30.0)), saved.kind, dim);

        // Todo en una línea: nombre, tipo y conexión, estado.
        let x = rect.left() + NAME_X;
        let right = rect.right() - STATE_W;
        let mid = (x + right) / 2.0;
        // Con un nombre propio, debajo queda el de fábrica para saber qué aparato es.
        let mut cut = row_name(p, x, c, saved.title(), saved.factory(), ink, mid - x - 14.0);
        let mut sub = kind_and_conn(saved);
        if let Some(d) = live.filter(|d| d.kind == Kind::Display) {
            sub = format!("{}, {}", saved.conn.label(), d.detail);
        }
        let g_sub = line(p, &sub, font(W::Regular, 14.0), MUTED, 0.0, right - mid - 14.0);
        cut |= g_sub.elided;
        p.galley(pos2(mid, c - g_sub.size().y / 2.0), g_sub, MUTED);

        let (state, color) = match (in_use, live.is_some(), l) {
            (_, true, List::Input) if s.config.mic_block && s.mics_silent => (t!("Bloqueado"), ACCENT),
            (true, _, List::Display) => (t!("Principal"), ACCENT),
            (true, ..) => (t!("En uso"), ACCENT),
            (_, true, _) => (t!("Conectado"), INK),
            _ => (t!("Sin conectar"), MUTED),
        };
        let extra = facts(saved, live);
        let y = if extra.is_empty() { c } else { c - 8.0 };
        p.text(pos2(right, y), Align2::LEFT_CENTER, state, font(W::Medium, 14.0), color);
        let g_extra = line(p, &extra, font(W::Regular, 12.5), MUTED, 0.0, STATE_W - 44.0);
        cut |= g_extra.elided;
        p.galley(pos2(right, c + 1.0), g_extra, MUTED);

        sliders(p, Rect::from_center_size(pos2(rect.right() - 15.0, c), TOOL), open, r.hovered());
        // Sale un poco a los lados para no tocar los puntos ni el botón de ajustes.
        focus_ring(ui, &r, rect.expand2(vec2(7.0, -4.0)), 8);
        let r = if cut { r.on_hover_text(format!("{}\n{sub}\n{extra}", saved.full_title()).trim_end()) } else { r };
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.open = (!open).then(|| key.to_string());
            self.alias = saved.alias.clone().unwrap_or_default();
            self.draft = None;
            self.done = None;
        }
        if open {
            ui.push_id(id, |ui| {
                Frame::new().inner_margin(Margin { left: NAME_X as i8, right: 0, top: 12, bottom: 18 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.spacing_mut().interact_size.y = 28.0;
                    ui.spacing_mut().button_padding.y = 5.0;
                    self.details(ui, s, l, key, in_use);
                });
            });
        }
        ui.painter().hline(rect.x_range(), ui.min_rect().bottom(), Stroke::new(1.0, LINE));
        if self.reveal.as_deref() == Some(key) {
            self.reveal = None;
            ui.scroll_to_rect(Rect::from_min_max(rect.min, pos2(rect.right(), ui.min_rect().bottom())), None);
            ui.ctx().request_repaint();
        }
        (rect, g.drag_stopped())
    }

    /// Control deslizante que solo guarda al soltarlo.
    fn slider(&mut self, ui: &mut Ui, id: &str, value: u32, range: std::ops::RangeInclusive<u32>, unit: &str) -> Option<u32> {
        let mut v = self.draft.as_ref().filter(|d| d.0 == id).map_or(value, |d| d.1);
        let r = ui.add(Slider::new(&mut v, range).show_value(false).trailing_fill(true));
        ui.label(RichText::new(format!("{v}{unit}")).font(font(W::Medium, 15.0)).color(INK));
        if r.dragged() {
            self.draft = Some((id.to_string(), v));
            return None;
        }
        if r.drag_stopped() || r.changed() {
            self.draft = None;
            return (v != value).then_some(v);
        }
        None
    }

    /// "Guardar", en negro mientras hay algo sin guardar. Al guardar lo confirma unos segundos.
    fn save_button(&mut self, ui: &mut Ui, id: &str, changed: bool) -> bool {
        const SHOWN: f64 = 2.5;
        let now = ui.input(|i| i.time);
        if changed {
            let hit = primary(ui, t!("Guardar")).clicked();
            if hit {
                self.done = Some((id.into(), now));
            }
            return hit;
        }
        if let Some(left) = self.done.as_ref().filter(|d| d.0 == id).map(|d| d.1 + SHOWN - now).filter(|t| *t > 0.0) {
            saved_mark(ui);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
        } else {
            ui.add_enabled_ui(false, |ui| secondary(ui, t!("Guardar")));
        }
        false
    }

    fn details(&mut self, ui: &mut Ui, s: &Snapshot, l: List, key: &str, in_use: bool) {
        let Some(saved) = s.config.devices.get(key) else { return };
        let live = s.device(key);
        let owned = key.to_string();

        match l {
            List::Output | List::Input => {
                let what = if l == List::Output { t!("Volumen al conectar") } else { t!("Nivel al conectar") };
                let id = format!("vol:{key}");
                let shown = self.draft.as_ref().filter(|d| d.0 == id).map(|d| d.1).or(saved.volume.map(u32::from));
                setting(ui, what, |ui| match shown {
                    _ if saved.fixed_volume => {
                        muted(ui, t!("Se ajusta en el dispositivo. Windows no puede cambiarlo."));
                    }
                    Some(mut v) => {
                        if let Some(new) = self.slider(ui, &id, v, 0..=100, " %") {
                            v = new;
                            self.draft = Some((id.clone(), v));
                        }
                        let level = self.draft.as_ref().map_or(v, |d| d.1) as u8;
                        if self.save_button(ui, &id, saved.volume != Some(level)) {
                            let k = owned.clone();
                            self.edit_seen(move |c| set(c, &k, |d| d.volume = Some(level)));
                            if live.is_some() && self.live {
                                self.engine.send(Cmd::ApplyVolume(owned.clone()));
                            }
                        }
                        if secondary(ui, if saved.volume.is_some() { t!("Quitar") } else { t!("Cancelar") }).clicked() {
                            self.draft = None;
                            if saved.volume.is_some() {
                                let k = owned.clone();
                                self.edit_seen(move |c| set(c, &k, |d| d.volume = None));
                            }
                        }
                    }
                    None => {
                        if secondary(ui, if l == List::Output { t!("Fijar un volumen") } else { t!("Fijar un nivel") }).clicked() {
                            self.draft = Some((id, 40));
                        }
                    }
                });
            }
            List::Mouse => {
                setting(ui, t!("Perfil"), |ui| match saved.mouse {
                    None => {
                        if secondary(ui, t!("Crear con los ajustes actuales")).clicked() {
                            let (k, m) = (owned.clone(), s.mouse);
                            self.edit_seen(move |c| set(c, &k, |d| d.mouse = Some(m)));
                        }
                    }
                    Some(_) => {
                        if secondary(ui, t!("Quitar perfil")).clicked() {
                            let k = owned.clone();
                            self.edit_seen(move |c| set(c, &k, |d| d.mouse = None));
                        }
                    }
                });
                if let Some(m) = saved.mouse {
                    explained(ui, t!("Velocidad del puntero"), t!("Qué tan rápido se mueve la flecha en la pantalla cuando mueves el mouse.\n\nMás alto: cruzas la pantalla con menos movimiento.\nMás bajo: tienes más precisión.\n\nLo normal en Windows es 10."), |ui| {
                        if let Some(v) = self.slider(ui, &format!("vel:{key}"), m.speed, 1..=20, t!(" de 20")) {
                            let k = owned.clone();
                            self.edit_seen(move |c| set(c, &k, |d| d.mouse = Some(MouseProfile { speed: v, ..m })));
                        }
                    });
                    explained(ui, t!("Líneas por giro"), t!("Cuántas líneas avanza una página con cada paso de la rueda del mouse.\n\nMás alto: avanzas más rápido en páginas largas.\nMás bajo: te mueves con más precisión.\n\nLo normal en Windows es 3. Algunos programas y juegos usan su propia velocidad."), |ui| {
                        if let Some(v) = self.slider(ui, &format!("rueda:{key}"), m.scroll.min(20), 1..=20, "") {
                            let k = owned.clone();
                            self.edit_seen(move |c| set(c, &k, |d| d.mouse = Some(MouseProfile { scroll: v, ..m })));
                        }
                    });
                }
            }
            List::Keyboard => {
                setting(ui, t!("Idioma y distribución"), |ui| {
                    let now = saved.layout.and_then(|h| s.layouts.iter().find(|x| x.0 == h)).map_or(t!("No cambiar"), |x| x.1.as_str());
                    let mut pick = saved.layout;
                    ComboBox::from_id_salt("dist").selected_text(now).width(340.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut pick, None, t!("No cambiar"));
                        for (h, name) in &s.layouts {
                            ui.selectable_value(&mut pick, Some(*h), name);
                        }
                    });
                    if pick != saved.layout {
                        let k = owned.clone();
                        self.edit_seen(move |c| set(c, &k, |d| d.layout = pick));
                    }
                });
            }
            List::Display => self.screen_settings(ui, s, key, saved),
        }

        if live.is_some() && l == List::Output {
            setting(ui, t!("Sonido"), |ui| {
                let busy = s.sound.as_ref().is_some_and(|(_, t)| *t == SoundTest::Playing);
                let mine = s.sound.as_ref().filter(|(k, _)| k == key).map(|(_, t)| *t);
                let label = if mine == Some(SoundTest::Playing) { t!("Sonando…") } else { t!("Probar sonido") };
                if ui.add_enabled_ui(!busy, |ui| secondary(ui, label)).inner.clicked() {
                    self.engine.send(Cmd::TestSound(owned.clone()));
                }
                muted(
                    ui,
                    match mine {
                        Some(SoundTest::Silent) if saved.fixed_volume => t!("Windows lo tiene en silencio."),
                        Some(SoundTest::Silent) => t!("Está en silencio. Guarda un volumen para oírlo."),
                        Some(SoundTest::Failed) => t!("Windows no pudo reproducirlo aquí."),
                        _ => t!("Izquierda, derecha y ambos lados."),
                    },
                );
            });
        }

        setting(ui, t!("Nombre"), |ui| {
            let r = ui.add(TextEdit::singleline(&mut self.alias).hint_text(&saved.name).desired_width(240.0).margin(vec2(12.0, 5.0)).char_limit(60));
            let new = self.alias.trim().to_string();
            let changed = !new.is_empty() && new != saved.title();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let id = format!("nombre:{key}");
            let save = self.save_button(ui, &id, changed);
            let mut to = None;
            if changed && (enter || save) {
                self.done = Some((id, ui.input(|i| i.time)));
                // Con el nombre de fábrica no hay nada personalizado que recordar.
                to = Some((new != saved.name).then_some(new));
            }
            if saved.alias.is_some() && secondary(ui, t!("Quitar")).on_hover_text(t!("Vuelve a llamarse {0}", saved.name)).clicked() {
                to = Some(None);
            }
            if let Some(a) = to {
                self.alias = a.clone().unwrap_or_default();
                let k = owned.clone();
                self.engine.edit(move |c| set(c, &k, |d| d.alias = a));
            }
        });

        if let Some(d) = live.and_then(|d| d.driver.as_ref()) {
            setting(ui, t!("Driver"), |ui| {
                muted(ui, format!("{}, {}, {}", d.version, d.provider, d.date));
            });
        }

        // Cada acción lleva su etiqueta, igual que los demás ajustes.
        if self.live && live.is_some() && !in_use && matches!(l, List::Output | List::Input | List::Display) {
            setting(ui, t!("Por esta vez"), |ui| {
                let label = if l == List::Display { t!("Hacer principal ahora") } else { t!("Usar ahora") };
                if secondary(ui, label).on_hover_text(t!("No cambia el orden de prioridad")).clicked() {
                    self.engine.send(Cmd::UseNow(owned.clone()));
                }
            });
        }
        if live.is_some() && matches!(l, List::Mouse | List::Keyboard) && !s.config.trusted.contains(key) {
            setting(ui, t!("Sin reconocer"), |ui| {
                if primary(ui, t!("Revisar en Monitoreo")).clicked() {
                    self.go(Page::Watch);
                }
            });
        }
        if live.is_none() {
            setting(ui, t!("Ya no lo uso"), |ui| {
                self.forget_button(ui, key);
            });
        }
    }
}

impl App {
    pub(super) fn forget_button(&mut self, ui: &mut Ui, key: &str) {
        if secondary(ui, t!("Desconectar del OS")).clicked() {
            self.confirm_forget = Some(key.to_string());
        }
    }

    /// Confirmación antes de olvidar un accesorio en Windows.
    pub(super) fn forget_dialog(&mut self, ui: &mut Ui, s: &Snapshot) {
        let Some(key) = self.confirm_forget.clone() else { return };
        // Si se conectó mientras se decidía, ya no hay nada que olvidar.
        let Some(saved) = s.config.devices.get(&key).filter(|_| s.device(&key).is_none()) else {
            self.confirm_forget = None;
            return;
        };
        let r = Modal::new(Id::unique("olvidar")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
            ui.set_width(470.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            heading(ui, t!("¿Desconectarlo del OS?"), 26.0, INK);
            text(ui, saved.full_title(), W::Semi, 16.0, INK);
            let yes = if logic::bt_address(&key).is_some() {
                text(ui, t!("Windows borra su emparejamiento Bluetooth, incluido su micrófono si tiene, y sale de esta lista con sus ajustes. Para usarlo otra vez tendrás que emparejarlo."), W::Regular, 15.0, BODY);
                t!("Sí, desconectar")
            } else {
                text(ui, t!("Windows solo deja quitarlo con permiso de administrador, y esta app funciona sin él. Lo quito de esta lista, con sus ajustes, y te abro el Administrador de dispositivos."), W::Regular, 15.0, BODY);
                text(ui, t!("Ahí, en el menú Ver, elige Mostrar dispositivos ocultos. Luego haz clic derecho en el accesorio y elige Desinstalar el dispositivo."), W::Regular, 15.0, BODY);
                t!("Quitar y abrir")
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary(ui, yes).clicked() {
                    self.confirm_forget = None;
                    self.open = None;
                    self.engine.send(Cmd::ForgetInWindows(key.clone()));
                }
                if secondary(ui, t!("Cancelar")).clicked() {
                    self.confirm_forget = None;
                }
            });
        });
        if r.should_close() {
            self.confirm_forget = None;
        }
    }
}

fn set(c: &mut Config, key: &str, f: impl FnOnce(&mut Saved)) {
    if let Some(d) = c.devices.get_mut(key) {
        f(d);
    }
}

fn shift(l: List, key: String, by: isize) -> impl FnOnce(&mut Config) + Send + 'static {
    move |c| {
        let list = c.list_mut(l);
        if let Some(i) = list.iter().position(|k| *k == key)
            && let Some(j) = i.checked_add_signed(by).filter(|j| *j < list.len())
        {
            list.swap(i, j);
        }
    }
}

impl App {
    /// Resolución, frecuencia y giro de un monitor, y si el setup los deja fijados.
    fn screen_settings(&mut self, ui: &mut Ui, s: &Snapshot, key: &str, saved: &Saved) {
        let now = s.screens.get(key).copied();
        // En el setup activo se parte de lo que se ve; en otro, de lo que tiene fijado.
        let Some(m) = (if self.live { now.or(saved.screen) } else { saved.screen.or(now) }) else { return };
        let owned = key.to_string();
        let fix = t!("Initial pone así este monitor al conectarlo, al despertar la PC y al activar este setup.");
        let Some(modes) = s.modes.get(key).filter(|l| !l.is_empty() && (now.is_some() || !self.live)) else {
            // Sin conectar no se sabe qué acepta: solo se ve lo fijado.
            setting(ui, t!("Resolución"), |ui| {
                muted(ui, format!("{}, {} Hz, {}", m.size(), m.hz, Screen::turn_name(m.turn)));
            });
            explained(ui, t!("Al conectar"), fix, |ui| {
                if secondary(ui, t!("Dejar de fijar")).clicked() {
                    self.edit_seen(move |c| set(c, &owned, |d| d.screen = None));
                }
            });
            return;
        };
        let mut pick = m;
        // Con nombre: así un lector de pantalla dice qué lista es y puede abrirla.
        let named = |r: Response, what: &str, now: &str| r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{what}: {now}")));
        setting(ui, t!("Resolución"), |ui| {
            let r = ComboBox::from_id_salt("res").selected_text(m.size()).width(220.0).show_ui(ui, |ui| {
                let mut last = (0, 0);
                for o in modes.iter() {
                    if (o.w, o.h) != last {
                        last = (o.w, o.h);
                        if ui.selectable_label((m.w, m.h) == last, o.size()).clicked() {
                            (pick.w, pick.h) = last;
                            ui.close();
                        }
                    }
                }
            });
            named(r.response, t!("Resolución"), &m.size());
        });
        setting(ui, t!("Frecuencia"), |ui| {
            let r = ComboBox::from_id_salt("hz").selected_text(format!("{} Hz", m.hz)).width(220.0).show_ui(ui, |ui| {
                for o in modes.iter().filter(|o| (o.w, o.h) == (m.w, m.h)) {
                    if ui.selectable_value(&mut pick.hz, o.hz, format!("{} Hz", o.hz)).clicked() {
                        ui.close();
                    }
                }
            });
            named(r.response, t!("Frecuencia"), &format!("{} Hz", m.hz));
        });
        setting(ui, t!("Orientación"), |ui| {
            let r = ComboBox::from_id_salt("giro").selected_text(Screen::turn_name(m.turn)).width(220.0).show_ui(ui, |ui| {
                for turn in 0..4 {
                    if ui.selectable_value(&mut pick.turn, turn, Screen::turn_name(turn)).clicked() {
                        ui.close();
                    }
                }
            });
            named(r.response, t!("Orientación"), Screen::turn_name(m.turn));
        });
        // Otro tamaño puede no tener la misma frecuencia: se queda la más cercana.
        let to = (pick != m).then(|| logic::nearest(modes, pick)).flatten();
        let mut fixed = saved.screen.is_some();
        explained(ui, t!("Al conectar"), fix, |ui| {
            let label = if fixed { t!("Dejar de fijar") } else { t!("Fijar como está") };
            if secondary(ui, label).clicked() {
                fixed = !fixed;
            }
        });
        let k = owned.clone();
        match (to, fixed, saved.screen.is_some()) {
            // En el setup activo se ve de una vez, y queda fijado si se conserva.
            (Some(to), ..) if self.live => self.engine.send(Cmd::Screen(owned, to)),
            (Some(to), ..) => self.edit_seen(move |c| set(c, &k, |d| d.screen = Some(to))),
            (None, true, false) => self.edit_seen(move |c| set(c, &k, |d| d.screen = Some(m))),
            (None, false, true) => self.edit_seen(move |c| set(c, &k, |d| d.screen = None)),
            _ => {}
        }
    }

    /// Tras cambiar una pantalla: si nadie dice que se ve bien, regresa sola a como estaba.
    pub(super) fn screen_dialog(&mut self, ui: &mut Ui, s: &Snapshot) {
        let Some(c) = &s.screen_check else { return };
        let left = c.until.saturating_duration_since(std::time::Instant::now()).as_secs() + 1;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        Modal::new(Id::unique("pantalla")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            heading(ui, &t!("¿Se ve bien {0}?", s.config.title(&c.key)), 26.0, INK);
            text(ui, t!("Si no respondes, en {0} s regresa a como estaba.", left), W::Regular, 15.0, BODY);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary(ui, t!("Conservar")).clicked() {
                    self.engine.send(Cmd::KeepScreen(true));
                }
                if secondary(ui, t!("Regresar")).clicked() {
                    self.engine.send(Cmd::KeepScreen(false));
                }
            });
        });
    }
}

pub(super) fn setting(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    explained(ui, label, "", add);
}

/// Un ajuste con una "i" junto al nombre que explica qué hace.
fn explained(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(178.0, 32.0), Sense::hover());
        let name = ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, font(W::Medium, 15.0), INK);
        if !help.is_empty() {
            info(ui, pos2(name.right() + 14.0, rect.center().y), label, help);
        }
        add(ui);
    });
}

/// "Audífonos, Bluetooth". La conexión se omite si Windows no la recuerda.
pub(super) fn kind_and_conn(s: &Saved) -> String {
    if s.conn == Conn::Other { s.kind.label().into() } else { format!("{}, {}", s.kind.label(), s.conn.label()) }
}

pub(super) fn last_seen(s: &Saved) -> Option<String> {
    s.seen.map(|t| t!("Última vez: {0}", local_day(t)))
}

fn facts(saved: &Saved, live: Option<&Device>) -> String {
    let mut out = vec![];
    if live.is_none() {
        out.extend(last_seen(saved));
    }
    if let Some(b) = live.and_then(|d| d.battery) {
        out.push(t!("Batería {0} %", b));
    }
    if let Some(v) = saved.start_volume() {
        out.push(t!("Inicia al {0} %", v));
    }
    if let Some(m) = saved.screen {
        out.push(t!("Fijado en {0}", m.size()));
    }
    if let Some(m) = saved.mouse {
        out.push(t!("Velocidad {0}, rueda {1}", m.speed, m.scroll));
    }
    if saved.layout.is_some() {
        out.push(t!("Con distribución propia").into());
    }
    out.join(", ")
}
