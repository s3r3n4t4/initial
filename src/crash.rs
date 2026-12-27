//! Si la app falla, deja anotado dónde. Se queda en esta PC: nada se envía.
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const FILE: &str = "fallas.txt";
const MAX: u64 = 64 * 1024;
static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Anota cada falla antes de seguir con lo que Rust hace normalmente.
pub fn install(dir: PathBuf) {
    if PATH.set(dir.join(FILE)).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&info.to_string());
        default(info);
    }));
}

fn write(what: &str) {
    let Some(p) = PATH.get() else { return };
    let full = std::fs::metadata(p).is_ok_and(|m| m.len() > MAX);
    let f = std::fs::OpenOptions::new().create(true).write(true).append(!full).truncate(full).open(p);
    if let Ok(mut f) = f {
        let _ = writeln!(f, "{} | Initial {} | {what}\n", crate::win::local_time(crate::win::now()), env!("CARGO_PKG_VERSION"));
    }
}

/// Dónde quedó anotado, para decírselo al usuario.
pub fn place() -> String {
    PATH.get().map(|p| p.display().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failure_is_written_down() {
        let dir = std::env::temp_dir().join(format!("initial-test-{}-falla", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        super::install(dir.clone());
        assert!(std::thread::spawn(|| panic!("prueba de falla")).join().is_err());
        let text = std::fs::read_to_string(super::place()).unwrap();
        assert!(text.contains("prueba de falla") && text.contains("crash.rs"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
