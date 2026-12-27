//! Prueba de ida y vuelta en este equipo. Cada ajuste regresa a su valor.
use initial_core::model::{Conn, Kind, Sensor};
use initial_core::win;
use windows::Win32::Media::Audio::eCommunications;

fn main() {
    win::init_com();
    let busy = win::sensors::usage().iter().any(|u| u.sensor == Sensor::Microphone && u.stop.is_none());
    let (tx, rx) = std::sync::mpsc::channel();
    let a = win::audio::Audio::new(tx).unwrap();
    let devices = a.devices(&win::pnp::bluetooth(false));
    let before = a.default_id(true, true);
    if busy {
        println!("micrófono en uso: no se prueba el cambio");
    } else if let (Some(old), Some(other)) = (&before, devices.iter().find(|d| d.kind == Kind::Microphone && Some(&d.sys_id) != before.as_ref() && d.conn != Conn::Virtual)) {
        let music = a.default_id(false, false);
        println!("cambiar a {}: {:?}", other.name, a.set_default_role(&other.sys_id, eCommunications));
        println!("quedó aplicado: {}", a.default_id(true, true).as_ref() == Some(&other.sys_id));
        println!("regresar: {:?}", a.set_default_role(old, eCommunications));
        println!("restaurado: {}", a.default_id(true, true) == before);
        println!("salida intacta: {}", music == a.default_id(false, false));
        println!("avisos de Windows recibidos: {}", rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok());
    }
    if let Some(d) = devices.iter().find(|d| d.kind == Kind::Headphones && Some(&d.sys_id) != a.default_id(false, false).as_ref() && d.conn != Conn::Virtual) {
        let v = a.volume(&d.sys_id).unwrap();
        let t = if v > 50 { v - 7 } else { v + 7 };
        a.set_volume(&d.sys_id, t).unwrap();
        println!("volumen de {}: {v} -> {:?}", d.name, a.volume(&d.sys_id));
        a.set_volume(&d.sys_id, v).unwrap();
        println!("volumen restaurado: {}", a.volume(&d.sys_id) == Some(v));
    }
    let s = win::display::screens();
    for d in &s.devices {
        println!("principal {} (solo validar): {:?}", d.name, win::display::set_primary(&d.sys_id, true));
    }
    let m = win::input::mouse();
    let mut t = m;
    t.speed = if m.speed > 1 { m.speed - 1 } else { 2 };
    t.scroll = m.scroll + 1;
    win::input::set_mouse(t);
    let mid = win::input::mouse();
    win::input::set_mouse(m);
    println!("mouse aplicado: {}, restaurado: {}", mid == t, win::input::mouse() == m);
}
