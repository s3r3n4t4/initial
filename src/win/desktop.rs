//! Escritorio: monitores, ventanas abiertas, programas instalados, y abrir o acomodar.
use super::{display, from_wide, reg, shell};
use crate::browser::{self, Profile};
use crate::logic;
use crate::setup::{Area, Icon, Installed, Monitor, Show, StartApp, Target, Win};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR, w};

const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const LINK_ARGS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };
const LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

fn area(r: RECT) -> Area {
    Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// Monitores con su lugar en el escritorio, con las mismas claves que la lista de monitores.
pub fn monitors() -> Vec<Monitor> {
    let mut s = display::screens();
    logic::dedupe_keys(&mut s.devices);
    let mut out: Vec<Monitor> = vec![];
    for d in &s.devices {
        let Some(&(x, y)) = s.at.get(&d.sys_id) else { continue };
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let h = unsafe { MonitorFromPoint(POINT { x: x + 1, y: y + 1 }, MONITOR_DEFAULTTONEAREST) };
        // Dos monitores duplicados comparten el mismo lugar: basta con uno.
        if !unsafe { GetMonitorInfoW(h, &mut i) }.as_bool() || out.iter().any(|m| m.area == area(i.rcMonitor)) {
            continue;
        }
        let name = match d.key.rsplit_once('#') {
            Some((_, n)) => format!("{} ({n})", d.name),
            None => d.name.clone(),
        };
        out.push(Monitor { key: d.key.clone(), name, primary: i.dwFlags & 1 != 0, area: area(i.rcMonitor), work: area(i.rcWork) });
    }
    out
}

fn window_app_id(h: HWND) -> String {
    let get = || -> windows::core::Result<String> {
        let s: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(h)? };
        Ok(unsafe { s.GetValue(&APP_ID)? }.to_string())
    };
    get().unwrap_or_default()
}

/// Ejecutable e identificador de paquete del dueño de una ventana.
fn process(h: HWND) -> (String, String) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Default::default() };
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let exe = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).map(|_| from_wide(&buf)).unwrap_or_default();
        let mut buf = [0u16; 512];
        let mut n = buf.len() as u32;
        let id = if GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr()))) == ERROR_SUCCESS { from_wide(&buf) } else { String::new() };
        let _ = CloseHandle(p);
        (exe, id)
    }
}

/// Lo que se ve de una ventana. Windows le suma bordes invisibles para poder agarrarla.
fn visible(h: HWND) -> Option<Area> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) }.ok()?;
    Some(area(r))
}

fn outer(h: HWND) -> Option<Area> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(area(r))
}

fn describe(h: HWND) -> Option<Win> {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if !IsWindowVisible(h).as_bool()
            || GetWindowTextLengthW(h) == 0
            || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())
            || ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0
        {
            return None;
        }
        // Las que están en otro escritorio virtual o suspendidas no se ven.
        let mut hidden = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as *mut _, 4);
        let mut class = [0u16; 64];
        GetClassNameW(h, &mut class);
        if hidden != 0 || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&from_wide(&class).as_str()) {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let show = if IsIconic(h).as_bool() {
            Show::Min
        } else if IsZoomed(h).as_bool() {
            Show::Max
        } else {
            Show::Normal
        };
        let area = if show == Show::Normal {
            visible(h)?
        } else {
            // El tamaño que tendrá al restaurarla.
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(h, &mut p).ok()?;
            let normal = area(p.rcNormalPosition);
            match (show, outer(h)) {
                // Maximizada, el monitor es donde se ve; el tamaño guardado puede ser de otro.
                (Show::Max, Some(o)) => {
                    let (cx, cy) = o.center();
                    if o.contains(normal.center()) { normal } else { Area::new(cx - normal.w / 2, cy - normal.h / 2, normal.w, normal.h) }
                }
                _ => normal,
            }
        };
        if area.w < 120 || area.h < 60 {
            return None;
        }
        let (exe, package) = process(h);
        let own = window_app_id(h);
        let app_id = if own.is_empty() { package } else { own };
        let resizable = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        Some(Win { hwnd: h.0 as isize, exe, app_id, area, show, resizable })
    }
}

/// Ventanas abiertas, de adelante hacia atrás.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.into_iter().filter_map(describe).collect()
}

/// Estado actual de una ventana ya conocida. `None` si se cerró o se escondió.
pub fn window(hwnd: isize) -> Option<Win> {
    let h = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(Some(h)) }.as_bool() { None } else { describe(h) }
}

/// Le pide a una ventana que se cierre, como con su X: el programa puede preguntar antes.
/// `false`: Windows no deja tocarla.
pub fn close(hwnd: isize) -> bool {
    unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Si tiene un cuadro de diálogo encima esperando respuesta. `None`: el programa está ocupado.
pub fn asking(hwnd: isize) -> Option<bool> {
    let h = HWND(hwnd as *mut _);
    unsafe { if IsHungAppWindow(h).as_bool() { None } else { Some(!IsWindowEnabled(h).as_bool()) } }
}

/// Trae al frente una ventana que espera respuesta.
pub fn bring(hwnd: isize) {
    shell::show_window(hwnd, true);
}

/// Ordena esas ventanas entre sí, de adelante hacia atrás. No activa ninguna ni las pone delante de otras
/// que ya estaban delante de todas ellas.
pub fn stack(order: &[isize]) {
    unsafe {
        let topmost = |h: HWND| GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        // Las que siempre van encima tienen su propio orden, y ponerse detrás de una las contagia.
        let usable = |h: HWND| IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !IsHungAppWindow(h).as_bool() && !topmost(h);
        let want: Vec<isize> = order.iter().copied().filter(|h| usable(HWND(*h as *mut _))).collect();
        let now: Vec<isize> = windows().into_iter().map(|w| w.hwnd).filter(|h| want.contains(h)).collect();
        if now.len() < 2 || now == want {
            return;
        }
        let put = |h: isize, after: HWND| SetWindowPos(HWND(h as *mut _), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER).is_ok();
        if now[0] != want[0] {
            let above = GetWindow(HWND(now[0] as *mut _), GW_HWNDPREV).ok().filter(|h| !topmost(*h));
            put(want[0], above.unwrap_or(HWND_TOP));
        }
        let mut last = want[0];
        for h in &want[1..] {
            // Una de administrador no se deja mover: la siguiente va detrás de la anterior.
            if put(*h, HWND(last as *mut _)) {
                last = *h;
            }
        }
    }
}

/// Si alguien la está arrastrando en este momento.
pub fn being_moved(hwnd: isize) -> bool {
    unsafe {
        let t = GetWindowThreadProcessId(HWND(hwnd as *mut _), None);
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(t, &mut g).is_ok() && g.flags.0 & GUI_INMOVESIZE.0 != 0
    }
}

/// Lleva una ventana a su lugar sin quitarle el foco a la que se está usando.
/// `false`: Windows no deja tocarla.
pub fn place(w: &Win, to: Area, show: Show, resizable: bool) -> bool {
    let h = HWND(w.hwnd as *mut _);
    unsafe {
        if w.show != Show::Normal {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
        }
        // Dos veces: al cambiar de monitor, algunos programas se reescalan solos y pierden el tamaño.
        for _ in 0..2 {
            let (Some(o), Some(v)) = (outer(h), visible(h)) else { return false };
            let (l, t) = (v.x - o.x, v.y - o.y);
            let (r, b) = (o.right() - v.right(), o.bottom() - v.bottom());
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | if resizable { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOSIZE };
            if SetWindowPos(h, None, to.x - l, to.y - t, to.w + l + r, to.h + t + b, flags).is_err() {
                return false;
            }
        }
        match show {
            Show::Max if resizable => drop(ShowWindow(h, SW_MAXIMIZE)),
            Show::Min => drop(ShowWindow(h, SW_SHOWMINNOACTIVE)),
            _ => {}
        }
    }
    true
}

fn parse_name(t: &Target) -> String {
    match t {
        Target::App(id) => format!(r"shell:AppsFolder\{id}"),
        Target::Exe(p) => p.clone(),
    }
}

fn user_data(exe: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(browser::user_data(exe)?))
}

/// Cuentas del navegador de este ejecutable. Vacío si no es un navegador o solo tiene una.
fn profiles(t: &Target, exe: &str) -> Vec<Profile> {
    if t.id().to_ascii_lowercase().contains("._crx_") {
        return vec![];
    }
    user_data(exe).and_then(|d| std::fs::read_to_string(d.join("Local State")).ok()).map(|s| browser::parse(&s)).unwrap_or_default()
}

/// Abre un programa como si se hiciera doble clic en su acceso directo, o con su cuenta.
pub fn launch(a: &StartApp) -> bool {
    let (mut file, mut args) = (parse_name(&a.target), String::new());
    if let Some(c) = &a.account {
        let exe = if let Target::Exe(p) = &a.target { p } else { &a.exe };
        // Con una carpeta que no existe, Chrome crearía una cuenta nueva.
        if !browser::valid(&c.dir) || !Path::new(exe).is_file() || !user_data(exe).is_some_and(|d| d.join(&c.dir).is_dir()) {
            return false;
        }
        (file, args) = (exe.clone(), format!("--profile-directory=\"{}\"", c.dir));
    } else if matches!(&a.target, Target::Exe(p) if !Path::new(p).is_file()) {
        return false;
    }
    let (file, args) = (HSTRING::from(file), HSTRING::from(args));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.is_ok()
}

/// Para leer íconos y accesos, Windows pide un hilo de este tipo.
pub fn init_shell_thread() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn icon(item: &IShellItem) -> Option<Arc<Icon>> {
    let f: IShellItemImageFactory = item.cast().ok()?;
    unsafe {
        let bmp = f.GetImage(SIZE { cx: 48, cy: 48 }, SIIGBF_ICONONLY).ok()?;
        let mut b = BITMAP::default();
        let ok = GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut _)) != 0;
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut px = vec![0u8; (w * h * 4).max(0) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = GetDC(None);
        let lines = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if !ok || lines != h || px.is_empty() {
            return None;
        }
        px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        let (mut light, mut solid) = (0u32, 0u32);
        for p in px.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
            solid += 1;
            light += u32::from(p[..3].iter().all(|c| u32::from(*c) * 255 / u32::from(p[3]) > 225));
        }
        (solid > 0).then(|| Arc::new(Icon { size: [w as usize, h as usize], rgba: px, pale: light * 10 > solid * 9 }))
    }
}

/// Ícono de un ejecutable que no está en el menú Inicio.
pub fn describe_target(name: &str, t: &Target) -> Installed {
    let item: Option<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(parse_name(t)), None) }.ok();
    let exe = if let Target::Exe(p) = t { p.clone() } else { String::new() };
    Installed { name: name.into(), target: t.clone(), icon: item.and_then(|i| icon(&i)), profiles: profiles(t, &exe), exe }
}

/// Programas del menú Inicio, por nombre. Deja fuera desinstaladores, manuales y enlaces.
pub fn installed() -> Vec<Installed> {
    let read = || -> windows::core::Result<Vec<Installed>> {
        let mut out = vec![];
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let mut one = [None];
                let mut n = 0;
                if list.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                let text = |k| {
                    item.GetDisplayName(k)
                        .map(|p| {
                            let s = p.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(p.0 as *const _));
                            s
                        })
                        .unwrap_or_default()
                };
                let (name, id) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING));
                let exe = link(&item, &LINK_TARGET);
                if wanted(&name, &id, &exe) {
                    let target = Target::App(id);
                    out.push(Installed { name, icon: icon(&item), profiles: profiles(&target, &exe), target, exe });
                }
            }
        }
        Ok(out)
    };
    let mut out = read().unwrap_or_default();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Un dato de un acceso directo. Vacío si no lo tiene.
fn link(item: &IShellItem, what: &PROPERTYKEY) -> String {
    let read = || unsafe { item.cast::<IShellItem2>()?.GetString(what) };
    read()
        .map(|p| unsafe {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
        .unwrap_or_default()
}

fn wanted(name: &str, id: &str, exe: &str) -> bool {
    let (n, e, i) = (name.to_lowercase(), exe.to_lowercase(), id.to_lowercase());
    let not_app = [".txt", ".chm", ".url", ".html", ".htm", ".pdf", ".rtf", ".md", ".msc", ".bat", ".cmd"];
    !id.is_empty()
        && !["uninstall", "desinstalar", "desinstalación", "deinstall", "désinstall", "卸载"].iter().any(|w| n.contains(w))
        && !["http:", "https:"].iter().any(|w| i.starts_with(w))
        && !not_app.iter().any(|x| e.ends_with(x) || (e.is_empty() && i.ends_with(x)))
}

/// Comandos de los programas que ya inician con Windows, en minúsculas.
pub fn starts_with_windows() -> Vec<String> {
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    // El Administrador de tareas anota aquí los que el usuario apagó.
    let off = |root, list: &str, name: &str| reg::binary(root, &format!(r"{APPROVED}\{list}"), name).is_some_and(|b| b.first().is_some_and(|f| f & 1 == 1));
    let mut out = vec![];
    let all: [(HKEY, &str, &str); 3] = [(HKEY_CURRENT_USER, RUN, "Run"), (HKEY_LOCAL_MACHINE, RUN, "Run"), (HKEY_LOCAL_MACHINE, RUN_32, "Run32")];
    for (root, path, list) in all {
        for name in reg::values(root, path) {
            if !off(root, list, &name)
                && let Some(c) = reg::string(root, path, &name) {
                out.push(c.to_lowercase());
            }
        }
    }
    // Accesos directos en la carpeta Inicio, la del usuario y la de todos.
    for (root, folder) in [(HKEY_CURRENT_USER, &FOLDERID_Startup), (HKEY_LOCAL_MACHINE, &FOLDERID_CommonStartup)] {
        for f in std::fs::read_dir(shell::known_folder(folder)).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if !name.to_lowercase().ends_with(".lnk") || off(root, "StartupFolder", &name) {
                continue;
            }
            let item: Option<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(f.path().as_path()), None) }.ok();
            if let Some(i) = item {
                out.push(format!("\"{}\" {}", link(&i, &LINK_TARGET), link(&i, &LINK_ARGS)).to_lowercase());
            }
        }
    }
    // Los de la Tienda guardan su permiso de inicio aparte: 2 es encendido y 4, encendido por la empresa.
    const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
    for family in reg::subkeys(HKEY_CURRENT_USER, STORE) {
        let path = format!(r"{STORE}\{family}");
        let on = |task: &String| matches!(reg::dword(HKEY_CURRENT_USER, &format!(r"{path}\{task}"), "State"), Some(2 | 4));
        if reg::subkeys(HKEY_CURRENT_USER, &path).iter().any(on) {
            out.push(format!("{STORE_APP}{family}").to_lowercase());
        }
    }
    out
}

const STORE_APP: &str = "tienda:";

/// Si uno de esos comandos abre este programa con su ventana.
pub fn is_started_by(commands: &[String], t: &Target, exe: &str) -> bool {
    // Con esto el programa inicia, pero se queda sin ventana.
    const QUIET: [&str; 5] = ["no-startup-window", "minimized", "hidden", "silent", "background"];
    if let Target::App(id) = t
        && let Some((family, _)) = id.split_once('!')
        && commands.contains(&format!("{STORE_APP}{}", family.to_lowercase()))
    {
        return true;
    }
    let exe = exe.to_lowercase();
    !exe.is_empty()
        && commands.iter().any(|c| c.trim_start_matches('"').strip_prefix(&exe).is_some_and(|args| !QUIET.iter().any(|q| args.contains(q))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_commands_match_with_and_without_quotes() {
        let c = [r#""c:\apps\slack\slack.exe" --startup"#.to_string(), r"c:\apps\discord\update.exe --processstart discord.exe".into(), r#""c:\apps\chrome.exe" --no-startup-window"#.into()];
        let none = Target::Exe(String::new());
        assert!(is_started_by(&c, &none, r"C:\Apps\Slack\slack.exe"));
        assert!(is_started_by(&c, &none, r"C:\Apps\Discord\Update.exe"));
        assert!(!is_started_by(&c, &none, r"C:\Apps\Chrome.exe"));
        assert!(!is_started_by(&c, &none, r"C:\Apps\Otro.exe"));
        assert!(!is_started_by(&c, &none, ""));
        let store = ["tienda:spotifyab.spotifymusic_zpdnekdrzrea0".to_string()];
        assert!(is_started_by(&store, &Target::App("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()), ""));
        assert!(!is_started_by(&store, &Target::App("Otra_zpdnekdrzrea0!Otra".into()), ""));
    }

    #[test]
    fn uninstallers_and_links_are_not_programs() {
        assert!(wanted("Slack", "com.squirrel.slack.slack", r"C:\slack.exe"));
        assert!(!wanted("Uninstall Slack", "x", r"C:\u.exe"));
        assert!(!wanted("Manual", "x", r"C:\a\manual.PDF"));
        assert!(!wanted("Sitio", "https://ejemplo.com", ""));
        assert!(!wanted("Vacío", "", r"C:\a.exe"));
    }
}
