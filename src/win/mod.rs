//! Todo el contacto con Windows vive aquí.
pub mod audio;
pub mod desktop;
pub mod display;
pub mod input;
pub mod pnp;
pub mod reg;
pub mod seal;
pub mod sensors;
pub mod shell;
pub mod sound;
pub mod update;
pub mod updates;

use crate::model::Past;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

pub fn from_wide(w: &[u16]) -> String {
    let end = w.iter().position(|c| *c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// Prepara COM en el hilo actual.
pub fn init_com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Quién hizo la PC y su tarjeta madre, según ellas mismas.
pub fn pc_makers() -> Vec<String> {
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    ["SystemManufacturer", "BaseBoardManufacturer"].iter().filter_map(|v| reg::string(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS", v)).collect()
}

/// Todo lo que Windows recuerda y no está conectado. Solo lee.
pub fn remembered(audio: Option<&audio::Audio>) -> Vec<Past> {
    let bt = pnp::bluetooth(true);
    let mut out = audio.map(|a| a.past(&bt)).unwrap_or_default();
    out.extend(display::past());
    out.extend(pnp::past(&bt));
    out
}

/// Día local: "26 dic". Con año si ya pasó mucho tiempo.
pub fn local_day(secs: u64) -> String {
    if now().saturating_sub(secs) > 300 * 86_400 {
        return crate::logic::civil((secs / 86_400) as i64);
    }
    local_time(secs).split(',').next().unwrap_or_default().to_string()
}

/// Fecha y hora local: "26 dic, 14:05".
pub fn local_time(secs: u64) -> String {
    let ft = (secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut st) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut st);
    }
    const M: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
    let m = M.get((st.wMonth as usize).wrapping_sub(1)).unwrap_or(&"");
    format!("{} {}, {:02}:{:02}", st.wDay, m, st.wHour, st.wMinute)
}
