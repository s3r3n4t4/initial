//! Monitores activos y cuál es la pantalla principal.
use super::from_wide;
use super::pnp::{self, Node};
use super::reg;
use crate::logic;
use crate::model::*;
use std::collections::HashMap;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

pub struct Screens {
    pub devices: Vec<Device>,
    /// `sys_id` de la pantalla principal.
    pub primary: Option<String>,
    /// Esquina de cada monitor en el escritorio, por su `sys_id`.
    pub at: HashMap<String, (i32, i32)>,
    /// Cómo se ve cada monitor ahora, por su `sys_id`.
    pub now: HashMap<String, Screen>,
    /// Lo que cada monitor acepta, por su `sys_id`.
    pub modes: HashMap<String, Vec<Screen>>,
    /// Una pantalla de respaldo de la tarjeta de video, con su tamaño: no es un monitor de verdad.
    pub stand_in: Option<String>,
}

fn query() -> Option<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    let (mut np, mut nm) = (0, 0);
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return None;
        }
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        Some((paths, modes))
    }
}

fn target(p: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_TARGET_DEVICE_NAME> {
    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    t.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    t.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
    t.header.adapterId = p.targetInfo.adapterId;
    t.header.id = p.targetInfo.id;
    (unsafe { DisplayConfigGetDeviceInfo(&mut t.header) } == 0).then_some(t)
}

/// `\\.\DISPLAY2`: el nombre con el que Windows cambia el modo de esa salida.
fn gdi_name(p: &DISPLAYCONFIG_PATH_INFO) -> Option<[u16; 32]> {
    let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
    s.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
    s.header.adapterId = p.sourceInfo.adapterId;
    s.header.id = p.sourceInfo.id;
    (unsafe { DisplayConfigGetDeviceInfo(&mut s.header) } == 0).then_some(s.viewGdiDeviceName)
}

fn blank() -> DEVMODEW {
    DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() }
}

/// De lo que dice Windows al tamaño del panel sin girar.
fn screen_of(m: &DEVMODEW) -> Screen {
    let turn = if m.dmFields.contains(DM_DISPLAYORIENTATION) { unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation.0 as u8 % 4 } } else { 0 };
    let (w, h) = if turn % 2 == 1 { (m.dmPelsHeight, m.dmPelsWidth) } else { (m.dmPelsWidth, m.dmPelsHeight) };
    Screen { w, h, hz: m.dmDisplayFrequency, turn }
}

fn current(gdi: &[u16; 32]) -> Option<Screen> {
    let mut m = blank();
    unsafe { EnumDisplaySettingsExW(PCWSTR(gdi.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m, ENUM_DISPLAY_SETTINGS_FLAGS(0)) }.as_bool().then(|| screen_of(&m))
}

/// Los modos que acepta, sin repetir y del más grande al más chico. El giro se elige aparte.
fn modes_of(gdi: &[u16; 32]) -> Vec<Screen> {
    let mut all = vec![];
    for i in 0.. {
        let mut m = blank();
        if !unsafe { EnumDisplaySettingsExW(PCWSTR(gdi.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut m, ENUM_DISPLAY_SETTINGS_FLAGS(0)) }.as_bool() {
            break;
        }
        // Menos colores o entrelazado no se ofrecen: nadie los elige a propósito.
        if m.dmBitsPerPel == 32 && unsafe { m.Anonymous2.dmDisplayFlags } == 0 {
            all.push(Screen { turn: 0, ..screen_of(&m) });
        }
    }
    logic::tidy_modes(all)
}

/// Pone un monitor en ese modo y lo deja guardado en Windows. Con `only_check`, solo pregunta si lo acepta.
pub fn set_mode(sys_id: &str, to: Screen, only_check: bool) -> Result<(), i32> {
    let (paths, _) = query().ok_or(-1)?;
    let gdi = paths.iter().find(|p| target(p).is_some_and(|t| from_wide(&t.monitorDevicePath) == sys_id)).and_then(gdi_name).ok_or(-1)?;
    let mut m = blank();
    let (w, h) = to.seen();
    (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency) = (w, h, to.hz);
    m.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(u32::from(to.turn % 4));
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION;
    let flags = if only_check { CDS_TEST } else { CDS_UPDATEREGISTRY };
    match unsafe { ChangeDisplaySettingsExW(PCWSTR(gdi.as_ptr()), Some(&m), None, flags, None) } {
        DISP_CHANGE_SUCCESSFUL => Ok(()),
        e => Err(e.0),
    }
}

fn source_index(p: &DISPLAYCONFIG_PATH_INFO) -> Option<usize> {
    let i = unsafe { p.sourceInfo.Anonymous.modeInfoIdx };
    (i != DISPLAYCONFIG_PATH_MODE_IDX_INVALID).then_some(i as usize)
}

fn connection(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> Conn {
    match t {
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI => Conn::Hdmi,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL => Conn::DisplayPort,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL => Conn::UsbC,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI => Conn::Dvi,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 => Conn::Vga,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
        | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS => Conn::Internal,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL => Conn::Virtual,
        _ => Conn::Other,
    }
}

/// `\\?\DISPLAY#SAM7454#5&5f&0&UID4355#{...}` → `DISPLAY\SAM7454\5&5f&0&UID4355`
fn instance(path: &str) -> String {
    path.trim_start_matches(r"\\?\").split('#').take(3).collect::<Vec<_>>().join(r"\")
}

pub fn screens() -> Screens {
    read(true)
}

/// `sys_id` de la pantalla principal, sin leer lo demás.
pub fn primary() -> Option<String> {
    read(false).primary
}

fn read(with_modes: bool) -> Screens {
    let mut out = Screens { devices: vec![], primary: None, at: HashMap::new(), now: HashMap::new(), modes: HashMap::new(), stand_in: None };
    let Some((paths, modes)) = query() else { return out };
    for p in &paths {
        let Some(t) = target(p) else { continue };
        let path = from_wide(&t.monitorDevicePath);
        let node = Node::find(&instance(&path));
        let conn = connection(t.outputTechnology);
        let mut name = from_wide(&t.monitorFriendlyDeviceName);
        // La clave no cambia con el idioma de la app.
        let mut fixed = name.clone();
        if name.is_empty() {
            (name, fixed) = match node.map(|n| n.name()) {
                _ if conn == Conn::Internal => (t!("Pantalla integrada").into(), "Pantalla integrada".into()),
                Some(n) => (n.clone(), n),
                None => (t!("Monitor").into(), "Monitor".into()),
            };
        }
        let mut detail = String::new();
        if let Some(m) = source_index(p).and_then(|i| modes.get(i)) {
            let s = unsafe { m.Anonymous.sourceMode };
            let r = p.targetInfo.refreshRate;
            let hz = if r.Denominator > 0 { (f64::from(r.Numerator) / f64::from(r.Denominator)).round() as u32 } else { 0 };
            out.at.insert(path.clone(), (s.position.x, s.position.y));
            detail = format!("{} × {}, {hz} Hz", s.width, s.height);
            if s.position.x == 0 && s.position.y == 0 && out.primary.is_none() && !stand_in(&name) {
                out.primary = Some(path.clone());
            }
        }
        // Una pantalla de respaldo no es un accesorio ni puede ser la principal de las listas.
        if stand_in(&name) {
            out.stand_in = Some(detail.split(',').next().unwrap_or_default().to_string());
            continue;
        }
        if with_modes && let Some(g) = gdi_name(p) {
            if let Some(now) = current(&g) {
                out.now.insert(path.clone(), now);
            }
            out.modes.insert(path.clone(), modes_of(&g));
        }
        out.devices.push(Device {
            key: format!("disp:{:04x}{:04x}:{}", t.edidManufactureId, t.edidProductCodeId, fixed.to_lowercase()),
            sys_id: path,
            name,
            kind: Kind::Display,
            conn,
            detail,
            battery: None,
            driver: node.and_then(|n| n.driver()),
            hw_ids: node.map(|n| n.hw_ids()).unwrap_or_default(),
        });
    }
    out
}

/// Monitores que Windows recuerda y no están conectados.
pub fn past() -> Vec<Past> {
    const CLASS_MONITOR: &str = "{4d36e96e-e325-11ce-bfc1-08002be10318}";
    let mut out = vec![];
    for n in pnp::nodes(CLASS_MONITOR, true) {
        let id = n.id();
        let Some(code) = id.split('\\').nth(1).and_then(logic::edid_code) else { continue };
        let path = format!(r"SYSTEM\CurrentControlSet\Enum\{id}\Device Parameters");
        // Sin nombre propio no se podría distinguir de otro.
        let Some(name) = reg::binary(HKEY_LOCAL_MACHINE, &path, "EDID").and_then(|e| logic::edid_name(&e)) else { continue };
        if n.present() {
            continue;
        }
        out.push(Past {
            seen: n.seen(),
            device: Device {
                key: format!("disp:{code}:{}", name.to_lowercase()),
                sys_id: id,
                name,
                kind: Kind::Display,
                conn: Conn::Other,
                detail: String::new(),
                battery: None,
                driver: n.driver(),
                hw_ids: n.hw_ids(),
            },
        });
    }
    out
}

/// Desplaza todas las pantallas para que `sys_id` quede en el origen, que es como
/// Windows define la principal. El acomodo entre ellas no cambia.
/// Con `only_check`, Windows valida el cambio sin aplicarlo.
pub fn set_primary(sys_id: &str, only_check: bool) -> Result<(), i32> {
    let (paths, mut modes) = query().ok_or(-1)?;
    let origin = paths
        .iter()
        .find(|p| target(p).is_some_and(|t| from_wide(&t.monitorDevicePath) == sys_id))
        .and_then(source_index)
        .and_then(|i| modes.get(i))
        .map(|m| unsafe { m.Anonymous.sourceMode.position })
        .ok_or(-1)?;
    for m in modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
        unsafe {
            m.Anonymous.sourceMode.position.x -= origin.x;
            m.Anonymous.sourceMode.position.y -= origin.y;
        }
    }
    let flags = if only_check { SDC_VALIDATE } else { SDC_APPLY | SDC_SAVE_TO_DATABASE | SDC_ALLOW_CHANGES };
    match unsafe { SetDisplayConfig(Some(&paths), Some(&modes), flags | SDC_USE_SUPPLIED_DISPLAY_CONFIG) } {
        0 => Ok(()),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn monitor_path_to_instance() {
        assert_eq!(super::instance(r"\\?\DISPLAY#SAM7454#5&5f&0&UID4355#{e6f07b5f}"), r"DISPLAY\SAM7454\5&5f&0&UID4355");
    }
}
