//! El nivel de cada micrófono en Windows. Con un nombre y un número, lo cambia.
use initial_core::win::{self, audio::Audio, pnp};

fn main() {
    win::init_com();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let audio = Audio::new(std::sync::mpsc::channel().0).unwrap();
    for d in audio.devices(&pnp::bluetooth(false)).iter().filter(|d| d.key.starts_with("in:")) {
        if let [name, level] = &args[..]
            && *name == d.name
        {
            println!("{:?}", audio.set_volume(&d.sys_id, level.parse().unwrap()));
        }
        println!("{:<34} nivel={:?} silencio={:?}", d.name, audio.volume(&d.sys_id), audio.muted(&d.sys_id));
    }
}
