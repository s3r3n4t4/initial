//! Contenido de cada sección.
use super::parts::*;
use super::theme::*;
use super::{App, band};
use crate::engine::{Cmd, Search, Snapshot};
use crate::lang::{self, Lang};
use crate::makers::{self, Maker};
use crate::model::*;
use crate::win::{local_time, shell};
use eframe::egui::*;
use std::collections::BTreeMap;
use std::sync::mpsc::channel;
use std::time::Duration;

/// Portada: el estado actual en grande sobre la retícula de puntos.
fn hero(ui: &mut Ui, top: &str, accent: &str, add: impl FnOnce(&mut Ui)) {
    dotted(ui, 44.0, |ui| {
        heading(ui, top, 46.0, INK);
        heading(ui, accent, 46.0, ACCENT);
        ui.add_space(14.0);
        ui.spacing_mut().item_spacing.y = 14.0;
        add(ui);
    });
}

/// Encabezado sobre la retícula de puntos azules.
pub(super) fn dotted(ui: &mut Ui, pad: f32, add: impl FnOnce(&mut Ui)) {
    let bg = ui.painter().add(Shape::Noop);
    let start = ui.cursor().min;
    band(ui, Color32::TRANSPARENT, pad, add);
    let rect = Rect::from_min_max(start, pos2(ui.max_rect().right(), ui.cursor().top()));
    // Los puntos van detrás del texto: ocupan el lugar que se reservó al principio.
    ui.painter().set(bg, dots(rect));
}

pub(super) fn section(ui: &mut Ui, title: &str, sub: &str) {
    titled(ui, title, 32.0, sub);
}

/// Una parte de una página que ya tiene su título grande.
fn subsection(ui: &mut Ui, title: &str, sub: &str) {
    titled(ui, title, 22.0, sub);
}

fn titled(ui: &mut Ui, title: &str, size: f32, sub: &str) {
    heading(ui, title, size, INK);
    ui.add_space(6.0);
    muted(ui, sub);
    ui.add_space(22.0);
}

pub(super) fn rule(ui: &mut Ui) {
    let y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, LINE));
}

fn receiver_note(ui: &mut Ui, s: &Snapshot, kind: Kind) {
    if s.devices.iter().any(|d| d.kind == kind && d.conn == Conn::Wireless24) {
        ui.add_space(14.0);
        text(ui, t!("Un receptor inalámbrico puede aparecer en Mouse y en Teclado aunque solo tenga uno de los dos. Ponle nombre para distinguirlo."), W::Regular, 14.0, MUTED);
    }
}

/// Drivers que Windows ofrece para algo que no es un accesorio de la lista.
pub(super) fn other_updates(s: &Snapshot) -> Vec<&DriverUpdate> {
    s.updates.iter().filter(|u| !s.devices.iter().any(|d| s.update_for(d) == Some(u))).collect()
}

impl App {
    /// Quién decide cuál se usa. Con Accesorios apagado lo dice el aviso de arriba.
    fn state_note(&mut self, ui: &mut Ui, s: &Snapshot, i: usize, l: List) {
        if !s.config.auto {
            return;
        }
        if s.manual[i] {
            text(ui, t!("Lo elegiste a mano. Se respeta hasta que lo desconectes o conectes uno que vaya primero en tu lista."), W::Regular, 17.0, BODY);
            if primary(ui, t!("Volver a la prioridad")).clicked()
                && let Some(k) = s.config.list(l).iter().find(|k| s.device(k).is_some())
            {
                self.engine.send(Cmd::UseNow(k.clone()));
            }
        } else {
            text(ui, t!("Se usa el primero de la lista que esté conectado. Arrastra o usa las flechas para cambiar el orden."), W::Regular, 17.0, BODY);
        }
    }

    pub(super) fn output(&mut self, ui: &mut Ui, s: &Snapshot) {
        let out = s.current[0].as_ref().map_or(t!("nada conectado").into(), |k| s.config.title(k));
        let top = if self.live { t!("Escuchas por") } else { t!("Con este setup escuchas por") };
        hero(ui, top, &t!("{0}.", out), |ui| self.state_note(ui, s, 0, List::Output));
        band(ui, BG, 8.0, |ui| self.list(ui, s, List::Output));
    }

    pub(super) fn mics(&mut self, ui: &mut Ui, s: &Snapshot) {
        let blocked = s.config.mic_block;
        let mic = s.current[1].as_ref().map(|k| s.config.title(k));
        let live = self.live;
        let (top, accent) = match (blocked, mic) {
            (true, _) if !live => (t!("Con este setup tus micrófonos quedan"), t!("bloqueados.").to_string()),
            (_, Some(m)) if !live => (t!("Con este setup hablas por"), t!("{0}.", m)),
            (true, _) if s.mics_silent => (t!("Tus micrófonos están"), t!("bloqueados.").to_string()),
            (true, _) => (t!("El bloqueo está"), t!("incompleto.").to_string()),
            (_, Some(m)) => (t!("Hablas por"), t!("{0}.", m)),
            _ => (t!("No hay micrófono"), t!("en uso.").to_string()),
        };
        hero(ui, top, &accent, |ui| {
            self.state_note(ui, s, 1, List::Input);
            // Al bloquear, el botón para quitarlo queda en la franja superior de todas las secciones.
            if !blocked && primary(ui, t!("Bloquear micrófonos")).clicked() {
                self.edit_seen(|c| c.mic_block = true);
            }
            // En el activo, quitarlo está en la franja de arriba.
            if blocked && !live && secondary(ui, t!("Desbloquear micrófonos")).clicked() {
                self.edit_seen(|c| c.mic_block = false);
            }
            if blocked && live && !s.autostart {
                text(ui, t!("Si reinicias, siguen en silencio, pero los que conectes después no se bloquean hasta que abras Initial."), W::Regular, 15.0, BODY);
                if secondary(ui, t!("Iniciar con Windows")).clicked() {
                    // Setup se veía apagado. Solo se enciende en Configuración.
                    self.engine.edit(|c| c.setup.on = false);
                    self.engine.send(Cmd::SetAutostart(true));
                }
            }
        });
        band(ui, BG, 8.0, |ui| self.list(ui, s, List::Input));
    }

    pub(super) fn cameras(&mut self, ui: &mut Ui, s: &Snapshot) {
        let mut users: Vec<_> = s.usage.iter().filter(|u| u.sensor == Sensor::Camera && u.stop.is_none()).map(|u| u.app.as_str()).collect();
        users.dedup();
        let cams: Vec<_> = s.devices.iter().filter(|d| d.kind == Kind::Webcam).collect();
        let (top, accent) = match (cams.is_empty(), users.is_empty()) {
            (true, _) => (t!("No hay cámaras").to_string(), t!("conectadas.")),
            (_, true) => (t!("Nadie está usando").to_string(), t!("tu cámara.")),
            _ => (t!("{0} usa", users.join(", ")), t!("tu cámara.")),
        };
        hero(ui, &top, accent, |ui| {
            text(ui, t!("Cada programa elige su cámara, así que aquí no hay orden de prioridad."), W::Regular, 17.0, BODY);
        });
        band(ui, BG, 8.0, |ui| {
            rule(ui);
            for d in cams {
                let state = if users.is_empty() { t!("Conectada") } else { t!("Conectada, hay una en uso") };
                camera_row(ui, Some(d.kind), &d.name, &format!("{}, {}", d.detail, d.conn.label()), state, !users.is_empty());
            }
            for (key, c) in s.config.devices.iter().filter(|(k, c)| c.kind == Kind::Webcam && c.conn == Conn::Usb && s.device(k).is_none()) {
                let sub = super::rows::last_seen(c).unwrap_or_else(|| c.conn.label().into());
                let info = Info { kind: Some(c.kind), title: c.title(), sub: &sub, state: t!("Sin conectar"), on: false, side: 330.0 };
                let rect = info_row(ui, ROW, info);
                row_buttons(ui, rect, 200.0, |ui| self.forget_button(ui, key));
            }
        });
    }

    pub(super) fn displays(&mut self, ui: &mut Ui, s: &Snapshot) {
        let main = s.current[2].as_ref().map_or(t!("sin detectar").into(), |k| s.config.title(k));
        let top = if self.live { t!("Tu pantalla principal es") } else { t!("Con este setup tu pantalla principal es") };
        hero(ui, top, &t!("{0}.", main), |ui| self.state_note(ui, s, 2, List::Display));
        band(ui, BG, 8.0, |ui| self.list(ui, s, List::Display));
    }

    pub(super) fn mouse(&mut self, ui: &mut Ui, s: &Snapshot) {
        hero(ui, t!("Tu puntero va a"), &t!("{0} de 20.", s.mouse.speed), |ui| {
            if s.config.auto {
                text(ui, t!("Windows usa un solo ajuste para todos. La app aplica el perfil del primero de la lista que esté conectado."), W::Regular, 17.0, BODY);
            }
        });
        band(ui, BG, 8.0, |ui| {
            self.list(ui, s, List::Mouse);
            receiver_note(ui, s, Kind::Mouse);
        });
    }

    pub(super) fn keyboard(&mut self, ui: &mut Ui, s: &Snapshot) {
        let now = s.layout.and_then(|h| s.layouts.iter().find(|x| x.0 == h)).map_or(t!("sin detectar"), |x| language(&x.1));
        hero(ui, t!("Tu teclado predeterminado:"), &t!("{0}.", now), |ui| {
            text(ui, t!("Elige con qué idioma y distribución quieres escribir en cada teclado."), W::Regular, 17.0, BODY);
        });
        band(ui, BG, 8.0, |ui| {
            self.list(ui, s, List::Keyboard);
            receiver_note(ui, s, Kind::Keyboard);
        });
    }

    pub(super) fn watch(&mut self, ui: &mut Ui, s: &Snapshot) {
        let n = s.pending();
        let (a, b) = match n {
            0 => (t!("Tus accesorios"), t!("sin avisos pendientes.").to_string()),
            1 => (t!("Hay un aviso"), t!("por revisar.").to_string()),
            _ => (t!("Hay avisos por revisar:"), t!("{0}.", n)),
        };
        hero(ui, a, &b, |ui| {
            text(ui, t!("Complementa a Microsoft Defender. Avisa, pero no bloquea ni elimina nada."), W::Regular, 17.0, BODY);
        });
        let open: Vec<_> = s.events.iter().filter(|e| !e.resolved && e.kind != EventKind::ConfigTampered).collect();
        // Sin avisos no se deja su franja vacía: la lista queda a la misma distancia que en las demás páginas.
        let gap = if open.is_empty() { 0.0 } else { 8.0 };
        band(ui, BG, gap, |ui| {
            for e in open {
                rule(ui);
                ui.add_space(22.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                text(ui, &e.title, W::Semi, 19.0, INK);
                muted(ui, format!("{} {}", e.detail, local_time(e.ts)));
                ui.add_space(8.0);
                ui.push_id((e.ts, &e.title), |ui| {
                    ui.horizontal(|ui| match (&e.kind, &e.key) {
                        (EventKind::UnknownInput, Some(k)) => {
                            if primary(ui, t!("Lo reconozco")).clicked() {
                                self.engine.send(Cmd::Trust(k.clone()));
                            }
                            if secondary(ui, t!("Ya lo desconecté")).clicked() {
                                self.engine.send(Cmd::Resolve(Box::new(e.clone())));
                            }
                        }
                        _ => {
                            if primary(ui, t!("Entendido")).clicked() {
                                self.engine.send(Cmd::Resolve(Box::new(e.clone())));
                            }
                        }
                    });
                });
                ui.add_space(22.0);
                ui.spacing_mut().item_spacing.y = 0.0;
            }
        });
        band(ui, BG, 8.0, |ui| {
            subsection(ui, t!("Micrófono y cámara"), t!("Quién los usa ahora y quién los usó antes, según el registro de Windows."));
            rule(ui);
            if s.usage.is_empty() {
                ui.add_space(16.0);
                muted(ui, t!("Windows no tiene usos registrados."));
            }
            for u in s.usage.iter().take(8) {
                let (kind, what) = match u.sensor {
                    Sensor::Microphone => (Kind::Microphone, t!("Micrófono")),
                    Sensor::Camera => (Kind::Webcam, t!("Cámara")),
                };
                let state = match u.stop {
                    None => t!("{0} en uso", what),
                    Some(t) => format!("{what}, {}", local_time(t)),
                };
                plain_row(ui, Some(kind), &u.app, &u.path, &state, u.stop.is_none());
            }
        });
        ui.add_space(40.0);
        band(ui, SURFACE, 32.0, |ui| {
            subsection(ui, t!("Historial"), t!("Se guarda solo en esta PC."));
            rule(ui);
            let old: Vec<_> = s.events.iter().filter(|e| e.resolved).collect();
            if old.is_empty() {
                ui.add_space(16.0);
                muted(ui, t!("Aquí aparecerán los accesorios nuevos y los cambios de driver."));
            }
            for e in old.iter().take(30) {
                plain_row(ui, None, &e.title, &e.detail, &local_time(e.ts), false);
            }
            if !old.is_empty() {
                ui.add_space(20.0);
                if secondary(ui, t!("Borrar historial")).clicked() {
                    self.engine.send(Cmd::ClearEvents);
                }
            }
        });
    }

    pub(super) fn drivers(&mut self, ui: &mut Ui, s: &Snapshot) {
        band(ui, BG, 48.0, |ui| {
            section(ui, t!("Drivers"), t!("La versión instalada y lo que Windows Update ofrece. La app no descarga ni instala nada."));
            ui.horizontal(|ui| {
                if primary(ui, t!("Abrir Windows Update")).clicked() {
                    shell::open_update(false);
                }
                if s.search != Search::Running && secondary(ui, t!("Buscar ahora")).clicked() {
                    self.confirm_online = true;
                }
                muted(
                    ui,
                    match s.search {
                        Search::Idle => String::new(),
                        Search::Running => t!("Consultando a Windows…").into(),
                        Search::Done(t) => t!("Consultado el {0}", local_time(t)),
                        Search::Failed => t!("Windows Update no respondió.").into(),
                    },
                );
            });
            ui.add_space(26.0);
            rule(ui);
            // Los accesorios de una marca que comparten driver van en una sola fila.
            let mut groups: BTreeMap<(&str, String, String), Vec<&Device>> = BTreeMap::new();
            for d in s.devices.iter().filter(|d| d.conn != Conn::Virtual || s.config.show_virtual) {
                if let Some(v) = &d.driver {
                    let maker = makers::of_device(d).map_or("", |m| m.name);
                    groups.entry((maker, v.inf.clone(), v.version.clone())).or_default().push(d);
                }
            }
            let mut rows: Vec<_> = groups.into_values().map(|ds| (ds.iter().find_map(|d| s.update_for(d)), ds)).collect();
            rows.sort_by_key(|(u, ds)| (u.is_none(), s.config.title(&ds[0].key).to_lowercase()));
            for (up, ds) in &rows {
                let Some(v) = &ds[0].driver else { continue };
                let mut names: Vec<String> = ds.iter().map(|d| s.config.devices.get(&d.key).map_or(d.name.clone(), |c| c.full_title())).collect();
                names.sort();
                names.dedup();
                let state = match (up, s.search) {
                    (Some(_), _) => t!("Hay uno más reciente"),
                    (None, Search::Done(_)) => t!("Sin novedades"),
                    _ => t!("Sin consultar"),
                };
                let sub = match up {
                    Some(u) => offer(u),
                    None => format!("{}, {}, {}", v.version, v.provider, v.date),
                };
                let title = names.join(", ");
                let info = Info { kind: Some(ds[0].kind), title: &title, sub: &sub, state, on: up.is_some(), side: if up.is_some() { 480.0 } else { 300.0 } };
                driver_row(ui, info, makers::of_device(ds[0]), *up);
            }
            where_in_windows(ui, rows.iter().filter_map(|(u, _)| *u));
            ui.add_space(14.0);
            text(ui, t!("\"Sin novedades\" significa que Windows no ha encontrado otra versión. El fabricante podría tener una más nueva."), W::Regular, 14.0, MUTED);
            ui.add_space(4.0);
            text(ui, t!("\"Sitio de…\" abre su página oficial en tu navegador. La app no le agrega datos de tu equipo. Lo integrado en la PC te lleva al fabricante de la PC."), W::Regular, 14.0, MUTED);
        });
        let others = other_updates(s);
        if !others.is_empty() {
            band(ui, SURFACE, 48.0, |ui| {
                section(ui, t!("Otros drivers disponibles"), t!("Son de partes de tu PC que no están en tu lista. Si todo te funciona bien, no necesitas instalarlos."));
                rule(ui);
                for u in &others {
                    let info = Info { kind: None, title: &u.title, sub: &offer(u), state: if u.optional { t!("Opcional") } else { t!("Pendiente") }, on: false, side: 300.0 };
                    // Sin la página del fabricante: ahí no está este paquete, solo lo da Windows.
                    driver_row(ui, info, None, Some(u));
                }
                where_in_windows(ui, others.iter().copied());
            });
        }
        if self.confirm_online {
            let r = Modal::new(Id::unique("online")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
                ui.set_width(430.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                heading(ui, t!("¿Buscar en línea?"), 26.0, INK);
                text(ui, t!("Windows consultará a Microsoft y le enviará identificadores de tu hardware, igual que en sus revisiones normales. La app no envía nada por su cuenta."), W::Regular, 15.0, BODY);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary(ui, t!("Buscar")).clicked() {
                        self.engine.send(Cmd::SearchUpdates { online: true });
                        self.confirm_online = false;
                    }
                    if secondary(ui, t!("Cancelar")).clicked() {
                        self.confirm_online = false;
                    }
                });
            });
            if r.should_close() {
                self.confirm_online = false;
            }
        }
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, s: &Snapshot) {
        band(ui, BG, 48.0, |ui| {
            section(ui, t!("Configuración"), t!("Todo se guarda en esta PC. La app no tiene cuentas ni se conecta a internet."));
            text(ui, t!("¿Qué quieres activar?"), W::Medium, 15.0, INK);
            ui.add_space(12.0);
            self.decisions(ui, s);
            ui.add_space(26.0);
            rule(ui);
            let (row, _) = setting_row(ui, t!("Idioma"), t!("Cambia los textos de Initial. Los nombres de tus programas y accesorios se quedan igual."), 220.0, Sense::hover());
            row_buttons(ui, row, 220.0, |ui| {
                ui.spacing_mut().interact_size.y = 34.0;
                let mut pick = lang::now();
                ComboBox::from_id_salt("idioma").selected_text(pick.name()).width(180.0).height(300.0).show_ui(ui, |ui| {
                    for l in Lang::ALL {
                        ui.selectable_value(&mut pick, l, l.name());
                    }
                });
                if pick != lang::now() {
                    // Desde ya, sin esperar al motor.
                    lang::set(pick);
                    self.engine.edit(move |c| c.lang = Some(pick));
                }
            });
            if switch(ui, t!("Iniciar con Windows"), t!("Arranca oculta en la bandeja cuando entras a tu sesión. Hace falta para que tus programas se abran solos."), s.autostart) {
                self.engine.send(Cmd::SetAutostart(!s.autostart));
            }
            if switch(ui, t!("Usar el mismo dispositivo para llamadas"), t!("Si lo apagas, Windows conserva aparte el dispositivo de comunicaciones."), s.config.calls) {
                self.engine.edit(|c| c.calls = !c.calls);
            }
            if switch(ui, t!("Mostrar dispositivos virtuales"), t!("Son salidas y micrófonos que crean programas como SteelSeries Sonar. No son accesorios físicos."), s.config.show_virtual) {
                self.engine.edit(|c| c.show_virtual = !c.show_virtual);
            }
            let help = t!("¿Un error o una idea? Escríbeme en X, a @salazarparis. Se abre en tu navegador y es público: no pongas datos personales.");
            if action_row(ui, t!("Soporte"), help, |ui| primary(ui, t!("Escribir en X"))) {
                shell::open_support();
            }
            if action_row(ui, t!("Licencias"), t!("Initial usa trabajo de otras personas. Aquí están sus licencias."), |ui| secondary(ui, t!("Ver licencias"))) && !shell::open_licenses() {
                shell::error("Initial", t!("No se pudo escribir el archivo de licencias en la carpeta de la app."));
            }
            let title = t!("Versión {0}", env!("CARGO_PKG_VERSION"));
            let help = t!("Las nuevas se publican en GitHub. Descarga la más reciente y ábrela: reemplaza a esta y conserva tu configuración.");
            if action_row(ui, &title, help, |ui| secondary(ui, t!("Ver versiones"))) {
                shell::open_releases();
            }
            let help = if s.config.mic_block {
                t!("Tus micrófonos seguirán bloqueados: desbloquéalos antes si los vas a usar. No borra nada.")
            } else {
                t!("La X solo la esconde en la bandeja. Cerrada, deja de ordenar tus accesorios hasta que la abras otra vez. No borra nada.")
            };
            if action_row(ui, t!("Cerrar por completo"), help, |ui| secondary(ui, t!("Cerrar Initial"))) {
                shell::show_window(self.hwnd, false);
                self.engine.quit();
            }
            let help = t!("Borra el programa, su configuración y su historial de esta PC.");
            if action_row(ui, t!("Desinstalar el app de mi sistema"), help, |ui| danger(ui, t!("Desinstalar app"))) {
                self.confirm_uninstall = true;
            }
            ui.add_space(28.0);
            text(ui, t!("Dónde se guarda"), W::Semi, 17.0, INK);
            ui.add_space(4.0);
            muted(ui, shell::data_dir().display().to_string());
        });
        if self.confirm_uninstall {
            let r = Modal::new(Id::unique("desinstalar")).frame(Frame::window(ui.style()).inner_margin(28.0)).show(ui.ctx(), |ui| {
                ui.set_width(470.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                heading(ui, t!("¿Desinstalar la app?"), 26.0, INK);
                text(ui, t!("Se borran tus setups, tus listas, perfiles e historial, y no se pueden recuperar. También se quita el inicio con Windows y se elimina este archivo:"), W::Regular, 15.0, BODY);
                muted(ui, std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
                text(ui, t!("Se quitan el bloqueo de micrófonos y los perfiles de mouse y teclado. Tus dispositivos y drivers se quedan como están."), W::Regular, 15.0, BODY);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger(ui, t!("Sí, desinstalar")).clicked() {
                        self.confirm_uninstall = false;
                        self.uninstall();
                    }
                    if secondary(ui, t!("Cancelar")).clicked() {
                        self.confirm_uninstall = false;
                    }
                });
            });
            if r.should_close() {
                self.confirm_uninstall = false;
            }
        }
    }

    fn uninstall(&self) {
        const NAME: &str = "Initial";
        let (tx, rx) = channel();
        self.engine.send(Cmd::Uninstall(tx));
        let Ok(mut left) = rx.recv_timeout(Duration::from_secs(20)) else {
            shell::error(NAME, t!("Windows tardó demasiado en responder y no se pudo confirmar la desinstalación. Usa Cerrar Initial, ábrela e intenta de nuevo."));
            return;
        };
        shell::remove_icon();
        shell::show_window(self.hwnd, false);
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        if !shell::delete_self_on_exit() {
            left.push(t!("Borra a mano el programa: {0}", exe));
        }
        if left.is_empty() {
            shell::info(NAME, t!("Se borraron tu configuración y tu historial. El programa se elimina al cerrar este aviso."));
        } else {
            shell::error(NAME, &t!("La app se desinstaló, pero quedó algo pendiente:\n\n{0}", left.join("\n")));
        }
        std::process::exit(0);
    }
}

/// Ajuste con un botón a la derecha. `true` si se presionó.
fn action_row(ui: &mut Ui, title: &str, help: &str, button: impl FnOnce(&mut Ui) -> Response) -> bool {
    let (row, r) = setting_row(ui, title, help, 200.0, Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, title));
    let mut hit = false;
    row_buttons(ui, row, 200.0, |ui| {
        ui.spacing_mut().interact_size.y = 34.0;
        hit = button(ui).clicked();
    });
    hit
}

/// Datos de una fila informativa.
struct Info<'a> {
    kind: Option<Kind>,
    title: &'a str,
    sub: &'a str,
    state: &'a str,
    on: bool,
    /// Ancho de la columna del estado, con sus botones.
    side: f32,
}

/// Cámara en una sola línea, alineada con las listas de prioridad.
fn camera_row(ui: &mut Ui, kind: Option<Kind>, title: &str, sub: &str, state: &str, on: bool) {
    info_row(ui, ROW, Info { kind, title, sub, state, on, side: STATE_W });
}

/// Fila informativa en dos líneas compactas, para rutas y avisos largos.
fn plain_row(ui: &mut Ui, kind: Option<Kind>, title: &str, sub: &str, state: &str, on: bool) {
    info_row(ui, 50.0, Info { kind, title, sub, state, on, side: STATE_W });
}

/// "Tienes la 1.0. Windows ofrece la 1.1, del 2026-10-28".
fn offer(u: &DriverUpdate) -> String {
    let now = u.now.as_ref().map_or(String::new(), |n| t!("Tienes la {0}. ", n));
    let new = if u.version.is_empty() { t!("otra versión") } else { &t!("la {0}", u.version) };
    t!("{0}Windows ofrece {1}, del {2}", now, new, u.date)
}

/// Dónde está cada driver en Windows, que esconde los opcionales en una parte cerrada.
fn where_in_windows<'a>(ui: &mut Ui, ups: impl Iterator<Item = &'a DriverUpdate> + Clone) {
    for (optional, help) in [
        (true, t!("Los opcionales: \"Ver en Windows\" abre \"Optional updates\". Ahí despliega \"Driver updates\" y marca el del mismo nombre. Lo que veas en \"Windows updates\" es del sistema, no de este driver.")),
        (false, t!("Los pendientes: \"Ver en Windows\" abre Windows Update. Están en la lista principal con el mismo nombre.")),
    ] {
        if ups.clone().any(|u| u.optional == optional) {
            ui.add_space(14.0);
            text(ui, help, W::Regular, 14.0, MUTED);
        }
    }
}

/// Fila de un driver, con la página oficial de su fabricante y, si Windows ofrece uno, dónde instalarlo.
fn driver_row(ui: &mut Ui, info: Info, maker: Option<&'static Maker>, offered: Option<&DriverUpdate>) {
    let rect = info_row(ui, 50.0, info);
    row_buttons(ui, rect, 330.0, |ui| {
        if let Some(m) = maker
            && secondary(ui, &t!("Sitio de {0}", m.name)).on_hover_text(m.url).clicked()
        {
            shell::open_maker(m);
        }
        if let Some(u) = offered
            && secondary(ui, t!("Ver en Windows")).on_hover_text(if u.optional { t!("Abre las actualizaciones opcionales de Windows") } else { t!("Abre Windows Update") }).clicked()
        {
            shell::open_update(u.optional);
        }
    });
}

fn info_row(ui: &mut Ui, high: f32, i: Info) -> Rect {
    let Info { kind, title, sub, state, on, side } = i;
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {sub}. {state}")));
    let p = ui.painter();
    let c = rect.center().y;
    let mut x = rect.left();
    if let Some(k) = kind {
        icon(p, Rect::from_center_size(pos2(x + 15.0, c), vec2(30.0, 30.0)), k, false);
        x += 42.0;
    }
    let right = rect.right() - side;
    let single = high <= ROW;
    let mid = (rect.left() + NAME_X + right) / 2.0;
    let t = line(p, title, font(W::Semi, if single { 14.5 } else { 14.0 }), INK, -0.3, if single { mid } else { right } - x - 14.0);
    let cut = t.elided;
    put(p, pos2(x, if single { c - t.size().y / 2.0 } else { c - 19.0 }), t);
    let sx = if single { mid } else { x };
    let t = line(p, sub, font(W::Regular, if single { 14.0 } else { 13.0 }), MUTED, 0.0, right - sx - 14.0);
    let cut = cut || t.elided;
    put(p, pos2(sx, if single { c - t.size().y / 2.0 } else { c + 1.0 }), t);
    let t = line(p, state, font(W::Medium, 14.0), if on { ACCENT } else { MUTED }, 0.0, side);
    let h = t.size().y;
    put(p, pos2(right, c - h / 2.0), t);
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, LINE));
    if cut {
        r.on_hover_text(format!("{title}\n{sub}"));
    }
    rect
}

/// El idioma de "Español (México), teclado Latinoamericano". Hay idiomas con coma entre paréntesis.
fn language(full: &str) -> &str {
    let cut = full.rsplit_once(", ").or_else(|| full.rsplit_once('，')).map(|c| c.0);
    cut.filter(|l| l.matches('(').count() == l.matches(')').count()).unwrap_or(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_goes_without_its_keyboard() {
        assert_eq!(language("Español (México), teclado Latinoamericano"), "Español (México)");
        assert_eq!(language("Spanish (Mexico)，Latin American 键盘"), "Spanish (Mexico)");
        assert_eq!(language("Chinese (Simplified, China)"), "Chinese (Simplified, China)");
        assert_eq!(language("Chinese (Simplified, China), US keyboard"), "Chinese (Simplified, China)");
    }

    /// Con botones o sin ellos, cada fila ocupa su alto completo y la siguiente no se encima.
    #[test]
    fn driver_rows_keep_their_height_without_buttons() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx);
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), ..Default::default() };
        let mut high = vec![];
        let up = DriverUpdate { title: "a (2.0)".into(), hw_id: "x".into(), date: "2026-01-01".into(), version: "2.0".into(), now: None, optional: true };
        let mut out = ctx.run_ui(raw, |ui| {
            CentralPanel::default().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                high.clear();
                for (maker, offered) in [(None, None), (Some(&makers::MAKERS[0]), None), (None, Some(&up)), (Some(&makers::MAKERS[0]), Some(&up))] {
                    let top = ui.cursor().top();
                    driver_row(ui, Info { kind: None, title: "a", sub: "b", state: "c", on: false, side: 300.0 }, maker, offered);
                    high.push(ui.cursor().top() - top);
                }
            });
        });
        out.textures_delta.clear();
        assert_eq!(high, [50.0; 4]);
    }
}
