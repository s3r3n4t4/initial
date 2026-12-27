//! Qué dice cada salida de su volumen y si conserva un cambio. No suena nada y al final lo regresa.
//! Sin argumentos solo lee.
use initial_core::win::{self, audio::Audio, pnp};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::HSTRING;

fn main() {
    win::init_com();
    let mut args = std::env::args().skip(1);
    let (name, level) = (args.next(), args.next().and_then(|v| v.parse::<f32>().ok()));
    let audio = Audio::new(std::sync::mpsc::channel().0).unwrap();
    let list: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.unwrap();
    for d in audio.devices(&pnp::bluetooth(false)).iter().filter(|d| d.key.starts_with("out:")) {
        let v: IAudioEndpointVolume = unsafe { list.GetDevice(&HSTRING::from(&d.sys_id)).unwrap().Activate(CLSCTX_ALL, None).unwrap() };
        let read = || unsafe { (v.GetMasterVolumeLevelScalar().unwrap(), v.GetMasterVolumeLevel().unwrap()) };
        let (mut lo, mut hi, mut step) = (0.0, 0.0, 0.0);
        unsafe { v.GetVolumeRange(&mut lo, &mut hi, &mut step) }.unwrap();
        let (mut at, mut steps) = (0, 0);
        unsafe { v.GetVolumeStepInfo(&mut at, &mut steps) }.unwrap();
        println!("{} [{}] {:?}\n   nivel={:?} rango={lo}..{hi} dB paso={step} pasos={steps} hardware={:#b} canales={:?}", d.detail, d.key, d.conn, read(), unsafe { v.QueryHardwareSupport() }.unwrap(), unsafe { v.GetChannelCount() });
        let Some(level) = level.filter(|_| name.as_ref() == Some(&d.name)) else { continue };
        let before = read().0;
        let t = Instant::now();
        println!("   poner {level}: {:?}", unsafe { v.SetMasterVolumeLevelScalar(level / 100.0, std::ptr::null()) });
        let mut last = (-1.0, 0.0);
        while t.elapsed() < Duration::from_secs(4) {
            if read() != last {
                last = read();
                println!("   {:>7} µs {last:?}", t.elapsed().as_micros());
            }
        }
        let _ = unsafe { v.SetMasterVolumeLevelScalar(before, std::ptr::null()) };
    }
}
