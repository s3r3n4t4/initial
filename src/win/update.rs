//! Actualización sin internet: la versión nueva, al abrirla, reemplaza a la que ya estaba.
//!
//! La app nunca busca ni descarga nada. El usuario baja el archivo y lo abre.
use super::{from_wide, shell};
use crate::logic::{self, Step};
use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{HSTRING, PWSTR};

/// Con esto se abre la versión recién puesta, para que confirme que quedó.
pub const UPDATED: &str = "--actualizada";
const NAME: &str = "Initial";
/// Lo que se espera a que la anterior se cierre sola, guardando lo suyo.
const PATIENCE: Duration = Duration::from_secs(5);

/// Versión de un ejecutable, solo si es Initial. Así nunca se reemplaza otro programa.
fn version_of(exe: &Path) -> Option<[u16; 3]> {
    let file = HSTRING::from(exe);
    unsafe {
        let mut data = vec![0u8; GetFileVersionInfoSizeW(&file, None) as usize];
        if data.is_empty() {
            return None;
        }
        GetFileVersionInfoW(&file, None, data.len() as u32, data.as_mut_ptr() as *mut _).ok()?;
        let query = |what: &str| {
            let (mut p, mut n) = (std::ptr::null_mut::<c_void>(), 0u32);
            VerQueryValueW(data.as_ptr() as *const _, &HSTRING::from(what), &mut p, &mut n).as_bool().then_some((p, n as usize)).filter(|(p, n)| !p.is_null() && *n > 0)
        };
        let (p, n) = query(r"\VarFileInfo\Translation")?;
        if n < 4 {
            return None;
        }
        let lang = std::slice::from_raw_parts(p as *const u16, 2);
        let (p, n) = query(&format!(r"\StringFileInfo\{:04x}{:04x}\ProductName", lang[0], lang[1]))?;
        if from_wide(std::slice::from_raw_parts(p as *const u16, n)) != NAME {
            return None;
        }
        let (p, n) = query(r"\")?;
        if n < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let v = &*(p as *const VS_FIXEDFILEINFO);
        Some([(v.dwFileVersionMS >> 16) as u16, v.dwFileVersionMS as u16, (v.dwFileVersionLS >> 16) as u16])
    }
}

/// La copia que está abierta: su proceso y su archivo.
fn running() -> Option<(u32, PathBuf)> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(shell::other_window()?, Some(&mut pid)) };
    let p = Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let (mut buf, mut n) = ([0u16; 1024], 1024u32);
    unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n) }.ok()?;
    Some((pid, from_wide(&buf).into()))
}

struct Process(HANDLE);

impl Process {
    fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Process> {
        unsafe { OpenProcess(access, false, pid) }.ok().map(Process)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Si ya hay otra copia de Initial, ofrece actualizarla. `true` si esta copia ya no debe abrirse.
pub fn offer() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let open = running();
    let known: Vec<PathBuf> = open.as_ref().map(|o| o.1.clone()).into_iter().chain(shell::remembered_exe()).chain(shell::autostart_exe()).collect();
    // Esta ya es la que se usa: las demás son copias olvidadas y no se tocan.
    if known.iter().any(|p| real(p) == real(&me)) {
        return false;
    }
    let Some((old, was)) = known.into_iter().find_map(|p| version_of(&p).map(|v| (p, v))) else { return false };
    let Some(mine) = version_of(&me) else { return false };
    let text = |v: [u16; 3]| format!("{}.{}.{}", v[0], v[1], v[2]);
    match logic::update_step(mine, was) {
        // Si se abriera esta, habría dos copias y la de siempre dejaría de ser la que se usa.
        Step::Same => {
            shell::info(NAME, &format!("Ya tienes Initial {}. Se abrirá la que ya tienes, en:\n{}\n\nPuedes borrar el archivo que acabas de abrir.", text(was), old.display()));
            start(&old, None);
        }
        Step::Older => {
            shell::info(NAME, &format!("Ya tienes Initial {}, que es más nueva que esta ({}). Se abrirá la que ya tienes.", text(was), text(mine)));
            start(&old, None);
        }
        Step::Update => {
            let ask = format!("¿Actualizar Initial de {} a {}?\n\nSe reemplaza el programa que está en:\n{}\n\nTu configuración se conserva.", text(was), text(mine), old.display());
            if !shell::ask(NAME, &ask) {
                start(&old, None);
                return true;
            }
            match replace(&me, &old, open.filter(|o| o.1 == old).map(|o| o.0)) {
                Ok(()) => start(&old, Some(UPDATED)),
                Err(e) => {
                    shell::error(NAME, &format!("No se pudo actualizar: {e}\n\nSigues con la versión {}. También puedes cerrarla desde la bandeja, con Salir, y copiar este archivo en su lugar.", text(was)));
                    start(&old, None);
                }
            }
        }
    }
    true
}

/// Si ya está abierta, solo la muestra.
fn start(exe: &Path, arg: Option<&str>) {
    let dir = exe.parent().unwrap_or(Path::new("."));
    if let Err(e) = std::process::Command::new(exe).args(arg).current_dir(dir).spawn() {
        shell::error(NAME, &format!("No se pudo abrir {}: {e}", exe.display()));
    }
}

/// Pone `new` en el lugar de `old`. Deja lista la copia antes de cerrar nada, así que si algo falla queda la anterior.
fn replace(new: &Path, old: &Path, pid: Option<u32>) -> io::Result<()> {
    let bytes = std::fs::read(new)?;
    let ready = staged(old);
    let act = || {
        // Se escribe el contenido y no se copia el archivo: el usuario ya aceptó abrirlo, y con la marca
        // de "descargado de internet" Windows volvería a preguntar cada vez que inicia sesión.
        let mut f = std::fs::File::create(&ready)?;
        io::Write::write_all(&mut f, &bytes)?;
        f.sync_all()?;
        drop(f);
        if std::fs::read(&ready)? != bytes {
            return Err(io::Error::other("la copia no quedó completa"));
        }
        if let Some(pid) = pid {
            close(pid)?;
        }
        // Un antivirus puede tener el archivo ocupado un momento.
        let start = Instant::now();
        loop {
            match std::fs::rename(&ready, old) {
                Err(_) if start.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(200)),
                r => return r,
            }
        }
    };
    let r = act();
    if r.is_err() {
        let _ = std::fs::remove_file(&ready);
    }
    r
}

fn staged(exe: &Path) -> PathBuf {
    exe.with_extension("nueva")
}

/// Pide a la copia abierta que se cierre. La 0.2.0 no conoce ese aviso: a esa la cierra Windows,
/// sin perder nada porque todo lo que guarda ya está completo en el disco.
fn close(pid: u32) -> io::Result<()> {
    let denied = || io::Error::other("Windows no deja cerrar la que está abierta, quizá porque corre como administrador");
    let p = Process::open(pid, PROCESS_SYNCHRONIZE | PROCESS_TERMINATE).ok_or_else(denied)?;
    let gone = |wait: Duration| unsafe { WaitForSingleObject(p.0, wait.as_millis() as u32) } == WAIT_OBJECT_0;
    shell::ask_to_quit();
    if gone(PATIENCE) {
        return Ok(());
    }
    unsafe { TerminateProcess(p.0, 0) }.map_err(|_| denied())?;
    if gone(PATIENCE) { Ok(()) } else { Err(denied()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_programs_are_never_taken_for_initial() {
        assert_eq!(version_of(&PathBuf::from(r"C:\Windows\System32\notepad.exe")), None);
        assert_eq!(version_of(&PathBuf::from(r"C:\no\existe.exe")), None);
        assert_eq!(version_of(&PathBuf::from("Cargo.toml")), None);
    }

    #[test]
    fn the_new_file_takes_the_place_and_nothing_is_left_behind() {
        let dir = std::env::temp_dir().join(format!("initial-test-{}-version", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (new, old) = (dir.join("descarga.exe"), dir.join("Initial.exe"));
        std::fs::write(&new, "nueva").unwrap();
        std::fs::write(&old, "vieja").unwrap();
        replace(&new, &old, None).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"nueva");
        assert!(new.exists() && !staged(&old).exists());
        // Si no se puede escribir ahí, la anterior no se toca.
        assert!(replace(&dir.join("no-existe.exe"), &old, None).is_err());
        assert_eq!(std::fs::read(&old).unwrap(), b"nueva");
        let _ = std::fs::remove_dir_all(dir);
    }
}
