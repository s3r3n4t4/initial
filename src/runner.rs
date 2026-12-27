//! Abre los programas de Initial Setup y lleva cada ventana a su lugar, una sola vez.
use crate::setup::{Area, Monitor, RunState, Show, StartApp, Win};
use crate::win::desktop;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(250);
/// Al iniciar sesión todo tarda más en abrir.
const LIMIT: Duration = Duration::from_secs(60);
const LIMIT_BOOT: Duration = Duration::from_secs(150);
/// Tiempo para que aparezca solo un programa que ya inicia con Windows.
const OWN_START: Duration = Duration::from_secs(30);
/// Espera antes de pedir otra ventana del mismo programa.
const AGAIN: Duration = Duration::from_secs(6);
/// Muchos programas recuperan su último lugar justo después de abrir: se revisa varias veces.
const CHECKS: [u64; 7] = [400, 1000, 2000, 3500, 5000, 7000, 9000];
/// Con dos revisiones seguidas en su lugar desde este momento, se da por acomodada.
const SETTLED: Duration = Duration::from_secs(5);
const NEAR: i32 = 12;
/// Lo que se espera a que un programa deje mover su ventana.
const ANSWER: Duration = Duration::from_secs(5);

/// Tras contestar una pregunta, una ventana que sigue ahí todo este tiempo es que no se quiso cerrar.
const STAYED: Duration = Duration::from_secs(4);
/// Lo que tarda en cerrar un programa que no pregunta nada.
const QUICK: Duration = Duration::from_millis(1500);

/// Lo que se aprende de una ventana al verla por primera vez.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Learned {
    pub fixed: bool,
    pub size: (i32, i32),
}

struct Slot {
    app: StartApp,
    launch_at: Instant,
    hwnd: Option<isize>,
    placed: Instant,
    checks: usize,
    /// Revisiones seguidas en su lugar.
    steady: u8,
    state: RunState,
}

/// Cuántas veces se ha abierto un programa con la misma cuenta. Sus ventanas pueden tomar cualquiera de sus
/// lugares, así que la cuenta es del programa y no de cada lugar.
#[derive(Default)]
struct Launches {
    /// Ventanas que faltaban al empezar.
    missing: u32,
    count: u32,
    last: Option<Instant>,
}

impl Launches {
    fn due(&self, now: Instant) -> bool {
        self.count < self.missing && self.last.is_none_or(|t| now >= t + AGAIN)
    }
}

#[derive(PartialEq, Debug)]
enum Placed {
    Yes,
    Denied,
    /// El programa está trabado.
    NoAnswer,
}

/// Mover una ventana espera a que su programa conteste. Va aparte para que uno trabado no detenga a los demás.
fn place(w: &Win, to: Area, show: Show) -> Placed {
    let w = w.clone();
    within(ANSWER, move || desktop::place(&w, to, show, w.resizable))
}

fn within(limit: Duration, act: impl FnOnce() -> bool + Send + 'static) -> Placed {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(act());
    });
    match rx.recv_timeout(limit) {
        Ok(true) => Placed::Yes,
        Ok(false) => Placed::Denied,
        Err(_) => Placed::NoAnswer,
    }
}

/// Pone delante la que va delante. Los programas van de atrás hacia adelante.
fn stack(slots: &[Slot]) {
    let order: Vec<isize> = slots.iter().rev().filter(|s| s.app.place.show != Show::Min).filter_map(|s| s.hwnd).collect();
    within(ANSWER, move || {
        desktop::stack(&order);
        true
    });
}

/// Reparte las ventanas libres entre los programas que esperan una. Con varias del mismo
/// programa, cada lugar toma la más cercana. Devuelve pares (lugar, ventana).
pub fn assign(waiting: &[(usize, &StartApp, Area)], free: &[Win]) -> Vec<(usize, usize)> {
    let mut pairs = vec![];
    for (slot, app, to) in waiting {
        for (i, w) in free.iter().enumerate() {
            let s = app.score(w);
            // Si se sabe que su ventana cambia de tamaño, una fija es la de bienvenida.
            if s == 0 || (app.fixed == Some(false) && !w.resizable) {
                continue;
            }
            let ((ax, ay), (bx, by)) = (w.area.center(), to.center());
            let far = (i64::from(ax - bx)).pow(2) + (i64::from(ay - by)).pow(2);
            pairs.push((std::cmp::Reverse(s), far, *slot, i));
        }
    }
    pairs.sort();
    let mut out: Vec<(usize, usize)> = vec![];
    for (_, _, slot, i) in pairs {
        if out.iter().all(|(s, w)| *s != slot && *w != i) {
            out.push((slot, i));
        }
    }
    out
}

/// Ventanas abiertas que ya le sirven a un acomodo: no hace falta cerrarlas, solo moverlas.
pub fn keep(apps: &[StartApp], wins: &[Win], monitors: &[Monitor]) -> Vec<isize> {
    let waiting: Vec<(usize, &StartApp, Area)> = apps.iter().enumerate().filter_map(|(i, a)| Some((i, a, a.place.real(a.place.monitor(monitors)?, a.is_fixed())))).collect();
    assign(&waiting, wins).into_iter().map(|(_, w)| wins[w].hwnd).collect()
}

/// Lo que el usuario decide mientras un programa no se cierra.
pub const WAIT: u8 = 0;
pub const STOP: u8 = 1;
pub const GO_ON: u8 = 2;

#[derive(Clone, PartialEq, Debug)]
pub enum Ending {
    /// Ya no queda nada, o el usuario quiso seguir con lo que quedó.
    Clear,
    /// El usuario detuvo el cambio, o contestó que no cierra ese programa.
    Stopped(Option<String>),
}

/// Una ventana que se pidió cerrar.
struct Leaving {
    hwnd: isize,
    name: String,
    /// Ya mostró una pregunta.
    asked: bool,
    /// Desde cuándo no pregunta nada.
    free: Option<Instant>,
}

impl Leaving {
    /// `true` si ya contestaron su pregunta y aun así se quedó. `asking`: `None` si está ocupado.
    fn stayed(&mut self, asking: Option<bool>, now: Instant) -> bool {
        match asking {
            Some(false) if self.asked => now >= *self.free.get_or_insert(now) + STAYED,
            Some(true) => {
                (self.asked, self.free) = (true, None);
                false
            }
            _ => {
                self.free = None;
                false
            }
        }
    }
}

/// Pide que se cierren esas ventanas y espera a que se vayan, sin forzar a ninguna.
/// `report` recibe las que quedan y si ya se está esperando al usuario. Devuelve cómo acabó y las que Windows no deja tocar.
pub fn close(wins: Vec<(isize, String)>, answer: &AtomicU8, mut report: impl FnMut(Vec<String>, bool)) -> (Ending, Vec<String>) {
    let start = Instant::now();
    let (mut left, mut denied): (Vec<Leaving>, Vec<String>) = (vec![], vec![]);
    for (hwnd, name) in wins {
        if desktop::close(hwnd) {
            left.push(Leaving { hwnd, name, asked: false, free: None });
        } else if desktop::window(hwnd).is_some() {
            denied.push(name);
        }
    }
    let (mut told, mut front) = (None, None);
    loop {
        left.retain(|w| desktop::window(w.hwnd).is_some());
        match answer.load(Ordering::Relaxed) {
            _ if left.is_empty() => return (Ending::Clear, denied),
            STOP => return (Ending::Stopped(None), denied),
            GO_ON => return (Ending::Clear, denied),
            _ => {}
        }
        let now = Instant::now();
        if let Some(w) = left.iter_mut().find_map(|w| w.stayed(desktop::asking(w.hwnd), now).then_some(&*w)) {
            return (Ending::Stopped(Some(w.name.clone())), denied);
        }
        let waiting = start.elapsed() > QUICK;
        let state = (left.iter().map(|w| w.name.clone()).collect::<Vec<_>>(), waiting);
        if told.as_ref() != Some(&state) {
            report(state.0.clone(), waiting);
            told = Some(state);
        }
        // Su pregunta puede haber quedado detrás de otra ventana.
        if waiting && front != Some(left[0].hwnd) {
            front = Some(left[0].hwnd);
            desktop::bring(left[0].hwnd);
        }
        std::thread::sleep(STEP);
    }
}

/// Abre lo que falte y acomoda todo. Bloquea hasta terminar: va en su propio hilo.
pub fn run(apps: Vec<StartApp>, boot: bool, mut report: impl FnMut(u32, RunState, Option<Learned>)) {
    let start = Instant::now();
    let own = if boot { desktop::starts_with_windows() } else { vec![] };
    let mut slots: Vec<Slot> = vec![];
    for app in apps {
        let wait = if desktop::is_started_by(&own, &app.target, &app.exe) { OWN_START } else { Duration::from_millis(400 * slots.len() as u64) };
        report(app.id, RunState::Waiting, None);
        slots.push(Slot { app, launch_at: start + wait, hwnd: None, placed: start, checks: 0, steady: 0, state: RunState::Waiting });
    }
    let key = |a: &StartApp| { let (id, account) = a.key(); (id.to_string(), account.to_string()) };
    let mut launches: Option<HashMap<(String, String), Launches>> = None;
    let limit = if boot { LIMIT_BOOT } else { LIMIT };
    let mut restack: Option<Instant> = None;
    while slots.iter().any(|s| matches!(s.state, RunState::Waiting | RunState::Opening)) && start.elapsed() < limit {
        let monitors = desktop::monitors();
        let target = |a: &StartApp| a.place.monitor(&monitors).map(|m| a.place.real(m, a.is_fixed()));
        let taken: Vec<isize> = slots.iter().filter_map(|s| s.hwnd).collect();
        let free: Vec<Win> = desktop::windows().into_iter().filter(|w| !taken.contains(&w.hwnd)).collect();
        let waiting: Vec<(usize, &StartApp, Area)> =
            slots.iter().enumerate().filter(|(_, s)| s.hwnd.is_none() && matches!(s.state, RunState::Waiting | RunState::Opening)).filter_map(|(i, s)| Some((i, &s.app, target(&s.app)?))).collect();
        let found = assign(&waiting, &free);
        let arrived = !found.is_empty();
        if arrived {
            restack = Some(Instant::now() + SETTLED);
        }
        for (i, w) in found {
            let (s, w) = (&mut slots[i], &free[w]);
            let Some(to) = target(&s.app) else { continue };
            (s.hwnd, s.placed, s.checks, s.steady) = (Some(w.hwnd), Instant::now(), 0, 0);
            if let Some(bad) = match place(w, to, s.app.place.show) {
                Placed::Yes => None,
                Placed::Denied => Some(RunState::Denied),
                Placed::NoAnswer => Some(RunState::Moved),
            } {
                s.state = bad;
                report(s.app.id, s.state, None);
            }
        }
        // Al aparecer, y otra vez cuando ya terminó de abrir: algunos programas vuelven a ponerse delante.
        // No más tarde: si uno nunca abre, no se le tapa a nadie la ventana en la que ya trabaja.
        let settled = restack.take_if(|t| Instant::now() >= *t).is_some();
        if arrived || settled {
            stack(&slots);
        }
        let launches = launches.get_or_insert_with(|| {
            let mut m: HashMap<(String, String), Launches> = HashMap::new();
            for s in slots.iter().filter(|s| s.hwnd.is_none()) {
                m.entry(key(&s.app)).or_default().missing += 1;
            }
            m
        });
        let now = Instant::now();
        for s in slots.iter_mut().filter(|s| matches!(s.state, RunState::Waiting | RunState::Opening)) {
            let Some(h) = s.hwnd else {
                if let Some(l) = launches.get_mut(&key(&s.app)).filter(|l| now >= s.launch_at && l.due(now)) {
                    (l.count, l.last) = (l.count + 1, Some(now));
                    s.state = if desktop::launch(&s.app) { RunState::Opening } else { RunState::NoWindow };
                    report(s.app.id, s.state, None);
                }
                continue;
            };
            if now < s.placed + Duration::from_millis(CHECKS[s.checks.min(CHECKS.len() - 1)]) {
                continue;
            }
            s.checks += 1;
            // Era la ventana de bienvenida: se espera a la de verdad.
            let Some(w) = desktop::window(h) else {
                (s.hwnd, s.checks) = (None, 0);
                continue;
            };
            let Some(to) = target(&s.app) else { continue };
            let fits = |w: &Win| match s.app.place.show {
                Show::Normal if w.resizable => w.show == Show::Normal && w.area.off(&to) <= NEAR,
                Show::Normal => w.show == Show::Normal && (w.area.x - to.x).abs().max((w.area.y - to.y).abs()) <= NEAR,
                Show::Max if !w.resizable => true,
                other => w.show == other,
            };
            s.steady = if fits(&w) { s.steady + 1 } else { 0 };
            let last = s.checks >= CHECKS.len() || (s.steady > 1 && now >= s.placed + SETTLED);
            if !fits(&w) && !desktop::being_moved(h) && !last {
                place(&w, to, s.app.place.show);
            }
            if last {
                // Un tamaño mínimo del programa puede impedir la medida exacta; importa que esté en su lugar.
                let near = (w.area.x - to.x).abs().max((w.area.y - to.y).abs()) <= NEAR * 4;
                s.state = if fits(&w) || (w.show == s.app.place.show && near) { RunState::Done } else { RunState::Moved };
                report(s.app.id, s.state, Some(Learned { fixed: !w.resizable, size: (w.area.w, w.area.h) }));
            }
        }
        std::thread::sleep(STEP);
    }
    if restack.is_some() {
        stack(&slots);
    }
    for s in slots.iter().filter(|s| matches!(s.state, RunState::Waiting | RunState::Opening)) {
        report(s.app.id, RunState::NoWindow, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{Place, Target};

    fn app(id: u32, exe: &str, fixed: Option<bool>) -> StartApp {
        StartApp { id, name: exe.into(), target: Target::Exe(exe.into()), exe: exe.into(), fixed, account: None, place: Place::default() }
    }
    fn win(hwnd: isize, exe: &str, x: i32, resizable: bool) -> Win {
        Win { hwnd, exe: exe.into(), area: Area::new(x, 0, 500, 400), resizable, ..Default::default() }
    }

    #[test]
    fn several_windows_of_one_program_go_to_the_nearest_place() {
        let (a, b) = (app(1, r"C:\x\a.exe", None), app(2, r"C:\x\a.exe", None));
        let waiting = [(0, &a, Area::new(3000, 0, 500, 400)), (1, &b, Area::new(0, 0, 500, 400))];
        let mut got = assign(&waiting, &[win(1, r"C:\x\a.exe", 10, true), win(2, r"C:\x\a.exe", 2900, true)]);
        got.sort();
        assert_eq!(got, [(0, 1), (1, 0)]);
    }

    #[test]
    fn a_program_opens_once_per_missing_window() {
        let t = Instant::now();
        let mut l = Launches { missing: 2, ..Default::default() };
        assert!(l.due(t));
        (l.count, l.last) = (1, Some(t));
        // La segunda espera, por si el programa recupera varias ventanas solo.
        assert!(!l.due(t + AGAIN / 2) && l.due(t + AGAIN));
        l.count = 2;
        assert!(!l.due(t + AGAIN * 9));
        assert!(!Launches::default().due(t));
    }

    #[test]
    fn a_frozen_program_does_not_stop_the_rest() {
        let t = Instant::now();
        let stuck = within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(2));
            true
        });
        assert_eq!(stuck, Placed::NoAnswer);
        assert!(t.elapsed() < Duration::from_secs(1));
        assert_eq!((within(ANSWER, || true), within(ANSWER, || false)), (Placed::Yes, Placed::Denied));
    }

    #[test]
    fn a_program_that_is_in_both_layouts_is_not_closed() {
        let m = Monitor { key: "m".into(), name: "m".into(), primary: true, area: Area::new(0, 0, 4000, 1000), work: Area::new(0, 0, 4000, 1000) };
        let at = |x: i32| Place::new(&m, Area::new(x, 0, 500, 400), Show::Normal);
        let apps = [StartApp { place: at(3000), ..app(1, r"C:\x\a.exe", None) }, StartApp { place: at(0), ..app(2, r"C:\y\b.exe", None) }];
        let open = [win(7, r"C:\x\a.exe", 0, true), win(8, r"C:\x\a.exe", 2900, true), win(9, r"C:\z\c.exe", 0, true)];
        // De dos ventanas del mismo programa se queda la más cercana a su lugar.
        assert_eq!(keep(&apps, &open, std::slice::from_ref(&m)), [8]);
        assert!(keep(&[], &open, &[m]).is_empty());
    }

    #[test]
    fn answering_no_is_noticed_but_saving_slowly_is_not() {
        let t = Instant::now();
        let new = || Leaving { hwnd: 1, name: "a".into(), asked: false, free: None };
        // Nunca preguntó: se le sigue esperando.
        let mut w = new();
        assert!(!w.stayed(Some(false), t) && !w.stayed(Some(false), t + STAYED * 9));
        let mut w = new();
        assert!(!w.stayed(Some(true), t) && !w.stayed(Some(false), t + STEP) && !w.stayed(Some(false), t + STAYED));
        assert!(w.stayed(Some(false), t + STEP + STAYED));
        // Ocupado guardando, o con otra pregunta: la cuenta empieza de nuevo.
        let mut w = new();
        w.stayed(Some(true), t);
        w.stayed(Some(false), t + STEP);
        assert!(!w.stayed(None, t + STAYED) && !w.stayed(Some(false), t + STAYED * 2) && !w.stayed(Some(true), t + STAYED * 4) && !w.stayed(Some(false), t + STAYED * 5));
    }

    #[test]
    fn a_splash_window_is_not_the_program() {
        let a = app(1, r"C:\x\a.exe", Some(false));
        let to = Area::new(0, 0, 500, 400);
        assert!(assign(&[(0, &a, to)], &[win(1, r"C:\x\a.exe", 0, false)]).is_empty());
        assert_eq!(assign(&[(0, &a, to)], &[win(1, r"C:\x\a.exe", 0, false), win(2, r"C:\x\a.exe", 900, true)]), [(0, 1)]);
        // Mientras no se conoce, se acepta cualquiera.
        assert_eq!(assign(&[(0, &app(1, r"C:\x\a.exe", None), to)], &[win(1, r"C:\x\a.exe", 0, false)]).len(), 1);
    }
}
