//! Muestra cómo ve Initial los monitores de esta PC. Solo lee: lo único que pregunta a Windows
//! es si aceptaría el modo que ya tiene cada uno.
use initial_core::win::display;

fn main() {
    let s = display::screens();
    println!("pantalla de respaldo: {:?}", s.stand_in);
    for d in &s.devices {
        let now = s.now.get(&d.sys_id);
        let modes = s.modes.get(&d.sys_id).map(Vec::as_slice).unwrap_or_default();
        println!("{} ({}): ahora {:?}, {} modos", d.name, d.detail, now, modes.len());
        for m in modes.iter().take(4) {
            println!("   {} a {} Hz", m.size(), m.hz);
        }
        if let Some(now) = now {
            println!("   Windows acepta el modo actual: {:?}", display::set_mode(&d.sys_id, *now, true));
            println!("   lo ofrece en su lista: {}", initial_core::logic::nearest(modes, *now) == Some(*now));
            for turn in 0..4 {
                let to = initial_core::model::Screen { turn, ..*now };
                println!("   giro {turn}: {:?}", display::set_mode(&d.sys_id, to, true));
            }
        }
    }
}
