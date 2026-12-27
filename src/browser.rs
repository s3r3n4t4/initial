//! Cuentas de los navegadores tipo Chrome (sus "perfiles"). Se leen de esta PC, solo para
//! elegir con cuál abre cada ventana. De Chrome no se toca ni se lee nada más.
use serde::{Deserialize, Serialize};

/// La cuenta elegida para un programa.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Account {
    /// Carpeta del perfil, como `Default` o `Profile 1`.
    pub dir: String,
    pub name: String,
}

/// Una cuenta que se puede elegir.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Profile {
    pub account: Account,
    /// Para distinguirlas al elegir. Solo se guarda si es lo que distingue a dos con el mismo nombre.
    pub mail: String,
}

/// Dónde guarda sus perfiles el navegador de este ejecutable, dentro de `%LOCALAPPDATA%`.
/// Todos siguen el mismo orden: `Marca\Navegador\Application\navegador.exe`.
pub fn user_data(exe: &str) -> Option<String> {
    let parts: Vec<&str> = exe.split('\\').collect();
    let [.., maker, product, app, file] = parts[..] else { return None };
    // Los `_proxy` abren apps web, no el navegador.
    let ok = app.eq_ignore_ascii_case("Application") && !maker.contains(':') && !file.to_ascii_lowercase().contains("_proxy");
    ok.then(|| format!(r"{maker}\{product}\User Data"))
}

/// Nombre de carpeta sencillo: va en la línea de comandos y en una ruta.
pub fn valid(dir: &str) -> bool {
    !dir.is_empty() && dir.len() <= 64 && dir.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_' || c == '-')
}

/// Lee las cuentas del archivo `Local State`. Con una sola no hay nada que elegir.
pub fn parse(local_state: &str) -> Vec<Profile> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(local_state) else { return vec![] };
    let Some(all) = v["profile"]["info_cache"].as_object() else { return vec![] };
    let mut out: Vec<Profile> = all
        .iter()
        .filter(|(dir, p)| valid(dir) && p["is_ephemeral"] != true)
        .map(|(dir, p)| {
            let get = |k: &str| p[k].as_str().unwrap_or_default().trim().to_string();
            // Sin nombre propio, Chrome pone "Persona 1"; el de la cuenta dice más.
            let own = if p["is_using_default_name"] == true { get("gaia_name") } else { String::new() };
            let name = [own, get("name"), dir.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
            Profile { account: Account { dir: dir.clone(), name }, mail: get("user_name") }
        })
        .collect();
    let names: Vec<String> = out.iter().map(|p| p.account.name.clone()).collect();
    for p in &mut out {
        if names.iter().filter(|n| **n == p.account.name).count() > 1 {
            // Con el mismo nombre, el correo dice cuál es y cabe mejor que los dos juntos.
            p.account.name = if p.mail.is_empty() { format!("{} ({})", p.account.name, p.account.dir) } else { p.mail.clone() };
        }
    }
    out.sort_by_key(|p| p.account.name.to_lowercase());
    if out.len() < 2 { vec![] } else { out }
}

/// Si una ventana es de este perfil. El navegador lo declara en su identificador:
/// `Chrome.UserData.Profile1`, o solo `Chrome` para el perfil inicial.
pub fn shows(dir: &str, app_id: &str) -> bool {
    if app_id.to_ascii_lowercase().contains("._crx_") {
        return false;
    }
    match app_id.split_once(".UserData.") {
        Some((_, own)) => dir.chars().filter(char::is_ascii_alphanumeric).eq(own.chars()),
        None => dir == "Default",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_live_next_to_their_browser() {
        assert_eq!(user_data(r"C:\Program Files\Google\Chrome\Application\chrome.exe").as_deref(), Some(r"Google\Chrome\User Data"));
        assert_eq!(user_data(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe").as_deref(), Some(r"Microsoft\Edge\User Data"));
        assert_eq!(user_data(r"C:\Program Files\Google\Chrome\Application\chrome_proxy.exe"), None);
        assert_eq!(user_data(r"C:\Windows\notepad.exe"), None);
        assert_eq!(user_data(""), None);
    }

    #[test]
    fn a_window_belongs_to_one_profile() {
        assert!(shows("Profile 1", "Chrome.UserData.Profile1"));
        assert!(!shows("Profile 1", "Chrome.UserData.Profile12"));
        assert!(!shows("Profile 1", "Chrome") && shows("Default", "Chrome"));
        assert!(!shows("Default", "Chrome.UserData.Profile1"));
        assert!(!shows("Default", "Chrome._crx_abc"));
    }

    #[test]
    fn accounts_are_read_with_names_that_tell_them_apart() {
        let two = r#"{"profile":{"info_cache":{
            "Default":{"name":"Persona 1","is_using_default_name":true,"gaia_name":"Ana","user_name":"ana@a.test"},
            "Profile 1":{"name":"Ana","user_name":"ana@b.test"},
            "Profile 2":{"name":"Trabajo","user_name":""},
            "..\\x\" --y":{"name":"Raro"}}}}"#;
        let names: Vec<_> = parse(two).into_iter().map(|p| (p.account.dir, p.account.name)).collect();
        let want = [("Default", "ana@a.test"), ("Profile 1", "ana@b.test"), ("Profile 2", "Trabajo")];
        assert_eq!(names, want.map(|(d, n)| (d.to_string(), n.to_string())));
        assert!(parse(r#"{"profile":{"info_cache":{"Default":{"name":"Yo"}}}}"#).is_empty());
        assert!(parse("no es json").is_empty());
    }
}
