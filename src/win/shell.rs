//! Ícono de la bandeja, avisos, instancia única e inicio con Windows.
use super::reg;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, SetDllDirectoryW};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, PCWSTR, w};

/// Nombre interno. En desarrollo, una prueba con sus propios datos no se mezcla con la app abierta.
fn tagged(name: &str) -> String {
    #[cfg(debug_assertions)]
    if std::env::var_os("INITIAL_DATOS").is_some() {
        return format!("{name}-prueba");
    }
    name.into()
}

fn class_name() -> &'static HSTRING {
    static CLASS: OnceLock<HSTRING> = OnceLock::new();
    CLASS.get_or_init(|| HSTRING::from(tagged("InitialTray")))
}

const MSG_ICON: u32 = WM_APP + 1;
const MSG_BALLOON: u32 = WM_APP + 2;
const MSG_SHOW: u32 = WM_APP + 3;
const MSG_TIP: u32 = WM_APP + 4;
/// Una versión nueva va a ocupar su lugar.
const MSG_QUIT: u32 = WM_APP + 5;
const ID_OPEN: usize = 1;
const ID_AUTO: usize = 2;
const ID_QUIT: usize = 3;
const ID_MIC: usize = 4;
/// A partir de aquí, un setup por número.
const ID_SETUP: usize = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TrayAction {
    Open,
    ToggleAuto,
    ToggleMic,
    /// Activar el setup con ese número.
    Setup(u32),
    Quit,
}

struct Tray {
    hwnd: HWND,
    icon: HICON,
    changed: Sender<()>,
    action: Box<dyn Fn(TrayAction)>,
    taskbar_created: u32,
}

struct Note {
    title: String,
    text: String,
    warning: bool,
    /// Accesorio que se abre al tocarlo.
    device: Option<String>,
}

/// Accesorio del último aviso, y el que el usuario tocó.
static SHOWN: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static TOUCHED: Mutex<Option<String>> = Mutex::new(None);

/// Accesorio del aviso que el usuario acaba de tocar.
pub fn touched() -> Option<String> {
    TOUCHED.lock().unwrap_or_else(|e| e.into_inner()).take()
}

thread_local!(static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) });
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static AUTO: AtomicBool = AtomicBool::new(true);
static MIC: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
/// La PC acaba de despertar: los monitores pueden haber vuelto de otra forma.
static WOKE: AtomicBool = AtomicBool::new(false);
/// Los setups con su nombre, y cuál está activo.
static SETUPS: Mutex<(Vec<(u32, String)>, u32)> = Mutex::new((Vec::new(), 0));
/// Avisos por mostrar. Van aquí y no dentro del mensaje: cualquier programa puede mandar uno falso.
static NOTES: Mutex<VecDeque<Note>> = Mutex::new(VecDeque::new());
/// Al iniciar sesión la barra puede tardar en aceptar el ícono: se insiste.
const RETRY: usize = 1;

fn tip() -> &'static str {
    if BUSY.load(Ordering::Relaxed) {
        t!("Initial: acomodando tus programas")
    } else if MIC.load(Ordering::Relaxed) {
        t!("Initial: micrófonos bloqueados")
    } else {
        "Initial"
    }
}

fn data(t: &Tray) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: t.hwnd, uID: 1, ..Default::default() }
}

fn copy(dst: &mut [u16], s: &str) {
    let max = dst.len() - 1;
    for (d, c) in dst[..max].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

fn show_icon(t: &Tray) {
    let mut d = data(t);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = MSG_ICON;
    d.hIcon = t.icon;
    copy(&mut d.szTip, tip());
    unsafe {
        // Si ya estaba, agregarlo falla y modificarlo no.
        if Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
            let _ = KillTimer(Some(t.hwnd), RETRY);
            show_notes(t);
        } else {
            SetTimer(Some(t.hwnd), RETRY, 2000, None);
        }
    }
}

fn next_note() -> Option<Note> {
    NOTES.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
}

fn show_notes(t: &Tray) {
    while let Some(note) = next_note() {
        let mut d = data(t);
        d.uFlags = NIF_INFO;
        if note.warning {
            d.dwInfoFlags = NIIF_WARNING;
        } else {
            (d.dwInfoFlags, d.hBalloonIcon) = (NIIF_USER, t.icon);
        }
        copy(&mut d.szInfoTitle, &note.title);
        copy(&mut d.szInfo, &note.text);
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool() {
            // Todavía no hay ícono: espera a que lo haya.
            NOTES.lock().unwrap_or_else(|e| e.into_inner()).push_front(note);
            unsafe { SetTimer(Some(t.hwnd), RETRY, 2000, None) };
            return;
        }
        // Windows no dice cuál aviso se tocó. Uno normal no borra el accesorio de hace un momento;
        // una advertencia sí, para no llevar a otro lado.
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = note.device {
            *shown = Some((d, Instant::now()));
        } else if note.warning || shown.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(60)) {
            *shown = None;
        }
    }
}

fn run(a: TrayAction) {
    // Se toma prestado solo mientras dura la llamada; la acción no vuelve a entrar aquí.
    TRAY.with_borrow(|t| {
        if let Some(t) = t {
            (t.action)(a)
        }
    });
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        MSG_ICON => match lp.0 as u32 {
            WM_LBUTTONUP => run(TrayAction::Open),
            NIN_BALLOONUSERCLICK => {
                *TOUCHED.lock().unwrap_or_else(|e| e.into_inner()) = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).take().map(|s| s.0);
                run(TrayAction::Open)
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => unsafe { menu(hwnd) },
            _ => {}
        },
        MSG_SHOW => run(TrayAction::Open),
        MSG_QUIT => run(TrayAction::Quit),
        MSG_TIP => TRAY.with_borrow(|t| {
            if let Some(t) = t {
                let mut d = data(t);
                d.uFlags = NIF_TIP;
                copy(&mut d.szTip, tip());
                let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
            }
        }),
        MSG_BALLOON => TRAY.with_borrow(|t| {
            if let Some(t) = t {
                show_notes(t);
            }
        }),
        WM_TIMER if wp.0 == RETRY => TRAY.with_borrow(|t| {
            if let Some(t) = t {
                show_icon(t);
            }
        }),
        WM_DEVICECHANGE | WM_DISPLAYCHANGE | WM_POWERBROADCAST => {
            // PBT_APMRESUMESUSPEND y PBT_APMRESUMEAUTOMATIC.
            if msg == WM_POWERBROADCAST && matches!(wp.0, 7 | 18) {
                WOKE.store(true, Ordering::Relaxed);
            }
            TRAY.with_borrow(|t| {
                if let Some(t) = t {
                    let _ = t.changed.send(());
                }
            });
            return LRESULT(1);
        }
        _ => {
            let recreate = TRAY.with_borrow(|t| t.as_ref().is_some_and(|t| msg == t.taskbar_created));
            if recreate {
                TRAY.with_borrow(|t| t.as_ref().map(show_icon));
            }
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
    }
    LRESULT(0)
}

unsafe fn menu(hwnd: HWND) {
    let choice = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let check = if AUTO.load(Ordering::Relaxed) { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(m, MF_STRING, ID_OPEN, &HSTRING::from(t!("Abrir")));
        let (setups, active) = SETUPS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // Con uno solo no hay a cuál cambiar.
        if setups.len() > 1 {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            // Mientras abre o cierra programas no se empieza otro cambio.
            let busy = if BUSY.load(Ordering::Relaxed) { MF_GRAYED } else { MF_ENABLED };
            for (id, name) in &setups {
                // En un menú, "&" subraya la letra que sigue.
                let _ = AppendMenuW(m, MF_STRING | busy, ID_SETUP + *id as usize, &HSTRING::from(name.replace('&', "&&")));
            }
            let (first, last) = (setups[0].0, setups[setups.len() - 1].0);
            let _ = CheckMenuRadioItem(m, ID_SETUP as u32 + first, ID_SETUP as u32 + last, ID_SETUP as u32 + active, MF_BYCOMMAND.0);
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        }
        let _ = AppendMenuW(m, MF_STRING | check, ID_AUTO, &HSTRING::from(t!("Activar accesorios")));
        let mic = MIC.load(Ordering::Relaxed);
        let _ = AppendMenuW(m, MF_STRING | if mic { MF_CHECKED } else { MF_UNCHECKED }, ID_MIC, &HSTRING::from(t!("Bloquear micrófonos")));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, ID_QUIT, &HSTRING::from(if mic { t!("Salir (los micrófonos seguirán en silencio)") } else { t!("Salir") }));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        c.0 as usize
    };
    match choice {
        ID_OPEN => run(TrayAction::Open),
        ID_AUTO => run(TrayAction::ToggleAuto),
        ID_MIC => run(TrayAction::ToggleMic),
        ID_QUIT => run(TrayAction::Quit),
        id if id >= ID_SETUP => run(TrayAction::Setup((id - ID_SETUP) as u32)),
        _ => {}
    }
}

/// Arranca la bandeja en su propio hilo. `changed` recibe un aviso cuando algo se conecta.
pub fn start(changed: Sender<()>, action: Box<dyn Fn(TrayAction) + Send>) {
    std::thread::spawn(move || unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let inst = HINSTANCE(module.0);
        let icon = LoadImageW(Some(inst), PCWSTR(std::ptr::without_provenance(1)), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: PCWSTR(class_name().as_ptr()), ..Default::default() };
        RegisterClassW(&class);
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, class_name(), w!("Initial"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None) else {
            return;
        };
        let t = Tray { hwnd, icon, changed, action, taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")) };
        show_icon(&t);
        TRAY.set(Some(t));
        WINDOW.store(hwnd.0 as isize, Ordering::Release);
        // Por si llegó un aviso justo mientras se creaba.
        let _ = PostMessageW(Some(hwnd), MSG_BALLOON, WPARAM(0), LPARAM(0));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}

fn window() -> Option<HWND> {
    let h = WINDOW.load(Ordering::Acquire);
    (h != 0).then_some(HWND(h as *mut _))
}

/// Estado que muestra el menú de la bandeja.
pub fn set_state(auto: bool, mic_block: bool) {
    AUTO.store(auto, Ordering::Relaxed);
    if MIC.swap(mic_block, Ordering::Relaxed) != mic_block {
        refresh_tip();
    }
}

/// Los setups que ofrece el menú de la bandeja.
pub fn set_setups(all: Vec<(u32, String)>, active: u32) {
    *SETUPS.lock().unwrap_or_else(|e| e.into_inner()) = (all, active);
}

/// Trae la ventana de la app al frente.
pub fn show() {
    if let Some(h) = window() {
        let _ = unsafe { PostMessageW(Some(h), MSG_SHOW, WPARAM(0), LPARAM(0)) };
    }
}

/// Mientras abre y acomoda programas, el ícono lo dice.
/// Si la PC despertó desde la última vez que se preguntó.
pub fn woke() -> bool {
    WOKE.swap(false, Ordering::Relaxed)
}

pub fn set_busy(busy: bool) {
    if BUSY.swap(busy, Ordering::Relaxed) != busy {
        refresh_tip();
    }
}

fn refresh_tip() {
    if let Some(h) = window() {
        let _ = unsafe { PostMessageW(Some(h), MSG_TIP, WPARAM(0), LPARAM(0)) };
    }
}

/// Algo que revisar.
pub fn balloon(title: &str, text: &str) {
    add_note(title, text, true, None);
}

/// Una buena noticia: sale con el ícono de la app y no como advertencia.
pub fn notice(title: &str, text: &str) {
    add_note(title, text, false, None);
}

/// Como `notice`, y al tocarla la app abre ese accesorio.
pub fn offer(title: &str, text: &str, device: Option<String>) {
    add_note(title, text, false, device);
}

fn add_note(title: &str, text: &str, warning: bool, device: Option<String>) {
    {
        let mut n = NOTES.lock().unwrap_or_else(|e| e.into_inner());
        n.push_back(Note { title: title.into(), text: text.into(), warning, device });
        // Sin ícono, los más viejos ya no dicen nada útil.
        while n.len() > 10 {
            n.pop_front();
        }
    }
    if let Some(h) = window() {
        let _ = unsafe { PostMessageW(Some(h), MSG_BALLOON, WPARAM(0), LPARAM(0)) };
    }
}

pub fn remove_icon() {
    if let Some(h) = window() {
        let d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() };
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
    }
}

/// `true` si esta es la única copia abierta. Si no, muestra la que ya existe.
/// `quiet`: la abrió Windows, así que no interrumpe con avisos.
pub fn single_instance(quiet: bool) -> bool {
    static KEEP: OnceLock<isize> = OnceLock::new();
    let made = unsafe { CreateMutexW(None, false, &HSTRING::from(tagged(r"Local\Initial-30205B02-CE85-4FF2-9F49-6C851026FEE0"))).map(|h| (h, GetLastError() == ERROR_ALREADY_EXISTS)) };
    match made {
        Ok((h, false)) => {
            let _ = KEEP.set(h.0 as isize);
            return true;
        }
        // La otra puede estar terminando de abrir.
        Ok(_) => {
            for _ in 0..20 {
                if unsafe { show_other() } {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
        // Windows no deja ni verla: corre con más permisos.
        Err(_) => {}
    }
    if !quiet {
        info("Initial", t!("Initial ya está abierta, pero no se pudo mostrar su ventana. Búscala en la bandeja. Si la abriste como administrador, ciérrala y ábrela normal: no necesita esos permisos."));
    }
    false
}

/// La ventana de bandeja de la copia que ya está abierta.
pub fn other_window() -> Option<HWND> {
    unsafe { FindWindowW(class_name(), None) }.ok()
}

/// Le pide a la copia abierta que se cierre, como con Salir.
pub fn ask_to_quit() {
    if let Some(w) = other_window() {
        let _ = unsafe { PostMessageW(Some(w), MSG_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

unsafe fn show_other() -> bool {
    unsafe {
        let Some(w) = other_window() else { return false };
        // Windows solo deja pasar al frente a quien se lo cede el proceso activo.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(w), MSG_SHOW, WPARAM(0), LPARAM(0)).is_ok()
    }
}

pub fn show_window(hwnd: isize, visible: bool) {
    let h = HWND(hwnd as *mut _);
    unsafe {
        if visible {
            let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(h);
        } else {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

/// Vuelve invisible una ventana aunque Windows la considere abierta.
pub fn cloak(hwnd: isize, on: bool) {
    let v = windows::core::BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(HWND(hwnd as *mut _), DWMWA_CLOAK, &v as *const _ as *const _, 4) };
}

/// Abre algo con el programa que Windows le asigna.
fn open(what: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
}

/// Carpeta de Windows con sus propios programas. Con la ruta completa, nadie puede poner otro en su lugar.
fn system_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    unsafe { GetSystemDirectoryW(Some(&mut buf)) };
    super::from_wide(&buf).into()
}

/// Deja de buscar bibliotecas en la carpeta desde donde se abrió la app.
/// Las que se cargan al arrancar se protegen en `initial.manifest`.
pub fn safe_libraries() {
    let _ = unsafe { SetDllDirectoryW(w!("")) };
}

/// La página de Windows donde está ese driver: las opcionales van aparte.
pub fn open_update(optional: bool) {
    open(if optional { "ms-settings:windowsupdate-optionalupdates" } else { "ms-settings:windowsupdate" });
}

/// Lista de accesorios Bluetooth de Windows.
pub fn open_bluetooth() {
    open("ms-settings:bluetooth");
}

/// Donde Windows deja quitar un accesorio que no es Bluetooth. Pide permiso por su cuenta.
pub fn open_device_manager() {
    open(&system_dir().join("devmgmt.msc").display().to_string());
}

/// Abre en el navegador la página de un fabricante. Solo acepta los de la lista fija.
pub fn open_maker(m: &'static crate::makers::Maker) {
    open(m.url);
}

/// Publicación nueva en X con la mención ya escrita. Es fija: no lleva ningún dato de la app ni de la PC.
const SUPPORT: &str = "https://x.com/intent/post?text=%40salazarparis%20";

pub fn open_support() {
    open(SUPPORT);
}

/// Página pública con las versiones. Es fija y no lleva ningún dato.
const RELEASES: &str = "https://github.com/s3r3n4t4/initial/releases/latest";

pub fn open_releases() {
    open(RELEASES);
}

pub const LICENSES: &str = "licencias.txt";

/// Escribe las licencias junto a la configuración y las abre. `false` si no se pudieron escribir.
pub fn open_licenses() -> bool {
    let p = data_dir().join(LICENSES);
    let ok = std::fs::write(&p, include_str!("../../assets/licencias.txt")).is_ok();
    if ok {
        open(&p.display().to_string());
    }
    ok
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn run_name() -> String {
    tagged("Initial")
}

fn run_value() -> Option<String> {
    Some(format!("\"{}\" --oculto", std::env::current_exe().ok()?.display()))
}

/// El programa que Windows abre al iniciar sesión, si es uno de los nuestros.
pub fn autostart_exe() -> Option<PathBuf> {
    let v = reg::string(HKEY_CURRENT_USER, RUN, &run_name())?;
    Some(v.strip_prefix('"')?.split_once('"')?.0.into())
}

pub const PLACE: &str = "programa.txt";

/// Dónde estaba la app la última vez que se abrió.
pub fn remembered_exe() -> Option<PathBuf> {
    std::fs::read_to_string(data_dir().join(PLACE)).ok().map(|s| s.trim().into())
}

/// Lo anota, para que una versión nueva sepa cuál reemplazar.
pub fn remember_exe() {
    if let Ok(exe) = std::env::current_exe()
        && remembered_exe().as_ref() != Some(&exe)
    {
        let _ = std::fs::write(data_dir().join(PLACE), exe.display().to_string());
    }
}

pub fn autostart() -> bool {
    reg::string(HKEY_CURRENT_USER, RUN, &run_name()).is_some_and(|v| Some(v) == run_value())
}

pub fn set_autostart(on: bool) -> bool {
    if on { run_value().is_some_and(|v| reg::set_string(HKEY_CURRENT_USER, RUN, &run_name(), &v)) } else { reg::delete(HKEY_CURRENT_USER, RUN, &run_name()) }
}

/// Quita el inicio automático, si existe.
pub fn clear_autostart() -> bool {
    reg::string(HKEY_CURRENT_USER, RUN, &run_name()).is_none() || set_autostart(false)
}

/// Borra este ejecutable cuando la app termine: Windows no permite hacerlo mientras está abierto.
pub fn delete_self_on_exit() -> bool {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    // La ruta viaja en una variable, nunca dentro del texto del comando.
    const SCRIPT: &str = "$ErrorActionPreference='SilentlyContinue'; Wait-Process -Id $env:INITIAL_PID; \
        foreach($i in 1..20){ Remove-Item -LiteralPath $env:INITIAL_EXE -Force; \
        if(-not (Test-Path -LiteralPath $env:INITIAL_EXE)){ break }; Start-Sleep -Milliseconds 500 }";
    let Ok(exe) = std::env::current_exe() else { return false };
    let system = system_dir();
    let shell = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
    std::process::Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("INITIAL_EXE", exe)
        .env("INITIAL_PID", std::process::id().to_string())
        .current_dir(system)
        .creation_flags(NO_WINDOW)
        .spawn()
        .is_ok()
}

/// Carpeta de datos de la app, dentro del perfil del usuario. Es la local: la otra (Roaming)
/// se copia a un servidor en las PC de algunas empresas.
pub fn data_dir() -> PathBuf {
    // Solo en desarrollo: permite probar sin tocar la configuración real.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("INITIAL_DATOS") {
        return d.into();
    }
    known_folder(&FOLDERID_LocalAppData).join("Initial")
}

pub fn fonts_dir() -> PathBuf {
    known_folder(&FOLDERID_Fonts)
}

pub fn known_folder(id: &GUID) -> PathBuf {
    let path = unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    };
    path.unwrap_or_else(|| ".".into()).into()
}

const OLD_NAME: &str = "AccesoriesGateway";

/// La app se llamaba Accesories Gateway: trae sus datos y su inicio con Windows.
/// `false` si la versión anterior sigue abierta.
pub fn adopt_old_name() -> bool {
    unsafe {
        if let Ok(h) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\AccesoriesGateway")) {
            let _ = CloseHandle(h);
            return false;
        }
    }
    let new = data_dir();
    if new != known_folder(&FOLDERID_LocalAppData).join("Initial") {
        return true;
    }
    for old in ["Initial", OLD_NAME] {
        if !new.join("config.json").exists() {
            crate::config::adopt(&known_folder(&FOLDERID_RoamingAppData).join(old), &new);
        }
    }
    if reg::string(HKEY_CURRENT_USER, RUN, OLD_NAME).is_some() && set_autostart(true) {
        reg::delete(HKEY_CURRENT_USER, RUN, OLD_NAME);
    }
    true
}

pub fn info(title: &str, text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONINFORMATION) };
}

/// `true` si contestó que sí.
pub fn ask(title: &str, text: &str) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES }
}

pub fn error(title: &str, text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_support_page_is_fixed_and_carries_nothing_else() {
        assert_eq!(SUPPORT.split_once("?text="), Some(("https://x.com/intent/post", "%40salazarparis%20")));
    }

    #[test]
    fn the_releases_page_is_fixed_too() {
        assert!(RELEASES.starts_with("https://github.com/") && RELEASES.ends_with("/releases/latest") && !RELEASES.contains(['?', '#', '%', '@']), "{RELEASES}");
    }

    #[test]
    fn system_tools_are_opened_by_their_full_path() {
        assert!(system_dir().join("devmgmt.msc").is_file());
        assert!(system_dir().join(r"WindowsPowerShell\v1.0\powershell.exe").is_file());
    }
}
