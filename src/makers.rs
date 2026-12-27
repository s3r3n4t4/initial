//! Páginas oficiales de los fabricantes.
//!
//! La lista es fija y va dentro del programa: ningún accesorio ni archivo puede
//! agregar una dirección, y ninguna lleva datos del equipo.
use crate::logic::field;
use crate::model::{Conn, Device};
use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
pub struct Maker {
    pub name: &'static str,
    pub url: &'static str,
    /// Códigos USB (VID) y PCI (VEN) asignados a la marca.
    codes: &'static [&'static str],
    /// Código de tres letras de sus monitores.
    screens: &'static [&'static str],
    /// Con qué empiezan sus nombres, en minúsculas.
    names: &'static [&'static str],
}

const fn m(name: &'static str, url: &'static str, codes: &'static [&'static str], screens: &'static [&'static str], names: &'static [&'static str]) -> Maker {
    Maker { name, url, codes, screens, names }
}

pub static MAKERS: &[Maker] = &[
    m("Logitech", "https://support.logi.com/hc/en-us/categories/360001764393-Downloads", &["046D"], &[], &["logitech", "logi "]),
    m("SteelSeries", "https://steelseries.com/gg/download", &["1038"], &[], &["steelseries"]),
    m("Razer", "https://support.razer.com/", &["1532"], &[], &["razer"]),
    m("Corsair", "https://www.corsair.com/us/en/s/downloads", &["1B1C"], &[], &["corsair"]),
    m("Elgato", "https://www.elgato.com/us/en/s/downloads", &["0FD9"], &[], &["elgato"]),
    m("HyperX", "https://hyperx.com/pages/support", &["0951"], &[], &["hyperx"]),
    m("JBL", "https://support.jbl.com/", &["0ECB"], &[], &["jbl"]),
    m("Sony", "https://www.sony.com/electronics/support/downloads", &["054C"], &["SNY"], &["sony", "wh-1000x", "wf-1000x"]),
    m("Bose", "https://support.bose.com/", &["05A7"], &[], &["bose"]),
    m("Jabra", "https://www.jabra.com/supportpages", &["0B0E"], &[], &["jabra"]),
    m("RØDE", "https://rode.com/en/support", &["19F7"], &[], &["rode", "røde"]),
    m("Focusrite", "https://downloads.focusrite.com/", &["1235"], &[], &["focusrite"]),
    m("Samsung", "https://www.samsung.com/support/", &["04E8"], &["SAM"], &["samsung"]),
    m("LG", "https://www.lg.com/us/support/software-firmware-drivers", &["043E"], &["GSM"], &["lg "]),
    m("Intel", "https://www.intel.com/content/www/us/en/download-center/home.html", &["8086", "8087"], &[], &["intel"]),
    m("NVIDIA", "https://www.nvidia.com/en-us/drivers/", &["10DE", "0955"], &[], &["nvidia"]),
    m("AMD", "https://www.amd.com/en/support/download/drivers.html", &["1002", "1022"], &[], &["amd ", "advanced micro"]),
    m("ASUS", "https://www.asus.com/support/download-center/", &["0B05"], &["AUS", "ACI"], &["asus"]),
    m("MSI", "https://www.msi.com/support", &["0DB0"], &["MSI"], &["msi", "micro-star"]),
    m("Gigabyte", "https://www.gigabyte.com/us/Support/Consumer/Download", &["0414"], &["GBT"], &["gigabyte"]),
    m("ASRock", "https://www.asrock.com/support/index.asp", &["26CE"], &[], &["asrock"]),
    m("Dell", "https://www.dell.com/support/home/en-us", &["413C"], &["DEL"], &["dell", "alienware"]),
    m("HP", "https://support.hp.com/us-en/drivers", &["03F0"], &["HWP", "HPN"], &["hp", "hewlett"]),
    m("Lenovo", "https://pcsupport.lenovo.com/us/en/", &["17EF"], &["LEN"], &["lenovo"]),
    m("Acer", "https://www.acer.com/us-en/support/drivers-and-manuals", &["0502"], &["ACR"], &["acer"]),
    m("Microsoft", "https://support.microsoft.com/surface", &["045E"], &[], &["microsoft"]),
    m("Realtek", "https://www.realtek.com/Download/Index", &["0BDA", "10EC"], &[], &["realtek"]),
];

fn by_name(name: &str) -> Option<&'static Maker> {
    let n = name.trim().to_lowercase();
    MAKERS.iter().find(|m| m.names.iter().any(|p| n.starts_with(p)))
}

fn by_ids<'a>(ids: impl Iterator<Item = &'a str> + Clone) -> Option<&'static Maker> {
    let code = |tag: &'static str| ids.clone().filter_map(move |i| field(i, tag, 4)).find_map(|c| MAKERS.iter().find(|m| m.codes.contains(&c.as_str())));
    // `VID&02` y `VID&0002` son las formas en que Bluetooth escribe un código USB.
    code("VID_").or_else(|| code("VID&02")).or_else(|| code("VID&0002")).or_else(|| code("VEN_")).or_else(|| {
        ids.clone().filter_map(|i| field(i, "MONITOR\\", 3)).find_map(|c| MAKERS.iter().find(|m| m.screens.contains(&c.as_str())))
    })
}

/// Marca de esta PC, leída del registro local.
fn pc() -> Option<&'static Maker> {
    static PC: OnceLock<Option<&'static Maker>> = OnceLock::new();
    *PC.get_or_init(|| crate::win::pc_makers().iter().find_map(|n| by_name(n)))
}

/// Lo integrado se descarga del fabricante de la PC, que lo adapta a cada modelo.
fn prefer_pc(found: Option<&'static Maker>, built_in: bool, pc: Option<&'static Maker>) -> Option<&'static Maker> {
    match found {
        // El nombre del chip no dice quién hizo la PC.
        Some(m) if m.name == "Realtek" || (built_in && ["Intel", "AMD"].contains(&m.name)) => pc.or(found),
        None if built_in => pc,
        _ => found,
    }
}

pub fn of_device(d: &Device) -> Option<&'static Maker> {
    let found = by_name(&d.name).or_else(|| by_ids(d.hw_ids.iter().map(String::as_str)));
    prefer_pc(found, matches!(d.conn, Conn::Internal | Conn::Jack), pc())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(i: &[&str]) -> Option<&'static str> {
        by_ids(i.iter().copied()).map(|m| m.name)
    }

    #[test]
    fn addresses_are_plain_and_secure() {
        for m in MAKERS {
            let host = m.url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap();
            assert!(host.contains('.') && !host.contains(['@', ':']), "{}", m.url);
            assert!(!m.url.contains(['?', '#', '%', '{']), "{}", m.url);
        }
    }

    #[test]
    fn codes_belong_to_one_maker() {
        let mut all: Vec<_> = MAKERS.iter().flat_map(|m| m.codes.iter().chain(m.screens)).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn makers_are_recognized() {
        assert_eq!(ids(&[r"USB\VID_046D&PID_085C"]), Some("Logitech"));
        assert_eq!(ids(&[r"BTHLEDEVICE\{1812}_Dev_VID&02046d_PID&b034"]), Some("Logitech"));
        assert_eq!(ids(&[r"BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&1015"]), Some("Sony"));
        // Con 0001 el código es de otra lista, la de Bluetooth, y no dice quién es.
        assert_eq!(ids(&[r"BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&0001054c_PID&1015"]), None);
        assert_eq!(ids(&[r"HDAUDIO\FUNC_01&VEN_10DE&DEV_00A3"]), Some("NVIDIA"));
        assert_eq!(ids(&[r"MONITOR\SAM7454"]), Some("Samsung"));
        assert_eq!(ids(&[r"USB\VID_FFFF&PID_0001", "HID_DEVICE"]), None);
        assert_eq!(by_name("JBL Boombox 2").map(|m| m.name), Some("JBL"));
        assert_eq!(by_name("ASUSTeK COMPUTER INC.").map(|m| m.name), Some("ASUS"));
        assert_eq!(by_name("Odyssey G93SC"), None);
    }

    #[test]
    fn built_in_parts_go_to_the_pc_maker() {
        let (realtek, dell, logi) = (by_name("Realtek"), by_name("Dell Inc."), by_name("Logitech"));
        assert_eq!(prefer_pc(realtek, false, dell), dell);
        assert_eq!(prefer_pc(realtek, false, None), realtek);
        assert_eq!(prefer_pc(None, true, dell), dell);
        assert_eq!(prefer_pc(None, false, dell), None);
        assert_eq!(prefer_pc(logi, true, dell), logi);
        let intel = by_name("Intel");
        assert_eq!((prefer_pc(intel, true, dell), prefer_pc(intel, true, None), prefer_pc(intel, false, dell)), (dell, intel, intel));
    }
}
