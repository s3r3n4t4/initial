//! Sonido de prueba para una bocina o unos audífonos.
//!
//! Se genera aquí mismo y va directo a esa salida: no cambia cuál está en uso ni su volumen.
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result};

const RATE: u32 = 48_000;
/// Cuándo empieza y termina cada nota, su tono y en qué lados suena.
/// El silencio del principio da tiempo a que despierte un accesorio inalámbrico.
const NOTES: [(f32, f32, f32, [f32; 2]); 3] = [
    (0.4, 1.2, 523.25, [1.0, 0.0]),
    (1.3, 2.1, 659.25, [0.0, 1.0]),
    (2.2, 3.4, 783.99, [1.0, 1.0]),
];
pub const SECONDS: f32 = 3.5;

/// Los dos lados del sonido en ese instante.
fn sample(t: f32) -> [f32; 2] {
    let Some((from, to, tone, sides)) = NOTES.iter().find(|n| (n.0..n.1).contains(&t)) else { return [0.0; 2] };
    let at = t - from;
    // Entra y sale poco a poco para que no truene.
    let soft = (at / 0.02).min((to - t) / 0.08).clamp(0.0, 1.0) * (-2.0 * at).exp();
    let wave = |k: f32| (at * tone * k * std::f32::consts::TAU).sin();
    let v = 0.25 * soft * (wave(1.0) + 0.25 * wave(2.0)) / 1.25;
    sides.map(|s| v * s)
}

/// Reproduce el sonido y regresa cuando termina. Nunca tarda más de 5 segundos.
pub fn play(id: &str) -> Result<()> {
    unsafe {
        let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = list.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // Windows lo convierte al formato de cada salida. La duración va en unidades de 100 ns.
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
        let size = client.GetBufferSize()?;
        let out: IAudioRenderClient = client.GetService()?;
        let total = (SECONDS * RATE as f32) as u32;
        let (mut done, mut started) = (0, false);
        let end = Instant::now() + Duration::from_millis(4_800);
        while Instant::now() < end {
            let waiting = client.GetCurrentPadding()?;
            if done == total && waiting == 0 {
                break;
            }
            let n = (size - waiting).min(total - done);
            if n > 0 {
                let buf = std::slice::from_raw_parts_mut(out.GetBuffer(n)?.cast::<[i16; 2]>(), n as usize);
                for (i, f) in buf.iter_mut().enumerate() {
                    *f = sample((done + i as u32) as f32 / RATE as f32).map(|v| (v * f32::from(i16::MAX)) as i16);
                }
                out.ReleaseBuffer(n, 0)?;
                done += n;
            }
            if !started {
                client.Start()?;
                started = true;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        client.Stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_plays_left_then_right_then_both_and_stays_soft() {
        let loud = |from: f32, to: f32| {
            let mut max = [0f32; 2];
            for i in (from * RATE as f32) as u32..(to * RATE as f32) as u32 {
                let s = sample(i as f32 / RATE as f32);
                max = [max[0].max(s[0].abs()), max[1].max(s[1].abs())];
            }
            max
        };
        let [l, r] = loud(0.4, 1.2);
        assert!(l > 0.1 && r == 0.0);
        let [l, r] = loud(1.3, 2.1);
        assert!(l == 0.0 && r > 0.1);
        let [l, r] = loud(2.2, 3.4);
        assert!(l > 0.1 && l == r);
        assert!(loud(0.0, SECONDS).iter().all(|v| *v <= 0.25));
        assert_eq!(loud(3.4, SECONDS), [0.0; 2]);
        const { assert!(SECONDS < 4.8) };
    }
}
