//! Initial Setup: qué programas abren al iniciar, dónde y de qué tamaño. Solo decisiones, sin tocar Windows.
use crate::browser::{self, Account, Profile};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Rectángulo en pixeles reales de la pantalla.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
    fn overlap(&self, o: &Area) -> i64 {
        let w = self.right().min(o.right()) - self.x.max(o.x);
        let h = self.bottom().min(o.bottom()) - self.y.max(o.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    }
    /// Diferencia más grande entre los lados de dos rectángulos.
    pub fn off(&self, o: &Area) -> i32 {
        [self.x - o.x, self.y - o.y, self.right() - o.right(), self.bottom() - o.bottom()].iter().map(|d| d.abs()).max().unwrap_or(0)
    }
    /// Lo mete en `into` sin cambiarle el tamaño, salvo que no quepa.
    pub fn inside(self, into: &Area) -> Area {
        let (w, h) = (self.w.min(into.w), self.h.min(into.h));
        Area::new(self.x.clamp(into.x, into.right() - w), self.y.clamp(into.y, into.bottom() - h), w, h)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Monitor {
    /// La misma clave que usa la lista de monitores.
    pub key: String,
    pub name: String,
    pub primary: bool,
    pub area: Area,
    /// Lo que queda libre de la barra de tareas.
    pub work: Area,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Show {
    #[default]
    Normal,
    Max,
    Min,
}

/// Lugar de una ventana, relativo al área libre de su monitor.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub monitor: String,
    /// Tamaño del área libre cuando se guardó. Si cambia la resolución, el lugar se ajusta en proporción.
    pub base: [i32; 2],
    pub at: Area,
    pub show: Show,
}

impl Place {
    pub fn new(m: &Monitor, real: Area, show: Show) -> Place {
        Place { monitor: m.key.clone(), base: [m.work.w, m.work.h], at: Area { x: real.x - m.work.x, y: real.y - m.work.y, ..real }, show }
    }

    /// Monitor donde va. Si no está conectado, el principal.
    pub fn monitor<'a>(&self, all: &'a [Monitor]) -> Option<&'a Monitor> {
        all.iter().find(|m| m.key == self.monitor).or_else(|| all.iter().find(|m| m.primary)).or(all.first())
    }

    /// Dónde queda ahora, en pixeles reales. Una ventana fija conserva su tamaño.
    pub fn real(&self, m: &Monitor, fixed: bool) -> Area {
        let [bw, bh] = self.base;
        let a = if bw <= 0 || bh <= 0 || [m.work.w, m.work.h] == self.base {
            self.at
        } else {
            let k = |v: i32, now: i32, was: i32| (i64::from(v) * i64::from(now) / i64::from(was)) as i32;
            let (x, y) = (k(self.at.x, m.work.w, bw), k(self.at.y, m.work.h, bh));
            if fixed {
                Area { x, y, ..self.at }
            } else {
                // Se escalan los bordes y no el ancho, para que dos ventanas pegadas sigan pegadas.
                Area::new(x, y, k(self.at.right(), m.work.w, bw) - x, k(self.at.bottom(), m.work.h, bh) - y)
            }
        };
        Area { x: a.x + m.work.x, y: a.y + m.work.y, ..a }.inside(&m.work)
    }
}

/// Con qué se abre un programa.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Target {
    /// Identificador en la carpeta de aplicaciones de Windows.
    App(String),
    /// Ruta completa de un ejecutable.
    Exe(String),
}

impl Target {
    pub fn id(&self) -> &str {
        match self {
            Target::App(s) | Target::Exe(s) => s,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct StartApp {
    pub id: u32,
    pub name: String,
    pub target: Target,
    /// Ejecutable de su acceso directo, para reconocer su ventana.
    #[serde(default)]
    pub exe: String,
    /// `None` hasta ver su ventana por primera vez.
    #[serde(default)]
    pub fixed: Option<bool>,
    /// Con qué cuenta abre, si es un navegador. `None`: la que elija el navegador.
    #[serde(default)]
    pub account: Option<Account>,
    pub place: Place,
}

impl StartApp {
    pub fn is_fixed(&self) -> bool {
        self.fixed == Some(true)
    }
    /// Qué tanto le corresponde una ventana. Con cuenta elegida, solo valen las de esa cuenta.
    pub fn score(&self, w: &Win) -> u8 {
        let s = score(&self.target, &self.exe, w) * 2;
        match &self.account {
            Some(a) if s > 0 => if browser::shows(&a.dir, &w.app_id) { s + 1 } else { 0 },
            _ => s,
        }
    }
    /// Dos lugares con la misma clave se llenan con ventanas del mismo tipo.
    pub fn key(&self) -> (&str, &str) {
        (self.target.id(), self.account.as_ref().map_or("", |a| &a.dir))
    }
}

/// Cuántos acomodos se pueden guardar.
pub const LAYOUTS: usize = 3;
/// Letras que caben en el nombre de un acomodo.
pub const LAYOUT_NAME: usize = 24;

/// Un acomodo: sus programas, cada uno con su lugar.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub id: u32,
    /// Vacío en el que viene de una versión con un solo acomodo.
    pub name: String,
    pub apps: Vec<StartApp>,
    /// Sus accesorios. `None` en el activo, que los tiene en `Config`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gear: Option<crate::model::Gear>,
}

/// Todos los acomodos. El activo va aparte, así que nunca puede haber dos.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// Abrir y acomodar al iniciar sesión.
    pub on: bool,
    /// En el archivo queda al mismo nivel, como lo guardaban las versiones con un solo acomodo.
    #[serde(flatten)]
    pub active: Layout,
    pub others: Vec<Layout>,
}

impl Setup {
    /// Por número, sin importar cuál está activo.
    pub fn layouts(&self) -> Vec<&Layout> {
        let mut all: Vec<&Layout> = std::iter::once(&self.active).chain(&self.others).collect();
        all.sort_by_key(|l| l.id);
        all
    }
    pub fn layouts_mut(&mut self) -> impl Iterator<Item = &mut Layout> {
        std::iter::once(&mut self.active).chain(&mut self.others)
    }
    pub fn layout(&self, id: u32) -> Option<&Layout> {
        self.layouts().into_iter().find(|l| l.id == id)
    }
    pub fn layout_mut(&mut self, id: u32) -> Option<&mut Layout> {
        self.layouts_mut().find(|l| l.id == id)
    }
    pub fn full(&self) -> bool {
        self.others.len() + 1 >= LAYOUTS
    }
    /// El primer número libre.
    pub fn next_layout(&self) -> u32 {
        (0..).find(|id| self.layout(*id).is_none()).unwrap_or(0)
    }
    /// Sin nombre propio, lleva su número, que no cambia aunque se eliminen otros.
    pub fn name(&self, l: &Layout) -> String {
        if !l.name.is_empty() {
            return l.name.clone();
        }
        t!("Setup {0}", l.id + 1)
    }
    /// Agrega uno sin activarlo. `false` si ya no caben.
    pub fn add(&mut self, name: &str, apps: Vec<StartApp>) -> bool {
        if self.full() {
            return false;
        }
        let id = self.next_layout();
        self.others.push(Layout { id, name: name.trim().chars().take(LAYOUT_NAME).collect(), apps, gear: None });
        true
    }
    /// Activa sus programas. El que estaba activo se queda guardado. Con los accesorios: `Config::activate`.
    pub fn activate(&mut self, id: u32) -> bool {
        let Some(l) = self.others.iter_mut().find(|l| l.id == id) else { return false };
        std::mem::swap(l, &mut self.active);
        true
    }
    /// Quita uno que no esté activo.
    pub fn remove(&mut self, id: u32) {
        self.others.retain(|l| l.id != id);
    }
    /// Corrige lo que viene de un archivo escrito por fuera y los nombres automáticos de la 0.4.0.
    pub fn tidy(&mut self) {
        self.others.truncate(LAYOUTS - 1);
        let mut ids: Vec<u32> = self.layouts().iter().map(|l| l.id).collect();
        ids.dedup();
        if ids.len() != self.others.len() + 1 || ids.last().is_some_and(|id| *id as usize >= LAYOUTS) {
            let mut all: Vec<&mut Layout> = self.layouts_mut().collect();
            all.sort_by_key(|l| l.id);
            for (i, l) in all.into_iter().enumerate() {
                l.id = i as u32;
            }
        }
        for l in self.layouts_mut() {
            l.name = l.name.trim().chars().take(LAYOUT_NAME).collect();
            // El nombre que ponía la 0.4.0 en cada idioma, guardado sin cambiarlo.
            if ["Acomodo", "Layout", "布局", "Disposition"].iter().any(|old| l.name == format!("{old} {}", l.id + 1)) {
                l.name.clear();
            }
        }
    }
}

impl Layout {
    pub fn next_id(&self) -> u32 {
        self.apps.iter().map(|a| a.id).max().unwrap_or(0) + 1
    }
    /// Nombre para mostrar, con su cuenta. Las ventanas que se llamarían igual van numeradas.
    pub fn title(&self, a: &StartApp) -> String {
        self.numbered(a, a.account.as_ref().map_or(a.name.clone(), |c| format!("{}, {}", a.name, c.name)))
    }
    /// El mismo nombre en dos renglones: el programa y, debajo, su cuenta si la tiene.
    pub fn lines(&self, a: &StartApp) -> (String, Option<String>) {
        match &a.account {
            Some(c) => (a.name.clone(), Some(self.numbered(a, c.name.clone()))),
            None => (self.title(a), None),
        }
    }
    fn numbered(&self, a: &StartApp, name: String) -> String {
        // Por el orden en que se agregaron: cambiar quién va delante no les cambia el nombre.
        let mut same: Vec<u32> = self.apps.iter().filter(|o| o.key() == a.key()).map(|o| o.id).collect();
        same.sort_unstable();
        match same.iter().position(|i| *i == a.id) {
            Some(n) if same.len() > 1 => format!("{name} ({})", n + 1),
            _ => name,
        }
    }
    /// Los programas de adelante hacia atrás. `apps` va al revés: el último se dibuja encima.
    pub fn front_first(&self) -> impl Iterator<Item = &StartApp> {
        self.apps.iter().rev()
    }
    /// Pone una ventana justo delante de `behind`, o detrás de todas.
    pub fn put_before(&mut self, id: u32, behind: Option<u32>) {
        let find = |apps: &[StartApp], id: u32| apps.iter().position(|a| a.id == id);
        if behind == Some(id) {
            return;
        }
        let Some(from) = find(&self.apps, id) else { return };
        let a = self.apps.remove(from);
        let at = match behind {
            Some(b) => find(&self.apps, b).map_or(from, |i| i + 1),
            None => 0,
        };
        self.apps.insert(at, a);
    }
    /// Regresa programas eliminados a su lugar en la lista, sin tocar los demás.
    pub fn restore(&mut self, removed: Vec<(usize, StartApp)>) {
        for (i, mut a) in removed {
            // Su número pudo tomarlo un programa agregado después.
            if self.get(a.id).is_some() {
                a.id = self.next_id();
            }
            self.apps.insert(i.min(self.apps.len()), a);
        }
    }
    pub fn get(&self, id: u32) -> Option<&StartApp> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut StartApp> {
        self.apps.iter_mut().find(|a| a.id == id)
    }
}

/// Ícono en colores premultiplicados.
#[derive(Clone, PartialEq, Debug)]
pub struct Icon {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    /// Casi blanco: necesita fondo oscuro para verse.
    pub pale: bool,
}

/// Un programa que Windows tiene en su menú Inicio.
#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub name: String,
    pub target: Target,
    pub exe: String,
    pub icon: Option<Arc<Icon>>,
    /// Cuentas para elegir, si es un navegador con varias.
    pub profiles: Vec<Profile>,
}

/// Una ventana abierta.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Win {
    pub hwnd: isize,
    pub exe: String,
    /// Identificador de aplicación, si la ventana o su paquete lo declaran.
    pub app_id: String,
    /// Lo que se ve, sin los bordes invisibles de Windows.
    pub area: Area,
    pub show: Show,
    pub resizable: bool,
}

impl Win {
    /// Nombre de su archivo, sin la extensión.
    pub fn file(&self) -> &str {
        self.exe.rsplit('\\').next().unwrap_or(&self.exe).trim_end_matches(".exe")
    }
}

/// Nombres sin repetir, en orden, con cuántas veces sale cada uno: "Chrome (3)".
pub fn counted(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<(String, usize)> = vec![];
    for n in names {
        match out.iter_mut().find(|o| o.0 == n) {
            Some(o) => o.1 += 1,
            None => out.push((n, 1)),
        }
    }
    out.into_iter().map(|(n, c)| if c > 1 { format!("{n} ({c})") } else { n }).collect()
}

/// Aviso al empezar a abrir los programas.
pub fn opening(programs: usize) -> String {
    if programs == 1 { t!("Abriendo tu programa").into() } else { t!("Abriendo tus {0} programas", programs) }
}

/// Aviso cuando todos quedaron en su lugar.
pub fn ready(programs: usize) -> String {
    if programs == 1 { t!("Listo: tu programa está en su lugar").into() } else { t!("Listo: tus {0} programas están en su lugar", programs) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunState {
    Waiting,
    Opening,
    Done,
    /// No apareció ninguna ventana.
    NoWindow,
    /// Windows no deja moverla: corre como administrador.
    Denied,
    /// Quedó en otro lugar: el programa se acomoda solo.
    Moved,
}

fn folder(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |p| p.0)
}

/// Qué tanto se parece una ventana a un programa. Cero: no es suya.
pub fn score(target: &Target, exe: &str, w: &Win) -> u8 {
    let same = |a: &str, b: &str| !a.is_empty() && a.eq_ignore_ascii_case(b);
    if let Target::App(id) = target
        && same(id, &w.app_id)
    {
        return 4;
    }
    // Las apps web comparten ejecutable con su navegador, pero declaran su propio identificador.
    let web = |id: &str| id.to_ascii_lowercase().contains("._crx_");
    if web(&w.app_id) || web(target.id()) {
        return 0;
    }
    let exe = if let Target::Exe(p) = target { p } else { exe };
    if same(exe, &w.exe) {
        return 3;
    }
    // Algunos accesos abren un lanzador que vive en la carpeta del programa, como Discord y Slack.
    let (dir, mine) = (folder(exe).to_ascii_lowercase(), w.exe.to_ascii_lowercase());
    let own = dir.matches('\\').count() >= 2 && !dir.contains(r"\windows");
    let shared = [r"\program files", r"\program files (x86)", r"\programs", r"\common files"].iter().any(|s| dir.ends_with(s));
    if own && !shared && mine.starts_with(&format!("{dir}\\")) { 2 } else { 0 }
}

/// El programa instalado al que mejor corresponde una ventana.
pub fn owner<'a>(all: &'a [Installed], w: &Win) -> Option<&'a Installed> {
    all.iter().map(|a| (score(&a.target, &a.exe, w), a)).filter(|s| s.0 > 0).max_by_key(|s| (s.0, std::cmp::Reverse(s.1.name.len()))).map(|s| s.1)
}

/// Monitor donde está la mayor parte de una ventana.
pub fn monitor_of<'a>(all: &'a [Monitor], a: &Area) -> Option<&'a Monitor> {
    all.iter().max_by_key(|m| (m.area.overlap(a), m.primary))
}

/// Convierte lo que está abierto en un acomodo.
pub fn capture(wins: &[Win], installed: &[Installed], monitors: &[Monitor]) -> Vec<StartApp> {
    let mut out: Vec<StartApp> = vec![];
    // Windows las entrega de adelante hacia atrás; la lista se dibuja al revés.
    for w in wins.iter().rev() {
        let Some(m) = monitor_of(monitors, &w.area) else { continue };
        let own = owner(installed, w);
        let account = own.and_then(|i| i.profiles.iter().find(|p| browser::shows(&p.account.dir, &w.app_id))).map(|p| p.account.clone());
        let (name, target, exe) = match own {
            Some(i) => (i.name.clone(), i.target.clone(), i.exe.clone()),
            None if !w.exe.is_empty() => (w.file().to_string(), Target::Exe(w.exe.clone()), w.exe.clone()),
            None => continue,
        };
        out.push(StartApp { id: out.len() as u32 + 1, name, target, exe, fixed: Some(!w.resizable), account, place: Place::new(m, w.area.inside(&m.work), w.show) });
    }
    out
}

/// Un programa agregado con su ventana abierta: toma su lugar. Si estaba minimizada, se agrega normal:
/// quien lo agrega quiere verlo, y minimizarlo al abrir se elige después.
pub fn added(win: &Win, installed: &[Installed], monitors: &[Monitor]) -> Option<StartApp> {
    let mut a = capture(std::slice::from_ref(win), installed, monitors).pop()?;
    if a.place.show == Show::Min {
        a.place.show = Show::Normal;
    }
    Some(a)
}

/// Lugar para un programa recién agregado: al centro y sin tapar por completo al anterior.
pub fn default_place(m: &Monitor, nth: usize) -> Place {
    let (w, h) = ((m.work.w * 3 / 5).min(1400), (m.work.h * 3 / 5).min(1000));
    let step = (nth % 6) as i32 * 48;
    let a = Area::new(m.work.x + (m.work.w - w) / 2 + step, m.work.y + (m.work.h - h) / 2 + step, w, h);
    Place::new(m, a.inside(&m.work), Show::Normal)
}

/// Acomodos rápidos para un monitor: los tercios siguen su lado más largo.
pub fn presets(work: &Area) -> Vec<(&'static str, Area)> {
    let part = |i: i32, n: i32, side: bool| {
        let cut = |len: i32, i: i32| len * i / n;
        if side {
            let (a, b) = (cut(work.w, i), cut(work.w, i + 1));
            Area::new(work.x + a, work.y, b - a, work.h)
        } else {
            let (a, b) = (cut(work.h, i), cut(work.h, i + 1));
            Area::new(work.x, work.y + a, work.w, b - a)
        }
    };
    let wide = work.w >= work.h;
    let thirds = if wide { [t!("Tercio izquierdo"), t!("Tercio central"), t!("Tercio derecho")] } else { [t!("Tercio de arriba"), t!("Tercio de en medio"), t!("Tercio de abajo")] };
    let mut out = vec![(t!("Mitad izquierda"), part(0, 2, true)), (t!("Mitad derecha"), part(1, 2, true)), (t!("Mitad de arriba"), part(0, 2, false)), (t!("Mitad de abajo"), part(1, 2, false))];
    out.extend(thirds.iter().enumerate().map(|(i, n)| (*n, part(i as i32, 3, wide))));
    out
}

/// Qué lados se están moviendo: izquierda, arriba, derecha, abajo.
pub type Sides = [bool; 4];
pub const MIN: (i32, i32) = (240, 160);

/// Aplica un arrastre. Con todos los lados activos mueve; si no, cambia el tamaño.
/// Se pega a los bordes, mitades y tercios de los monitores y a las otras ventanas.
pub fn drag(start: Area, by: (i32, i32), sides: Sides, monitors: &[Monitor], others: &[Area], near: i32) -> Area {
    let moving = sides == [true; 4];
    let (mut l, mut t, mut r, mut b) = (start.x, start.y, start.right(), start.bottom());
    let (dx, dy) = by;
    if sides[0] {
        l += dx;
    }
    if sides[1] {
        t += dy;
    }
    if sides[2] {
        r += dx;
    }
    if sides[3] {
        b += dy;
    }
    let mut a = Area::new(l, t, r - l, b - t);
    // El monitor lo decide el centro al mover, y el inicio al cambiar el tamaño.
    let from = if moving { a } else { start };
    let Some(m) = monitors.iter().find(|m| m.area.contains(from.center())).or_else(|| monitors.iter().min_by_key(|m| gap(&m.area, from.center()))) else { return a };
    let w = m.work;
    let cuts = |s: i32, len: i32| vec![s, s + len / 3, s + len / 2, s + len * 2 / 3, s + len];
    let (mut xs, mut ys) = (cuts(w.x, w.w), cuts(w.y, w.h));
    for o in others.iter().filter(|o| w.overlap(o) > 0) {
        xs.extend([o.x, o.right()]);
        ys.extend([o.y, o.bottom()]);
    }
    let pull = |v: i32, to: &[i32]| to.iter().map(|t| t - v).min_by_key(|d| d.abs()).filter(|d| d.abs() <= near);
    let best = |a: Option<i32>, b: Option<i32>| [a, b].into_iter().flatten().min_by_key(|d| d.abs()).unwrap_or(0);
    if moving {
        a.x += best(pull(a.x, &xs), pull(a.right(), &xs));
        a.y += best(pull(a.y, &ys), pull(a.bottom(), &ys));
        return a.inside(&w);
    }
    let (min_w, min_h) = (MIN.0.min(start.w), MIN.1.min(start.h));
    if sides[0] {
        l = (l + pull(l, &xs).unwrap_or(0)).clamp(w.x, (r - min_w).max(w.x));
    }
    if sides[2] {
        r = (r + pull(r, &xs).unwrap_or(0)).clamp((l + min_w).min(w.right()), w.right());
    }
    if sides[1] {
        t = (t + pull(t, &ys).unwrap_or(0)).clamp(w.y, (b - min_h).max(w.y));
    }
    if sides[3] {
        b = (b + pull(b, &ys).unwrap_or(0)).clamp((t + min_h).min(w.bottom()), w.bottom());
    }
    Area::new(l, t, r - l, b - t)
}

fn gap(a: &Area, (x, y): (i32, i32)) -> i64 {
    let dx = i64::from((a.x - x).max(x - a.right()).max(0));
    let dy = i64::from((a.y - y).max(y - a.bottom()).max(0));
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide() -> Monitor {
        Monitor { key: "a".into(), name: "A".into(), primary: true, area: Area::new(0, 0, 5120, 1440), work: Area::new(0, 0, 5120, 1392) }
    }
    fn tall() -> Monitor {
        Monitor { key: "b".into(), name: "B".into(), primary: false, area: Area::new(5120, -1881, 2160, 3840), work: Area::new(5120, -1881, 2160, 3792) }
    }
    fn win(exe: &str, id: &str) -> Win {
        Win { exe: exe.into(), app_id: id.into(), area: Area::new(100, 100, 800, 600), resizable: true, ..Default::default() }
    }

    #[test]
    fn startup_notices_fit_in_a_windows_notification() {
        assert_eq!((opening(1).as_str(), opening(8).as_str()), ("Abriendo tu programa", "Abriendo tus 8 programas"));
        assert_eq!((ready(1).as_str(), ready(8).as_str()), ("Listo: tu programa está en su lugar", "Listo: tus 8 programas están en su lugar"));
        // Windows corta los títulos de más de 63 letras.
        assert!(ready(100).chars().count() < 64);
    }

    #[test]
    fn a_place_survives_the_round_trip_on_every_monitor() {
        for m in [wide(), tall()] {
            let a = Area::new(m.work.x + 40, m.work.y + 50, 900, 700);
            assert_eq!(Place::new(&m, a, Show::Normal).real(&m, false), a);
        }
    }

    #[test]
    fn a_missing_monitor_falls_back_to_the_primary_and_fits() {
        let all = [wide(), tall()];
        let p = Place::new(&all[1], Area::new(5120, 1000, 2160, 911), Show::Normal);
        assert_eq!(p.monitor(&all).unwrap().key, "b");
        let m = p.monitor(&all[..1]).unwrap();
        assert_eq!(m.key, "a");
        let r = p.real(m, false);
        assert!(r.x >= 0 && r.right() <= m.work.right() && r.bottom() <= m.work.bottom(), "{r:?}");
        // La fija no se deforma.
        let f = Place::new(&all[1], Area::new(5200, 0, 400, 300), Show::Normal).real(m, true);
        assert_eq!((f.w, f.h), (400, 300));
    }

    #[test]
    fn neighbours_stay_together_after_a_resolution_change() {
        let m = wide();
        let small = Monitor { work: Area::new(0, 0, 1707, 912), ..wide() };
        let [l, r] = [presets(&m.work)[0].1, presets(&m.work)[1].1].map(|a| Place::new(&m, a, Show::Normal).real(&small, false));
        assert_eq!(l.right(), r.x);
        assert_eq!((l.x, r.right(), l.h), (0, 1707, 912));
    }

    #[test]
    fn windows_are_matched_to_their_program() {
        let app = |id: &str| Target::App(id.into());
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let proxy = r"C:\Program Files\Google\Chrome\Application\chrome_proxy.exe";
        let pwa = "Chrome._crx_abc";
        assert_eq!(score(&app("Chrome"), chrome, &win(chrome, "")), 3);
        assert_eq!(score(&app(pwa), proxy, &win(chrome, pwa)), 4);
        assert_eq!(score(&app(pwa), proxy, &win(chrome, "Chrome")), 0);
        assert_eq!(score(&app("Chrome"), chrome, &win(chrome, pwa)), 0);
        let update = r"C:\Users\x\AppData\Local\Discord\Update.exe";
        assert_eq!(score(&app("com.squirrel.Discord.Discord"), update, &win(r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe", "")), 2);
        assert_eq!(score(&app("x"), r"C:\Windows\System32\charmap.exe", &win(r"C:\Windows\System32\notepad.exe", "")), 0);
        assert_eq!(score(&app("x"), r"C:\Program Files\a.exe", &win(r"C:\Program Files\Otro\b.exe", "")), 0);
        assert_eq!(score(&app("x"), "", &win("", "")), 0);
        assert_eq!(score(&Target::Exe(chrome.into()), "", &win(chrome, "")), 3);
    }

    #[test]
    fn windows_change_who_is_in_front_and_keep_their_name() {
        let app = |id: u32| StartApp { id, name: "Uno".into(), target: Target::Exe("uno".into()), exe: String::new(), fixed: None, account: None, place: Place::default() };
        let start = Layout { apps: vec![app(1), app(2), app(3)], ..Default::default() };
        let order = |id, behind| {
            let mut l = start.clone();
            l.put_before(id, behind);
            l.front_first().map(|a| a.id).collect::<Vec<_>>()
        };
        assert_eq!(start.front_first().map(|a| a.id).collect::<Vec<_>>(), [3, 2, 1]);
        assert_eq!(order(1, Some(3)), [1, 3, 2]);
        assert_eq!(order(1, Some(2)), [3, 1, 2]);
        assert_eq!(order(3, None), [2, 1, 3]);
        assert_eq!(order(2, Some(2)), [3, 2, 1]);
        // La de referencia ya no está: nada cambia.
        assert_eq!(order(2, Some(9)), [3, 2, 1]);
        let mut l = start.clone();
        l.put_before(1, Some(3));
        assert_eq!(l.front_first().map(|a| l.title(a)).collect::<Vec<_>>(), ["Uno (1)", "Uno (3)", "Uno (2)"]);
    }

    #[test]
    fn a_program_added_while_minimized_opens_normal() {
        let with = |show| Win { show, ..win(r"D:\portable\Notas.exe", "") };
        let show = |s| added(&with(s), &[], &[wide()]).unwrap().place.show;
        assert_eq!([show(Show::Min), show(Show::Max), show(Show::Normal)], [Show::Normal, Show::Max, Show::Normal]);
        // Al copiar todo lo abierto, cada ventana queda como está.
        assert_eq!(capture(&[with(Show::Min)], &[], &[wide()])[0].place.show, Show::Min);
    }

    #[test]
    fn capture_keeps_each_window_and_unknown_programs() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let inst = [Installed { name: "Google Chrome".into(), target: Target::App("Chrome".into()), exe: chrome.into(), icon: None, profiles: vec![] }];
        let mut far = win(r"D:\portable\Notas.exe", "");
        far.area = Area::new(5200, 200, 600, 500);
        far.resizable = false;
        let got = capture(&[win(chrome, ""), win(chrome, ""), far], &inst, &[wide(), tall()]);
        assert_eq!(got.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Notas", "Google Chrome", "Google Chrome"]);
        assert_eq!(got[0].place.monitor, "b");
        assert!(got[0].is_fixed() && !got[1].is_fixed());
        assert_eq!(got.iter().map(|a| a.id).collect::<Vec<_>>(), [1, 2, 3]);
        let s = Layout { apps: got, ..Default::default() };
        assert_eq!(s.apps.iter().map(|a| s.title(a)).collect::<Vec<_>>(), ["Notas", "Google Chrome (1)", "Google Chrome (2)"]);
    }

    #[test]
    fn each_browser_window_keeps_its_account() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let p = |dir: &str, name: &str| Profile { account: Account { dir: dir.into(), name: name.into() }, mail: String::new() };
        let inst = [Installed { name: "Google Chrome".into(), target: Target::App("Chrome".into()), exe: chrome.into(), icon: None, profiles: vec![p("Default", "Casa"), p("Profile 1", "Trabajo")] }];
        let wins = [win(chrome, "Chrome.UserData.Profile1"), win(chrome, "Chrome"), win(chrome, "Chrome.UserData.Profile1")];
        let s = Layout { apps: capture(&wins, &inst, &[wide(), tall()]), ..Default::default() };
        assert_eq!(s.apps.iter().map(|a| s.title(a)).collect::<Vec<_>>(), ["Google Chrome, Trabajo (1)", "Google Chrome, Casa", "Google Chrome, Trabajo (2)"]);
        assert_eq!(s.lines(&s.apps[0]), ("Google Chrome".into(), Some("Trabajo (1)".into())));
        assert_eq!(s.lines(&StartApp { account: None, ..s.apps[1].clone() }).1, None);
        let (work, home) = (&s.apps[0], &s.apps[1]);
        assert!(work.score(&wins[0]) > 0 && work.score(&wins[1]) == 0);
        assert!(home.score(&wins[1]) > 0 && home.score(&wins[0]) == 0);
        // Sin cuenta elegida sirve cualquiera, pero pierde contra quien sí la eligió.
        let any = StartApp { account: None, ..work.clone() };
        assert!(any.score(&wins[1]) > 0 && any.score(&wins[0]) < work.score(&wins[0]));
    }

    #[test]
    fn removed_programs_come_back_to_their_place() {
        let app = |id: u32| StartApp { id, name: id.to_string(), target: Target::Exe(id.to_string()), exe: String::new(), fixed: None, account: None, place: Place::default() };
        let names = |s: &Layout| s.apps.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        let mut s = Layout { apps: vec![app(1), app(2), app(3)], ..Default::default() };
        let gone = s.apps.remove(1);
        s.restore(vec![(1, gone)]);
        assert_eq!(names(&s), ["1", "2", "3"]);
        // Todos a la vez, con uno nuevo que ya ocupó un número.
        let all = std::mem::take(&mut s.apps).into_iter().enumerate().collect();
        s.apps.push(StartApp { name: "nuevo".into(), ..app(1) });
        s.restore(all);
        assert_eq!(names(&s), ["1", "2", "3", "nuevo"]);
        let mut ids: Vec<u32> = s.apps.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn there_is_always_one_active_layout_and_three_at_most() {
        let names = |s: &Setup| s.layouts().iter().map(|l| s.name(l)).collect::<Vec<_>>();
        let mut s = Setup::default();
        assert_eq!((names(&s), s.active.id), (vec!["Setup 1".to_string()], 0));
        assert!(s.add(" Trabajo ", vec![]) && s.add(&"x".repeat(60), vec![]) && !s.add("otro", vec![]));
        assert_eq!(names(&s), ["Setup 1".to_string(), "Trabajo".into(), "x".repeat(LAYOUT_NAME)]);
        assert!(s.activate(1) && !s.activate(1) && !s.activate(9));
        // Activar otro no cambia el orden, y el anterior sigue guardado.
        assert_eq!((s.active.name.as_str(), s.others.len(), names(&s)[1].as_str()), ("Trabajo", 2, "Trabajo"));
        s.remove(1);
        assert_eq!(s.layouts().len(), 3);
        s.remove(0);
        assert!(!s.full());
        // El nuevo ocupa el lugar que quedó libre.
        s.add("Nuevo", vec![]);
        assert_eq!(names(&s), ["Nuevo".to_string(), "Trabajo".into(), "x".repeat(LAYOUT_NAME)]);
    }

    #[test]
    fn the_old_standard_name_becomes_the_new_one() {
        let mut s = Setup::default();
        s.active.name = "Acomodo 1".into();
        assert!(s.add("Acomodo de casa", vec![]) && s.add("Acomodo 3", vec![]));
        s.tidy();
        let names = |s: &Setup| s.layouts().iter().map(|l| s.name(l)).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Setup 1", "Acomodo de casa", "Setup 3"]);
        // En los otros idiomas también, pero solo con su propio número.
        for (i, old) in ["Layout 1", "布局 2", "Disposition 3"].into_iter().enumerate() {
            s.layout_mut(i as u32).unwrap().name = old.into();
        }
        s.tidy();
        assert_eq!(names(&s), ["Setup 1", "Setup 2", "Setup 3"]);
        s.active.name = "Layout 2".into();
        s.tidy();
        assert_eq!(names(&s)[0], "Layout 2");
    }

    #[test]
    fn an_unnamed_layout_keeps_its_number_when_another_is_removed() {
        let mut s = Setup::default();
        assert!(s.add("", vec![]) && s.add("", vec![]));
        assert!(s.activate(2));
        s.remove(0);
        let names = |s: &Setup| s.layouts().iter().map(|l| s.name(l)).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Setup 2", "Setup 3"]);
        assert_eq!(s.next_layout(), 0);
        assert!(s.add("", vec![]));
        assert_eq!(names(&s), ["Setup 1", "Setup 2", "Setup 3"]);
    }

    #[test]
    fn a_file_from_a_single_layout_version_is_kept_and_a_strange_one_is_fixed() {
        let app = r#"{"id":1,"name":"a","target":{"Exe":"a"},"place":{"monitor":"m","base":[1,1],"at":{"x":0,"y":-5,"w":1,"h":1}}}"#;
        let old: Setup = serde_json::from_str(&format!(r#"{{"on":true,"apps":[{app}]}}"#)).unwrap();
        assert!(old.on && old.others.is_empty() && old.active.apps.len() == 1 && old.active.apps[0].place.at.y == -5);
        assert_eq!(serde_json::from_str::<Setup>(&serde_json::to_string(&old).unwrap()).unwrap(), old);
        let l = |id| Layout { id, ..Default::default() };
        let mut odd = Setup { others: vec![l(0), l(4), l(4), l(5)], ..Default::default() };
        odd.tidy();
        assert_eq!(odd.layouts().iter().map(|l| l.id).collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn moving_snaps_and_crosses_monitors() {
        let all = [wide(), tall()];
        let s = Area::new(100, 100, 800, 600);
        assert_eq!(drag(s, (-90, -85), [true; 4], &all, &[], 30), Area::new(0, 0, 800, 600));
        assert_eq!(drag(s, (300, 270), [true; 4], &all, &[], 30), Area::new(400, 370, 800, 600));
        // Pegada a otra ventana.
        assert_eq!(drag(s, (912, 200), [true; 4], &all, &[Area::new(0, 200, 1000, 500)], 30).x, 1000);
        // Al otro monitor, incluso si se suelta en el hueco de afuera.
        let r = drag(s, (6000, -9000), [true; 4], &all, &[], 30);
        assert_eq!((r.x, r.y), (6100, -1881));
        assert_eq!((r.w, r.h), (800, 600));
    }

    #[test]
    fn resizing_moves_only_the_dragged_side() {
        let all = [wide()];
        let s = Area::new(100, 100, 800, 600);
        let r = drag(s, (1650, 0), [false, false, true, false], &all, &[], 60);
        assert_eq!(r, Area::new(100, 100, 5120 / 2 - 100, 600));
        let r = drag(s, (5000, 5000), [true, true, false, false], &all, &[], 0);
        assert_eq!((r.w, r.h, r.right(), r.bottom()), (MIN.0, MIN.1, 900, 700));
        let r = drag(s, (9000, 9000), [false, false, true, true], &all, &[], 0);
        assert_eq!((r.right(), r.bottom()), (5120, 1392));
    }

    #[test]
    fn presets_fill_the_monitor() {
        for m in [wide(), tall()] {
            let p = presets(&m.work);
            assert_eq!(p.iter().skip(4).map(|x| i64::from(x.1.w) * i64::from(x.1.h)).sum::<i64>(), i64::from(m.work.w) * i64::from(m.work.h));
            assert_eq!(p[1].1.right(), m.work.right());
            assert_eq!(p[3].1.bottom(), m.work.bottom());
        }
    }
}
