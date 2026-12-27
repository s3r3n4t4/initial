//! Árbol de dispositivos de Windows: mouse, teclados, webcams y datos de drivers.
use super::from_wide;
use crate::logic;
use crate::model::*;
use std::collections::{BTreeSet, HashMap};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, HSTRING};

const CLASS_MOUSE: &str = "{4d36e96f-e325-11ce-bfc1-08002be10318}";
const CLASS_KEYBOARD: &str = "{4d36e96b-e325-11ce-bfc1-08002be10318}";
const CLASS_CAMERA: &str = "{ca3e7ab9-b4c3-4ae6-8251-579ef933890f}";
const CLASS_IMAGE: &str = "{6bdd1fc6-810f-11d0-bec7-08002be2092f}";
const CLASS_BLUETOOTH: &str = "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}";
const CLASS_MEDIA: &str = "{4d36e96c-e325-11ce-bfc1-08002be10318}";
const CLASS_SYSTEM: &str = "{4d36e97d-e325-11ce-bfc1-08002be10318}";

/// Batería que reportan los accesorios Bluetooth.
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
/// Si un accesorio Bluetooth emparejado está conectado ahora.
const BT_CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 15 };

/// De qué colgaba un nodo que ya no está conectado.
const LAST_PARENT: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 10 };

/// Un nodo del árbol de dispositivos.
#[derive(Clone, Copy)]
pub struct Node(u32);

impl Node {
    pub fn find(instance: &str) -> Option<Node> {
        let mut n = 0;
        let r = unsafe { CM_Locate_DevNodeW(&mut n, &HSTRING::from(instance), CM_LOCATE_DEVNODE_NORMAL) };
        (r == CR_SUCCESS).then_some(Node(n))
    }

    /// También encuentra lo que Windows recuerda y no está conectado.
    pub fn find_any(instance: &str) -> Option<Node> {
        let mut n = 0;
        let r = unsafe { CM_Locate_DevNodeW(&mut n, &HSTRING::from(instance), CM_LOCATE_DEVNODE_PHANTOM) };
        (r == CR_SUCCESS).then_some(Node(n))
    }

    pub fn present(self) -> bool {
        self.flag(&DEVPKEY_Device_IsPresent).unwrap_or(false)
    }

    /// Última vez que estuvo conectado.
    pub fn seen(self) -> Option<u64> {
        [DEVPKEY_Device_LastRemovalDate, DEVPKEY_Device_LastArrivalDate]
            .iter()
            .filter_map(|k| Some(u64::from_le_bytes(self.raw(k)?.get(..8)?.try_into().ok()?)))
            .filter(|ft| *ft > 0)
            .max()
            .map(logic::filetime_secs)
    }

    pub fn id(self) -> String {
        let mut buf = [0u16; 512];
        unsafe { CM_Get_Device_IDW(self.0, &mut buf, 0) };
        from_wide(&buf)
    }

    pub fn parent(self) -> Option<Node> {
        if !self.present()
            && let Some(p) = self.text(&LAST_PARENT)
        {
            return Node::find_any(&p);
        }
        let mut p = 0;
        (unsafe { CM_Get_Parent(&mut p, self.0, 0) } == CR_SUCCESS).then_some(Node(p))
    }

    fn raw(self, key: &DEVPROPKEY) -> Option<Vec<u8>> {
        let (mut ty, mut len) = (DEVPROPTYPE::default(), 0u32);
        unsafe {
            CM_Get_DevNode_PropertyW(self.0, key, &mut ty, None, &mut len, 0);
            if len == 0 {
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            let r = CM_Get_DevNode_PropertyW(self.0, key, &mut ty, Some(buf.as_mut_ptr()), &mut len, 0);
            (r == CR_SUCCESS).then_some(buf)
        }
    }

    fn wide(self, key: &DEVPROPKEY) -> Option<Vec<u16>> {
        Some(self.raw(key)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect())
    }

    pub fn text(self, key: &DEVPROPKEY) -> Option<String> {
        self.wide(key).map(|w| from_wide(&w)).filter(|s| !s.is_empty())
    }

    pub fn texts(self, key: &DEVPROPKEY) -> Vec<String> {
        let w = self.wide(key).unwrap_or_default();
        w.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    fn flag(self, key: &DEVPROPKEY) -> Option<bool> {
        self.raw(key).and_then(|b| b.first().map(|v| *v != 0))
    }

    pub fn container(self) -> Option<Vec<u8>> {
        self.raw(&DEVPKEY_Device_ContainerId)
    }

    /// Forma parte del equipo, no es algo que se conecta.
    pub fn internal(self) -> bool {
        self.flag(&DEVPKEY_Device_InLocalMachineContainer).unwrap_or(false)
    }

    pub fn driver(self) -> Option<Driver> {
        let version = self.text(&DEVPKEY_Device_DriverVersion)?;
        let date = self
            .raw(&DEVPKEY_Device_DriverDate)
            .and_then(|b| Some(u64::from_le_bytes(b.get(..8)?.try_into().ok()?)))
            .map(|ft| logic::civil(logic::filetime_secs(ft) as i64 / 86_400))
            .unwrap_or_default();
        Some(Driver {
            version,
            date,
            provider: self.text(&DEVPKEY_Device_DriverProvider).unwrap_or_default(),
            inf: self.text(&DEVPKEY_Device_DriverInfPath).unwrap_or_default(),
        })
    }

    pub fn hw_ids(self) -> Vec<String> {
        self.texts(&DEVPKEY_Device_HardwareIds)
    }

    pub fn name(self) -> String {
        [DEVPKEY_Device_FriendlyName, DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_DeviceDesc]
            .iter()
            .find_map(|k| self.text(k))
            .unwrap_or_default()
    }

    /// El aparato completo al que pertenece este nodo: el que se conecta por USB o Bluetooth.
    pub fn physical(self) -> Option<Node> {
        let mut n = Some(self);
        let mut from_bt = false;
        for _ in 0..8 {
            let node = n?;
            let id = node.id().to_ascii_uppercase();
            let usb = id.starts_with(r"USB\VID_") && !id.contains("&MI_");
            let bt = (id.starts_with("BTHENUM") || id.starts_with("BTHLE")) && id.contains(r"\DEV_");
            if usb && from_bt {
                return None; // Ya es el adaptador Bluetooth, no el accesorio.
            }
            if usb || bt {
                return Some(node);
            }
            from_bt |= id.starts_with("BTH");
            n = node.parent();
        }
        None
    }
}

/// Nodos de una clase de dispositivo. Con `past` incluye los que Windows solo recuerda.
pub(super) fn nodes(class: &str, past: bool) -> Vec<Node> {
    let flags = if past { CM_GETIDLIST_FILTER_CLASS } else { CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT };
    list(&HSTRING::from(class), flags)
}

fn list(filter: &HSTRING, flags: u32) -> Vec<Node> {
    let mut len = 0u32;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, filter, flags) != CR_SUCCESS || len == 0 {
            return vec![];
        }
        // Algo puede conectarse entre las dos llamadas: se deja margen.
        let mut buf = vec![0u16; len as usize + 2048];
        if CM_Get_Device_ID_ListW(filter, &mut buf, flags) != CR_SUCCESS {
            return vec![];
        }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).filter_map(|s| Node::find_any(&String::from_utf16_lossy(s))).collect()
    }
}

/// La versión instalada en el dispositivo conectado que lleva ese identificador.
/// Si hay varios, la más vieja: es la que se puede actualizar.
pub fn installed(hw_ids: &[String]) -> Vec<Option<String>> {
    let mut found: Vec<Option<String>> = vec![None; hw_ids.len()];
    for n in list(&HSTRING::new(), CM_GETIDLIST_FILTER_PRESENT) {
        let ids = n.hw_ids();
        for (want, best) in hw_ids.iter().zip(&mut found) {
            if ids.iter().any(|i| i.eq_ignore_ascii_case(want))
                && let Some(v) = n.text(&DEVPKEY_Device_DriverVersion)
                && best.as_ref().is_none_or(|b| logic::newer(b, &v))
            {
                *best = Some(v);
            }
        }
    }
    found
}

/// Lo que se sabe de un accesorio Bluetooth por su contenedor, que comparten todas sus partes.
#[derive(Default, Clone)]
pub struct Bt {
    pub battery: Option<u8>,
    pub address: Option<String>,
    /// Identificador con el código de la marca. El micrófono de unos audífonos no lo trae.
    pub hw_id: Option<String>,
}
pub type BtMap = HashMap<Vec<u8>, Bt>;

pub fn bluetooth(past: bool) -> BtMap {
    let mut out = BtMap::new();
    for class in [CLASS_BLUETOOTH, CLASS_SYSTEM, CLASS_MEDIA] {
        for n in nodes(class, past) {
            if n.internal() {
                continue;
            }
            let Some(c) = n.container() else { continue };
            let battery = n.raw(&BATTERY).and_then(|b| b.first().copied()).filter(|b| *b <= 100);
            let address = logic::physical_key(&n.id()).strip_prefix("bt:").map(str::to_string);
            let hw_id = n.hw_ids().into_iter().find(|h| h.to_ascii_uppercase().contains("VID&"));
            if battery.is_some() || address.is_some() || hw_id.is_some() {
                let e = out.entry(c).or_default();
                e.battery = battery.or(e.battery);
                e.address = address.or(e.address.take());
                e.hw_id = e.hw_id.take().or(hw_id);
            }
        }
    }
    out
}

pub fn connection(phys: &Node, name: &str) -> Conn {
    let id = phys.id();
    if id.to_ascii_uppercase().starts_with("BTH") {
        Conn::Bluetooth
    } else if logic::is_receiver(&id, name) {
        Conn::Wireless24
    } else {
        Conn::Usb
    }
}

/// Nombre útil aunque el aparato solo diga "USB Receiver".
pub fn physical_name(phys: &Node) -> String {
    let id = phys.id();
    let bus = phys.text(&DEVPKEY_Device_BusReportedDeviceDesc);
    let bt = id.to_ascii_uppercase().starts_with("BTH");
    let name = if bt { phys.name() } else { bus.unwrap_or_else(|| phys.name()) };
    if name.eq_ignore_ascii_case("USB Receiver") {
        return t!("Receptor {0}", logic::vendor(&id).unwrap_or(t!("inalámbrico")));
    }
    match logic::vendor(&id) {
        Some(v) if !bt && !name.to_lowercase().contains(&v.to_lowercase()) => format!("{v} {name}"),
        _ => name,
    }
}

/// Nombres de Windows que no dicen de qué accesorio se trata.
fn generic(name: &str) -> bool {
    let n = name.to_lowercase();
    n.is_empty() || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "hid") || ["usb composite", "usb input", "compuesto usb", "entrada usb", "composto usb", "usb-verbundgerät", "usb-eingabegerät", "entrée usb", "usb 输入设备", "bluetooth le"].iter().any(|g| n.contains(g))
}

fn group(class: &str, kind: Kind, tag: &str, bt: &BtMap, past: bool) -> Vec<Past> {
    let mut found: Vec<(String, Past)> = vec![];
    for n in nodes(class, past) {
        // Sin aparato USB o Bluetooth detrás es parte del equipo o algo virtual.
        let Some(phys) = n.physical() else { continue };
        let off = !phys.present() || phys.raw(&BT_CONNECTED).is_some_and(|b| b.first() == Some(&0));
        if n.internal() || off != past {
            continue;
        }
        let pid = phys.id();
        if found.iter().any(|(p, _)| *p == pid) {
            continue;
        }
        let name = physical_name(&phys);
        if past && generic(&name) {
            continue;
        }
        let mut hw_ids = n.hw_ids();
        hw_ids.extend(phys.hw_ids());
        let seen = phys.seen().or_else(|| n.seen());
        found.push((
            pid.clone(),
            Past { seen, device: Device {
                key: format!("{tag}:{}", logic::physical_key(&pid)),
                sys_id: pid,
                conn: connection(&phys, &name),
                detail: phys.text(&DEVPKEY_Device_Manufacturer).filter(|m| !m.starts_with('(')).unwrap_or_default(),
                name,
                kind,
                battery: phys.container().and_then(|c| bt.get(&c)?.battery),
                driver: n.driver(),
                hw_ids,
            } },
        ));
    }
    found.into_iter().map(|f| f.1).collect()
}

fn live(p: Vec<Past>) -> Vec<Device> {
    p.into_iter().map(|p| p.device).collect()
}

pub fn mice(bt: &BtMap) -> Vec<Device> {
    live(group(CLASS_MOUSE, Kind::Mouse, "mouse", bt, false))
}

pub fn keyboards(bt: &BtMap) -> Vec<Device> {
    live(group(CLASS_KEYBOARD, Kind::Keyboard, "kbd", bt, false))
}

pub fn webcams() -> Vec<Device> {
    live(cameras(false))
}

/// Aparatos con un nombre propio en esta clase, no solo "HID".
fn named(class: &str) -> BTreeSet<String> {
    nodes(class, true).into_iter().filter(|n| !generic(&n.name())).filter_map(|n| n.physical()).map(|p| p.id()).collect()
}

/// Mouse, teclados y cámaras que Windows recuerda y no están conectados.
pub fn past(bt: &BtMap) -> Vec<Past> {
    let mut mice = group(CLASS_MOUSE, Kind::Mouse, "mouse", bt, true);
    let mut keyboards = group(CLASS_KEYBOARD, Kind::Keyboard, "kbd", bt, true);
    // Muchos mouse también se presentan como teclado, y al revés: vale la función que lleva su nombre.
    let (m, k) = (named(CLASS_MOUSE), named(CLASS_KEYBOARD));
    mice.retain(|p| m.contains(&p.device.sys_id) || !k.contains(&p.device.sys_id));
    keyboards.retain(|p| k.contains(&p.device.sys_id) || !m.contains(&p.device.sys_id));
    let mut out = mice;
    out.extend(keyboards);
    out.extend(cameras(true).into_iter().filter(|p| p.device.conn == Conn::Usb && !generic(&p.device.name)));
    out
}

fn cameras(past: bool) -> Vec<Past> {
    let mut out: Vec<Past> = vec![];
    for (class, camera_only) in [(CLASS_CAMERA, true), (CLASS_IMAGE, false)] {
        for n in nodes(class, past) {
            if n.present() == past {
                continue;
            }
            // La clase "Image" también incluye escáneres e impresoras.
            let video = || n.texts(&DEVPKEY_Device_CompatibleIds).iter().any(|c| c.to_ascii_uppercase().starts_with(r"USB\CLASS_0E"));
            if !camera_only && !video() {
                continue;
            }
            let phys = n.physical();
            let id = phys.map(|p| p.id()).unwrap_or_else(|| n.id());
            if out.iter().any(|p| p.device.sys_id == id) {
                continue;
            }
            let internal = n.internal();
            let conn = match phys {
                _ if internal => Conn::Internal,
                Some(_) => Conn::Usb,
                None => Conn::Virtual,
            };
            let mut hw_ids = n.hw_ids();
            hw_ids.extend(phys.map(|p| p.hw_ids()).unwrap_or_default());
            out.push(Past { seen: n.seen(), device: Device {
                key: format!("cam:{}", logic::physical_key(&id)),
                sys_id: id,
                name: n.name(),
                kind: Kind::Webcam,
                conn,
                detail: n.text(&DEVPKEY_Device_Manufacturer).unwrap_or_default(),
                battery: None,
                driver: n.driver(),
                hw_ids,
            } });
        }
    }
    out
}

/// Windows ya no conoce ese accesorio.
pub const NOT_FOUND: u32 = 1168;

/// Borra el emparejamiento de un accesorio Bluetooth en Windows. Devuelve el código de Windows si falla.
pub fn unpair(address: &str) -> Result<(), u32> {
    use windows::Win32::Devices::Bluetooth::{BLUETOOTH_ADDRESS, BLUETOOTH_ADDRESS_0, BluetoothRemoveDevice};
    let n = u64::from_str_radix(address, 16).map_err(|_| NOT_FOUND)?;
    let a = BLUETOOTH_ADDRESS { Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: n } };
    match unsafe { BluetoothRemoveDevice(&a) } {
        0 => Ok(()),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    /// Una dirección que no existe: comprueba la llamada sin tocar ningún accesorio.
    #[test]
    fn unpairing_an_unknown_address_fails() {
        assert!(super::unpair("000000000001").is_err());
        assert!(super::unpair("no es una dirección").is_err());
    }
}
