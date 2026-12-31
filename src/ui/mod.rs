//! Ventana principal.
mod pages;
mod parts;
mod rows;
mod setup;
mod theme;

use crate::config::Tamper;
use crate::engine::{Cmd, Handle, Snapshot, Switching};
use crate::lang::{self, Lang};
use crate::model::{Config, List};
use crate::runner;
use crate::win::shell;
use eframe::egui::collapsing_header::CollapsingState;
use eframe::egui::{self, *};
use parts::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use theme::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Desk,
    Output,
    Mics,
    Cameras,
    Displays,
    Mouse,
    Keyboard,
    Watch,
    Drivers,
    Settings,
}

/// Lo que se abre dentro de "Accesorios" en el menú.
const ACCESSORIES: [(Page, &str); 8] = [
    (Page::Output, later!("Bocinas y audífonos")),
    (Page::Mics, later!("Micrófonos")),
    (Page::Cameras, later!("Cámaras")),
    (Page::Displays, later!("Monitores")),
    (Page::Mouse, later!("Mouse")),
    (Page::Keyboard, later!("Teclado")),
    (Page::Watch, later!("Monitoreo")),
    (Page::Drivers, later!("Drivers")),
];

pub struct App {
    engine: Handle,
    hwnd: isize,
    page: Page,
    /// "Accesorios" está desplegado en el menú.
    unfolded: bool,
    desk: setup::Desk,
    /// El setup que se ve en Programas y Accesorios, y si es el activo.
    setup: u32,
    live: bool,
    /// Lo que publica el motor, con los accesorios del setup que se ve en lugar de los del activo.
    shown: Option<(Arc<Snapshot>, u32, Arc<Snapshot>)>,
    /// Fila abierta.
    open: Option<String>,
    /// Fila que hay que dejar a la vista.
    reveal: Option<String>,
    /// Texto del nombre que se está editando.
    alias: String,
    /// Valor de un control mientras se arrastra, o sin guardar todavía.
    draft: Option<(String, u32)>,
    /// Lo último que se guardó con su botón y cuándo.
    done: Option<(String, f64)>,
    /// Fila que se está moviendo.
    drag: Option<String>,
    confirm_online: bool,
    confirm_uninstall: bool,
    /// Se acaba de actualizar y todavía no se dice.
    updated: bool,
    /// Accesorio que se está por olvidar en Windows.
    confirm_forget: Option<String>,
    /// Cuadros que faltan para esconder la ventana al arrancar oculta.
    hide_in: u8,
    told_tray: Arc<AtomicBool>,
    chinese: Chinese,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: Handle, hwnd: isize, start_hidden: bool, updated: bool) -> App {
        theme::install(&cc.egui_ctx);
        if start_hidden {
            // La biblioteca de ventanas siempre muestra el primer cuadro; así no se alcanza a ver.
            shell::cloak(hwnd, true);
        }
        App {
            engine,
            hwnd,
            page: Page::Desk,
            unfolded: false,
            desk: Default::default(),
            setup: 0,
            live: true,
            shown: None,
            open: None,
            reveal: None,
            alias: String::new(),
            draft: None,
            done: None,
            drag: None,
            confirm_online: false,
            confirm_uninstall: false,
            updated,
            confirm_forget: None,
            hide_in: if start_hidden { 2 } else { 0 },
            told_tray: Arc::new(AtomicBool::new(start_hidden)),
            chinese: Chinese::No,
        }
    }

    /// Abre la página de un accesorio, con su fila desplegada.
    fn show_device(&mut self, s: &Snapshot, key: &str) {
        let Some(saved) = s.config.devices.get(key) else { return };
        let page = match List::of(saved.kind) {
            Some(List::Output) => Page::Output,
            Some(List::Input) => Page::Mics,
            Some(List::Display) => Page::Displays,
            Some(List::Mouse) => Page::Mouse,
            Some(List::Keyboard) => Page::Keyboard,
            None => Page::Cameras,
        };
        self.unfolded = true;
        self.go(page);
        // El aviso habla de lo que pasa ahora: se ve en el setup activo.
        self.desk.see(s.config.setup.active.id);
        self.alias = saved.alias.clone().unwrap_or_default();
        (self.open, self.reveal) = (Some(key.to_string()), Some(key.to_string()));
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.open = None;
        self.draft = None;
    }

    /// Cambia los accesorios del setup que se ve, sea o no el activo.
    fn edit_seen(&self, f: impl FnOnce(&mut Config) + Send + 'static) {
        let id = self.setup;
        self.engine.edit(move |c| c.edit_as(id, f));
    }

    /// Lo que publica el motor, visto desde el setup elegido en el menú.
    fn shown(&mut self, s: &Arc<Snapshot>) -> Arc<Snapshot> {
        if self.live {
            return s.clone();
        }
        if let Some((from, id, made)) = &self.shown
            && Arc::ptr_eq(from, s)
            && *id == self.setup
        {
            return made.clone();
        }
        let mut made = (**s).clone();
        made.config = s.config.seen_as(self.setup);
        // Todavía no se usa: lo que cuenta es cuál usaría, y nada está elegido a mano.
        made.current = [List::Output, List::Input, List::Display].map(|l| made.config.list(l).iter().find(|k| s.device(k).is_some()).cloned());
        made.manual = [false; 3];
        let made = Arc::new(made);
        self.shown = Some((s.clone(), self.setup, made.clone()));
        made
    }

    fn side(&mut self, ui: &mut Ui, s: &Snapshot) {
        ui.spacing_mut().item_spacing.y = 4.0;
        let (top, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        r.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Initial"));
        logo(ui.painter(), top.min + vec2(14.0, 0.0), 40.0);
        let name = line(ui.painter(), "Initial", font(W::Semi, 22.0), INK, -0.8, 140.0);
        put(ui.painter(), pos2(top.left() + 66.0, top.center().y - name.size().y / 2.0), name);
        ui.add_space(24.0);
        self.setup_picker(ui, s);
        ui.add_space(14.0);
        if side_item(ui, t!("Programas"), self.page == Page::Desk, 0) {
            self.go(Page::Desk);
        }
        // Plegado, el grupo muestra lo que esconde: la sección abierta y los avisos.
        let inside = ACCESSORIES.iter().any(|p| p.0 == self.page);
        let mut fold = CollapsingState::load_with_default_open(ui.ctx(), Id::unique("accesorios"), self.unfolded);
        let shown = fold.openness(ui.ctx());
        if side_group(ui, t!("Accesorios"), inside && !self.unfolded, shown, if self.unfolded { 0 } else { s.pending() }) {
            self.unfolded = !self.unfolded;
        }
        fold.set_open(self.unfolded);
        fold.show_body_unindented(ui, |ui| {
            for (p, name) in ACCESSORIES {
                let badge = if p == Page::Watch { s.pending() } else { 0 };
                if side_child(ui, lang::tr(name), self.page == p, badge) {
                    self.go(p);
                }
            }
        });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            // De abajo hacia arriba: la versión al pie y, después de la línea, lo que es de toda la app.
            let (foot, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            let version = env!("CARGO_PKG_VERSION");
            r.widget_info(|| WidgetInfo::labeled(Role::Label, true, t!("Versión {0}", version)));
            // "ver" queda igual en todos los idiomas, como parte del número.
            ui.painter().text(foot.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, format!("ver {version}"), font(W::Regular, 13.0), MUTED);
            if side_item(ui, t!("Configuración"), self.page == Page::Settings, 0) {
                self.go(Page::Settings);
            }
            ui.add_space(6.0);
            let y = ui.cursor().bottom();
            ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, LINE));
        });
    }

    /// Lo primero de Configuración: qué partes de la app trabajan. No está en ninguna otra página.
    fn decisions(&mut self, ui: &mut Ui, s: &Snapshot) {
        let (setup, auto) = (s.setup_works(), s.config.auto);
        let [setup_hit, auto_hit] = big_switches(
            ui,
            [
                (t!("Activar programas"), t!("Al entrar a tu sesión, abre tus programas y pone cada uno en su lugar. Inicia con Windows."), setup),
                (t!("Activar accesorios"), t!("Usa siempre el accesorio que va primero en tu lista, con su volumen y su perfil. Apagado, decide Windows."), auto),
            ],
        );
        if setup_hit {
            self.engine.edit(move |c| c.setup.on = !setup);
            if !setup && !s.autostart {
                self.engine.send(Cmd::SetAutostart(true));
            }
        }
        if auto_hit {
            self.engine.edit(move |c| c.auto = !auto);
        }
    }

    /// Avisa que la función de esta página no está activa y lleva a donde se activa.
    fn off_notice(&mut self, ui: &mut Ui, s: &Snapshot) {
        let (title, help) = match self.page {
            Page::Settings => return,
            Page::Desk if !s.setup_works() => (t!("Programas aún no está activo"), t!("Tus programas no se abren solos al iniciar. Ve a Configuración y actívalo.")),
            Page::Desk => return,
            _ if !s.config.auto => (t!("Accesorios aún no está activo"), t!("Initial no aplica tu prioridad, tu volumen ni tus perfiles. Ve a Configuración y actívalo.")),
            _ => return,
        };
        if notice(ui, SURFACE, [INK, MUTED], title, help, |ui| accent(ui, t!("Ir a Configuración")).clicked()) {
            self.go(Page::Settings);
        }
    }

    fn notices(&mut self, ui: &mut Ui, s: &Snapshot) {
        if s.config.mic_block {
            let (title, help) = if s.mics_silent {
                (t!("Micrófonos bloqueados"), t!("Todos están en silencio, también los que conectes después."))
            } else {
                (t!("El bloqueo de micrófonos está incompleto"), t!("Windows no dejó silenciar alguno. Desconéctalo si necesitas privacidad."))
            };
            if notice(ui, INK, [BG, Color32::from_rgb(0x9a, 0xa1, 0xb0)], title, help, |ui| secondary(ui, t!("Desbloquear micrófonos")).clicked()) {
                self.engine.edit(|c| c.mic_block = false);
            }
        }
        if let Some(size) = s.stand_in.as_ref().filter(|_| self.page == Page::Displays) {
            band(ui, SURFACE, 20.0, |ui| {
                text(ui, t!("Windows no reconoció un monitor"), W::Semi, 17.0, INK);
                muted(ui, t!("Tu tarjeta de video puso una pantalla temporal de {0} porque no pudo leer los datos del monitor. Apágalo y enciéndelo, o presiona Windows + Ctrl + Shift + B. Cuando vuelva, Initial le pone lo que tenga fijado.", size));
            });
        }
        if self.updated {
            band(ui, SURFACE, 20.0, |ui| {
                text(ui, t!("Listo: ya tienes Initial {0}", env!("CARGO_PKG_VERSION")), W::Semi, 17.0, INK);
                muted(ui, t!("Tu configuración sigue igual. Ya puedes borrar el archivo que descargaste."));
                ui.add_space(4.0);
                if primary(ui, t!("Entendido")).clicked() {
                    self.updated = false;
                }
            });
        }
        if s.stopped {
            band(ui, SURFACE, 20.0, |ui| {
                text(ui, t!("Initial dejó de funcionar"), W::Semi, 17.0, DANGER);
                muted(ui, t!("Ya no aplica tus listas ni vigila nada. Ciérrala desde la bandeja, con Salir, y vuelve a abrirla. Si se repite, escríbeme desde Configuración, Soporte."));
                muted(ui, t!("El detalle quedó solo en esta PC: {0}", crate::crash::place()));
            });
        }
        if let Some(Switching::Closing { left, waiting, .. }) = &s.switching {
            band(ui, SURFACE, 20.0, |ui| {
                if !waiting {
                    text(ui, t!("Cerrando lo que tienes abierto…"), W::Semi, 17.0, INK);
                    return;
                }
                text(ui, t!("Sigue abierto: {0}", left.join(", ")), W::Semi, 17.0, INK);
                muted(ui, t!("Si te pregunta algo, contesta en su ventana. Initial no cierra nada a la fuerza."));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if primary(ui, t!("Seguir y dejarlo abierto")).clicked() {
                        self.engine.send(Cmd::Answer(runner::GO_ON));
                    }
                    if secondary(ui, t!("Detener el cambio")).clicked() {
                        self.engine.send(Cmd::Answer(runner::STOP));
                    }
                });
            });
        }
        if let Some(p) = &s.problem {
            band(ui, SURFACE, 14.0, |ui| {
                text(ui, p, W::Medium, 15.0, INK);
            });
        }
        if let Some(t) = &s.tamper {
            band(ui, SURFACE, 20.0, |ui| {
                text(ui, t!("La configuración cambió fuera de la app"), W::Semi, 17.0, INK);
                muted(
                    ui,
                    match t {
                        Tamper::Modified => t!("Sigo usando tu última versión, y guardo ahí lo que cambies. ¿Reconoces lo que cambió en el archivo?"),
                        Tamper::Unverified => t!("No encontré la copia protegida para comparar. Es normal si copiaste la carpeta desde otra PC. Revísala: hasta que la aceptes no abro programas, no aplico tus listas y no guardo cambios."),
                    },
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let keep = if *t == Tamper::Modified { t!("Restaurar mi versión") } else { t!("Usar esta configuración") };
                    if primary(ui, keep).clicked() {
                        self.engine.send(Cmd::KeepConfig);
                    }
                    if *t == Tamper::Modified && secondary(ui, t!("Aceptar el cambio")).clicked() {
                        self.engine.send(Cmd::AcceptConfig);
                    }
                });
            });
        }
        // Junto a la página, porque habla de ella.
        self.off_notice(ui, s);
    }
}

/// Aviso a todo el ancho: título, explicación y, a la derecha, su botón. `inks`: colores del título y la explicación.
fn notice(ui: &mut Ui, fill: Color32, inks: [Color32; 2], title: &str, help: &str, button: impl FnOnce(&mut Ui) -> bool) -> bool {
    band(ui, fill, 16.0, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 240.0);
                text(ui, title, W::Semi, 17.0, inks[0]);
                ui.add_space(2.0);
                text(ui, help, W::Regular, 14.0, inks[1]);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), button).inner
        })
        .inner
    })
}

/// Franja a todo el ancho con el contenido centrado.
pub(crate) fn band<R>(ui: &mut Ui, fill: Color32, pad: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let full = ui.available_rect_before_wrap();
    let side = ((full.width() - WRAP) / 2.0).max(40.0);
    let inner = Rect::from_min_max(full.min + vec2(side, pad), pos2(full.right() - side, f32::INFINITY));
    let r = ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.set_width(inner.width());
        add(ui)
    });
    ui.add_space(pad);
    let area = Rect::from_x_y_ranges(full.x_range(), full.top()..=r.response.rect.bottom() + pad);
    ui.painter().set(bg, Shape::rect_filled(area, 0, fill));
    r.inner
}

impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [1.0, 1.0, 1.0, 1.0]
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            // Cerrar la ventana no detiene la vigilancia: queda en la bandeja.
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            shell::show_window(self.hwnd, false);
            if !self.told_tray.swap(true, Ordering::Relaxed) {
                shell::notice(t!("Sigo activo en la bandeja"), t!("Para cerrar por completo, entra a Configuración y elige Cerrar Initial."));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if self.hide_in > 0 {
            self.hide_in -= 1;
            if self.hide_in == 0 {
                shell::show_window(self.hwnd, false);
                shell::cloak(self.hwnd, false);
            } else {
                ui.ctx().request_repaint();
            }
        }
        // Un clic cambia el estado después de dibujar: hace falta un cuadro más para mostrarlo.
        if ui.input(|i| i.events.iter().any(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_)))) {
            ui.ctx().request_repaint();
        }
        let need = if lang::now() == Lang::Zh { Chinese::Full } else if self.page == Page::Settings { Chinese::Regular } else { Chinese::No };
        if need > self.chinese {
            self.chinese = need;
            theme::fonts(ui.ctx(), need);
        }
        let s = self.engine.snapshot();
        if let Some(k) = shell::touched() {
            self.show_device(&s, &k);
        }
        self.setup = self.desk.seen(&s.config.setup);
        self.live = self.setup == s.config.setup.active.id;
        self.menu(ui, &s);
        let mine = self.shown(&s);
        self.body(ui, &s, &mine);
    }
}

impl App {
    fn menu(&mut self, ui: &mut Ui, s: &Snapshot) {
        Panel::left("lado")
            .exact_size(SIDE_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 16, right: 16, top: 26, bottom: 20 }))
            .show(ui, |ui| {
                self.side(ui, s);
                let r = ui.max_rect().expand2(vec2(16.0, 26.0));
                ui.painter().with_clip_rect(r).vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, LINE));
            });
    }

    /// Contenido de la sección abierta.
    /// `mine`: lo mismo que `s`, con los accesorios del setup que se ve.
    fn body(&mut self, ui: &mut Ui, s: &Snapshot, mine: &Snapshot) {
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| {
            let page = self.page as u8;
            scrolling(ui, page, |ui| {
                ScrollArea::vertical().id_salt(page).auto_shrink(false).show(ui, |ui| {
                    ui.visuals_mut().extreme_bg_color = BG;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if !s.ready {
                        band(ui, BG, 60.0, |ui| muted(ui, t!("Buscando tus accesorios…")));
                        return;
                    }
                    self.notices(ui, s);
                    self.forget_dialog(ui, s);
                    match self.page {
                        Page::Desk => self.desk(ui, s),
                        Page::Output => self.output(ui, mine),
                        Page::Mics => self.mics(ui, mine),
                        Page::Cameras => self.cameras(ui, s),
                        Page::Displays => self.displays(ui, mine),
                        Page::Mouse => self.mouse(ui, mine),
                        Page::Keyboard => self.keyboard(ui, mine),
                        Page::Watch => self.watch(ui, s),
                        Page::Drivers => self.drivers(ui, s),
                        Page::Settings => self.settings(ui, s),
                    }
                    self.setup_dialogs(ui, s);
                    self.screen_dialog(ui, s);
                    // Si la sección termina en una franja gris, el gris sigue hasta el borde de la ventana.
                    let gray = match self.page {
                        Page::Watch => true,
                        Page::Drivers => !pages::other_updates(s).is_empty(),
                        _ => false,
                    };
                    if gray {
                        let rest = Rect::from_min_max(ui.cursor().left_top(), ui.clip_rect().max);
                        if rest.is_positive() {
                            ui.painter().rect_filled(rest, 0, SURFACE);
                        }
                    } else {
                        ui.add_space(48.0);
                    }
                })
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Config, Conn, Device, DriverUpdate, EventKind, Kind, List, Saved};

    fn device(key: &str) -> Device {
        Device {
            key: key.into(),
            sys_id: String::new(),
            name: key.into(),
            kind: Kind::Headphones,
            conn: Conn::Usb,
            detail: String::new(),
            battery: None,
            driver: None,
            hw_ids: vec![],
        }
    }

    fn app(keys: &[&str]) -> (App, std::sync::mpsc::Receiver<Cmd>, Config) {
        let mut config = Config::default();
        for k in keys {
            config.output.push(k.to_string());
            config.devices.insert(
                k.to_string(),
                Saved::new(&device(k)),
            );
        }
        let (engine, rx) = Handle::fixed(Snapshot { config: config.clone(), ready: true, ..Default::default() });
        let app = App {
            engine,
            hwnd: 0,
            page: Page::Output,
            unfolded: false,
            desk: Default::default(),
            setup: 0,
            live: true,
            shown: None,
            open: None,
            reveal: None,
            alias: String::new(),
            draft: None,
            done: None,
            drag: None,
            confirm_online: false,
            confirm_uninstall: false,
            updated: false,
            confirm_forget: None,
            hide_in: 0,
            told_tray: Arc::new(AtomicBool::new(true)),
            chinese: Chinese::No,
        };
        (app, rx, config)
    }

    fn frame(ctx: &egui::Context, app: &mut App, t: f64, events: Vec<egui::Event>) {
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120.0, 900.0))), time: Some(t), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            let s = app.engine.snapshot();
            CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0; // Como en la app.
                app.list(ui, &s, List::Output)
            });
        });
        out.textures_delta.clear();
    }

    /// Clic en la flecha de una fila: la mitad de arriba sube y la de abajo baja.
    fn press_arrow(y: f32) -> Vec<String> {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (mut app, rx, mut config) = app(&["a", "b", "c"]);
        let at = pos2(48.0, y);
        let press = |pressed: bool| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
        for (i, e) in [vec![], vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]].into_iter().enumerate() {
            frame(&ctx, &mut app, i as f64 * 0.1, e);
        }
        while let Ok(Cmd::Edit(f)) = rx.try_recv() {
            f(&mut config);
        }
        config.output
    }

    #[test]
    fn arrows_move_one_place_and_stop_at_the_ends() {
        assert_eq!(press_arrow(ROW * 1.25), ["b", "a", "c"]);
        assert_eq!(press_arrow(ROW * 1.75), ["a", "c", "b"]);
        assert_eq!(press_arrow(ROW * 0.25), ["a", "b", "c"]);
        assert_eq!(press_arrow(ROW * 2.75), ["a", "b", "c"]);
    }

    /// Abre los ajustes de un accesorio conectado y presiona un botón, si está.
    /// Devuelve cómo queda, si se pidió aplicar el volumen y la app.
    fn press_in_details(before: impl FnOnce(&mut App, &mut Saved), button: &str) -> (Saved, bool, App) {
        fn find(s: &Shape, text: &str, out: &mut Option<Pos2>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| find(s, text, out)),
                // El primero de arriba: el volumen va antes que el nombre.
                Shape::Text(t) if t.galley.text() == text && out.is_none() => *out = Some(t.pos + t.galley.size() / 2.0),
                _ => {}
            }
        }
        let (mut app, rx, mut config) = app(&["fabrica"]);
        app.open = Some("fabrica".into());
        before(&mut app, config.devices.get_mut("fabrica").unwrap());
        let s = Snapshot { config: config.clone(), devices: vec![device("fabrica")], ready: true, ..Default::default() };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut run = |t: f64, events: Vec<egui::Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120.0, 900.0))), time: Some(t), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                CentralPanel::default().frame(Frame::new()).show(ui, |ui| app.list(ui, &s, List::Output));
            });
            out.textures_delta.clear();
            let mut at = None;
            out.shapes.iter().for_each(|c| find(&c.shape, button, &mut at));
            at
        };
        run(0.0, vec![]);
        if let Some(at) = run(0.1, vec![]) {
            let press = |pressed: bool| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
            for (i, e) in [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]].into_iter().enumerate() {
                run(0.2 + i as f64 * 0.1, e);
            }
        }
        let mut applied = false;
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Edit(f) => f(&mut config),
                Cmd::ApplyVolume(_) => applied = true,
                _ => {}
            }
        }
        (config.devices.remove("fabrica").unwrap(), applied, app)
    }

    /// Escribe un nombre y presiona un botón. Devuelve el nombre propio que queda.
    fn rename(before: Option<&str>, typed: &str, button: &str) -> Option<String> {
        let set = |app: &mut App, s: &mut Saved| (app.alias, s.alias) = (typed.into(), before.map(Into::into));
        press_in_details(set, button).0.alias
    }

    #[test]
    fn a_volume_is_applied_only_when_saved() {
        let press = |before: Option<u8>, moved: Option<u32>, button: &str| {
            let set = |app: &mut App, s: &mut Saved| (app.draft, s.volume) = (moved.map(|v| ("vol:fabrica".into(), v)), before);
            let (s, applied, app) = press_in_details(set, button);
            (s.volume, applied, app.done.is_some(), app.draft.map(|d| d.1))
        };
        assert_eq!(press(Some(40), Some(80), "Guardar"), (Some(80), true, true, Some(80)));
        // Mover la barra sin guardar no cambia nada.
        assert_eq!(press(Some(40), Some(80), "Nombre"), (Some(40), false, false, Some(80)));
        assert_eq!(press(Some(40), None, "Quitar"), (None, false, false, None));
        // La primera vez se elige y luego se guarda, o se cancela.
        assert_eq!(press(None, None, "Fijar un volumen"), (None, false, false, Some(40)));
        assert_eq!(press(None, Some(40), "Guardar"), (Some(40), true, true, Some(40)));
        assert_eq!(press(None, Some(40), "Cancelar"), (None, false, false, None));
    }

    #[test]
    fn a_custom_name_is_saved_changed_and_removed_with_its_buttons() {
        let is = |got: Option<String>, want: Option<&str>| assert_eq!(got.as_deref(), want);
        is(rename(None, " Sala ", "Guardar"), Some("Sala"));
        is(rename(Some("Sala"), "Cuarto", "Guardar"), Some("Cuarto"));
        is(rename(Some("Sala"), "Sala", "Quitar"), None);
        // Escribir sin guardar no cambia nada, y vacío no se puede guardar.
        is(rename(Some("Sala"), "Cuarto", "Nombre"), Some("Sala"));
        is(rename(Some("Sala"), "", "Guardar"), Some("Sala"));
        // Sin nombre propio no hay nada que quitar.
        is(rename(None, "Sala", "Quitar"), None);
        is(rename(Some("Sala"), "fabrica", "Guardar"), None);
    }

    #[test]
    fn a_notice_opens_its_device_and_brings_it_into_view() {
        let keys: Vec<String> = (0..30).map(|i| format!("d{i}")).collect();
        let (mut app, _rx, _) = app(&keys.iter().map(String::as_str).collect::<Vec<_>>());
        app.page = Page::Desk;
        let s = app.engine.snapshot();
        app.show_device(&s, "olvidado");
        assert_eq!(app.page, Page::Desk);
        app.show_device(&s, "d29");
        assert_eq!((app.unfolded, app.page, app.open.as_deref()), (true, Page::Output, Some("d29")));
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut seen = false;
        for i in 0..30 {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), time: Some(i as f64 * 0.1), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| app.body(ui, &s, &s));
            out.textures_delta.clear();
            seen = out.shapes.iter().any(|c| matches!(&c.shape, Shape::Text(t) if t.galley.text() == "d29" && c.clip_rect.contains(t.pos)));
        }
        assert!(seen);
    }

    /// Dibuja la ventana más chica que se permite, con el menú y la sección. Da clic en cada texto, en orden.
    fn click_through(app: &mut App, s: &Snapshot, names: &[&str]) -> Vec<epaint::ClippedShape> {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut t = 0.0;
        let mut run = |app: &mut App, events: Vec<egui::Event>| {
            t += 0.2;
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080.0, 680.0))), time: Some(t), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                app.menu(ui, s);
                app.body(ui, s, s);
            });
            out.textures_delta.clear();
            out.shapes
        };
        for name in names {
            (0..4).for_each(|_| drop(run(app, vec![])));
            let at = place_of(&run(app, vec![]), name).unwrap_or_else(|| panic!("no se ve {name}")).center();
            let press = |pressed: bool| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
            for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
                run(app, vec![e]);
            }
        }
        (0..4).for_each(|_| drop(run(app, vec![])));
        run(app, vec![])
    }

    /// Dónde está un texto que se ve completo.
    fn place_of(shapes: &[epaint::ClippedShape], text: &str) -> Option<Rect> {
        shapes.iter().find_map(|c| match &c.shape {
            Shape::Text(t) if t.galley.text() == text => Some(Rect::from_min_size(t.pos, t.galley.size())).filter(|r| c.clip_rect.contains_rect(*r)),
            _ => None,
        })
    }

    #[test]
    fn the_menu_folds_its_accessories_without_leaving_the_page() {
        let (mut app, _rx, _) = app(&["a"]);
        app.page = Page::Desk;
        let s = app.engine.snapshot();
        let seen = click_through(&mut app, &s, &[]);
        assert!(place_of(&seen, "Teclado").is_none());
        let seen = click_through(&mut app, &s, &["Accesorios"]);
        assert_eq!(app.page, Page::Desk);
        // Abierto cabe completo en la ventana más chica, sin encimarse con Configuración.
        let last = place_of(&seen, "Drivers").unwrap();
        assert!(last.bottom() + 12.0 < place_of(&seen, "Configuración").unwrap().top());
        click_through(&mut app, &s, &["Teclado"]);
        assert_eq!(app.page, Page::Keyboard);
        let seen = click_through(&mut app, &s, &["Accesorios"]);
        assert_eq!(app.page, Page::Keyboard);
        assert!(place_of(&seen, "Micrófonos").is_none());
        click_through(&mut app, &s, &["Programas"]);
        assert_eq!(app.page, Page::Desk);
    }

    #[test]
    fn both_functions_are_turned_on_only_in_settings() {
        let names = ["Activar programas", "Activar accesorios"];
        for (page, _) in ACCESSORIES.iter().chain(&[(Page::Desk, "")]) {
            let (mut app, _rx, _) = app(&["a"]);
            app.page = *page;
            let s = app.engine.snapshot();
            let seen = click_through(&mut app, &s, &[]);
            assert!(names.iter().all(|n| place_of(&seen, n).is_none()), "{page:?}");
        }
        for (i, name) in names.into_iter().enumerate() {
            let (mut app, rx, mut config) = app(&["a"]);
            let s = app.engine.snapshot();
            let before = (config.setup.on, config.auto);
            click_through(&mut app, &s, &["Configuración", name]);
            assert_eq!(app.page, Page::Settings);
            let mut starts = false;
            while let Ok(c) = rx.try_recv() {
                match c {
                    Cmd::Edit(f) => f(&mut config),
                    Cmd::SetAutostart(on) => starts = on,
                    _ => {}
                }
            }
            // Setup no sirve de nada si la app no inicia con Windows.
            assert_eq!((config.setup.on, config.auto, starts), if i == 0 { (true, before.1, true) } else { (before.0, !before.1, false) });
        }
    }

    #[test]
    fn starting_with_windows_from_the_mics_does_not_turn_setup_on() {
        let (mut app, rx, mut config) = app(&["a"]);
        app.page = Page::Mics;
        (config.setup.on, config.mic_block) = (true, true);
        let s = Snapshot { config: config.clone(), ready: true, ..Default::default() };
        assert!(!s.setup_works());
        click_through(&mut app, &s, &["Iniciar con Windows"]);
        let mut starts = false;
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Edit(f) => f(&mut config),
                Cmd::SetAutostart(on) => starts = on,
                _ => {}
            }
        }
        assert_eq!((starts, config.setup.on), (true, false));
    }

    #[test]
    fn a_section_that_is_off_says_so_and_leads_to_settings() {
        for (page, _) in ACCESSORIES.into_iter().chain([(Page::Desk, "")]) {
            let title = if page == Page::Desk { "Programas aún no está activo" } else { "Accesorios aún no está activo" };
            let (mut app, _rx, mut config) = app(&["a"]);
            app.page = page;
            (config.auto, config.setup.on) = (false, false);
            let off = Snapshot { config: config.clone(), ready: true, ..Default::default() };
            assert!(place_of(&click_through(&mut app, &off, &[]), title).is_some(), "{page:?}");
            let seen = click_through(&mut app, &off, &["Ir a Configuración"]);
            assert_eq!(app.page, Page::Settings, "{page:?}");
            assert!(place_of(&seen, "Ir a Configuración").is_none());
            // Activa, ya no dice nada.
            (config.auto, config.setup.on, app.page) = (true, true, page);
            let on = Snapshot { config, ready: true, autostart: true, ..Default::default() };
            assert!(place_of(&click_through(&mut app, &on, &[]), "Ir a Configuración").is_none(), "{page:?}");
        }
    }

    fn drag(from: f32, to: f32) -> Vec<String> {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (mut app, rx, mut config) = app(&["a", "b", "c"]);
        let press = |y: f32, pressed: bool| egui::Event::PointerButton { pos: pos2(12.0, y), button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
        let steps = [
            vec![],
            vec![egui::Event::PointerMoved(pos2(12.0, from))],
            vec![press(from, true)],
            vec![egui::Event::PointerMoved(pos2(12.0, (from + to) / 2.0))],
            vec![egui::Event::PointerMoved(pos2(12.0, to))],
            vec![press(to, false)],
            vec![],
        ];
        for (i, e) in steps.into_iter().enumerate() {
            frame(&ctx, &mut app, i as f64 * 0.1, e);
        }
        while let Ok(Cmd::Edit(f)) = rx.try_recv() {
            f(&mut config);
        }
        assert!(app.drag.is_none());
        config.output
    }

    // Las filas miden ROW y la lista empieza arriba.
    #[test]
    fn dragging_a_row_reorders_the_list() {
        assert_eq!(drag(ROW * 0.5, ROW * 2.9), ["b", "c", "a"]);
        assert_eq!(drag(ROW * 2.5, ROW * 0.1), ["c", "a", "b"]);
        assert_eq!(drag(ROW * 1.5, ROW * 1.55), ["a", "b", "c"]);
    }

    /// Arrastra un programa en el dibujo de los monitores. Devuelve su lugar guardado.
    fn drag_app(fixed: bool, show: crate::setup::Show, grab: (f32, f32), by: Vec2) -> crate::setup::Place {
        use crate::setup::{Area, Monitor, Place, StartApp, Target};
        let m = Monitor { key: "m".into(), name: "M".into(), primary: true, area: Area::new(0, 0, 2000, 1000), work: Area::new(0, 0, 2000, 1000) };
        let at = Area::new(400, 300, 600, 400);
        let (mut app, rx, mut config) = app(&[]);
        config.setup.active.apps.push(StartApp { id: 1, name: "Uno".into(), target: Target::Exe("uno".into()), exe: String::new(), fixed: Some(fixed), account: None, place: Place::new(&m, at, show) });
        let s = Snapshot { config: config.clone(), monitors: vec![m], ready: true, ..Default::default() };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        app.page = Page::Desk;
        let mut run = |t: f64, events: Vec<egui::Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(932.0, 900.0))), time: Some(t), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| app.body(ui, &s, &s));
            out.textures_delta.clear();
            out.shapes
        };
        run(0.0, vec![]);
        // La ventana dibujada es el único recuadro con esa proporción: blanco, o gris si abre minimizada.
        fn find(s: &Shape, out: &mut Vec<Rect>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| find(s, out)),
                Shape::Rect(r) if [BG, SURFACE].contains(&r.fill) && (r.rect.aspect_ratio() - 1.5).abs() < 0.01 && r.rect.width() > 100.0 => out.push(r.rect),
                _ => {}
            }
        }
        let mut found = vec![];
        run(0.1, vec![]).iter().for_each(|c| find(&c.shape, &mut found));
        let r = found[0];
        let k = r.width() / 600.0;
        let from = r.min + vec2(r.width() * grab.0, r.height() * grab.1);
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
        let to = from + by * k;
        for (i, e) in [
            vec![egui::Event::PointerMoved(from)],
            vec![press(from, true)],
            vec![egui::Event::PointerMoved(from + by * k * 0.5)],
            vec![egui::Event::PointerMoved(to)],
            vec![press(to, false)],
            vec![],
        ]
        .into_iter()
        .enumerate()
        {
            run(0.2 + i as f64 * 0.1, e);
        }
        while let Ok(c) = rx.try_recv() {
            if let Cmd::Edit(f) = c {
                f(&mut config)
            }
        }
        config.setup.active.apps[0].place.clone()
    }

    #[test]
    fn programs_move_and_resize_on_the_canvas() {
        use crate::setup::{Area, Show};
        let near = |a: Area, b: Area| assert!(a.off(&b) <= 6, "{a:?} {b:?}");
        near(drag_app(false, Show::Normal, (0.5, 0.5), vec2(100.0, -120.0)).at, Area::new(500, 180, 600, 400));
        near(drag_app(false, Show::Normal, (0.995, 0.5), vec2(200.0, 50.0)).at, Area::new(400, 300, 800, 400));
        // A la esquina: se pega a los bordes exactos.
        assert_eq!(drag_app(false, Show::Normal, (0.5, 0.5), vec2(-390.0, -290.0)).at, Area::new(0, 0, 600, 400));
        // De tamaño fijo: la orilla también la mueve, sin deformarla.
        near(drag_app(true, Show::Normal, (0.995, 0.5), vec2(130.0, 0.0)).at, Area::new(530, 300, 600, 400));
        // La que abre minimizada también cambia de tamaño, y sigue minimizada.
        let p = drag_app(false, Show::Min, (0.995, 0.5), vec2(200.0, 50.0));
        near(p.at, Area::new(400, 300, 800, 400));
        assert_eq!(p.show, Show::Min);
    }

    /// Tres programas encimados. Lleva el mouse de un punto a otro de la lista, medidos desde su primer renglón,
    /// y devuelve el orden de adelante hacia atrás y qué se dibujó.
    fn setup_rows(selected: bool, from: Vec2, to: Vec2) -> (Vec<u32>, Vec<epaint::ClippedShape>, Pos2) {
        use crate::setup::{Area, Monitor, Place, Show, StartApp, Target};
        let m = Monitor { key: "m".into(), name: "M".into(), primary: true, area: Area::new(0, 0, 2000, 1000), work: Area::new(0, 0, 2000, 1000) };
        let (mut app, rx, mut config) = app(&[]);
        for (id, name) in [(1, "Atrás"), (2, "Medio"), (3, "Delante")] {
            let place = Place::new(&m, Area::new(400, 300, 600, 400), Show::Normal);
            config.setup.active.apps.push(StartApp { id, name: name.into(), target: Target::Exe(name.into()), exe: String::new(), fixed: Some(false), account: None, place });
        }
        config.setup.on = true;
        let s = Snapshot { config: config.clone(), monitors: vec![m], ready: true, autostart: true, ..Default::default() };
        let ctx = egui::Context::default();
        theme::install(&ctx);
        app.page = Page::Desk;
        let mut run = |t: f64, events: Vec<egui::Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(932.0, 1400.0))), time: Some(t), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| app.body(ui, &s, &s));
            out.textures_delta.clear();
            out.shapes
        };
        run(0.0, vec![]);
        // El nombre sale en el dibujo y en la lista: vale el de más abajo.
        fn find(s: &Shape, text: &str, out: &mut Vec<Pos2>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| find(s, text, out)),
                Shape::Text(t) if t.galley.text() == text => out.push(t.pos + vec2(0.0, t.galley.size().y / 2.0)),
                _ => {}
            }
        }
        let mut found = vec![];
        run(0.1, vec![]).iter().for_each(|c| find(&c.shape, "Delante", &mut found));
        let first = found.into_iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap() - vec2(NAME_X, 0.0);
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() };
        let (from, to) = (first + from, first + to);
        let mut last = vec![];
        for (i, e) in [vec![egui::Event::PointerMoved(from)], vec![press(from, true)], vec![egui::Event::PointerMoved(from.lerp(to, 0.5))], vec![egui::Event::PointerMoved(to)], vec![press(to, false)], vec![], vec![]].into_iter().enumerate() {
            last = run(0.2 + i as f64 * 0.1, e);
        }
        while let Ok(c) = rx.try_recv() {
            if let Cmd::Edit(f) = c {
                f(&mut config)
            }
        }
        assert_eq!(app.desk.has_selection(), selected);
        (config.setup.active.front_first().map(|a| a.id).collect(), last, first)
    }

    #[test]
    fn the_setup_list_decides_who_is_in_front() {
        let order = |selected, from, to| setup_rows(selected, from, to).0;
        // La flecha de bajar del primero, la de subir del último y las que no tienen a dónde ir.
        let arrow = |row: f32, down: bool| vec2(48.0, ROW * row + if down { 11.0 } else { -11.0 });
        assert_eq!(order(false, arrow(0.0, true), arrow(0.0, true)), [2, 3, 1]);
        assert_eq!(order(false, arrow(1.0, true), arrow(1.0, true)), [3, 1, 2]);
        assert_eq!(order(false, arrow(2.0, false), arrow(2.0, false)), [3, 1, 2]);
        assert_eq!(order(false, arrow(0.0, false), arrow(0.0, false)), [3, 2, 1]);
        // Arrastrando: el de atrás hasta arriba, y el de adelante hasta abajo.
        assert_eq!(order(false, vec2(8.0, ROW * 2.0), vec2(8.0, -10.0)), [1, 3, 2]);
        assert_eq!(order(false, vec2(8.0, 0.0), vec2(8.0, ROW * 2.0 + 15.0)), [2, 1, 3]);
    }

    #[test]
    fn only_the_chosen_row_is_highlighted() {
        let at = vec2(300.0, 0.0);
        let (order, shapes, first) = setup_rows(true, at, at);
        assert_eq!(order, [3, 2, 1]);
        let picked = |y: f32| color_at(&shapes, first + vec2(300.0, y)) == Some(theme::PICKED);
        assert!(picked(0.0) && picked(ROW / 2.0 - 2.0));
        // Ni sus ajustes ni los demás renglones.
        assert!(!picked(ROW) && !picked(ROW * 2.0) && !picked(ROW * 4.0));
        let away = vec2(300.0, ROW * 8.0);
        let (_, shapes, first) = setup_rows(false, away, away);
        assert_ne!(color_at(&shapes, first + at), Some(theme::PICKED));
    }

    /// Color que se ve en un punto: el último rectángulo opaco dibujado ahí.
    fn color_at(shapes: &[epaint::ClippedShape], at: Pos2) -> Option<Color32> {
        fn find(s: &Shape, at: Pos2, out: &mut Option<Color32>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| find(s, at, out)),
                Shape::Rect(r) if r.rect.contains(at) && r.fill.a() == 255 => *out = Some(r.fill),
                _ => {}
            }
        }
        let mut out = None;
        shapes.iter().filter(|c| c.clip_rect.contains(at)).for_each(|c| find(&c.shape, at, &mut out));
        out
    }

    #[test]
    fn the_scroll_bar_hides_when_nothing_moves() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (mut app, _rx, _) = app(&[]);
        app.page = Page::Settings;
        let s = Snapshot { ready: true, ..Default::default() };
        // Tramos de 0.1 segundos: abre, espera, mueve la rueda, espera, se acerca a la barra y se aleja.
        let mut bar = vec![];
        for i in 0..90 {
            let mut events = vec![];
            if i == 30 {
                events.push(egui::Event::PointerMoved(pos2(500.0, 300.0)));
                events.push(egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -80.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::default() });
            }
            if i == 60 || i == 70 {
                events.push(egui::Event::PointerMoved(pos2(if i == 60 { 990.0 } else { 500.0 }, 300.0)));
            }
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), time: Some(i as f64 * 0.1), events, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| app.body(ui, &s, &s));
            out.textures_delta.clear();
            // Lo que se ve en la orilla es blanco cuando no hay barra.
            bar.push(out.shapes.iter().any(|c| matches!(&c.shape, Shape::Rect(r) if r.rect.left() > 980.0 && r.rect.width() < 13.0 && r.rect.height() > 40.0 && r.fill.a() > 0)));
        }
        assert_eq!([3, 25, 33, 55, 65, 85].map(|i| bar[i]), [true, false, true, false, true, false]);
    }

    #[test]
    fn gray_sections_reach_the_bottom_after_scrolling() {
        let update = DriverUpdate { title: "Intel".into(), hw_id: "x".into(), date: "2026-01-01".into(), version: String::new(), now: None, optional: true };
        let event = crate::model::Event { ts: 0, kind: EventKind::NewDevice, title: "a".into(), detail: "b".into(), key: None, resolved: true };
        let full = Snapshot { ready: true, updates: vec![update; 30], events: vec![event; 30], ..Default::default() };
        let empty = Snapshot { ready: true, ..Default::default() };
        for (page, s, want) in [
            (Page::Drivers, &full, SURFACE),
            (Page::Watch, &full, SURFACE),
            (Page::Watch, &empty, SURFACE),
            (Page::Drivers, &empty, BG),
            (Page::Settings, &full, BG),
        ] {
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let (mut app, _rx, _) = app(&[]);
            app.page = page;
            let mut seen = None;
            for i in 0..40 {
                let mut events = vec![egui::Event::PointerMoved(pos2(500.0, 300.0))];
                if (2..12).contains(&i) {
                    events.push(egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -2000.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::default() });
                }
                let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), time: Some(i as f64 * 0.1), events, ..Default::default() };
                let mut out = ctx.run_ui(raw, |ui| app.body(ui, s, s));
                out.textures_delta.clear();
                seen = color_at(&out.shapes, pos2(20.0, 598.0));
            }
            assert_eq!(seen, Some(want), "{page:?}");
        }
    }
}
