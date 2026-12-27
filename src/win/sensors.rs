//! Qué programas usan el micrófono o la cámara, según el registro de privacidad de Windows.
use super::reg;
use crate::logic::filetime_secs;
use crate::model::{Sensor, Usage};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::SystemInformation::GetTickCount64;

const STORE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

pub fn usage() -> Vec<Usage> {
    let boot = super::now().saturating_sub(unsafe { GetTickCount64() } / 1000);
    let mut out: Vec<Usage> = vec![];
    for (sensor, name) in [(Sensor::Microphone, "microphone"), (Sensor::Camera, "webcam")] {
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let base = format!(r"{STORE}\{name}");
            for sub in reg::subkeys(root, &base) {
                if sub == "NonPackaged" {
                    let np = format!(r"{base}\NonPackaged");
                    for app in reg::subkeys(root, &np) {
                        let path = app.replace('#', r"\");
                        let short = path.rsplit('\\').next().unwrap_or(&path).trim_end_matches(".exe").to_string();
                        let key = format!(r"{np}\{app}");
                        push(&mut out, root, &key, sensor, short, path, boot);
                    }
                } else {
                    // "Fabricante.Programa_idfirma" → "Programa"
                    let family = sub.split('_').next().unwrap_or(&sub);
                    let short = family.rsplit('.').next().unwrap_or(family).to_string();
                    push(&mut out, root, &format!(r"{base}\{sub}"), sensor, short, sub.clone(), boot);
                }
            }
        }
    }
    out.sort_by_key(|u| (u.stop.is_some(), std::cmp::Reverse(u.start)));
    out
}

fn push(out: &mut Vec<Usage>, root: windows::Win32::System::Registry::HKEY, key: &str, sensor: Sensor, app: String, path: String, boot: u64) {
    let Some(start) = reg::qword(root, key, "LastUsedTimeStart").filter(|v| *v > 0).map(filetime_secs) else { return };
    let stop = reg::qword(root, key, "LastUsedTimeStop").unwrap_or(0);
    // Un uso abierto de antes de encender el equipo es un programa que se cerró mal.
    let stop = if stop > 0 { Some(filetime_secs(stop)) } else { (start < boot).then_some(start) };
    out.push(Usage { sensor, app, path, start, stop });
}
