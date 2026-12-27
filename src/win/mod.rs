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

use crate::lang::{self, Lang};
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

/// El idioma en que Windows le habla al usuario, o inglés si la app no lo tiene.
pub fn language() -> Lang {
    Lang::of_windows(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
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
    let t = local(secs);
    day(lang::now(), t.wDay, t.wMonth)
}

/// Fecha y hora local: "26 dic, 14:05".
pub fn local_time(secs: u64) -> String {
    let t = local(secs);
    let l = lang::now();
    format!("{}{} {:02}:{:02}", day(l, t.wDay, t.wMonth), if l == Lang::Zh { "" } else { "," }, t.wHour, t.wMinute)
}

/// El día como se escribe en cada idioma.
fn day(l: Lang, day: u16, month: u16) -> String {
    let names = match l {
        Lang::Es => "ene feb mar abr may jun jul ago sep oct nov dic",
        Lang::En => "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec",
        Lang::Pt => "jan fev mar abr mai jun jul ago set out nov dez",
        Lang::De => "Jan. Feb. März Apr. Mai Juni Juli Aug. Sept. Okt. Nov. Dez.",
        Lang::Fr => "janv. févr. mars avr. mai juin juill. août sept. oct. nov. déc.",
        Lang::Zh => return format!("{month}月{day}日"),
    };
    let m = names.split(' ').nth((month as usize).wrapping_sub(1)).unwrap_or("");
    match l {
        Lang::En => format!("{m} {day}"),
        Lang::De => format!("{day}. {m}"),
        _ => format!("{day} {m}"),
    }
}

fn local(secs: u64) -> SYSTEMTIME {
    let ft = (secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let (mut utc, mut st) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut st);
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_each_language() {
        assert_eq!(Lang::ALL.map(|l| day(l, 26, 12)), ["26 dic", "Dec 26", "26 dez", "12月26日", "26. Dez.", "26 déc."]);
        assert_eq!(day(Lang::Es, 1, 0), "1 ");
    }
}
