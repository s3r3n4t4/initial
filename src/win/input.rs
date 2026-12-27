//! Ajustes de mouse y teclado. En Windows son globales, no por dispositivo.
use super::reg;
use crate::model::MouseProfile;
use std::ffi::c_void;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn mouse() -> MouseProfile {
    let (mut speed, mut scroll) = (10u32, 3u32);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETMOUSESPEED, 0, Some(&mut speed as *mut u32 as *mut c_void), Default::default());
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut scroll as *mut u32 as *mut c_void), Default::default());
    }
    MouseProfile { speed, scroll }
}

pub fn set_mouse(p: MouseProfile) {
    let save = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETMOUSESPEED, 0, Some(p.speed.clamp(1, 20) as usize as *mut c_void), save);
        let _ = SystemParametersInfoW(SPI_SETWHEELSCROLLLINES, p.scroll, None, save);
    }
}

fn handles() -> Vec<HKL> {
    unsafe {
        let n = GetKeyboardLayoutList(None);
        let mut v = vec![HKL::default(); n.max(0) as usize];
        let n = GetKeyboardLayoutList(Some(&mut v));
        v.truncate(n.max(0) as usize);
        v
    }
}

/// Distribuciones que el usuario ya tiene instaladas, con su nombre.
pub fn layouts() -> Vec<(u64, String)> {
    handles().into_iter().map(|h| (h.0 as usize as u64, layout_name(h.0 as usize as u32))).collect()
}

fn layout_name(hkl: u32) -> String {
    const BASE: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";
    let (lang, dev) = (hkl & 0xffff, hkl >> 16);
    let mut buf = [0u16; 128];
    unsafe { GetLocaleInfoW(lang, LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut buf)) };
    let language = super::from_wide(&buf);
    let layout = if dev & 0xf000 == 0xf000 {
        let id = format!("{:04x}", dev & 0x0fff);
        reg::subkeys(HKEY_LOCAL_MACHINE, BASE)
            .iter()
            .map(|k| format!(r"{BASE}\{k}"))
            .find(|k| reg::string(HKEY_LOCAL_MACHINE, k, "Layout Id").is_some_and(|v| v.eq_ignore_ascii_case(&id)))
            .and_then(|k| reg::string(HKEY_LOCAL_MACHINE, &k, "Layout Text"))
    } else {
        reg::string(HKEY_LOCAL_MACHINE, &format!(r"{BASE}\{dev:08x}"), "Layout Text")
    };
    match layout {
        Some(l) => t!("{0}, teclado {1}", language, l),
        None => language,
    }
}

/// Activa una distribución instalada para las ventanas abiertas y las nuevas.
pub fn set_layout(hkl: u64) -> bool {
    let Some(h) = handles().into_iter().find(|h| h.0 as usize as u64 == hkl) else { return false };
    unsafe {
        let mut raw = h.0 as usize;
        let ok = SystemParametersInfoW(SPI_SETDEFAULTINPUTLANG, 0, Some(&mut raw as *mut usize as *mut c_void), SPIF_SENDCHANGE).is_ok();
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(h.0 as isize));
        ok
    }
}

/// Distribución predeterminada actual.
pub fn default_layout() -> Option<u64> {
    let mut raw = 0usize;
    unsafe { SystemParametersInfoW(SPI_GETDEFAULTINPUTLANG, 0, Some(&mut raw as *mut usize as *mut c_void), Default::default()) }.ok()?;
    Some(raw as u64)
}
