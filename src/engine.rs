//! Motor: un hilo que detecta cambios, aplica prioridades y perfiles, y vigila.
use crate::config::{Store, Tamper};
use crate::lang;
use crate::logic::{self, Tracker, drop_virtual, review};
use crate::model::*;
use crate::runner::{self, Ending, Learned};
use crate::setup::{self, Installed, Monitor, Place, RunState, StartApp, Target, Win};
use crate::win::{self, audio::{Audio, MuteGuard}, desktop, display, input, pnp, sensors, shell, sound, updates};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Espera tras una conexión, para que un dock termine de mostrar todo.
const SETTLE: Duration = Duration::from_millis(1200);
const SETTLE_MAX: Duration = Duration::from_secs(4);
/// Tras una conexión, un cambio de dispositivo lo hizo Windows y no el usuario.
const GRACE: Duration = Duration::from_secs(6);
const TICK: Duration = Duration::from_secs(3);
/// Lo que se espera a que digan que un cambio de pantalla se ve bien, como hace Windows.
pub const KEEP: Duration = Duration::from_secs(15);
const RESCAN: Duration = Duration::from_secs(60);
const UPDATES_EVERY: Duration = Duration::from_secs(6 * 3600);

pub enum Cmd {
    Changed,
    Edit(Box<dyn FnOnce(&mut Config) + Send>),
    /// Fija el volumen inicial en el dispositivo ahora mismo.
    ApplyVolume(String),
    /// Suena unos segundos en esa salida, esté en uso o no.
    TestSound(String),
    SoundDone(String, SoundTest),
    /// Usar este dispositivo sin tocar la lista.
    UseNow(String),
    /// Cambia ahora la resolución, la frecuencia o el giro de un monitor y lo deja fijado en el setup activo.
    Screen(String, Screen),
    /// La respuesta a si el cambio se ve bien: conservarlo o regresar a como estaba.
    KeepScreen(bool),
    SearchUpdates { online: bool },
    UpdatesDone(Result<Vec<DriverUpdate>, String>),
    /// Reconocer un teclado o mouse por su aparato físico.
    Trust(String),
    /// Borra un accesorio desconectado de Windows y de la app.
    ForgetInWindows(String),
    Resolve(Box<Event>),
    ClearEvents,
    /// Se queda la configuración que la app está usando.
    KeepConfig,
    /// Se queda la del archivo que cambió.
    AcceptConfig,
    SetAutostart(bool),
    /// Lee los programas instalados. Tarda unos segundos la primera vez.
    LoadApps,
    AppsLoaded(Vec<Installed>),
    /// Agrega un programa a un acomodo. Si está abierto, toma su lugar actual.
    AddApp(u32, Target),
    /// Cambia los programas de un acomodo por lo que está abierto.
    Capture(u32),
    /// Crea un acomodo sin activarlo.
    NewLayout(String, Origin),
    /// Activa otro acomodo. Si hay ventanas que no son suyas, primero pregunta qué hacer con ellas.
    Activate(u32),
    /// La respuesta: cerrarlas, dejarlas abiertas, o `None` para no cambiar nada.
    Switch(Option<bool>),
    /// Qué hacer si un programa no se cierra: `runner::STOP` o `runner::GO_ON`.
    Answer(u8),
    SwitchState(Vec<String>, bool),
    SwitchEnded(u32, Ending, Vec<String>),
    /// Abre y acomoda los programas ahora.
    RunSetup,
    SetupState(u32, RunState, Option<Learned>),
    /// `tell`: se avisa en la bandeja cómo quedó.
    SetupEnded { tell: bool },
    /// Deshace lo que la app cambió y borra sus datos. Responde con lo que no pudo quitar.
    Uninstall(Sender<Vec<String>>),
    Quit(Sender<()>),
}

/// Con qué empieza un acomodo nuevo.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Origin {
    #[default]
    Empty,
    Copy(u32),
    Open,
}

/// El cambio a otro acomodo, mientras dura.
#[derive(Clone, PartialEq, Debug)]
pub enum Switching {
    /// Falta que el usuario diga qué hacer con estas ventanas.
    Ask { to: u32, open: Vec<String> },
    /// Se están cerrando. `waiting`: alguna espera la respuesta del usuario.
    Closing { to: u32, left: Vec<String>, waiting: bool },
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Search {
    #[default]
    Idle,
    Running,
    Done(u64),
    Failed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SoundTest {
    Playing,
    Done,
    /// Windows la tiene en silencio o con el volumen en 0.
    Silent,
    Failed,
}

/// Un cambio de pantalla que espera a que alguien diga que se ve bien. Sin respuesta, se regresa solo.
#[derive(Clone)]
pub struct ScreenCheck {
    pub key: String,
    pub until: Instant,
    back: Screen,
    /// Lo que el setup tenía fijado antes.
    saved: Option<Screen>,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub config: Config,
    pub devices: Vec<Device>,
    pub events: Vec<Event>,
    pub usage: Vec<Usage>,
    /// Claves del dispositivo en uso por lista: salida, micrófono y pantalla.
    pub current: [Option<String>; 3],
    /// El usuario eligió otro a mano y se respeta.
    pub manual: [bool; 3],
    pub mouse: MouseProfile,
    pub layouts: Vec<(u64, String)>,
    pub layout: Option<u64>,
    pub tamper: Option<Tamper>,
    pub updates: Vec<DriverUpdate>,
    pub search: Search,
    pub autostart: bool,
    /// La última salida que se probó y cómo va.
    pub sound: Option<(String, SoundTest)>,
    /// Todos los micrófonos están en silencio de verdad, no solo pedidos.
    pub mics_silent: bool,
    pub problem: Option<String>,
    pub ready: bool,
    /// El motor falló y ya no aplica ni vigila nada.
    pub stopped: bool,
    pub monitors: Vec<Monitor>,
    /// Cómo se ve ahora cada monitor conectado, por su clave.
    pub screens: BTreeMap<String, Screen>,
    /// Lo que acepta cada monitor conectado.
    pub modes: BTreeMap<String, Arc<Vec<Screen>>>,
    /// La tarjeta de video puso una pantalla de respaldo, de este tamaño, porque no reconoció un monitor.
    pub stand_in: Option<String>,
    pub screen_check: Option<ScreenCheck>,
    /// `None` hasta que se leen.
    pub installed: Option<Arc<Vec<Installed>>>,
    /// Cómo va cada programa desde la última vez que se acomodaron.
    pub run: BTreeMap<u32, RunState>,
    pub running: bool,
    pub switching: Option<Switching>,
}

impl Default for MouseProfile {
    fn default() -> Self {
        MouseProfile { speed: 10, scroll: 3 }
    }
}

impl Snapshot {
    /// Si es el acomodo al que se está cambiando: mientras tanto no se puede vaciar ni eliminar.
    pub fn arriving(&self, id: u32) -> bool {
        matches!(&self.switching, Some(Switching::Ask { to, .. } | Switching::Closing { to, .. }) if *to == id)
    }

    pub fn device(&self, key: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.key == key)
    }
    /// Si al entrar a la sesión se abren los programas. Sin iniciar con Windows no hay quien los abra.
    pub fn setup_works(&self) -> bool {
        self.config.setup.on && self.autostart
    }
    pub fn pending(&self) -> usize {
        self.events.iter().filter(|e| !e.resolved).count()
    }
    pub fn update_for(&self, d: &Device) -> Option<&DriverUpdate> {
        self.updates.iter().find(|u| d.hw_ids.iter().any(|h| h.eq_ignore_ascii_case(&u.hw_id)))
    }
}

/// En desarrollo, `INITIAL_SOLO` limita qué programas se pueden cerrar, para probar sin tocar lo demás.
#[cfg(debug_assertions)]
fn may_close(w: &Win) -> bool {
    std::env::var("INITIAL_SOLO").map_or(true, |only| only.split(';').any(|f| f.eq_ignore_ascii_case(w.file())))
}
#[cfg(not(debug_assertions))]
fn may_close(_: &Win) -> bool {
    true
}

pub type Shared = Arc<Mutex<Arc<Snapshot>>>;

#[derive(Clone)]
pub struct Handle {
    pub tx: Sender<Cmd>,
    shared: Shared,
}

impl Handle {
    /// Un motor de mentira con un estado fijo, para probar la interfaz.
    #[cfg(test)]
    pub fn fixed(s: Snapshot) -> (Handle, Receiver<Cmd>) {
        let (tx, rx) = channel();
        (Handle { tx, shared: Arc::new(Mutex::new(Arc::new(s))) }, rx)
    }
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn edit(&self, f: impl FnOnce(&mut Config) + Send + 'static) {
        self.send(Cmd::Edit(Box::new(f)));
    }
    /// Cierra la app por completo. Espera poco: aunque el motor no conteste, se tiene que poder salir.
    pub fn quit(&self) -> ! {
        let (tx, rx) = channel();
        self.send(Cmd::Quit(tx));
        let _ = rx.recv_timeout(Duration::from_secs(2));
        shell::remove_icon();
        std::process::exit(0)
    }
}

struct Engine {
    store: Store,
    cfg: Config,
    first_run: bool,
    tamper: Option<Tamper>,
    audio: Option<Audio>,
    snap: Snapshot,
    active: BTreeSet<String>,
    trackers: [Tracker; 3],
    /// Por lista: conectar un mouse no dice nada de quién cambió el audio.
    grace_until: [Instant; 3],
    /// Perfil que está puesto ahora, con su dueño.
    mouse_on: Option<(String, MouseProfile)>,
    layout_on: Option<(String, u64)>,
    /// Audio que se acaba de conocer.
    new_audio: BTreeSet<String>,
    /// Salida y micrófono de las llamadas, antes de conectar algo nuevo.
    calls_on: [Option<String>; 2],
    /// Algunos Bluetooth reponen su volumen al conectar: se aplica una segunda vez.
    volume_again: Vec<(Instant, String)>,
    mic_guards: HashMap<String, MuteGuard>,
    tx: Sender<Cmd>,
    shared: Shared,
    wake: Arc<dyn Fn() + Send + Sync>,
    loading: bool,
    /// Lo que el usuario decide mientras se cierran ventanas.
    answer: Arc<AtomicU8>,
    /// Las ventanas que se mostraron al preguntar si se cierran.
    asked: Vec<(isize, String)>,
}

/// Arranca el motor. `boot`: lo abrió Windows al iniciar sesión. `wake` pide a la interfaz que se vuelva a dibujar.
pub fn start(store: Store, boot: bool, wake: Box<dyn Fn() + Send + Sync>) -> (Handle, Sender<()>) {
    let (tx, rx) = channel();
    let shared: Shared = Arc::new(Mutex::new(Arc::new(Snapshot::default())));
    let handle = Handle { tx: tx.clone(), shared: shared.clone() };
    let (ping, pings) = channel::<()>();
    let forward = tx.clone();
    std::thread::spawn(move || {
        while pings.recv().is_ok() {
            if forward.send(Cmd::Changed).is_err() {
                break;
            }
        }
    });
    let ping2 = ping.clone();
    std::thread::spawn(move || {
        win::init_com();
        let (wake, seen): (Arc<dyn Fn() + Send + Sync>, _) = (wake.into(), shared.clone());
        let again = wake.clone();
        if catch_unwind(AssertUnwindSafe(|| Engine::new(store, ping2, tx, shared, wake).run(rx, boot))).is_err() {
            // Que se note: sin esto la ventana seguiría abierta prometiendo un bloqueo que nadie cuida.
            let mut last = seen.lock().unwrap_or_else(|e| e.into_inner());
            *last = Arc::new(Snapshot { mics_silent: false, ready: true, stopped: true, ..(**last).clone() });
            drop(last);
            shell::set_busy(false);
            shell::balloon(t!("Initial dejó de funcionar"), t!("Ciérrala desde este ícono, con Salir, y vuelve a abrirla."));
            again();
        }
    });
    (handle, ping)
}

impl Engine {
    fn new(mut store: Store, ping: Sender<()>, tx: Sender<Cmd>, shared: Shared, wake: Arc<dyn Fn() + Send + Sync>) -> Engine {
        let l = store.load();
        let mut snap = Snapshot { events: store.load_events(), ..Default::default() };
        let audio = match Audio::new(ping) {
            Ok(a) => Some(a),
            Err(e) => {
                snap.problem = Some(t!("No se pudo leer el audio de Windows: {0}", e.message()));
                None
            }
        };
        let mut e = Engine {
            store,
            cfg: l.config,
            first_run: l.first_run,
            tamper: None,
            audio,
            snap,
            active: BTreeSet::new(),
            trackers: Default::default(),
            grace_until: [Instant::now() + GRACE; 3],
            mouse_on: None,
            layout_on: None,
            volume_again: vec![],
            new_audio: BTreeSet::new(),
            calls_on: [None, None],
            mic_guards: HashMap::new(),
            tx,
            shared,
            wake,
            loading: false,
            answer: Default::default(),
            asked: vec![],
        };
        if e.first_run {
            e.cfg.lang = Some(lang::now());
        }
        lang::set(e.cfg.lang.unwrap_or_default());
        if let Some(t) = l.tamper {
            e.report_tamper(t);
        }
        if l.lost {
            let detail = t!("El archivo estaba dañado o es de una versión más nueva, así que la app empezó de cero. Una copia quedó en su carpeta, con la terminación .bak.");
            e.snap.problem = Some(t!("No se pudo leer tu configuración. {0} Si algún micrófono se quedó en silencio, actívalo en Sonido de Windows.", detail));
            shell::balloon(t!("No se pudo leer tu configuración"), detail);
            e.log(vec![Event { ts: win::now(), kind: EventKind::ConfigTampered, title: t!("No se pudo leer la configuración").into(), detail: detail.into(), key: None, resolved: true }]);
        }
        e
    }

    fn run(mut self, rx: Receiver<Cmd>, boot: bool) {
        let _ = self.tx.send(Cmd::SearchUpdates { online: false });
        self.scan();
        self.watch();
        // Con una alerta en la configuración no se abre nada: podría haberla escrito alguien más.
        if boot && self.cfg.setup.on && self.tamper.is_none() {
            self.run_setup(true, true);
        }
        self.publish();
        let (mut due, mut first): (Option<Instant>, Option<Instant>) = (None, None);
        let (mut last_scan, mut last_tick, mut last_search) = (Instant::now(), Instant::now(), Instant::now());
        loop {
            let now = Instant::now();
            let mut until = last_tick + TICK;
            for t in due.iter().chain(self.volume_again.iter().map(|v| &v.0)).chain(self.snap.screen_check.as_ref().map(|c| &c.until)) {
                until = until.min(*t);
            }
            match rx.recv_timeout(until.saturating_duration_since(now)) {
                Ok(Cmd::Changed) => {
                    // El bloqueo no espera a que se asienten las conexiones.
                    self.guard_mics();
                    let now = Instant::now();
                    let start = *first.get_or_insert(now);
                    due = Some((now + SETTLE).min(start + SETTLE_MAX));
                }
                Ok(Cmd::Quit(done)) => {
                    self.restore_input();
                    let _ = done.send(());
                    return;
                }
                Ok(Cmd::Uninstall(done)) => {
                    let _ = done.send(self.uninstall());
                    return;
                }
                Ok(c) => {
                    self.command(c);
                    self.publish();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            let ready: Vec<String> = self.volume_again.iter().filter(|v| v.0 <= now).map(|v| v.1.clone()).collect();
            self.volume_again.retain(|v| v.0 > now);
            for k in ready {
                self.apply_volume(&k);
            }
            // Nadie dijo que el cambio de pantalla se ve bien: puede que no se vea nada.
            if self.snap.screen_check.as_ref().is_some_and(|c| c.until <= now) {
                self.keep_screen(false);
                self.publish();
            }
            // Con una conexión en curso, la revisión de rutina espera a que termine.
            if due.map_or(now - last_scan >= RESCAN, |d| d <= now) {
                (due, first, last_scan) = (None, None, now);
                self.scan();
                self.publish();
            }
            if now - last_tick >= TICK {
                last_tick = now;
                if self.watch() {
                    self.publish();
                }
            }
            if now - last_search >= UPDATES_EVERY {
                last_search = now;
                self.command(Cmd::SearchUpdates { online: false });
            }
        }
    }

    fn publish(&mut self) {
        self.snap.config = self.cfg.clone();
        self.snap.tamper = self.tamper.clone();
        self.snap.manual = [0, 1, 2].map(|i| self.trackers[i].manual());
        self.snap.mouse = input::mouse();
        self.snap.layout = input::default_layout();
        self.snap.autostart = shell::autostart();
        self.snap.ready = true;
        shell::set_state(self.cfg.auto, self.cfg.mic_block);
        let setup = &self.cfg.setup;
        shell::set_setups(setup.layouts().into_iter().map(|l| (l.id, setup.name(l))).collect(), setup.active.id);
        *self.shared.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(self.snap.clone());
        (self.wake)();
    }

    fn save(&mut self) {
        self.cfg.tidy_gear();
        // Con una alerta abierta no se pisa el archivo ajeno hasta que el usuario decida.
        let saved = match self.tamper {
            None => self.store.save(&self.cfg),
            Some(Tamper::Modified) => self.store.save_own(&self.cfg),
            Some(Tamper::Unverified) => return,
        };
        if let Err(e) = saved {
            self.snap.problem = Some(t!("No se pudo guardar la configuración: {0}", e));
        }
    }

    /// La configuración pudo escribirla alguien más: no se aplica nada hasta que el usuario la revise.
    fn on_hold(&self) -> bool {
        self.tamper == Some(Tamper::Unverified)
    }

    /// Avisa de lo nuevo. Un dock trae varios a la vez: un solo aviso.
    fn offer(&self, news: &[&Event]) {
        match news {
            [] => {}
            [e] => shell::offer(&e.title, &t!("{0} Toca aquí para configurarlo.", e.detail), e.key.clone()),
            [e, ..] => {
                let names: Vec<String> = news.iter().filter_map(|e| e.key.as_deref()).map(|k| self.cfg.title(k)).collect();
                shell::offer(&t!("{0} dispositivos de audio nuevos", news.len()), &t!("{0}. Toca aquí para configurarlos.", names.join(", ")), e.key.clone());
            }
        }
    }

    fn log(&mut self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        for e in events.iter().filter(|e| !e.resolved) {
            shell::balloon(&e.title, &e.detail);
        }
        self.snap.events.splice(0..0, events);
        self.snap.events.truncate(200);
        self.save_events();
    }

    fn save_events(&mut self) {
        if let Err(e) = self.store.save_events(&self.snap.events) {
            self.snap.problem = Some(t!("No se pudo guardar el historial: {0}", e));
        }
    }

    fn report_tamper(&mut self, t: Tamper) {
        let detail = match t {
            Tamper::Modified => t!("Otro programa o persona modificó el archivo. La app sigue usando tu última versión."),
            Tamper::Unverified => t!("Falta la copia protegida o no corresponde a este usuario, así que no se pudo verificar."),
        };
        self.tamper = Some(t);
        self.log(vec![Event {
            ts: win::now(),
            kind: EventKind::ConfigTampered,
            title: t!("La configuración cambió fuera de la app").into(),
            detail: detail.into(),
            key: None,
            resolved: false,
        }]);
    }

    fn settle_tamper(&mut self) {
        self.tamper = None;
        self.save();
        for e in self.snap.events.iter_mut().filter(|e| e.kind == EventKind::ConfigTampered) {
            e.resolved = true;
        }
        self.save_events();
        self.trackers.iter_mut().for_each(Tracker::reset);
        self.scan();
    }

    fn read_devices(&mut self) -> Vec<Device> {
        let bt = pnp::bluetooth(false);
        let screens = display::screens();
        let mut all = self.audio.as_ref().map(|a| a.devices(&bt)).unwrap_or_default();
        // El audio de un monitor usa el mismo cable que su imagen.
        for d in all.iter_mut().filter(|d| d.kind == Kind::MonitorAudio) {
            if let Some(s) = screens.devices.iter().find(|s| s.name == d.name) {
                d.conn = s.conn;
            }
        }
        self.snap.current[2] = screens.primary;
        if screens.stand_in.is_some() && self.snap.stand_in.is_none() {
            shell::notice(t!("Windows no reconoció un monitor"), t!("Está usando una pantalla temporal. Apaga y enciende ese monitor."));
        }
        self.snap.stand_in = screens.stand_in;
        all.extend(screens.devices);
        all.extend(pnp::mice(&bt));
        all.extend(pnp::keyboards(&bt));
        all.extend(pnp::webcams());
        logic::dedupe_keys(&mut all);
        self.snap.screens = all.iter().filter_map(|d| Some((d.key.clone(), *screens.now.get(&d.sys_id)?))).collect();
        self.snap.modes = all.iter().filter_map(|d| Some((d.key.clone(), Arc::new(screens.modes.get(&d.sys_id)?.clone())))).collect();
        for d in all.iter_mut() {
            if let Some((_, n)) = d.key.rsplit_once('#') {
                d.name = format!("{} ({n})", d.name);
            }
        }
        all
    }

    fn read_current(&mut self) {
        let key = |id: Option<String>| id.and_then(|i| self.snap.devices.iter().find(|d| d.sys_id == i)).map(|d| d.key.clone());
        let out = self.audio.as_ref().and_then(|a| a.default_id(false, false));
        let inp = self.audio.as_ref().and_then(|a| a.default_id(true, false));
        self.snap.current = [key(out), key(inp), key(display::primary())];
    }

    /// Mantiene en silencio todos los micrófonos, o les regresa el sonido a los que silenció la app.
    fn guard_mics(&mut self) {
        let Some(a) = &self.audio else { return };
        if self.cfg.mic_block {
            let (new, ok) = a.mute_all_mics(&mut self.mic_guards);
            self.snap.mics_silent = ok;
            let before = self.cfg.mic_muted.len();
            self.cfg.mic_muted.extend(new);
            if self.cfg.mic_muted.len() != before {
                self.save();
            }
        } else {
            self.mic_guards.clear();
            self.snap.mics_silent = false;
            if !self.cfg.mic_muted.is_empty() && self.tamper != Some(Tamper::Unverified) {
                // Los que no estén conectados se quedan anotados para cuando vuelvan.
                let left: BTreeSet<String> = self.cfg.mic_muted.iter().filter(|id| a.set_mute(id, false).is_err()).cloned().collect();
                if left != self.cfg.mic_muted {
                    self.cfg.mic_muted = left;
                    self.save();
                }
            }
        }
    }

    fn scan(&mut self) {
        self.guard_mics();
        self.snap.devices = self.read_devices();
        self.snap.layouts = input::layouts();
        self.snap.monitors = desktop::monitors();
        self.read_current();
        let now: BTreeSet<String> = self.snap.devices.iter().map(|d| d.key.clone()).collect();
        let fresh: BTreeSet<String> = now.difference(&self.active).cloned().collect();
        self.new_audio.retain(|k| now.contains(k) && self.grace_until.iter().any(|t| Instant::now() < *t));
        for (until, tag) in self.grace_until.iter_mut().zip(["out:", "in:", "disp:"]) {
            if now.symmetric_difference(&self.active).any(|k| k.starts_with(tag)) {
                *until = Instant::now() + GRACE;
            }
        }
        let gone: Vec<String> = self.active.difference(&now).cloned().collect();
        for k in &gone {
            if let Some(s) = self.cfg.devices.get_mut(k) {
                s.seen = Some(win::now());
            }
        }
        self.active = now;

        if self.first_run
            && let Some(a) = &self.audio
        {
            // Si las llamadas ya usan otro dispositivo, se respeta esa separación.
            self.cfg.calls = [false, true].iter().all(|i| a.default_id(*i, false) == a.default_id(*i, true));
        }
        let f = review(&mut self.cfg, &self.snap.devices, &fresh, &self.snap.current, self.first_run, win::now());
        let mut dirty = f.dirty;
        if let Some(a) = &self.audio {
            for d in self.snap.devices.iter().filter(|d| matches!(List::of(d.kind), Some(List::Output | List::Input))) {
                if let Some(s) = self.cfg.devices.get_mut(&d.key) {
                    let fixed = a.fixed_volume(&d.sys_id);
                    dirty |= fixed != s.fixed_volume;
                    s.fixed_volume = fixed;
                }
            }
        }
        // Una sola vez: así, lo que se olvide en la app no vuelve a aparecer solo.
        let recall = !self.cfg.past_done && self.tamper.is_none();
        if recall {
            logic::add_past(&mut self.cfg, win::remembered(self.audio.as_ref()));
            self.cfg.past_done = true;
        }
        if dirty || recall || !gone.is_empty() || self.first_run {
            self.save();
        }
        self.first_run = false;
        let applying = self.cfg.auto && !self.on_hold();
        let news = logic::announce(&self.cfg, &self.snap.devices, &f.added, applying, win::now());
        // El micrófono de unos audífonos puede llegar unos segundos después: ya se avisó de ellos.
        let told = |e: &Event| self.new_audio.iter().any(|k| e.key.as_deref().is_some_and(|n| logic::same_device(k, n)));
        self.offer(&news.iter().filter(|e| !told(e)).collect::<Vec<_>>());
        self.new_audio.extend(f.added);
        self.log(news.into_iter().chain(f.events).collect());

        // El monitor que esperaba respuesta ya no está: no hay a qué regresar.
        if self.snap.screen_check.as_ref().is_some_and(|c| !self.active.contains(&c.key)) {
            self.snap.screen_check = None;
        }
        // Al despertar, un monitor puede volver con otra resolución o girado.
        let woke = shell::woke();
        if applying {
            for k in &fresh {
                self.apply_volume(k);
                if self.snap.device(k).is_some_and(|d| d.conn == Conn::Bluetooth) {
                    self.volume_again.push((Instant::now() + Duration::from_millis(2500), k.clone()));
                }
            }
            let screens: Vec<String> = self.snap.screens.keys().filter(|k| woke || fresh.contains(*k)).cloned().collect();
            for k in screens {
                self.apply_screen(&k);
            }
        }
        self.apply();
    }

    /// Pone un monitor como lo fijó el setup, si Windows lo tiene de otra forma.
    fn apply_screen(&mut self, key: &str) {
        let Some(want) = self.cfg.devices.get(key).and_then(|s| s.screen) else { return };
        let (Some(d), Some(now)) = (self.snap.device(key), self.snap.screens.get(key).copied()) else { return };
        // Un cambio hecho a mano que espera respuesta no se pisa.
        if self.snap.screen_check.is_some() {
            return;
        }
        let Some(to) = self.snap.modes.get(key).and_then(|m| logic::nearest(m, want)).filter(|to| *to != now) else { return };
        let sys = d.sys_id.clone();
        match display::set_mode(&sys, to, true).and_then(|()| display::set_mode(&sys, to, false)) {
            Ok(()) => {
                self.snap.screens.insert(key.to_string(), to);
            }
            Err(e) => self.snap.problem = Some(t!("{0} no aceptó {1}: código {2}", self.cfg.title(key), to.size(), e)),
        }
    }

    /// Cambia un monitor ahora, lo deja fijado en el setup y espera a que digan que se ve bien.
    fn set_screen(&mut self, key: &str, to: Screen) {
        let (Some(d), Some(now)) = (self.snap.device(key), self.snap.screens.get(key).copied()) else { return };
        let saved = self.cfg.devices.get(key).and_then(|s| s.screen);
        if to != now {
            let sys = d.sys_id.clone();
            if let Err(e) = display::set_mode(&sys, to, true).and_then(|()| display::set_mode(&sys, to, false)) {
                self.snap.problem = Some(t!("{0} no aceptó {1}: código {2}", self.cfg.title(key), to.size(), e));
                return;
            }
            self.snap.screens.insert(key.to_string(), to);
            // Si ya había uno esperando, se regresa al más antiguo: es el último que se vio bien.
            let (back, saved) = self.snap.screen_check.take().filter(|c| c.key == key).map_or((now, saved), |c| (c.back, c.saved));
            self.snap.screen_check = Some(ScreenCheck { key: key.to_string(), until: Instant::now() + KEEP, back, saved });
        }
        if let Some(s) = self.cfg.devices.get_mut(key) {
            s.screen = Some(to);
        }
        self.save();
    }

    /// Conserva el cambio de pantalla, o lo regresa a como estaba antes.
    fn keep_screen(&mut self, keep: bool) {
        let Some(c) = self.snap.screen_check.take() else { return };
        if keep {
            return;
        }
        if let Some(d) = self.snap.device(&c.key) {
            let sys = d.sys_id.clone();
            match display::set_mode(&sys, c.back, false) {
                Ok(()) => {
                    self.snap.screens.insert(c.key.clone(), c.back);
                }
                Err(e) => self.snap.problem = Some(t!("{0} no aceptó {1}: código {2}", self.cfg.title(&c.key), c.back.size(), e)),
            }
        }
        if let Some(s) = self.cfg.devices.get_mut(&c.key) {
            s.screen = c.saved;
        }
        self.save();
    }

    fn apply_volume(&mut self, key: &str) {
        let Some(v) = self.cfg.devices.get(key).and_then(Saved::start_volume) else { return };
        let (Some(a), Some(d)) = (&self.audio, self.snap.device(key)) else { return };
        if let Err(e) = a.set_volume(&d.sys_id, v) {
            self.snap.problem = Some(t!("{0} no aceptó el volumen: {1}", d.name, e.message()));
        } else if v > 0 && List::of(d.kind) == Some(List::Output) {
            // Con un volumen fijado se espera oírlo. Un micrófono en silencio nunca se activa solo.
            let _ = a.set_mute(&d.sys_id, false);
        }
        if self.snap.sound.as_ref().is_some_and(|(k, t)| k == key && *t == SoundTest::Silent) {
            self.snap.sound = None;
        }
    }

    /// Windows la tiene en silencio o con el volumen en 0.
    fn silent(&self, id: &str) -> bool {
        self.audio.as_ref().is_some_and(|a| a.muted(id) == Some(true) || a.volume(id) == Some(0))
    }

    /// Lleva el equipo a lo que dicen las listas.
    fn apply(&mut self) {
        if self.on_hold() {
            return;
        }
        for (i, l) in [List::Output, List::Input, List::Display].into_iter().enumerate() {
            let current = self.snap.current[i].clone();
            let grace = Instant::now() < self.grace_until[i];
            if let Some(k) = self.trackers[i].step(&self.active, current.as_deref(), self.cfg.list(l), self.cfg.auto, grace) {
                self.activate(i, &k);
            }
        }
        self.keep_calls();
        self.apply_input();
    }

    /// Windows también le da las llamadas a lo nuevo que se conecta: se regresan a donde estaban.
    fn keep_calls(&mut self) {
        let Some(a) = &self.audio else { return };
        for (i, input) in [false, true].into_iter().enumerate() {
            let now = a.default_id(input, true);
            let taken = self.snap.devices.iter().any(|d| Some(&d.sys_id) == now.as_ref() && self.new_audio.contains(&d.key));
            if !taken {
                self.calls_on[i] = now;
                continue;
            }
            let back = if self.cfg.calls { a.default_id(input, false) } else { self.calls_on[i].clone() };
            let connected = |id: &String| self.snap.devices.iter().any(|d| d.sys_id == *id);
            if let Some(id) = back.filter(connected).filter(|b| self.cfg.auto && Some(b) != now.as_ref()) {
                let _ = a.set_calls(&id);
            }
        }
    }

    fn activate(&mut self, i: usize, key: &str) {
        let Some(d) = self.snap.device(key).cloned() else { return };
        let r = if i == 2 {
            display::set_primary(&d.sys_id, false).map_err(|e| t!("código {0}", e))
        } else {
            self.audio.as_ref().map_or(Err(t!("audio no disponible").into()), |a| a.set_default(&d.sys_id, self.cfg.calls).map_err(|e| e.message()))
        };
        self.snap.problem = r.err().map(|e| t!("Windows no aceptó usar {0}: {1}", self.cfg.title(key), e));
        self.read_current();
    }

    fn apply_input(&mut self) {
        if !self.cfg.auto {
            // Apagada, el equipo queda con lo que tenía Windows antes de los perfiles.
            self.restore_input();
            (self.mouse_on, self.layout_on) = (None, None);
            return;
        }
        let owner = |cfg: &Config, active: &BTreeSet<String>, l: List, has: &dyn Fn(&Saved) -> bool| {
            cfg.list(l).iter().find(|k| active.contains(*k) && cfg.devices.get(*k).is_some_and(has)).cloned()
        };
        let m = owner(&self.cfg, &self.active, List::Mouse, &|s| s.mouse.is_some());
        let m = m.and_then(|k| Some((k.clone(), self.cfg.devices.get(&k)?.mouse?)));
        if m != self.mouse_on {
            match (&m, self.cfg.base_mouse) {
                (Some((_, p)), base) => {
                    if base.is_none() {
                        self.cfg.base_mouse = Some(input::mouse());
                        self.save();
                    }
                    input::set_mouse(*p);
                }
                (None, Some(b)) => {
                    input::set_mouse(b);
                    self.cfg.base_mouse = None;
                    self.save();
                }
                _ => {}
            }
            self.mouse_on = m;
        }
        let k = owner(&self.cfg, &self.active, List::Keyboard, &|s| s.layout.is_some());
        let k = k.and_then(|k| Some((k.clone(), self.cfg.devices.get(&k)?.layout?)));
        if k != self.layout_on {
            match (&k, self.cfg.base_layout) {
                (Some((_, h)), base) => {
                    if base.is_none() {
                        self.cfg.base_layout = input::default_layout();
                        self.save();
                    }
                    if !input::set_layout(*h) {
                        self.snap.problem = Some(t!("Esa distribución de teclado ya no está instalada en Windows.").into());
                    }
                }
                (None, Some(b)) => {
                    input::set_layout(b);
                    self.cfg.base_layout = None;
                    self.save();
                }
                _ => {}
            }
            self.layout_on = k;
        }
    }

    /// Al salir o al apagar la prioridad, mouse y teclado vuelven a como estaban antes de los perfiles.
    fn restore_input(&mut self) {
        if let Some(b) = self.cfg.base_mouse.take() {
            input::set_mouse(b);
            self.save();
        }
        if let Some(b) = self.cfg.base_layout.take() {
            input::set_layout(b);
            self.save();
        }
    }

    fn uninstall(&mut self) -> Vec<String> {
        let mut left = vec![];
        self.cfg.mic_block = false;
        self.guard_mics();
        if !self.cfg.mic_muted.is_empty() {
            left.push(t!("Un micrófono que no está conectado se quedó en silencio. Actívalo en Sonido de Windows cuando lo conectes.").into());
        }
        self.restore_input();
        if !shell::clear_autostart() {
            left.push(t!("Windows no dejó quitar el inicio automático.").into());
        }
        left.extend(self.store.wipe().iter().map(|p| t!("No se pudo borrar {0}", p.display())));
        left
    }

    /// Micrófono, cámara y archivo de configuración. `true` si hay algo nuevo que mostrar.
    fn watch(&mut self) -> bool {
        let usage = sensors::usage();
        let silent = self.snap.mics_silent;
        if self.cfg.mic_block {
            self.guard_mics();
        }
        let mut news = usage != self.snap.usage || silent != self.snap.mics_silent;
        self.snap.usage = usage;
        if self.tamper.is_none() && self.store.changed_outside() {
            self.report_tamper(Tamper::Modified);
            news = true;
        }
        news
    }

    fn forget_in_windows(&mut self, key: &str) {
        let title = self.cfg.title(key).to_string();
        let mac = logic::bt_address(key).map(str::to_string);
        // Los audífonos y su micrófono son el mismo accesorio.
        let same = |k: &str| k == key || (mac.is_some() && logic::bt_address(k) == mac.as_deref());
        if self.snap.devices.iter().any(|d| same(&d.key)) {
            self.snap.problem = Some(t!("{0} está conectado. Apágalo o desenchúfalo primero.", title));
            return;
        }
        match &mac {
            Some(m) => {
                // Quizá ya se quitó en Windows: entonces solo falta quitarlo aquí.
                let gone = |e| e == pnp::NOT_FOUND && !pnp::bluetooth(true).values().any(|b| b.address.as_ref() == Some(m));
                if let Err(e) = pnp::unpair(m)
                    && !gone(e)
                {
                    self.snap.problem = Some(t!("Windows no dejó desconectar {0} (código {1}). Quítalo en la ventana de Bluetooth que se abrió.", title, e));
                    shell::open_bluetooth();
                    return;
                }
            }
            None => shell::open_device_manager(),
        }
        let keys: Vec<String> = self.cfg.devices.keys().filter(|k| same(k)).cloned().collect();
        for k in keys {
            logic::forget(&mut self.cfg, &k);
        }
        self.snap.problem = None;
        self.save();
    }

    /// Lo que está abierto y no es del acomodo `to`.
    fn strangers(&self, to: u32) -> Vec<(isize, String)> {
        let Some(l) = self.cfg.setup.layout(to) else { return vec![] };
        let wins = desktop::windows();
        let stay = runner::keep(&l.apps, &wins, &desktop::monitors());
        let all = self.snap.installed.as_deref().map_or(&[][..], |v| v);
        wins.iter().filter(|w| !stay.contains(&w.hwnd) && may_close(w)).map(|w| (w.hwnd, setup::owner(all, w).map_or_else(|| w.file().to_string(), |i| i.name.clone()))).collect()
    }

    fn activate_layout(&mut self, to: u32) {
        if self.snap.running || self.snap.switching.is_some() {
            return;
        }
        if self.on_hold() {
            self.snap.problem = Some(t!("Primero revisa la configuración: hasta entonces la app no abre programas.").into());
            return;
        }
        // Lo que se dijo de un cambio anterior ya no aplica.
        self.snap.problem = None;
        // Un setup sin programas solo cambia los accesorios: las ventanas se quedan como están.
        let plain = self.cfg.setup.layout(to).is_none_or(|l| l.apps.is_empty());
        self.asked = if plain { vec![] } else { self.strangers(to) };
        let open = setup::counted(self.asked.iter().map(|w| w.1.clone()));
        if open.is_empty() {
            self.launch(to);
        } else {
            self.snap.switching = Some(Switching::Ask { to, open });
            // Si se pidió desde la bandeja, la pregunta tiene que verse.
            shell::show();
        }
    }

    fn switch(&mut self, close: Option<bool>) {
        let Some(Switching::Ask { to, .. }) = self.snap.switching.take() else { return };
        match close {
            None => {}
            Some(false) => self.launch(to),
            Some(true) => {
                self.snap.switching = Some(Switching::Closing { to, left: vec![], waiting: false });
                shell::set_busy(true);
                self.answer.store(runner::WAIT, Ordering::Relaxed);
                // Solo lo que salió en la pregunta: lo que se abrió después se queda.
                let mut wins = self.strangers(to);
                wins.retain(|w| self.asked.iter().any(|a| a.0 == w.0));
                let (answer, tx) = (self.answer.clone(), self.tx.clone());
                std::thread::spawn(move || {
                    let end = catch_unwind(AssertUnwindSafe(|| {
                        runner::close(wins, &answer, |left, waiting| {
                            let _ = tx.send(Cmd::SwitchState(left, waiting));
                        })
                    }));
                    let (end, denied) = end.unwrap_or((Ending::Stopped(None), vec![]));
                    let _ = tx.send(Cmd::SwitchEnded(to, end, denied));
                });
            }
        }
    }

    fn switch_ended(&mut self, to: u32, end: Ending, denied: Vec<String>) {
        self.snap.switching = None;
        shell::set_busy(false);
        if let Ending::Stopped(who) = end {
            let now = self.cfg.setup.name(&self.cfg.setup.active);
            self.snap.problem = Some(match who {
                Some(w) => t!("{0} se quedó abierto, así que el cambio se detuvo. Sigue activo {1}.", w, now),
                None => t!("Detuviste el cambio. Sigue activo {0}.", now),
            });
            return;
        }
        if !denied.is_empty() {
            self.snap.problem = Some(t!("Windows no dejó cerrar {0}. Quizá corre como administrador.", setup::counted(denied.into_iter()).join(", ")));
        }
        self.launch(to);
    }

    /// Activa un setup: sus accesorios desde ya, y abre sus programas.
    fn launch(&mut self, to: u32) {
        let before = self.cfg.mic_block;
        if !self.cfg.activate(to) {
            return;
        }
        self.snap.run.clear();
        self.save();
        self.wear(before);
        if self.cfg.setup.active.apps.is_empty() {
            shell::notice(&t!("{0} está activo", self.cfg.setup.name(&self.cfg.setup.active)), t!("Tus accesorios ya siguen este setup."));
        } else {
            self.run_setup(false, true);
        }
    }

    /// Lleva el equipo a los accesorios del setup que se acaba de activar.
    fn wear(&mut self, mic_block: bool) {
        // Lo elegido a mano era del setup anterior.
        for t in &mut self.trackers {
            t.reset();
        }
        // La ventana responde ya; aplicar un ajuste puede tardar si otro programa no contesta.
        self.publish();
        if mic_block != self.cfg.mic_block {
            self.guard_mics();
        }
        if self.cfg.auto && !self.on_hold() {
            for k in self.active.clone() {
                self.apply_volume(&k);
                self.apply_screen(&k);
            }
        }
        self.apply();
    }

    fn run_setup(&mut self, boot: bool, tell: bool) {
        if self.snap.running || self.snap.switching.is_some() || self.cfg.setup.active.apps.is_empty() {
            return;
        }
        if self.on_hold() {
            self.snap.problem = Some(t!("Primero revisa la configuración: hasta entonces la app no abre programas.").into());
            return;
        }
        self.snap.running = true;
        // Desde ya: si algo falla antes de empezar, que cuenten como pendientes.
        self.snap.run = self.cfg.setup.active.apps.iter().map(|a| (a.id, RunState::Waiting)).collect();
        shell::set_busy(true);
        if boot {
            shell::notice(&setup::opening(self.cfg.setup.active.apps.len()), t!("Te aviso cuando estén en su lugar."));
        }
        let (apps, tx) = (self.cfg.setup.active.apps.clone(), self.tx.clone());
        std::thread::spawn(move || {
            desktop::init_shell_thread();
            // Aunque falle, se avisa que terminó: si no, el botón se quedaría esperando.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                runner::run(apps, boot, |id, state, learned| {
                    let _ = tx.send(Cmd::SetupState(id, state, learned));
                })
            }));
            let _ = tx.send(Cmd::SetupEnded { tell });
        });
    }

    /// Al iniciar sesión la ventana está oculta, y al cambiar de acomodo queda detrás: el resultado se avisa en la bandeja.
    fn setup_ended(&mut self, tell: bool) {
        self.snap.running = false;
        shell::set_busy(false);
        if !tell {
            return;
        }
        let l = &self.cfg.setup.active;
        let apps = &l.apps;
        let state = |a: &StartApp| self.snap.run.get(&a.id);
        let bad: Vec<String> = apps.iter().filter(|a| state(a).is_some_and(|r| *r != RunState::Done)).map(|a| l.title(a)).collect();
        // Si la lista cambió mientras tanto, el usuario está en la app y ahí lo ve.
        let done = apps.iter().filter(|a| state(a).is_some()).count();
        if !bad.is_empty() {
            shell::balloon(t!("Algunos programas quedaron pendientes"), &t!("Revisa en la app: {0}.", bad.join(", ")));
        } else if done > 0 && done == apps.len() {
            shell::notice(&setup::ready(done), t!("Initial ya no moverá tus ventanas."));
        }
    }

    fn add_app(&mut self, to: u32, target: Target) {
        let Some(had) = self.cfg.setup.layout(to).map(|l| l.apps.clone()) else { return };
        let Some(i) = self.snap.installed.as_ref().and_then(|all| all.iter().find(|i| i.target == target)).cloned() else { return };
        self.snap.monitors = desktop::monitors();
        let all = self.snap.installed.clone().unwrap_or_default();
        let used = had.iter().filter(|a| a.target == target).count();
        let open: Vec<_> = desktop::windows().into_iter().filter(|w| setup::owner(&all, w).is_some_and(|o| o.target == target)).collect();
        let mut app = match open.get(used).and_then(|w| setup::added(w, &all, &self.snap.monitors)) {
            Some(a) => a,
            None => {
                let Some(m) = self.snap.monitors.iter().find(|m| m.primary).or(self.snap.monitors.first()) else { return };
                let fixed = open.first().map(|w| !w.resizable);
                let place: Place = setup::default_place(m, had.len());
                StartApp { id: 0, name: i.name, target, exe: i.exe, fixed, account: None, place }
            }
        };
        if let Some(l) = self.cfg.setup.layout_mut(to) {
            app.id = l.next_id();
            l.apps.push(app);
            self.save();
        }
    }

    /// Lo que está abierto ahora, como acomodo.
    fn capture(&mut self) -> Vec<StartApp> {
        self.snap.monitors = desktop::monitors();
        let all = self.snap.installed.clone().unwrap_or_default();
        let apps = setup::capture(&desktop::windows(), &all, &self.snap.monitors);
        // Trae el ícono de los que no están en el menú Inicio.
        if apps.iter().any(|a| !all.iter().any(|i| i.target == a.target)) {
            let _ = self.tx.send(Cmd::LoadApps);
        }
        apps
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Changed | Cmd::Quit(_) | Cmd::Uninstall(_) => {}
            Cmd::Edit(f) => {
                let before = self.cfg.clone();
                f(&mut self.cfg);
                if before.show_virtual && !self.cfg.show_virtual {
                    drop_virtual(&mut self.cfg, &self.snap.current);
                }
                for (i, l) in [List::Output, List::Input, List::Display].into_iter().enumerate() {
                    if before.list(l) != self.cfg.list(l) || before.auto != self.cfg.auto || before.calls != self.cfg.calls {
                        self.trackers[i].reset();
                    }
                }
                self.save();
                if before.lang != self.cfg.lang {
                    lang::set(self.cfg.lang.unwrap_or_default());
                    // Algunos nombres los pone la app: se leen otra vez, ya traducidos.
                    self.scan();
                }
                if (Config { setup: before.setup.clone(), lang: before.lang, ..self.cfg.clone() }) == before {
                    return;
                }
                // La ventana responde ya; aplicar un ajuste puede tardar si otro programa no contesta.
                self.publish();
                if before.mic_block != self.cfg.mic_block {
                    self.guard_mics();
                }
                if before.show_virtual != self.cfg.show_virtual { self.scan() } else { self.apply() }
            }
            Cmd::ApplyVolume(k) => self.apply_volume(&k),
            Cmd::TestSound(k) => {
                if self.snap.sound.as_ref().is_some_and(|(_, t)| *t == SoundTest::Playing) {
                    return;
                }
                let Some(id) = self.snap.device(&k).map(|d| d.sys_id.clone()) else { return };
                // Si está en silencio pero tiene un volumen guardado, se usa: se pidió oírla.
                if self.silent(&id) {
                    self.apply_volume(&k);
                }
                if self.silent(&id) {
                    self.snap.sound = Some((k, SoundTest::Silent));
                    return;
                }
                self.snap.sound = Some((k.clone(), SoundTest::Playing));
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    win::init_com();
                    let end = if sound::play(&id).is_ok() { SoundTest::Done } else { SoundTest::Failed };
                    let _ = tx.send(Cmd::SoundDone(k, end));
                });
            }
            Cmd::SoundDone(k, end) => self.snap.sound = Some((k, end)),
            Cmd::Screen(k, to) => self.set_screen(&k, to),
            Cmd::KeepScreen(keep) => self.keep_screen(keep),
            Cmd::UseNow(k) => {
                let kind = self.snap.device(&k).and_then(|d| List::of(d.kind));
                let i = match kind {
                    Some(List::Output) => 0,
                    Some(List::Input) => 1,
                    Some(List::Display) => 2,
                    _ => return,
                };
                self.activate(i, &k);
                // Elegir una salida que no se oye no sirve de nada: toma el volumen que tiene fijado.
                if i == 0 && self.snap.device(&k).is_some_and(|d| self.silent(&d.sys_id)) {
                    self.apply_volume(&k);
                    if self.snap.device(&k).is_some_and(|d| self.silent(&d.sys_id)) {
                        self.snap.sound = Some((k.clone(), SoundTest::Silent));
                    }
                }
                if self.snap.current[i].as_deref() == Some(k.as_str()) {
                    self.trackers[i].choose(&k);
                }
                // Si acaba de conectarse, usarlo para llamadas ya no es cosa de Windows.
                self.new_audio.remove(&k);
                self.apply();
            }
            Cmd::SearchUpdates { online } => {
                self.snap.search = Search::Running;
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    win::init_com();
                    let _ = tx.send(Cmd::UpdatesDone(updates::search(online).map_err(|e| e.message())));
                });
            }
            Cmd::UpdatesDone(Ok(u)) => {
                self.snap.updates = u;
                self.snap.search = Search::Done(win::now());
            }
            Cmd::UpdatesDone(Err(_)) => self.snap.search = Search::Failed,
            Cmd::Trust(phys) => {
                for tag in ["kbd", "mouse"] {
                    let k = format!("{tag}:{phys}");
                    if self.cfg.devices.contains_key(&k) {
                        self.cfg.trusted.insert(k);
                    }
                }
                for e in self.snap.events.iter_mut().filter(|e| e.kind == EventKind::UnknownInput && e.key.as_ref() == Some(&phys)) {
                    e.resolved = true;
                }
                self.save();
                self.save_events();
            }
            Cmd::ForgetInWindows(key) => self.forget_in_windows(&key),
            Cmd::Resolve(seen) => {
                for e in self.snap.events.iter_mut().filter(|e| **e == *seen) {
                    e.resolved = true;
                }
                self.save_events();
            }
            Cmd::ClearEvents => {
                self.snap.events.retain(|e| !e.resolved);
                self.save_events();
            }
            Cmd::KeepConfig => self.settle_tamper(),
            Cmd::AcceptConfig => {
                if let Some(c) = self.store.read_outside() {
                    self.cfg = c;
                    lang::set(self.cfg.lang.unwrap_or_default());
                    self.settle_tamper();
                } else {
                    self.snap.problem = Some(t!("El archivo modificado no se puede leer. Restaura tu versión.").into());
                }
            }
            Cmd::LoadApps => {
                if !std::mem::replace(&mut self.loading, true) {
                    let (tx, known) = (self.tx.clone(), self.cfg.setup.layouts().into_iter().flat_map(|l| l.apps.clone()).collect::<Vec<_>>());
                    std::thread::spawn(move || {
                        desktop::init_shell_thread();
                        let mut all = desktop::installed();
                        for a in known {
                            if !all.iter().any(|i| i.target == a.target) {
                                all.push(desktop::describe_target(&a.name, &a.target));
                            }
                        }
                        let _ = tx.send(Cmd::AppsLoaded(all));
                    });
                }
            }
            Cmd::AppsLoaded(all) => {
                self.loading = false;
                self.snap.installed = Some(Arc::new(all));
            }
            Cmd::AddApp(to, t) => self.add_app(to, t),
            Cmd::Capture(to) => {
                let apps = self.capture();
                if to == self.cfg.setup.active.id {
                    self.snap.run.clear();
                }
                if let Some(l) = self.cfg.setup.layout_mut(to) {
                    l.apps = apps;
                    self.save();
                }
            }
            Cmd::NewLayout(name, from) => {
                let apps = match from {
                    Origin::Empty => vec![],
                    Origin::Copy(id) => self.cfg.setup.layout(id).map(|l| l.apps.clone()).unwrap_or_default(),
                    Origin::Open => self.capture(),
                };
                // Sin copia, `save` le da los accesorios del activo.
                let gear = match from {
                    Origin::Copy(id) => self.cfg.setup.layout(id).and_then(|l| l.gear.clone()),
                    _ => None,
                };
                if self.cfg.setup.add(&name, apps) {
                    if let Some(l) = self.cfg.setup.others.last_mut() {
                        l.gear = gear;
                    }
                    self.save();
                }
            }
            Cmd::Activate(to) => self.activate_layout(to),
            Cmd::Switch(close) => self.switch(close),
            Cmd::Answer(a) => self.answer.store(a, Ordering::Relaxed),
            Cmd::SwitchState(names, waits) => {
                if let Some(Switching::Closing { left, waiting, .. }) = &mut self.snap.switching {
                    if waits && !*waiting {
                        // La ventana de Initial puede quedar tapada por la que pregunta.
                        shell::notice(t!("Hay un programa que sigue abierto"), t!("Contesta en su ventana, o decide en Initial cómo seguir."));
                    }
                    (*left, *waiting) = (setup::counted(names.into_iter()), waits);
                }
            }
            Cmd::SwitchEnded(to, end, denied) => self.switch_ended(to, end, denied),
            Cmd::RunSetup => self.run_setup(false, false),
            Cmd::SetupState(id, state, learned) => {
                self.snap.run.insert(id, state);
                if let (Some(l), Some(a)) = (learned, self.cfg.setup.active.get_mut(id)) {
                    let before = a.clone();
                    a.fixed = Some(l.fixed);
                    if l.fixed {
                        (a.place.at.w, a.place.at.h) = l.size;
                    }
                    if *a != before {
                        self.save();
                    }
                }
            }
            Cmd::SetupEnded { tell } => self.setup_ended(tell),
            Cmd::SetAutostart(on) => {
                if !shell::set_autostart(on) {
                    self.snap.problem = Some(t!("Windows no dejó cambiar el inicio automático.").into());
                }
            }
        }
    }
}
