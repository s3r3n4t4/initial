//! Muestra monitores, programas y ventanas que ve Initial Setup. No mueve ni abre nada.
use initial_core::setup::{capture, owner};
use initial_core::win::desktop;
use std::time::Instant;

fn main() {
    desktop::init_shell_thread();
    // Igual que la app: medidas en pixeles reales.
    unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.ok();
    println!("MONITORES");
    let monitors = desktop::monitors();
    for m in &monitors {
        println!("  {} {:?} libre {:?} principal {}", m.name, m.area, m.work, m.primary);
    }
    let t = Instant::now();
    let apps = desktop::installed();
    let icons = apps.iter().filter(|a| a.icon.is_some()).count();
    let pale: Vec<_> = apps.iter().filter(|a| a.icon.as_ref().is_some_and(|i| i.pale)).map(|a| a.name.as_str()).collect();
    println!("PROGRAMAS {} ({icons} con ícono, {} con ejecutable) en {:?}\n  claros: {pale:?}", apps.len(), apps.iter().filter(|a| !a.exe.is_empty()).count(), t.elapsed());
    println!("VENTANAS");
    let t = Instant::now();
    let wins = desktop::windows();
    let took = t.elapsed();
    let own = desktop::starts_with_windows();
    for w in &wins {
        let o = owner(&apps, w);
        println!("  {} -> {:?} {:?} {:?} cambia {} inicia {}", w.exe.rsplit('\\').next().unwrap_or(""), o.map(|o| o.name.as_str()), w.show, w.area, w.resizable, o.is_some_and(|o| desktop::is_started_by(&own, &o.target, &o.exe)));
    }
    println!("  leídas en {took:?}");
    println!("ACOMODO {}", capture(&wins, &apps, &monitors).len());
}
