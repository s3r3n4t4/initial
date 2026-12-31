//! Configuración local con copia sellada.
//!
//! `config.json` es legible. `config.seal` guarda la misma configuración cifrada
//! por Windows para este usuario; si no coinciden, alguien más la modificó.
//! Otro programa que corra con la misma cuenta de Windows podría sellar una propia: contra eso no protege.
use crate::lang::Lang;
use crate::model::{Config, Event};
use crate::setup::Area;
use crate::win::seal;
use std::{fs, io, io::Write, path::{Path, PathBuf}};

const CONFIG: &str = "config.json";
const SEAL: &str = "config.seal";
const EVENTS: &str = "events.json";
const FILES: [&str; 3] = [CONFIG, SEAL, EVENTS];
/// Lo demás que la app puede dejar en su carpeta.
const EXTRA: [&str; 3] = [crate::crash::FILE, crate::win::shell::LICENSES, crate::win::shell::PLACE];

/// Mientras se escribe.
fn temp(name: &str) -> String {
    format!("{name}.tmp")
}
/// Copia de un archivo que no se pudo leer.
fn backup(name: &str) -> String {
    format!("{name}.bak")
}

/// Lee una configuración y deja sus números en un rango posible, venga de donde venga.
fn parse(bytes: &[u8]) -> Option<Config> {
    let mut c: Config = serde_json::from_slice(bytes).ok()?;
    let far = |v: i32| v.clamp(-100_000, 100_000);
    let size = |v: i32| v.clamp(0, 100_000);
    c.setup.tidy();
    for a in c.setup.layouts_mut().flat_map(|l| &mut l.apps) {
        let p = &mut a.place;
        p.at = Area::new(far(p.at.x), far(p.at.y), size(p.at.w), size(p.at.h));
        p.base = p.base.map(size);
    }
    for s in c.devices.values_mut() {
        s.volume = s.volume.map(|v| v.min(100));
        if let Some(m) = &mut s.mouse {
            (m.speed, m.scroll) = (m.speed.clamp(1, 20), m.scroll.clamp(1, 100));
        }
    }
    for t in c.setup.others.iter_mut().filter_map(|l| l.gear.as_mut()).flat_map(|g| g.tuned.values_mut()) {
        t.volume = t.volume.map(|v| v.min(100));
        if let Some(m) = &mut t.mouse {
            (m.speed, m.scroll) = (m.speed.clamp(1, 20), m.scroll.clamp(1, 100));
        }
    }
    // Una pantalla de respaldo que una versión anterior guardó como monitor.
    let fake: Vec<String> = c.devices.iter().filter(|(_, s)| s.kind == crate::model::Kind::Display && crate::model::stand_in(&s.name)).map(|(k, _)| k.clone()).collect();
    for k in &fake {
        crate::logic::forget(&mut c, k);
    }
    c.tidy_gear();
    Some(c)
}

/// El idioma de la última vez, para lo que se muestra antes de abrir la configuración.
/// Sin configuración, o si no se puede leer, el de Windows. Una de cuando la app solo hablaba español sigue en español.
pub fn language(dir: &Path) -> Lang {
    language_or(fs::read(dir.join(CONFIG)).ok().as_deref(), crate::win::language())
}

fn language_or(file: Option<&[u8]>, windows: Lang) -> Lang {
    file.and_then(parse).map_or(windows, |c| c.lang.unwrap_or_default())
}

#[cfg(test)]
#[test]
fn a_damaged_config_speaks_the_language_of_windows() {
    assert_eq!(language_or(None, Lang::Fr), Lang::Fr);
    assert_eq!(language_or(Some(b"{ roto"), Lang::Fr), Lang::Fr);
    assert_eq!(language_or(Some(b"{}"), Lang::Fr), Lang::Es);
}

/// Pasa los datos de una carpeta anterior a la nueva. Copia todo antes de borrar nada.
pub fn adopt(old: &Path, new: &Path) {
    let have: Vec<&str> = FILES.into_iter().filter(|f| old.join(f).is_file()).collect();
    if !have.contains(&CONFIG) || fs::create_dir_all(new).is_err() {
        return;
    }
    // La configuración va al final: si algo falla, se vuelve a intentar la próxima vez.
    let done = have.iter().rev().all(|f| fs::copy(old.join(f), new.join(f)).is_ok());
    if done {
        for f in have {
            let _ = fs::remove_file(old.join(f));
        }
        let _ = fs::remove_dir(old);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tamper {
    /// El archivo cambió y se conserva la última versión propia.
    Modified,
    /// No hay copia sellada válida con la cual comparar.
    Unverified,
}

pub struct Store {
    dir: PathBuf,
    /// Bytes que la app escribió por última vez.
    last: Vec<u8>,
}

pub struct Loaded {
    pub config: Config,
    pub first_run: bool,
    pub tamper: Option<Tamper>,
    /// Había una configuración que no se pudo leer. Quedó una copia aparte.
    pub lost: bool,
}

impl Store {
    pub fn new(dir: PathBuf) -> io::Result<Store> {
        fs::create_dir_all(&dir)?;
        Ok(Store { dir, last: vec![] })
    }

    fn file(&self) -> PathBuf {
        self.dir.join(CONFIG)
    }
    fn seal_file(&self) -> PathBuf {
        self.dir.join(SEAL)
    }

    pub fn load(&mut self) -> Loaded {
        let mut plain = fs::read(self.file()).ok();
        let raw_seal = fs::read(self.seal_file()).ok();
        if plain.is_none() && raw_seal.is_none() {
            return Loaded { config: Config::default(), first_run: true, tamper: None, lost: false };
        }
        let sealed = raw_seal.and_then(|s| seal::open(&s));
        if let Some(s) = &sealed
            && let Some(config) = parse(s)
        {
            // La PC se apagó entre los dos archivos: se termina de guardar lo que ya estaba sellado.
            let tmp = self.dir.join(temp(CONFIG));
            if plain.as_ref() != Some(s) && fs::read(&tmp).ok().as_ref() == Some(s) && fs::rename(&tmp, self.file()).is_ok() {
                plain = Some(s.clone());
            }
            let tamper = (plain.as_ref() != Some(s)).then_some(Tamper::Modified);
            self.last = s.clone();
            return Loaded { config, first_run: false, tamper, lost: false };
        }
        match plain.as_deref().and_then(parse) {
            Some(config) => {
                self.last = plain.unwrap_or_default();
                Loaded { config, first_run: false, tamper: Some(Tamper::Unverified), lost: false }
            }
            None => {
                self.set_aside(CONFIG);
                self.set_aside(SEAL);
                Loaded { config: Config::default(), first_run: true, tamper: None, lost: true }
            }
        }
    }

    /// Guarda una copia de un archivo que no se pudo leer, antes de que la app escriba otro.
    fn set_aside(&self, name: &str) {
        let _ = fs::copy(self.dir.join(name), self.dir.join(backup(name)));
    }

    /// `true` si el archivo ya no es el que escribió la app.
    pub fn changed_outside(&self) -> bool {
        fs::read(self.file()).ok().as_ref() != Some(&self.last)
    }

    /// Lo que dice el archivo modificado, si se puede leer.
    pub fn read_outside(&self) -> Option<Config> {
        parse(&fs::read(self.file()).ok()?)
    }

    pub fn save(&mut self, config: &Config) -> io::Result<()> {
        let bytes = self.seal(config)?;
        // Los dos quedan completos en el disco antes de cambiar el primero.
        self.prepare(CONFIG, &bytes)?;
        self.commit(SEAL)?;
        self.commit(CONFIG)?;
        self.last = bytes;
        Ok(())
    }

    /// Guarda solo la versión propia, sin tocar el archivo que alguien modificó.
    pub fn save_own(&mut self, config: &Config) -> io::Result<()> {
        self.last = self.seal(config)?;
        self.commit(SEAL)
    }

    fn seal(&self, config: &Config) -> io::Result<Vec<u8>> {
        let bytes = serde_json::to_vec_pretty(config)?;
        let sealed = seal::close(&bytes).ok_or_else(|| io::Error::other(t!("Windows no pudo sellar la configuración")))?;
        self.prepare(SEAL, &sealed)?;
        Ok(bytes)
    }

    /// Escribe aparte y espera a que esté en el disco: un apagón no deja un archivo a medias.
    fn prepare(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut f = fs::File::create(self.dir.join(temp(name)))?;
        f.write_all(bytes)?;
        f.sync_all()
    }

    fn commit(&self, name: &str) -> io::Result<()> {
        fs::rename(self.dir.join(temp(name)), self.dir.join(name))
    }

    /// Borra solo los archivos de la app. La carpeta se quita si queda vacía.
    /// Devuelve lo que no se pudo borrar.
    pub fn wipe(&self) -> Vec<PathBuf> {
        let ours = FILES.iter().flat_map(|f| [f.to_string(), temp(f), backup(f)]);
        // Nombres que usó una versión anterior mientras escribía.
        let old = ["config.tmp", "events.tmp"].iter().chain(&EXTRA).map(|f| f.to_string());
        let left = ours
            .chain(old)
            .map(|n| self.dir.join(n))
            .filter(|p| fs::remove_file(p).is_err_and(|e| e.kind() != io::ErrorKind::NotFound))
            .collect();
        let _ = fs::remove_dir(&self.dir);
        left
    }

    pub fn load_events(&self) -> Vec<Event> {
        let Ok(b) = fs::read(self.dir.join(EVENTS)) else { return vec![] };
        serde_json::from_slice(&b).unwrap_or_else(|_| {
            self.set_aside(EVENTS);
            vec![]
        })
    }

    pub fn save_events(&self, events: &[Event]) -> io::Result<()> {
        self.prepare(EVENTS, &serde_json::to_vec_pretty(events)?)?;
        self.commit(EVENTS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("initial-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::new(dir).unwrap()
    }

    #[test]
    fn a_stand_in_saved_as_a_monitor_is_dropped() {
        use crate::model::{Conn, Device, Kind, Saved};
        let screen = |name: &str| Device {
            key: format!("disp:0000ffff:{}", name.to_lowercase()),
            sys_id: name.into(),
            name: name.into(),
            kind: Kind::Display,
            conn: Conn::DisplayPort,
            detail: String::new(),
            battery: None,
            driver: None,
            hw_ids: vec![],
        };
        let mut c = Config::default();
        for d in [screen("Odyssey G80SD"), screen("NV-Failsafe")] {
            c.display.push(d.key.clone());
            c.devices.insert(d.key.clone(), Saved::new(&d));
        }
        let c = parse(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(c.display, vec!["disp:0000ffff:odyssey g80sd"]);
        assert_eq!(c.devices.len(), 1);
    }

    #[test]
    fn round_trip_is_clean() {
        let mut s = store("clean");
        assert!(s.load().first_run);
        let c = Config { output: vec!["a".into()], ..Default::default() };
        s.save(&c).unwrap();
        assert!(!s.changed_outside());
        let l = Store::new(s.dir.clone()).unwrap().load();
        assert_eq!((l.config, l.first_run, l.tamper), (c, false, None));
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn outside_edit_is_detected_and_not_used() {
        let mut s = store("edit");
        let c = Config { output: vec!["mio".into()], ..Default::default() };
        s.save(&c).unwrap();
        let text = fs::read_to_string(s.file()).unwrap().replace("mio", "ajeno");
        fs::write(s.file(), text).unwrap();
        assert!(s.changed_outside());
        assert_eq!(s.read_outside().unwrap().output, ["ajeno"]);
        let l = Store::new(s.dir.clone()).unwrap().load();
        assert_eq!(l.config, c);
        assert_eq!(l.tamper, Some(Tamper::Modified));
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn wipe_removes_only_our_files() {
        let mut s = store("wipe");
        s.save(&Config::default()).unwrap();
        s.save_events(&[]).unwrap();
        let other = s.dir.join("notas.txt");
        fs::write(&other, "ajeno").unwrap();
        assert!(s.wipe().is_empty());
        assert_eq!(fs::read_dir(&s.dir).unwrap().count(), 1);
        assert!(other.exists());
        fs::remove_file(other).unwrap();
        assert!(s.wipe().is_empty());
        assert!(!s.dir.exists());
    }

    #[test]
    fn the_old_folder_moves_once_with_its_seal() {
        let mut s = store("viejo");
        let c = Config { output: vec!["a".into()], ..Default::default() };
        s.save(&c).unwrap();
        s.save_events(&[]).unwrap();
        let new = s.dir.with_extension("nuevo");
        let _ = fs::remove_dir_all(&new);
        adopt(&s.dir, &new);
        assert!(!s.dir.exists());
        let l = Store::new(new.clone()).unwrap().load();
        assert_eq!((l.config, l.first_run, l.tamper), (c, false, None));
        adopt(&s.dir, &new);
        assert!(new.join("config.json").exists());
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn missing_or_forged_seal_is_reported() {
        let mut s = store("seal");
        s.save(&Config::default()).unwrap();
        fs::write(s.seal_file(), b"falso").unwrap();
        assert_eq!(Store::new(s.dir.clone()).unwrap().load().tamper, Some(Tamper::Unverified));
        fs::remove_file(s.seal_file()).unwrap();
        assert_eq!(Store::new(s.dir.clone()).unwrap().load().tamper, Some(Tamper::Unverified));
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn an_unreadable_file_is_kept_aside() {
        let mut s = store("ilegible");
        s.save(&Config::default()).unwrap();
        fs::write(s.file(), b"\0\0\0").unwrap();
        fs::write(s.seal_file(), b"\0\0\0").unwrap();
        fs::write(s.dir.join(EVENTS), b"{").unwrap();
        let l = s.load();
        assert!(l.first_run && l.lost && l.tamper.is_none());
        assert!(s.load_events().is_empty());
        s.save(&l.config).unwrap();
        assert_eq!(fs::read(s.dir.join("config.json.bak")).unwrap(), b"\0\0\0");
        assert_eq!(fs::read(s.dir.join("events.json.bak")).unwrap(), b"{");
        // Al desinstalar también se van.
        assert!(s.wipe().is_empty());
        assert!(!s.dir.exists());
    }

    #[test]
    fn a_power_cut_between_both_files_is_not_a_stranger() {
        let mut s = store("apagon");
        s.save(&Config::default()).unwrap();
        let c = Config { output: vec!["nuevo".into()], ..Default::default() };
        let bytes = s.seal(&c).unwrap();
        s.prepare(CONFIG, &bytes).unwrap();
        s.commit(SEAL).unwrap();
        let l = Store::new(s.dir.clone()).unwrap().load();
        assert_eq!((l.config, l.tamper), (c, None));
        assert_eq!(fs::read(s.file()).unwrap(), bytes);
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn own_changes_survive_while_the_alert_is_open() {
        let mut s = store("alerta");
        s.save(&Config::default()).unwrap();
        fs::write(s.file(), b"{\"output\":[\"ajeno\"]}").unwrap();
        let c = Config { mic_block: true, ..Default::default() };
        s.save_own(&c).unwrap();
        // El archivo ajeno sigue ahí para decidir, y la alerta también.
        assert_eq!(s.read_outside().unwrap().output, ["ajeno"]);
        let l = Store::new(s.dir.clone()).unwrap().load();
        assert_eq!((l.config, l.tamper), (c, Some(Tamper::Modified)));
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn an_older_configuration_stays_in_spanish() {
        let mut s = store("idioma");
        assert_eq!(language(&s.dir), crate::win::language());
        s.save(&Config::default()).unwrap();
        assert_eq!(language(&s.dir), Lang::Es);
        s.save(&Config { lang: Some(Lang::De), ..Default::default() }).unwrap();
        assert_eq!(language(&s.dir), Lang::De);
        let _ = fs::remove_dir_all(&s.dir);
    }

    #[test]
    fn impossible_numbers_are_corrected() {
        let app = r#"{"setup":{"apps":[{"id":1,"name":"a","target":{"Exe":"a"},"place":{"monitor":"m","base":[-5,99999999],"at":{"x":-2147483648,"y":2147483647,"w":-2147483648,"h":2147483647}}}]}}"#;
        let p = parse(app.as_bytes()).unwrap().setup.active.apps[0].place.clone();
        assert_eq!((p.at, p.base), (Area::new(-100_000, 100_000, 0, 100_000), [0, 100_000]));
        let m = crate::setup::Monitor { key: "m".into(), name: "m".into(), primary: true, area: Area::new(0, 0, 100, 100), work: Area::new(0, 0, 100, 100) };
        assert!(p.real(&m, false).w <= 100);
    }
}
