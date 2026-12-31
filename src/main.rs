#![windows_subsystem = "windows"]
//! Initial: cómo arranca tu PC y qué accesorios usa. Todo local.
use initial_core::config::{self, Store};
use initial_core::{crash, engine, lang, t};
use initial_core::ui::App;
use initial_core::win::shell::{self, TrayAction};
use initial_core::win::update;
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn main() {
    shell::safe_libraries();
    lang::set(config::language(&shell::data_dir()));
    let hidden = std::env::args().any(|a| a == "--oculto");
    // Va antes que todo lo demás: si esta es una versión nueva, reemplaza a la que ya está.
    if !hidden && update::offer() {
        return;
    }
    if !shell::single_instance(hidden) {
        return;
    }
    if !shell::adopt_old_name() {
        shell::info("Initial", t!("Accesories Gateway, la versión anterior, sigue abierta. Ciérrala desde su ícono en la bandeja, con Salir, y vuelve a abrir Initial."));
        return;
    }
    crash::install(shell::data_dir());
    let updated = std::env::args().any(|a| a == update::UPDATED);
    match catch_unwind(AssertUnwindSafe(|| run(hidden, updated))) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => shell::error("Initial", &t!("No se pudo abrir la ventana: {0}", e)),
        Err(_) => {
            shell::remove_icon();
            shell::error("Initial", &t!("Initial se cerró por una falla. Vuelve a abrirla.\n\nEl detalle quedó solo en esta PC, en {0}. Si se repite, escríbeme desde Configuración, Soporte.", crash::place()));
        }
    }
}

fn run(hidden: bool, updated: bool) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::new(shell::data_dir())?;
    shell::remember_exe();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Initial")
            .with_inner_size([1180.0, 800.0])
            .with_min_inner_size([1080.0, 680.0])
            .with_icon(icon)
            .with_visible(!hidden),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Initial",
        options,
        Box::new(move |cc| {
            let hwnd = match cc.window_handle()?.as_raw() {
                RawWindowHandle::Win32(h) => h.hwnd.get(),
                _ => return Err(t!("ventana no compatible").into()),
            };
            let ctx = cc.egui_ctx.clone();
            let (handle, changed) = engine::start(store, hidden, Box::new(move || ctx.request_repaint()));
            let (h, ctx) = (handle.clone(), cc.egui_ctx.clone());
            shell::start(
                changed,
                Box::new(move |a| match a {
                    TrayAction::Open => {
                        shell::show_window(hwnd, true);
                        ctx.request_repaint();
                    }
                    TrayAction::ToggleAuto => h.edit(|c| c.auto = !c.auto),
                    TrayAction::ToggleMic => h.edit(|c| c.mic_block = !c.mic_block),
                    TrayAction::Setup(id) => h.send(engine::Cmd::Activate(id)),
                    TrayAction::Quit => h.quit(),
                }),
            );
            Ok(Box::new(App::new(cc, handle, hwnd, hidden, updated)))
        }),
    )?;
    Ok(())
}
