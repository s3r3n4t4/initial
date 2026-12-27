//! Lista el silencio de cada micrófono. Con `atacar`, intenta quitarlo y mide cuánto tarda en volver.
use initial_core::{model::Kind, win};
use std::time::{Duration, Instant};

fn main() {
    win::init_com();
    let (tx, _rx) = std::sync::mpsc::channel();
    let a = win::audio::Audio::new(tx).unwrap();
    for d in a.devices(&win::pnp::bluetooth(false)).iter().filter(|d| d.kind == Kind::Microphone) {
        println!("{}: silencio={:?}", d.name, a.muted(&d.sys_id));
        if std::env::args().skip(1).any(|x| x == d.name) {
            println!("   se silencia: {:?}", a.set_mute(&d.sys_id, true));
        }
        if std::env::args().any(|x| x == "atacar") {
            a.set_mute(&d.sys_id, false).unwrap();
            let t = Instant::now();
            while a.muted(&d.sys_id) != Some(true) && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("   volvió a silencio={:?} en {:?}", a.muted(&d.sys_id), t.elapsed());
        }
    }
}
