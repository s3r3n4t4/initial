//! Muestra lo que la app detecta, sin cambiar nada.
use initial_core::{logic, win};

fn main() {
    win::init_com();
    let (tx, _rx) = std::sync::mpsc::channel();
    let bt = win::pnp::bluetooth(false);
    let audio = win::audio::Audio::new(tx).expect("audio");
    let screens = win::display::screens();
    let mut all = audio.devices(&bt);
    all.extend(screens.devices);
    all.extend(win::pnp::mice(&bt));
    all.extend(win::pnp::keyboards(&bt));
    all.extend(win::pnp::webcams());
    logic::dedupe_keys(&mut all);
    for d in &all {
        println!("{:<14} {:<16} {:<44} bat={:?} vol={:?}\n    {}\n    {} | {:?}", d.kind.label(), d.conn.label(), d.name, d.battery,
            d.key.starts_with("out").then(|| audio.volume(&d.sys_id)).flatten(), d.key, d.detail, d.driver);
    }
    let t = std::time::Instant::now();
    let past = win::remembered(Some(&audio));
    println!("\nRecordados por Windows, en {:?}:", t.elapsed());
    for p in &past {
        let twin = all.iter().any(|d| logic::base(&d.key) == logic::base(&p.device.key));
        println!("  {:<14} {:<16} {:<34} {:?} {} {}", p.device.kind.label(), p.device.conn.label(), p.device.name, p.seen.map(win::local_day), p.device.key, if twin { "(ya conectado)" } else { "" });
    }
    println!();
    for d in &all {
        println!("fabricante {:<34} {:?} {:?}", d.name, initial_core::makers::of_device(d).map(|m| m.name), d.hw_ids.first());
    }
    let name = |id: Option<String>| id.and_then(|i| all.iter().find(|d| d.sys_id == i).map(|d| d.name.clone()));
    println!("\nsalida={:?} llamadas={:?}", name(audio.default_id(false, false)), name(audio.default_id(false, true)));
    println!("micro={:?} llamadas={:?}", name(audio.default_id(true, false)), name(audio.default_id(true, true)));
    println!("principal={:?}", name(screens.primary));
    println!("mouse={:?} teclado={:?} {:?}", win::input::mouse(), win::input::default_layout(), win::input::layouts());
    for u in win::sensors::usage().iter().take(6) {
        println!("{:?} {} {} {:?}", u.sensor, u.app, win::local_time(u.start), u.stop.map(win::local_time));
    }
    let t = std::time::Instant::now();
    println!("Windows Update sin conexión: {:#?} en {:?}", win::updates::search(false), t.elapsed());
}
