//! Decisiones puras: nada aquí llama a Windows.
use crate::lang::{self, Lang};
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Dos accesorios idénticos comparten identidad. El segundo recibe un sufijo,
/// y así una copia de un teclado conocido también aparece como desconocida.
pub fn dedupe_keys(devices: &mut [Device]) {
    devices.sort_by(|a, b| (&a.key, &a.sys_id).cmp(&(&b.key, &b.sys_id)));
    let mut seen: HashMap<String, u32> = HashMap::new();
    for d in devices.iter_mut() {
        let n = seen.entry(d.key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            d.key = format!("{}#{}", d.key, n);
        }
    }
}

/// Orden inicial razonable: primero lo que se conecta a propósito.
pub fn rank(kind: Kind, conn: Conn) -> u8 {
    match (conn, kind) {
        (Conn::Virtual, _) => 4,
        (Conn::Internal, _) => 3,
        (_, Kind::MonitorAudio) => 2,
        (_, Kind::Speakers) => 1,
        _ => 0,
    }
}

/// Lo integrado en la PC, que es solo un respaldo.
const BUILT_IN: u8 = 3;

/// De lo que Windows ya recordaba, los audífonos, bocinas y micrófonos que se conectan a propósito van antes que los integrados.
fn over_built_in(kind: Kind, conn: Conn) -> bool {
    matches!(List::of(kind), Some(List::Output | List::Input)) && rank(kind, conn) <= 1
}

/// Agrega un accesorio nuevo según su tipo, sin quitarle el primer lugar al actual.
pub fn insert_new(list: &mut Vec<String>, key: &str, r: u8, rank_of: impl Fn(&str) -> u8) {
    if list.iter().any(|k| k == key) {
        return;
    }
    let at = list.iter().skip(1).position(|k| rank_of(k) > r).map_or(list.len(), |i| i + 1);
    list.insert(at, key.to_string());
}

/// Mueve `key` para que quede justo antes de `before`, o al final si es `None`.
pub fn move_to(list: &mut Vec<String>, key: &str, before: Option<&str>) {
    if before == Some(key) {
        return;
    }
    let Some(from) = list.iter().position(|k| k == key) else { return };
    let item = list.remove(from);
    let at = before.and_then(|b| list.iter().position(|k| k == b)).unwrap_or(list.len());
    list.insert(at, item);
}

/// La parte de la identidad que no cambia aunque Windows presente el accesorio de otra forma.
/// El audio termina en su tipo de conector. Un monitor cambia de código según la entrada, pero no de nombre.
pub fn base(key: &str) -> &str {
    let key = key.split_once('#').map_or(key, |k| k.0);
    if key.starts_with("out:") || key.starts_with("in:") {
        key.rsplit_once(':').map_or(key, |k| k.0)
    } else if key.starts_with("disp:") {
        key.match_indices(':').nth(1).map_or(key, |(i, _)| &key[i + 1..])
    } else {
        key
    }
}

/// Agrega a las listas lo que Windows recuerda y la app no conoce: al final, o antes del audio integrado.
/// Devuelve cuántos fueron.
pub fn add_past(cfg: &mut Config, mut past: Vec<Past>) -> usize {
    past.sort_by_key(|p| std::cmp::Reverse(p.seen));
    let mut added = 0;
    for p in past {
        let key = &p.device.key;
        if cfg.devices.keys().any(|k| base(k) == base(key)) {
            continue;
        }
        if let Some(l) = List::of(p.device.kind) {
            let built_in = |k: &String| cfg.devices.get(k).is_some_and(|s| rank(s.kind, s.conn) == BUILT_IN);
            let at = cfg.list(l).iter().position(built_in).filter(|_| over_built_in(p.device.kind, p.device.conn));
            let list = cfg.list_mut(l);
            list.insert(at.unwrap_or(list.len()), key.clone());
        }
        cfg.devices.insert(key.clone(), Saved { past: true, seen: p.seen, ..Saved::new(&p.device) });
        added += 1;
    }
    added
}

/// Al conectarse, un accesorio recordado puede llegar con otra terminación: hereda su lugar y sus ajustes.
pub fn adopt_past(cfg: &mut Config, devices: &[Device]) {
    for d in devices {
        if cfg.devices.contains_key(&d.key) {
            continue;
        }
        let old = cfg.devices.iter().find(|(k, s)| s.past && List::of(s.kind) == List::of(d.kind) && base(k) == base(&d.key)).map(|(k, _)| k.clone());
        if let Some(old) = old
            && let Some(s) = cfg.devices.remove(&old)
        {
            cfg.devices.insert(d.key.clone(), s);
            if let Some(l) = List::of(d.kind)
                && let Some(k) = cfg.list_mut(l).iter_mut().find(|k| **k == old)
            {
                *k = d.key.clone();
            }
            cfg.rekey(&old, &d.key);
        }
    }
}

/// Deja cada modo una vez, del más grande al más chico y de la frecuencia más alta a la más baja.
pub fn tidy_modes(mut all: Vec<Screen>) -> Vec<Screen> {
    all.sort_by_key(|m| (std::cmp::Reverse(u64::from(m.w) * u64::from(m.h)), std::cmp::Reverse(m.w), std::cmp::Reverse(m.hz)));
    all.dedup();
    all
}

/// Lo que el monitor acepta para llegar a `want`: el mismo tamaño, con la frecuencia más cercana.
/// Con otro cable o en otra entrada puede no ofrecer la misma. Si no ofrece ese tamaño, nada.
pub fn nearest(modes: &[Screen], want: Screen) -> Option<Screen> {
    let same = modes.iter().filter(|m| (m.w, m.h) == (want.w, want.h));
    same.min_by_key(|m| m.hz.abs_diff(want.hz)).map(|m| Screen { turn: want.turn, ..*m })
}

/// Quita un accesorio de la app.
pub fn forget(cfg: &mut Config, key: &str) {
    if let Some(l) = cfg.devices.get(key).and_then(|s| List::of(s.kind)) {
        cfg.list_mut(l).retain(|k| k != key);
    }
    cfg.devices.remove(key);
    cfg.trusted.remove(key);
}

/// Dirección Bluetooth dentro de una clave: "out:bt:0F1E2D3C4B5A:1".
pub fn bt_address(key: &str) -> Option<&str> {
    let mac = key.split_once(":bt:")?.1.get(..12)?;
    mac.chars().all(|c| c.is_ascii_hexdigit()).then_some(mac)
}

/// Nombre del monitor dentro de los datos que él mismo reporta.
pub fn edid_name(edid: &[u8]) -> Option<String> {
    let block = [54, 72, 90, 108].iter().filter_map(|i| edid.get(*i..i + 18)).find(|b| b[..5] == [0, 0, 0, 0xFC, 0])?;
    let text: String = block[5..].iter().take_while(|c| **c != b'\n' && **c != 0).map(|c| *c as char).collect();
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// "SAM7454" → "2d4c7454", como lo entrega Windows para un monitor conectado.
pub fn edid_code(id: &str) -> Option<String> {
    let (maker, product) = (id.get(..3)?, id.get(3..7)?);
    if !maker.bytes().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let packed = maker.bytes().fold(0u16, |n, c| (n << 5) | u16::from(c - b'A' + 1));
    Some(format!("{:04x}{:04x}", packed.swap_bytes(), u16::from_str_radix(product, 16).ok()?))
}

/// Sigue una lista de prioridad y distingue lo que hizo la app de lo que hizo el usuario.
#[derive(Default, Debug)]
pub struct Tracker {
    active: BTreeSet<String>,
    expected: Option<String>,
    manual: bool,
    /// Lo que eligió a mano, para regresar a él si Windows lo cambia al conectar algo.
    chosen: Option<String>,
}

impl Tracker {
    /// El usuario cambió la lista: se vuelve a aplicar desde cero.
    pub fn reset(&mut self) {
        self.expected = None;
        self.manual = false;
        self.chosen = None;
    }

    /// El usuario lo eligió desde la app.
    pub fn choose(&mut self, key: &str) {
        self.manual = true;
        self.chosen = Some(key.to_string());
    }

    pub fn manual(&self) -> bool {
        self.manual
    }

    /// Devuelve qué dispositivo hay que activar, si hace falta.
    /// `grace`: acaba de conectarse algo, así que un cambio ajeno lo hizo Windows.
    pub fn step(
        &mut self,
        connected: &BTreeSet<String>,
        current: Option<&str>,
        order: &[String],
        auto: bool,
        grace: bool,
    ) -> Option<String> {
        let active: BTreeSet<String> = order.iter().filter(|k| connected.contains(*k)).cloned().collect();
        let first = order.iter().find(|k| active.contains(*k));
        if self.chosen.as_ref().is_some_and(|c| !connected.contains(c)) {
            self.reset();
        }
        if active != self.active {
            // Lo elegido a mano dura mientras siga conectado y no llegue otro que vaya primero.
            // Puede no estar en la lista: los virtuales se ocultan, y también se respetan.
            let arrived = first.is_some_and(|k| !self.active.contains(k));
            if self.chosen.is_none() || arrived {
                self.reset();
            }
            self.active = active;
        }
        if !auto {
            self.reset();
            return None;
        }
        let want = first.cloned()?;
        // Volver al primero de la lista termina la elección a mano, sin importar desde dónde se hizo.
        if current == Some(want.as_str()) {
            self.reset();
            self.expected = Some(want);
            return None;
        }
        if self.manual {
            if grace && self.chosen.is_some() && self.chosen.as_deref() != current {
                return self.chosen.clone();
            }
            self.chosen = current.map(str::to_string);
            return None;
        }
        if self.expected.as_ref() == Some(&want) && !grace {
            self.manual = true;
            self.chosen = current.map(str::to_string);
            return None;
        }
        self.expected = Some(want.clone());
        Some(want)
    }
}

/// La versión al final del nombre que da Windows: "Intel Driver Update (24.90.0.3)".
pub fn title_version(title: &str) -> &str {
    let v = title.trim_end().strip_suffix(')').and_then(|t| t.rsplit_once('(')).map_or("", |(_, v)| v);
    if parts(v).is_some() { v } else { "" }
}

/// Qué hacer al abrir una copia de la app cuando ya hay otra en la PC.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Update,
    /// La que ya está es más nueva.
    Older,
    /// La que ya está es esta misma versión.
    Same,
}

pub fn update_step(mine: [u16; 3], installed: [u16; 3]) -> Step {
    match mine.cmp(&installed) {
        std::cmp::Ordering::Greater => Step::Update,
        std::cmp::Ordering::Less => Step::Older,
        std::cmp::Ordering::Equal => Step::Same,
    }
}

fn parts(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// Windows a veces vuelve a ofrecer la versión instalada con otra fecha.
/// Si alguna no se puede leer, se muestra en lugar de esconderla.
pub fn newer(offered: &str, now: &str) -> bool {
    match (parts(offered), parts(now)) {
        (Some(a), Some(b)) => a > b,
        _ => true,
    }
}

/// ¿Cambió el driver respecto a lo guardado? Un dato que falta no cuenta como cambio.
pub fn driver_changed(old: Option<&Driver>, new: Option<&Driver>) -> bool {
    match (old, new) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

/// "3- Arctis Nova Pro" → "Arctis Nova Pro": Windows numera al cambiar de puerto.
pub fn strip_counter(name: &str) -> &str {
    let t = name.trim();
    match t.split_once("- ") {
        Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest.trim(),
        _ => t,
    }
}

/// Texto que va después de una marca como `VID_` en un identificador de Windows.
pub fn field(id: &str, tag: &str, len: usize) -> Option<String> {
    let up = id.to_ascii_uppercase();
    let at = up.find(tag)? + tag.len();
    up.get(at..at + len).map(|s| s.to_string())
}

/// Identidad del aparato físico a partir de su identificador de Windows.
/// Usa el número de serie si es real; los que genera Windows contienen `&`.
pub fn physical_key(instance: &str) -> String {
    let up = instance.to_ascii_uppercase();
    if up.starts_with("BTH")
        && let Some(mac) = field(&up, "DEV_", 12).filter(|m| m.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return format!("bt:{mac}");
    }
    if let (Some(v), Some(p)) = (field(&up, "VID_", 4), field(&up, "PID_", 4)) {
        let serial = up.rsplit('\\').next().unwrap_or("");
        return if serial.contains('&') || serial.is_empty() {
            format!("usb:{v}:{p}")
        } else {
            format!("usb:{v}:{p}:{serial}")
        };
    }
    let mut parts = up.split('\\');
    format!("{}:{}", parts.next().unwrap_or(""), parts.next().unwrap_or("")).to_ascii_lowercase()
}

pub fn vendor(id: &str) -> Option<&'static str> {
    Some(match field(id, "VID_", 4)?.as_str() {
        "046D" => "Logitech",
        "1038" => "SteelSeries",
        "1532" => "Razer",
        "045E" => "Microsoft",
        "1B1C" => "Corsair",
        "0951" => "HyperX",
        "03F0" => "HP",
        "413C" => "Dell",
        "17EF" => "Lenovo",
        "05AC" => "Apple",
        "3434" => "Keychron",
        "0B05" => "ASUS",
        "054C" => "Sony",
        "1E7D" => "Roccat",
        "3710" => "Pulsar",
        "373B" => "ATK",
        "0D8C" => "C-Media",
        "0BDA" => "Realtek",
        _ => return None,
    })
}

/// Receptores conocidos; Windows no distingue un receptor de un cable USB.
pub fn is_receiver(id: &str, name: &str) -> bool {
    let n = name.to_lowercase();
    if ["receiver", "receptor", "empfänger", "récepteur", "接收器", "dongle", "wireless", "2.4g", "lightspeed", "hyperspeed"].iter().any(|w| n.contains(w)) {
        return true;
    }
    let (Some(v), Some(p)) = (field(id, "VID_", 4), field(id, "PID_", 4)) else { return false };
    // Logitech reserva C5xx para receptores (Unifying, Bolt, Lightspeed, Nano).
    (v == "046D" && p.starts_with("C5")) || (v == "1532" && p == "00AB") || (v == "1038" && matches!(p.as_str(), "12E0" | "12E5" | "2202" | "2206"))
}

/// Días desde 1970 → AAAA-MM-DD.
pub fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Tiempo de Windows (100 ns desde 1601) → segundos desde 1970.
pub fn filetime_secs(ft: u64) -> u64 {
    (ft / 10_000_000).saturating_sub(11_644_473_600)
}

/// Resultado de comparar lo conectado con lo guardado.
#[derive(Default, Debug)]
pub struct Findings {
    pub events: Vec<Event>,
    pub dirty: bool,
    /// Bocinas, audífonos y micrófonos que la app no conocía.
    pub added: Vec<String>,
}

/// Aparato físico detrás de una clave: "kbd:usb:1:2" → "usb:1:2".
fn physical(key: &str) -> &str {
    key.split_once(':').map_or(key, |k| k.1)
}

/// Dos dispositivos de audio que son el mismo aparato.
pub fn same_device(a: &str, b: &str) -> bool {
    physical(base(a)) == physical(base(b))
}

/// Un aviso por aparato: unos audífonos con micrófono son dos dispositivos para Windows.
/// `applying`: la app está aplicando las listas, así que puede prometer que nada cambió.
pub fn announce(cfg: &Config, devices: &[Device], added: &[String], applying: bool, ts: u64) -> Vec<Event> {
    let mut found: BTreeMap<&str, Vec<&Device>> = BTreeMap::new();
    for d in devices.iter().filter(|d| added.contains(&d.key)) {
        // En el jack, Windows no dice que la salida y el micrófono son del mismo aparato.
        let which = if d.conn == Conn::Jack { "jack" } else { physical(base(&d.key)) };
        found.entry(which).or_default().push(d);
    }
    // Lo que ya estaba conectado y sirve para lo mismo.
    let others = |d: &Device| devices.iter().filter(|o| List::of(o.kind) == List::of(d.kind) && !added.contains(&o.key)).collect::<Vec<_>>();
    let listed = |o: &&Device| List::of(o.kind).is_some_and(|l| cfg.list(l).contains(&o.key));
    let mut events = vec![];
    for mut ds in found.into_values() {
        ds.sort_by_key(|d| List::of(d.kind) != Some(List::Output));
        let mut kinds: Vec<String> = ds.iter().map(|d| d.kind.label()).map(|k| if lang::now() == Lang::De { k.into() } else { k.to_lowercase() }).collect();
        kinds.dedup();
        let mut what = kinds.join(t!(" y "));
        if let Some(first) = what.chars().next() {
            what.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        let result = if applying && ds.iter().all(|d| others(d).iter().any(listed)) {
            t!("Quedó al final de tu lista, sin cambiar lo que usas.")
        } else if applying && ds.iter().all(|d| others(d).is_empty()) {
            t!("Ya está en uso, porque no hay otro conectado.")
        } else {
            t!("Quedó al final de tu lista.")
        };
        events.push(Event {
            ts,
            kind: EventKind::NewDevice,
            title: t!("Nuevo: {0}", ds[0].name),
            detail: t!("{0} por {1}. {2}", what, ds[0].conn.label(), result),
            key: Some(ds[0].key.clone()),
            resolved: true,
        });
    }
    events
}

/// Registra accesorios nuevos, detecta cambios de driver y teclados o mouse desconocidos.
/// `fresh`: claves que acaban de aparecer. `current`: dispositivos en uso.
pub fn review(cfg: &mut Config, devices: &[Device], fresh: &BTreeSet<String>, current: &[Option<String>], first_run: bool, ts: u64) -> Findings {
    let mut f = Findings::default();
    adopt_past(cfg, devices);
    let is_current = |k: &str| current.iter().flatten().any(|c| c == k);

    // Lo que ya se usa va primero, para no cambiar nada al estrenar la app.
    let mut order: Vec<&Device> = devices.iter().collect();
    order.sort_by_key(|d| (!(first_run && is_current(&d.key)), rank(d.kind, d.conn)));

    for d in order {
        let known = cfg.devices.contains_key(&d.key);
        let wanted = d.conn != Conn::Virtual || cfg.show_virtual || (first_run && is_current(&d.key));
        if let Some(l) = List::of(d.kind)
            && wanted
            && !cfg.list(l).contains(&d.key)
        {
            if !first_run && matches!(l, List::Output | List::Input) {
                // Al final: conectar algo nuevo no cambia por dónde se escucha ni se habla.
                cfg.list_mut(l).push(d.key.clone());
                if !known {
                    f.added.push(d.key.clone());
                }
            } else {
                let ranks: BTreeMap<String, u8> = cfg.devices.iter().map(|(k, s)| (k.clone(), rank(s.kind, s.conn))).collect();
                insert_new(cfg.list_mut(l), &d.key, rank(d.kind, d.conn), |k| ranks.get(k).copied().unwrap_or(0));
            }
            f.dirty = true;
        }
        match cfg.devices.get_mut(&d.key) {
            Some(s) => {
                if s.name != d.name || s.conn != d.conn || s.kind != d.kind {
                    (s.name, s.conn, s.kind) = (d.name.clone(), d.conn, d.kind);
                    f.dirty = true;
                }
                if s.past || s.seen.is_some() {
                    (s.past, s.seen) = (false, None);
                    f.dirty = true;
                }
            }
            None => {
                cfg.devices.insert(
                    d.key.clone(),
                    Saved::new(d),
                );
                f.dirty = true;
            }
        }
    }

    // Un mismo driver suele servir a varios accesorios: un solo aviso por cambio.
    let mut changes: BTreeMap<(String, String, String, bool), Vec<String>> = BTreeMap::new();
    for d in devices {
        let Some(s) = cfg.devices.get_mut(&d.key) else { continue };
        if driver_changed(s.driver.as_ref(), d.driver.as_ref())
            && let (Some(a), Some(b)) = (&s.driver, &d.driver)
        {
            // Windows renueva sus propios drivers cada mes; eso se anota sin alarmar.
            let routine = a.provider == "Microsoft" && b.provider == "Microsoft" && a.inf == b.inf;
            let side = |d: &Driver| format!("{} ({})", d.version, d.provider);
            changes.entry((side(a), side(b), b.inf.clone(), routine)).or_default().push(s.title().to_string());
        }
        if d.driver.is_some() && s.driver != d.driver {
            s.driver = d.driver.clone();
            f.dirty = true;
        }
    }
    for ((a, b, inf, routine), mut names) in changes {
        names.dedup();
        f.events.push(Event {
            ts,
            kind: EventKind::DriverChanged,
            title: if routine { t!("Windows actualizó un driver suyo").into() } else { t!("Cambió el driver de {0}", names[0]) },
            detail: t!("{0}: de {1} a {2}, archivo {3}.", names.join(", "), a, b, inf),
            key: None,
            resolved: routine,
        });
    }

    // Un aparato puede presentarse como teclado y mouse a la vez: también un solo aviso.
    let mut unknown: BTreeMap<&str, Vec<&Device>> = BTreeMap::new();
    for d in devices.iter().filter(|d| matches!(d.kind, Kind::Keyboard | Kind::Mouse)) {
        if first_run {
            f.dirty |= cfg.trusted.insert(d.key.clone());
        } else if !cfg.trusted.contains(&d.key) && fresh.contains(&d.key) {
            unknown.entry(physical(&d.key)).or_default().push(d);
        }
    }
    for (phys, ds) in unknown {
        let kbd = ds.iter().any(|d| d.kind == Kind::Keyboard);
        let what = match (kbd, ds.len() > 1) {
            (true, true) => t!("Teclado y mouse desconocidos"),
            (true, false) => t!("Teclado desconocido"),
            _ => t!("Mouse desconocido"),
        };
        f.events.push(Event {
            ts,
            kind: EventKind::UnknownInput,
            title: format!("{what}: {}", ds[0].name),
            detail: t!("Se conectó por {0}. Si no lo conectaste tú, desconéctalo.", ds[0].conn.label()),
            key: Some(phys.to_string()),
            resolved: false,
        });
    }
    f
}

/// Quita de las listas los dispositivos virtuales que no se están usando.
pub fn drop_virtual(cfg: &mut Config, current: &[Option<String>]) {
    let keep = |cfg: &Config, k: &String| {
        cfg.devices.get(k).is_none_or(|s| s.conn != Conn::Virtual) || current.iter().flatten().any(|c| c == k)
    };
    for l in [List::Output, List::Input] {
        let list: Vec<String> = cfg.list(l).iter().filter(|k| keep(cfg, k)).cloned().collect();
        *cfg.list_mut(l) = list;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(k: &[&str]) -> BTreeSet<String> {
        k.iter().map(|s| s.to_string()).collect()
    }
    fn order(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| s.to_string()).collect()
    }
    fn dev(key: &str, sys: &str) -> Device {
        Device {
            key: key.into(),
            sys_id: sys.into(),
            name: String::new(),
            kind: Kind::Keyboard,
            conn: Conn::Usb,
            detail: String::new(),
            battery: None,
            driver: None,
            hw_ids: vec![],
        }
    }

    #[test]
    fn only_newer_drivers_are_offered() {
        assert_eq!(title_version("Intel Corporation Bluetooth Driver Update (24.90.0.3)"), "24.90.0.3");
        assert_eq!(title_version("Realtek (R) Audio"), "");
        assert_eq!(title_version("Audio (Realtek)"), "");
        assert!(newer("24.90.0.3", "24.80.0.2"));
        assert!(newer("10.0", "9.9"));
        assert!(!newer("1.3.3.0", "1.3.3.0"));
        assert!(!newer("1.3.3.0", "1.3.4.0"));
        assert!(newer("", "1.0") && newer("1.0", "beta"));
    }

    #[test]
    fn an_older_download_never_replaces_a_newer_one() {
        assert_eq!(update_step([0, 3, 0], [0, 2, 0]), Step::Update);
        assert_eq!(update_step([0, 10, 0], [0, 9, 9]), Step::Update);
        assert_eq!(update_step([0, 2, 0], [0, 3, 0]), Step::Older);
        assert_eq!(update_step([1, 0, 0], [1, 0, 0]), Step::Same);
    }

    #[test]
    fn picks_first_connected() {
        let mut t = Tracker::default();
        assert_eq!(t.step(&set(&["b", "c"]), Some("c"), &order(&["a", "b", "c"]), true, false), Some("b".into()));
        assert_eq!(t.step(&set(&["b", "c"]), Some("b"), &order(&["a", "b", "c"]), true, false), None);
        assert_eq!(t.step(&set(&["a", "b", "c"]), Some("b"), &order(&["a", "b", "c"]), true, true), Some("a".into()));
    }

    #[test]
    fn a_manual_choice_survives_other_devices() {
        let mut t = Tracker::default();
        let o = order(&["a", "b"]);
        t.step(&set(&["a", "b"]), Some("a"), &o, true, false);
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, false), None);
        assert!(t.manual());
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, false), None);
        // Llega uno nuevo, al final de la lista, y Windows se pasa a él: se regresa a lo elegido.
        let (o, on) = (order(&["a", "b", "c"]), set(&["a", "b", "c"]));
        assert_eq!(t.step(&on, Some("c"), &o, true, true), Some("b".into()));
        assert_eq!(t.step(&on, Some("b"), &o, true, true), None);
        // Tampoco cambia al desconectar otro. Al volver el primero, sí.
        assert_eq!(t.step(&set(&["b", "c"]), Some("b"), &order(&["a", "c", "b"]), true, true), None);
        assert!(t.manual());
        assert_eq!(t.step(&on, Some("b"), &o, true, true), Some("a".into()));
        assert!(!t.manual());
    }

    #[test]
    fn a_hidden_virtual_device_chosen_by_hand_is_kept() {
        let mut t = Tracker::default();
        t.step(&set(&["a", "sonar"]), Some("a"), &order(&["a"]), true, true);
        assert_eq!(t.step(&set(&["a", "sonar"]), Some("sonar"), &order(&["a"]), true, false), None);
        // Se conecta uno nuevo y Windows se pasa a él.
        let on = set(&["a", "sonar", "n"]);
        assert_eq!(t.step(&on, Some("n"), &order(&["a", "n"]), true, true), Some("sonar".into()));
        assert_eq!(t.step(&on, Some("sonar"), &order(&["a", "n"]), true, true), None);
        assert_eq!(t.step(&set(&["a", "n"]), Some("n"), &order(&["a", "n"]), true, true), Some("a".into()));
    }

    #[test]
    fn a_manual_choice_ends_when_it_is_disconnected() {
        let mut t = Tracker::default();
        let o = order(&["a", "b", "c"]);
        t.step(&set(&["a", "b", "c"]), Some("a"), &o, true, true);
        // Elegido desde la app justo después de conectarlo.
        t.choose("c");
        assert_eq!(t.step(&set(&["a", "b", "c"]), Some("c"), &o, true, true), None);
        assert!(t.manual());
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, true), Some("a".into()));
        assert!(!t.manual());
    }

    #[test]
    fn going_back_to_the_first_one_ends_the_manual_choice() {
        let mut t = Tracker::default();
        let (on, o) = (set(&["a", "b"]), order(&["a", "b"]));
        t.step(&on, Some("a"), &o, true, false);
        t.step(&on, Some("b"), &o, true, false);
        assert!(t.manual());
        assert_eq!(t.step(&on, Some("a"), &o, true, false), None);
        assert!(!t.manual());
        // Y otra elección a mano se vuelve a respetar.
        assert_eq!(t.step(&on, Some("b"), &o, true, false), None);
        assert!(t.manual());
    }

    #[test]
    fn corrects_windows_after_a_connection() {
        let mut t = Tracker::default();
        let o = order(&["a", "b"]);
        assert_eq!(t.step(&set(&["a", "b"]), Some("a"), &o, true, true), None);
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, true), Some("a".into()));
        assert!(!t.manual());
    }

    #[test]
    fn a_refused_change_does_not_loop() {
        let mut t = Tracker::default();
        let o = order(&["a", "b"]);
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, false), Some("a".into()));
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, false), None);
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &o, true, false), None);
    }

    #[test]
    fn paused_never_acts_and_empty_is_safe() {
        let mut t = Tracker::default();
        assert_eq!(t.step(&set(&["a", "b"]), Some("b"), &order(&["a", "b"]), false, true), None);
        assert_eq!(t.step(&set(&[]), None, &order(&["a"]), true, true), None);
        assert_eq!(t.step(&set(&["x"]), Some("x"), &order(&["a"]), true, true), None);
    }

    #[test]
    fn new_device_never_takes_first_place() {
        let ranks = |k: &str| if k.starts_with('v') { 4 } else if k.starts_with('h') { 0 } else { 2 };
        let mut l = order(&["v1"]);
        insert_new(&mut l, "h1", 0, ranks);
        insert_new(&mut l, "m1", 2, ranks);
        insert_new(&mut l, "h2", 0, ranks);
        insert_new(&mut l, "h2", 0, ranks);
        assert_eq!(l, order(&["v1", "h1", "h2", "m1"]));
    }

    #[test]
    fn reorders() {
        let mut l = order(&["a", "b", "c"]);
        move_to(&mut l, "c", Some("a"));
        assert_eq!(l, order(&["c", "a", "b"]));
        move_to(&mut l, "c", None);
        assert_eq!(l, order(&["a", "b", "c"]));
        move_to(&mut l, "b", Some("b"));
        assert_eq!(l, order(&["a", "b", "c"]));
    }

    #[test]
    fn a_clone_of_a_known_keyboard_gets_its_own_key() {
        let mut d = vec![dev("k", "2"), dev("k", "1"), dev("z", "0")];
        dedupe_keys(&mut d);
        assert_eq!(d.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["k", "k#2", "z"]);
        assert_eq!(d[0].sys_id, "1");
    }

    #[test]
    fn identity_survives_a_port_change() {
        assert_eq!(physical_key(r"USB\VID_1038&PID_12E0\5&1a2b3c4d&0&9"), physical_key(r"USB\VID_1038&PID_12E0\5&1a2b3c4d&0&2"));
        assert_eq!(physical_key(r"USB\VID_046D&PID_085C\00C0FFEE"), "usb:046D:085C:00C0FFEE");
        assert_eq!(physical_key(r"BTHENUM\DEV_0A1B2C3D4E5F\7&1234567&4&BLUETOOTHDEVICE_0A1B2C3D4E5F"), "bt:0A1B2C3D4E5F");
        assert_eq!(physical_key(r"BTHLE\DEV_0A1B2C3D4E5F\7&2345678A&0&0A1B2C3D4E5F"), "bt:0A1B2C3D4E5F");
        assert_eq!(physical_key(r"HDAUDIO\FUNC_01&VEN_10DE\5&322"), "hdaudio:func_01&ven_10de");
    }

    #[test]
    fn names_receivers_and_dates() {
        assert_eq!(strip_counter("3- Arctis Nova Pro Wireless"), "Arctis Nova Pro Wireless");
        assert_eq!(strip_counter("JBL Boombox 2"), "JBL Boombox 2");
        assert_eq!(strip_counter("Sonar - Chat"), "Sonar - Chat");
        assert!(is_receiver(r"USB\VID_046D&PID_C548\5&1", "USB Receiver"));
        assert!(!is_receiver(r"USB\VID_046D&PID_085C\1", "C922 Pro Stream Webcam"));
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(19_782), "2024-02-29");
        assert_eq!(filetime_secs(116_444_736_000_000_000), 0);
    }

    #[test]
    fn driver_change_needs_both_sides() {
        let a = Driver { version: "1".into(), ..Default::default() };
        let b = Driver { version: "2".into(), ..Default::default() };
        assert!(driver_changed(Some(&a), Some(&b)));
        assert!(!driver_changed(Some(&a), Some(&a)));
        assert!(!driver_changed(None, Some(&b)));
        assert!(!driver_changed(Some(&a), None));
    }

    fn past(key: &str, kind: Kind, seen: u64) -> Past {
        Past { device: Device { kind, ..dev(key, key) }, seen: Some(seen) }
    }

    #[test]
    fn remembered_devices_go_last_and_never_repeat() {
        let mut c = Config { output: order(&["out:bt:AABBCCDDEEFF:3"]), ..Default::default() };
        c.devices.insert("out:bt:AABBCCDDEEFF:3".into(), Saved::new(&dev("out:bt:AABBCCDDEEFF:3", "")));
        let found = vec![
            past("out:usb:1:2:3", Kind::Headphones, 10),
            past("out:bt:AABBCCDDEEFF:5", Kind::Headphones, 99),
            past("out:usb:9:9:3", Kind::Headphones, 20),
            past("cam:usb:7:7", Kind::Webcam, 5),
        ];
        assert_eq!(add_past(&mut c, found.clone()), 3);
        assert_eq!(c.output, ["out:bt:AABBCCDDEEFF:3", "out:usb:9:9:3", "out:usb:1:2:3"]);
        assert!(c.devices["cam:usb:7:7"].past && c.devices["out:usb:9:9:3"].seen == Some(20));
        assert_eq!(add_past(&mut c, found), 0);
    }

    #[test]
    fn a_remembered_device_keeps_its_place_and_settings_when_it_returns() {
        let mut c = Config::default();
        add_past(&mut c, vec![past("out:usb:1:2:5", Kind::Headphones, 2), past("out:usb:8:8:3", Kind::Headphones, 1)]);
        c.devices.get_mut("out:usb:1:2:5").unwrap().volume = Some(30);
        adopt_past(&mut c, &[Device { kind: Kind::Headphones, ..dev("out:usb:1:2:3", "x") }]);
        assert_eq!(c.output, ["out:usb:1:2:3", "out:usb:8:8:3"]);
        assert_eq!(c.devices["out:usb:1:2:3"].volume, Some(30));
        assert!(!c.devices.contains_key("out:usb:1:2:5"));
        forget(&mut c, "out:usb:1:2:3");
        assert_eq!(c.output, ["out:usb:8:8:3"]);
    }

    #[test]
    fn reads_bluetooth_address_and_monitor_identity() {
        assert_eq!(bt_address("out:bt:0F1E2D3C4B5A:3"), Some("0F1E2D3C4B5A"));
        assert_eq!(bt_address("kbd:bt:0F1E2D3C4B5A"), Some("0F1E2D3C4B5A"));
        assert_eq!(bt_address("out:bt:audífonos viejos:3"), None);
        assert_eq!(bt_address("out:usb:1532:00AA:3"), None);
        assert_eq!(edid_code("SAM7454").as_deref(), Some("2d4c7454"));
        assert_eq!(edid_code("Default_Monitor"), None);
        assert_eq!(base("disp:2d4c7463:odyssey g93sc"), base("disp:2d4c7454:odyssey g93sc"));
        assert_ne!(base("disp:2d4c7463:odyssey g93sc"), base("disp:2d4c7463:odyssey g70b"));
        let mut edid = vec![0u8; 128];
        edid[72..77].copy_from_slice(&[0, 0, 0, 0xFC, 0]);
        edid[77..90].copy_from_slice(b"Odyssey G70B\n");
        assert_eq!(edid_name(&edid).as_deref(), Some("Odyssey G70B"));
        assert_eq!(edid_name(&[0; 40]), None);
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn a_monitor_offers_each_mode_once_and_the_biggest_first() {
        let m = |w, h, hz| Screen { w, h, hz, turn: 0 };
        let modes = tidy_modes(vec![m(1920, 1080, 60), m(3840, 2160, 60), m(3840, 2160, 240), m(1920, 1080, 60), m(2560, 1440, 120)]);
        assert_eq!(modes, vec![m(3840, 2160, 240), m(3840, 2160, 60), m(2560, 1440, 120), m(1920, 1080, 60)]);
        // Lo fijado se respeta con su giro; con otro cable puede tocar otra frecuencia.
        let tall = Screen { turn: 1, ..m(3840, 2160, 240) };
        assert_eq!(nearest(&modes, tall), Some(tall));
        assert_eq!(nearest(&modes, Screen { hz: 200, ..tall }), Some(tall));
        assert_eq!(nearest(&modes, m(2560, 1440, 60)), Some(m(2560, 1440, 120)));
        // Un tamaño que no ofrece no se cambia por otro.
        assert_eq!(nearest(&modes, m(5120, 1440, 240)), None);
    }

    fn dev(key: &str, kind: Kind, conn: Conn) -> Device {
        Device {
            key: key.into(),
            sys_id: key.into(),
            name: key.into(),
            kind,
            conn,
            detail: String::new(),
            battery: None,
            driver: Some(Driver { version: "1".into(), date: "2026-01-01".into(), provider: "Marca".into(), inf: "a.inf".into() }),
            hw_ids: vec![],
        }
    }
    fn all(d: &[Device]) -> BTreeSet<String> {
        d.iter().map(|d| d.key.clone()).collect()
    }
    fn base() -> Vec<Device> {
        vec![
            dev("out:auricular", Kind::Headphones, Conn::Usb),
            dev("out:tele", Kind::MonitorAudio, Conn::Hdmi),
            dev("out:virtual", Kind::Headphones, Conn::Virtual),
            dev("kbd:usb:1", Kind::Keyboard, Conn::Usb),
        ]
    }

    #[test]
    fn first_run_changes_nothing_and_trusts_what_is_there() {
        let mut c = Config::default();
        let d = base();
        let f = review(&mut c, &d, &all(&d), &[Some("out:tele".into()), None, None], true, 1);
        assert!(f.events.is_empty() && f.dirty);
        assert_eq!(c.output, ["out:tele", "out:auricular"]);
        assert!(c.trusted.contains("kbd:usb:1"));
        assert!(!review(&mut c, &d, &all(&d), &[], false, 2).dirty);
    }

    #[test]
    fn unknown_keyboard_and_mouse_make_one_alert() {
        let mut c = Config::default();
        let mut d = base();
        review(&mut c, &d, &all(&d), &[], true, 1);
        d.push(dev("kbd:usb:9", Kind::Keyboard, Conn::Usb));
        d.push(dev("mouse:usb:9", Kind::Mouse, Conn::Usb));
        let fresh = BTreeSet::from(["kbd:usb:9".to_string(), "mouse:usb:9".to_string()]);
        let f = review(&mut c, &d, &fresh, &[], false, 2);
        assert_eq!(f.events.len(), 1);
        assert_eq!(f.events[0].kind, EventKind::UnknownInput);
        assert_eq!(f.events[0].key.as_deref(), Some("usb:9"));
        assert!(!f.events[0].resolved);
        // Sigue conectado: no se repite. Al reconectarlo sin reconocerlo, sí.
        assert!(review(&mut c, &d, &BTreeSet::new(), &[], false, 3).events.is_empty());
        assert_eq!(review(&mut c, &d, &fresh, &[], false, 4).events.len(), 1);
    }

    #[test]
    fn known_mouse_that_also_becomes_a_keyboard_is_reported() {
        let mut c = Config::default();
        let mut d = vec![dev("mouse:usb:5", Kind::Mouse, Conn::Usb)];
        review(&mut c, &d, &all(&d), &[], true, 1);
        d.push(dev("kbd:usb:5", Kind::Keyboard, Conn::Usb));
        let f = review(&mut c, &d, &all(&d), &[], false, 2);
        assert_eq!(f.events.len(), 1);
        assert!(f.events[0].title.starts_with("Teclado desconocido"));
    }

    #[test]
    fn driver_change_is_reported_once_and_windows_routine_is_quiet() {
        let mut c = Config::default();
        let mut d = base();
        review(&mut c, &d, &all(&d), &[], true, 1);
        d[0].driver.as_mut().unwrap().version = "2".into();
        let f = review(&mut c, &d, &BTreeSet::new(), &[], false, 2);
        assert_eq!((f.events.len(), f.events[0].kind, f.events[0].resolved), (1, EventKind::DriverChanged, false));
        assert!(review(&mut c, &d, &BTreeSet::new(), &[], false, 3).events.is_empty());

        for x in d.iter_mut() {
            x.driver.as_mut().unwrap().provider = "Microsoft".into();
        }
        review(&mut c, &d, &BTreeSet::new(), &[], false, 4);
        for x in d.iter_mut() {
            x.driver.as_mut().unwrap().version = "3".into();
        }
        assert!(review(&mut c, &d, &BTreeSet::new(), &[], false, 5).events.iter().all(|e| e.resolved));
    }

    #[test]
    fn new_headphones_are_announced_without_taking_over() {
        let mut c = Config::default();
        let mut d = base();
        review(&mut c, &d, &all(&d), &[Some("out:tele".into())], true, 1);
        d.push(dev("out:nuevo", Kind::Headphones, Conn::Bluetooth));
        let f = review(&mut c, &d, &BTreeSet::from(["out:nuevo".into()]), &[], false, 2);
        assert_eq!(f.added, ["out:nuevo"]);
        assert_eq!(c.output, ["out:tele", "out:auricular", "out:nuevo"]);
        // En pausa o sin revisar la configuración, no se promete que nada cambió.
        assert!(announce(&c, &d, &f.added, true, 2)[0].detail.ends_with("sin cambiar lo que usas."));
        assert!(announce(&c, &d, &f.added, false, 2)[0].detail.ends_with("Quedó al final de tu lista."));
    }

    #[test]
    fn new_audio_goes_last_even_after_the_built_in_one() {
        let mut c = Config::default();
        let mut d = vec![dev("out:pc", Kind::Speakers, Conn::Internal), dev("out:tele", Kind::MonitorAudio, Conn::Hdmi), dev("in:pc", Kind::Microphone, Conn::Internal)];
        review(&mut c, &d, &all(&d), &[Some("out:pc".into())], true, 1);
        d.push(dev("out:usb:1:2:3", Kind::Headphones, Conn::Usb));
        d.push(dev("in:usb:1:2:5", Kind::Microphone, Conn::Usb));
        let f = review(&mut c, &d, &all(&d), &[], false, 2);
        assert_eq!((c.output.last().unwrap().as_str(), c.input.last().unwrap().as_str()), ("out:usb:1:2:3", "in:usb:1:2:5"));
        // Es un solo aparato: un solo aviso, que lleva a la salida.
        let told = announce(&c, &d, &f.added, true, 2);
        assert_eq!((told.len(), told[0].kind, told[0].key.as_deref()), (1, EventKind::NewDevice, Some("out:usb:1:2:3")));
        assert_eq!(told[0].detail, "Audífonos y micrófono por USB. Quedó al final de tu lista, sin cambiar lo que usas.");
        // Si el micrófono llega después que la salida, se reconoce que es el mismo.
        assert!(same_device("out:usb:1:2:3", "in:usb:1:2:5") && !same_device("out:usb:1:2:3", "in:usb:1:9:5"));
        // Por el jack, cada parte tiene su propia clave.
        let jack = [dev("out:realtek:frontal:3", Kind::Headphones, Conn::Jack), dev("in:realtek:entrada:5", Kind::Microphone, Conn::Jack)];
        assert_eq!(announce(&c, &jack, &jack.each_ref().map(|d| d.key.clone()), true, 2).len(), 1);
    }

    #[test]
    fn a_new_device_is_used_only_when_there_is_no_other() {
        let mut c = Config::default();
        review(&mut c, &[], &BTreeSet::new(), &[], true, 1);
        let d = vec![dev("out:nuevo", Kind::Headphones, Conn::Jack)];
        let f = review(&mut c, &d, &all(&d), &[], false, 2);
        assert!(announce(&c, &d, &f.added, true, 2)[0].detail.ends_with("Ya está en uso, porque no hay otro conectado."));
        // Hay otro, pero virtual y oculto: puede ser el elegido.
        let with = [d[0].clone(), dev("out:sonar", Kind::Headphones, Conn::Virtual)];
        assert!(announce(&c, &with, &f.added, true, 2)[0].detail.ends_with("Quedó al final de tu lista."));
    }

    #[test]
    fn hiding_virtual_devices_keeps_the_one_in_use() {
        let mut c = Config { show_virtual: true, ..Default::default() };
        let d = base();
        review(&mut c, &d, &all(&d), &[], true, 1);
        assert!(c.output.contains(&"out:virtual".to_string()));
        let mut kept = c.clone();
        drop_virtual(&mut kept, &[Some("out:virtual".into())]);
        assert!(kept.output.contains(&"out:virtual".to_string()));
        drop_virtual(&mut c, &[]);
        assert!(!c.output.contains(&"out:virtual".to_string()));
    }

    /// Una laptop: lo que Windows ya recordaba va antes que lo integrado; lo nuevo, siempre al final.
    #[test]
    fn plugging_something_new_into_a_laptop_changes_nothing() {
        let mut c = Config::default();
        let mut d = vec![dev("out:integradas", Kind::Speakers, Conn::Internal), dev("in:integrado", Kind::Microphone, Conn::Internal), dev("disp:panel", Kind::Display, Conn::Internal)];
        let now = [Some("out:integradas".to_string()), Some("in:integrado".to_string()), Some("disp:panel".to_string())];
        review(&mut c, &d, &all(&d), &now, true, 1);
        let past = |key: &str, kind| Past { device: dev(key, kind, Conn::Bluetooth), seen: Some(1) };
        add_past(&mut c, vec![past("out:bt:AAAAAAAAAAAA:1", Kind::Headphones)]);
        assert_eq!(c.output, ["out:bt:AAAAAAAAAAAA:1", "out:integradas"]);
        d.push(dev("out:usb", Kind::Headphones, Conn::Usb));
        d.push(dev("in:usb", Kind::Microphone, Conn::Usb));
        d.push(dev("out:tele", Kind::MonitorAudio, Conn::Hdmi));
        d.push(dev("disp:tele", Kind::Display, Conn::Hdmi));
        review(&mut c, &d, &all(&d), &now, false, 2);
        assert_eq!(c.output, ["out:bt:AAAAAAAAAAAA:1", "out:integradas", "out:usb", "out:tele"]);
        assert_eq!(c.input, ["in:integrado", "in:usb"]);
        // La pantalla principal no cambia sola por conectar un monitor.
        assert_eq!(c.display, ["disp:panel", "disp:tele"]);
    }
}
