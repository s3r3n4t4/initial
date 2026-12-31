//! Tipos compartidos por el motor y la interfaz.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Headphones,
    Speakers,
    MonitorAudio,
    Microphone,
    Display,
    Webcam,
    Mouse,
    Keyboard,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Headphones => t!("Audífonos"),
            Kind::Speakers => t!("Bocinas"),
            Kind::MonitorAudio => t!("Audio de monitor"),
            Kind::Microphone => t!("Micrófono"),
            Kind::Display => t!("Monitor"),
            Kind::Webcam => t!("Webcam"),
            Kind::Mouse => t!("Mouse"),
            Kind::Keyboard => t!("Teclado"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Conn {
    Usb,
    Bluetooth,
    Wireless24,
    Jack,
    Hdmi,
    DisplayPort,
    UsbC,
    Dvi,
    Vga,
    Internal,
    Virtual,
    Other,
}

impl Conn {
    pub fn label(self) -> &'static str {
        match self {
            Conn::Usb => t!("USB"),
            Conn::Bluetooth => t!("Bluetooth"),
            Conn::Wireless24 => t!("Receptor 2.4 GHz"),
            Conn::Jack => t!("Jack 3.5 mm"),
            Conn::Hdmi => t!("HDMI"),
            Conn::DisplayPort => t!("DisplayPort"),
            Conn::UsbC => t!("USB-C"),
            Conn::Dvi => t!("DVI"),
            Conn::Vga => t!("VGA"),
            Conn::Internal => t!("Integrado"),
            Conn::Virtual => t!("Virtual"),
            Conn::Other => t!("Otra conexión"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Driver {
    pub version: String,
    pub date: String,
    pub provider: String,
    pub inf: String,
}

/// Un accesorio conectado en este momento.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Device {
    /// Identidad estable: no cambia al mover el accesorio de puerto.
    pub key: String,
    /// Identificador de Windows, válido mientras siga conectado.
    pub sys_id: String,
    pub name: String,
    pub kind: Kind,
    pub conn: Conn,
    pub detail: String,
    pub battery: Option<u8>,
    pub driver: Option<Driver>,
    pub hw_ids: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MouseProfile {
    /// Velocidad del puntero de Windows, de 1 a 20.
    pub speed: u32,
    /// Líneas por paso de la rueda.
    pub scroll: u32,
}

/// Lo que se recuerda de un accesorio, conectado o no.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub kind: Kind,
    pub conn: Conn,
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub volume: Option<u8>,
    /// Solo se ajusta con sus propios controles: Windows no puede cambiarlo.
    #[serde(default)]
    pub fixed_volume: bool,
    #[serde(default)]
    pub mouse: Option<MouseProfile>,
    #[serde(default)]
    pub layout: Option<u64>,
    /// Cómo debe verse este monitor: se le pone al conectarlo, al despertar la PC y al activar el setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    #[serde(default)]
    pub driver: Option<Driver>,
    /// Lo recordaba Windows, pero la app todavía no lo ha visto conectado.
    #[serde(default)]
    pub past: bool,
    /// Última vez que estuvo conectado.
    #[serde(default)]
    pub seen: Option<u64>,
}

/// Un accesorio que Windows recuerda y que no está conectado.
#[derive(Clone, Debug)]
pub struct Past {
    pub device: Device,
    pub seen: Option<u64>,
}

impl Saved {
    pub fn new(d: &Device) -> Saved {
        Saved {
            name: d.name.clone(),
            kind: d.kind,
            conn: d.conn,
            alias: None,
            volume: None,
            fixed_volume: false,
            mouse: None,
            layout: None,
            screen: None,
            driver: d.driver.clone(),
            past: false,
            seen: None,
        }
    }

    /// El volumen que la app aplica al conectar, si el accesorio lo permite.
    pub fn start_volume(&self) -> Option<u8> {
        self.volume.filter(|_| !self.fixed_volume)
    }

    pub fn title(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
    /// Nombre de fábrica, si el usuario le puso otro.
    pub fn factory(&self) -> Option<&str> {
        (self.title() != self.name).then_some(&*self.name)
    }
    /// Los dos nombres en un solo texto.
    pub fn full_title(&self) -> String {
        self.factory().map_or(self.title().into(), |f| format!("{} ({f})", self.title()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    Output,
    Input,
    Display,
    Mouse,
    Keyboard,
}

impl List {
    pub fn of(kind: Kind) -> Option<List> {
        match kind {
            Kind::Headphones | Kind::Speakers | Kind::MonitorAudio => Some(List::Output),
            Kind::Microphone => Some(List::Input),
            Kind::Display => Some(List::Display),
            Kind::Mouse => Some(List::Mouse),
            Kind::Keyboard => Some(List::Keyboard),
            Kind::Webcam => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Aplicar prioridades y perfiles automáticamente.
    pub auto: bool,
    /// Usar el mismo dispositivo para llamadas.
    pub calls: bool,
    pub show_virtual: bool,
    pub output: Vec<String>,
    pub input: Vec<String>,
    pub display: Vec<String>,
    pub mouse: Vec<String>,
    pub keyboard: Vec<String>,
    pub devices: BTreeMap<String, Saved>,
    /// Teclados y mouse que el usuario reconoce.
    pub trusted: BTreeSet<String>,
    /// Ajustes de Windows antes de aplicar un perfil, para poder regresarlos.
    pub base_mouse: Option<MouseProfile>,
    pub base_layout: Option<u64>,
    /// Ningún micrófono puede captar sonido hasta que el usuario lo quite.
    pub mic_block: bool,
    /// Micrófonos que silenció la app. Los que ya estaban en silencio no se tocan al desbloquear.
    pub mic_muted: BTreeSet<String>,
    /// Ya se trajeron los accesorios que Windows recordaba.
    pub past_done: bool,
    /// Programas que abren al iniciar y su lugar.
    pub setup: crate::setup::Setup,
    /// `None` en una configuración de cuando la app solo hablaba español.
    pub lang: Option<crate::lang::Lang>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            auto: true,
            calls: true,
            show_virtual: false,
            output: vec![],
            input: vec![],
            display: vec![],
            mouse: vec![],
            keyboard: vec![],
            devices: BTreeMap::new(),
            trusted: BTreeSet::new(),
            base_mouse: None,
            base_layout: None,
            mic_block: false,
            mic_muted: BTreeSet::new(),
            past_done: false,
            setup: Default::default(),
            lang: None,
        }
    }
}

impl Config {
    pub fn list(&self, l: List) -> &Vec<String> {
        match l {
            List::Output => &self.output,
            List::Input => &self.input,
            List::Display => &self.display,
            List::Mouse => &self.mouse,
            List::Keyboard => &self.keyboard,
        }
    }
    pub fn list_mut(&mut self, l: List) -> &mut Vec<String> {
        match l {
            List::Output => &mut self.output,
            List::Input => &mut self.input,
            List::Display => &mut self.display,
            List::Mouse => &mut self.mouse,
            List::Keyboard => &mut self.keyboard,
        }
    }
    pub fn title(&self, key: &str) -> String {
        self.devices.get(key).map(|d| d.title().to_string()).unwrap_or_else(|| key.to_string())
    }

    /// Los accesorios del setup activo, como se guardan en uno que no lo está.
    pub fn gear(&self) -> Gear {
        let tune = |s: &Saved| Tune { volume: s.volume, mouse: s.mouse, layout: s.layout, screen: s.screen };
        Gear {
            output: self.output.clone(),
            input: self.input.clone(),
            display: self.display.clone(),
            mouse: self.mouse.clone(),
            keyboard: self.keyboard.clone(),
            tuned: self.devices.iter().map(|(k, s)| (k.clone(), tune(s))).filter(|(_, t)| *t != Tune::default()).collect(),
            mic_block: self.mic_block,
        }
    }

    fn wear(&mut self, g: Gear) {
        (self.output, self.input, self.display, self.mouse, self.keyboard, self.mic_block) = (g.output, g.input, g.display, g.mouse, g.keyboard, g.mic_block);
        for (k, s) in &mut self.devices {
            let t = g.tuned.get(k).cloned().unwrap_or_default();
            (s.volume, s.mouse, s.layout, s.screen) = (t.volume, t.mouse, t.layout, t.screen);
        }
    }

    /// Activa otro setup, con sus programas y sus accesorios. El que estaba activo se queda guardado.
    pub fn activate(&mut self, id: u32) -> bool {
        let (mine, home) = (self.gear(), self.setup.active.id);
        if !self.setup.activate(id) {
            return false;
        }
        let theirs = self.setup.active.gear.take();
        if let Some(l) = self.setup.others.iter_mut().find(|l| l.id == home) {
            l.gear = Some(mine);
        }
        // Uno que nunca guardó los suyos se queda con los de ahora.
        if let Some(g) = theirs {
            self.wear(g);
        }
        true
    }

    /// Cambia los accesorios del setup `id` sin activarlo. Si ya no existe, no cambia nada.
    pub fn edit_as(&mut self, id: u32, f: impl FnOnce(&mut Config)) {
        let home = self.setup.active.id;
        if id == home {
            f(self);
        } else if self.activate(id) {
            f(self);
            self.activate(home);
        }
    }

    /// La configuración como quedaría con el setup `id` activo.
    pub fn seen_as(&self, id: u32) -> Config {
        let mut c = self.clone();
        c.activate(id);
        c
    }

    /// Cada setup guarda sus accesorios, y todos conocen los mismos que el activo.
    pub fn tidy_gear(&mut self) {
        let mine = self.gear();
        for l in &mut self.setup.others {
            // El que viene de una versión con accesorios compartidos empieza con los de ahora.
            let g = l.gear.get_or_insert_with(|| mine.clone());
            for (list, now) in g.lists_mut().into_iter().zip(mine.lists()) {
                list.retain(|k| now.contains(k));
                list.dedup();
                // Al final: lo nuevo no cambia por dónde se escucha ni se habla en ningún setup.
                for k in now {
                    if !list.contains(k) {
                        list.push(k.clone());
                    }
                }
            }
            g.tuned.retain(|k, _| self.devices.contains_key(k));
        }
        self.setup.active.gear = None;
    }

    /// Un accesorio cambió de clave: los demás setups lo siguen teniendo en su lugar y con sus ajustes.
    pub fn rekey(&mut self, old: &str, new: &str) {
        for g in self.setup.others.iter_mut().filter_map(|l| l.gear.as_mut()) {
            for k in g.lists_mut().into_iter().flatten().filter(|k| k.as_str() == old) {
                *k = new.to_string();
            }
            if let Some(t) = g.tuned.remove(old) {
                g.tuned.insert(new.to_string(), t);
            }
        }
    }
}

/// Lo que cada setup decide de un accesorio.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mouse: Option<MouseProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
}

/// Resolución, frecuencia y giro de un monitor. El tamaño es el del panel sin girar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Screen {
    pub w: u32,
    pub h: u32,
    pub hz: u32,
    /// Cuartos de vuelta, como los cuenta Windows: 0 horizontal, 1 vertical, 2 y 3 los mismos volteados.
    #[serde(default)]
    pub turn: u8,
}

impl Screen {
    /// "3840 × 2160, 240 Hz".
    pub fn size(&self) -> String {
        format!("{} × {}", self.w, self.h)
    }

    /// El tamaño como se ve en el escritorio: de pie, el ancho y el alto se cambian.
    pub fn seen(&self) -> (u32, u32) {
        if self.turn % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) }
    }

    pub fn turn_name(turn: u8) -> &'static str {
        match turn % 4 {
            0 => t!("Horizontal"),
            1 => t!("Vertical"),
            2 => t!("Horizontal, volteada"),
            _ => t!("Vertical, volteada"),
        }
    }
}

/// La pantalla que pone la tarjeta de video cuando no logra leer los datos de un monitor.
/// No es un accesorio: desaparece cuando el monitor de verdad vuelve a reconocerse.
pub fn stand_in(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("NV-Failsafe")
}

/// Los accesorios de un setup que no está activo: su orden, sus ajustes y el bloqueo de micrófonos.
/// Los del activo van en `Config`, donde han estado siempre.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Gear {
    pub output: Vec<String>,
    pub input: Vec<String>,
    pub display: Vec<String>,
    pub mouse: Vec<String>,
    pub keyboard: Vec<String>,
    /// Solo los accesorios que tienen algún ajuste.
    pub tuned: BTreeMap<String, Tune>,
    pub mic_block: bool,
}

impl Gear {
    pub fn lists(&self) -> [&Vec<String>; 5] {
        [&self.output, &self.input, &self.display, &self.mouse, &self.keyboard]
    }
    pub fn lists_mut(&mut self) -> [&mut Vec<String>; 5] {
        [&mut self.output, &mut self.input, &mut self.display, &mut self.mouse, &mut self.keyboard]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum EventKind {
    /// Teclado o mouse que no se había visto.
    UnknownInput,
    DriverChanged,
    ConfigTampered,
    NewDevice,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Event {
    /// Segundos desde 1970.
    pub ts: u64,
    pub kind: EventKind,
    pub title: String,
    pub detail: String,
    pub key: Option<String>,
    /// Ya no necesita atención.
    pub resolved: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sensor {
    Microphone,
    Camera,
}

/// Un programa que usa o usó el micrófono o la cámara.
#[derive(Clone, PartialEq, Debug)]
pub struct Usage {
    pub sensor: Sensor,
    pub app: String,
    pub path: String,
    pub start: u64,
    /// `None` mientras lo sigue usando.
    pub stop: Option<u64>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct DriverUpdate {
    pub title: String,
    pub hw_id: String,
    pub date: String,
    pub version: String,
    /// La versión instalada, si se encontró el dispositivo.
    pub now: Option<String>,
    /// Windows la deja en "Optional updates". Las demás están en su página principal.
    pub optional: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_windows_cannot_change_is_never_promised() {
        let d = Device { key: "k".into(), sys_id: String::new(), name: "k".into(), kind: Kind::Headphones, conn: Conn::Usb, detail: String::new(), battery: None, driver: None, hw_ids: vec![] };
        let mut s = Saved { volume: Some(40), ..Saved::new(&d) };
        assert_eq!(s.start_volume(), Some(40));
        s.fixed_volume = true;
        assert_eq!(s.start_volume(), None);
        // Una configuración anterior no trae el dato.
        let old = serde_json::to_string(&s).unwrap().replace("\"fixed_volume\":true,", "");
        assert!(!serde_json::from_str::<Saved>(&old).unwrap().fixed_volume);
    }

    #[test]
    fn a_renamed_device_keeps_its_factory_name_in_sight() {
        let mut d = Saved {
            name: "1000X".into(),
            kind: Kind::Headphones,
            conn: Conn::Bluetooth,
            alias: None,
            volume: None,
            fixed_volume: false,
            mouse: None,
            layout: None,
            screen: None,
            driver: None,
            past: false,
            seen: None,
        };
        assert_eq!((d.factory(), d.full_title().as_str()), (None, "1000X"));
        d.alias = Some("Sala".into());
        assert_eq!((d.title(), d.factory(), d.full_title().as_str()), ("Sala", Some("1000X"), "Sala (1000X)"));
        // Escribir el mismo nombre no lo repite.
        d.alias = Some("1000X".into());
        assert_eq!(d.factory(), None);
    }

    fn speaker(key: &str) -> Saved {
        Saved::new(&Device { key: key.into(), sys_id: String::new(), name: key.into(), kind: Kind::Speakers, conn: Conn::Usb, detail: String::new(), battery: None, driver: None, hw_ids: vec![] })
    }

    /// Dos bocinas y dos setups; el segundo viene de una versión con accesorios compartidos.
    fn two_setups() -> Config {
        let mut c = Config::default();
        for k in ["a", "b"] {
            c.output.push(k.into());
            c.devices.insert(k.into(), speaker(k));
        }
        c.setup.others.push(crate::setup::Layout { id: 1, ..Default::default() });
        c.tidy_gear();
        c
    }

    fn heard(c: &Config) -> (Vec<&str>, bool, Option<u8>) {
        (c.output.iter().map(String::as_str).collect(), c.mic_block, c.devices["a"].volume)
    }

    #[test]
    fn a_setup_from_before_starts_with_the_accessories_of_today() {
        let c = two_setups();
        assert_eq!(c.setup.others[0].gear, Some(c.gear()));
        assert_eq!(c.setup.active.gear, None);
    }

    #[test]
    fn each_setup_keeps_its_own_accessories() {
        let mut c = two_setups();
        c.edit_as(1, |c| {
            c.output.reverse();
            c.mic_block = true;
            c.devices.get_mut("a").unwrap().volume = Some(30);
        });
        // Editar uno que no está activo no toca al activo.
        assert_eq!(heard(&c), (vec!["a", "b"], false, None));
        assert_eq!(heard(&c.seen_as(1)), (vec!["b", "a"], true, Some(30)));
        let home = c.clone();
        assert!(c.activate(1));
        assert_eq!((c.setup.active.id, heard(&c)), (1, (vec!["b", "a"], true, Some(30))));
        // Y de regreso todo queda como estaba.
        assert!(c.activate(0) && !c.activate(0));
        assert_eq!(c, home);
    }

    #[test]
    fn each_setup_keeps_how_its_monitors_look() {
        let mut c = two_setups();
        let tall = Screen { w: 3840, h: 2160, hz: 240, turn: 1 };
        c.edit_as(1, |c| c.devices.get_mut("a").unwrap().screen = Some(tall));
        assert_eq!(c.devices["a"].screen, None);
        assert!(c.activate(1));
        assert_eq!(c.devices["a"].screen, Some(tall));
        assert!(c.activate(0));
        assert_eq!(c.devices["a"].screen, None);
        // De pie, el escritorio lo ve con el ancho y el alto cambiados.
        assert_eq!((tall.seen(), Screen { turn: 2, ..tall }.seen(), tall.size().as_str()), ((2160, 3840), (3840, 2160), "3840 × 2160"));
    }

    #[test]
    fn the_stand_in_of_the_graphics_card_is_not_a_monitor() {
        assert!(stand_in("NV-Failsafe") && stand_in(" nv-failsafe "));
        assert!(!stand_in("Odyssey G80SD") && !stand_in(""));
    }

    #[test]
    fn a_setup_that_is_gone_is_not_edited_through_the_active_one() {
        let mut c = two_setups();
        let before = c.clone();
        c.edit_as(7, |c| c.mic_block = true);
        assert_eq!(c, before);
    }

    #[test]
    fn every_setup_knows_the_same_accessories() {
        let mut c = two_setups();
        c.edit_as(1, |c| {
            c.output.reverse();
            c.devices.get_mut("a").unwrap().volume = Some(30);
        });
        // Llega uno nuevo, que el activo pone primero, y se olvida otro.
        c.output = vec!["new".into(), "b".into()];
        c.devices.insert("new".into(), speaker("new"));
        c.devices.remove("a");
        c.tidy_gear();
        let g = c.setup.others[0].gear.as_ref().unwrap();
        // En los demás lo nuevo va al final, y de lo olvidado no queda nada.
        assert_eq!((g.output.clone(), g.tuned.len()), (vec!["b".to_string(), "new".into()], 0));
    }

    #[test]
    fn an_accessory_that_changes_its_key_keeps_its_place_in_every_setup() {
        let mut c = two_setups();
        c.edit_as(1, |c| {
            c.output.reverse();
            c.devices.get_mut("b").unwrap().volume = Some(55);
        });
        c.rekey("b", "b2");
        let g = c.setup.others[0].gear.as_ref().unwrap();
        assert_eq!((g.output.clone(), g.tuned["b2"].volume), (vec!["b2".to_string(), "a".into()], Some(55)));
    }

    #[test]
    fn the_file_of_one_setup_reads_the_same_as_before() {
        // Lo que guardaba la 1.0.0, con un segundo setup sin accesorios propios.
        let old = r#"{"output":["a","b"],"mic_block":true,"setup":{"on":true,"id":0,"name":"","apps":[],"others":[{"id":1,"name":"Juego","apps":[]}]}}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        c.tidy_gear();
        assert_eq!((c.output.len(), c.mic_block, c.setup.others[0].gear.as_ref().map(|g| (g.output.len(), g.mic_block))), (2, true, Some((2, true))));
        // El activo sigue al nivel de siempre: una versión anterior lo lee igual.
        let v: serde_json::Value = serde_json::to_value(&c).unwrap();
        assert!(v["setup"].get("gear").is_none() && v["output"].is_array() && v["setup"]["others"][0]["gear"]["output"].is_array());
    }
}
