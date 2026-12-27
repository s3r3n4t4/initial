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
}
