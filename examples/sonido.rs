//! Prueba el sonido de una salida y mide lo que de verdad llega a ella, por lado.
//! Sin argumentos solo enumera las salidas.
use initial_core::model::{Kind, Conn};
use initial_core::win::{self, audio::Audio, pnp, sound};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::HSTRING;

fn main() {
    win::init_com();
    let want = std::env::args().nth(1);
    // Con un segundo dato, usa ese volumen durante la prueba y luego deja todo como estaba.
    let level: Option<u8> = std::env::args().nth(2).and_then(|v| v.parse().ok());
    let audio = Audio::new(std::sync::mpsc::channel().0).unwrap();
    let all = audio.devices(&pnp::bluetooth(false));
    let before = audio.default_id(false, false);
    for d in all.iter().filter(|d| d.kind != Kind::Microphone && d.conn != Conn::Virtual) {
        println!("{:<34} volumen={:?} silencio={:?} en uso={}", d.name, audio.volume(&d.sys_id), audio.muted(&d.sys_id), before.as_ref() == Some(&d.sys_id));
        if want.as_ref() != Some(&d.name) {
            continue;
        }
        let (id, volume) = (d.sys_id.clone(), audio.volume(&d.sys_id));
        let mute = audio.muted(&id) == Some(true);
        if let Some(v) = level {
            println!("  poner {v}: {:?} {:?}", audio.set_volume(&id, v), audio.set_mute(&id, false));
            std::thread::sleep(Duration::from_millis(800));
            println!("  quedó volumen={:?} silencio={:?}", audio.volume(&id), audio.muted(&id));
        }
        let meter: IAudioMeterInformation = unsafe {
            let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            list.GetDevice(&HSTRING::from(&id)).unwrap().Activate(CLSCTX_ALL, None).unwrap()
        };
        let n = unsafe { meter.GetMeteringChannelCount() }.unwrap() as usize;
        let t = Instant::now();
        let playing = std::thread::spawn({
            let id = id.clone();
            move || {
                win::init_com();
                sound::play(&id)
            }
        });
        while !playing.is_finished() {
            let mut peaks = vec![0f32; n];
            unsafe { meter.GetChannelsPeakValues(&mut peaks) }.unwrap();
            println!("  {:>5} ms {}", t.elapsed().as_millis(), peaks.iter().map(|p| format!("{p:.3}")).collect::<Vec<_>>().join("  "));
            std::thread::sleep(Duration::from_millis(250));
        }
        println!("  {:?} en {:?}", playing.join().unwrap(), t.elapsed());
        if let (Some(_), Some(v)) = (level, volume) {
            let _ = (audio.set_volume(&id, v), audio.set_mute(&id, mute));
        }
        println!("  sigue igual: en uso={} volumen={}", audio.default_id(false, false) == before, audio.volume(&id) == volume);
    }
}
