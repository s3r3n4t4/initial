use std::{env, fs, path::PathBuf, process::Command};

const MANIFEST: &str = "initial.manifest";

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed={MANIFEST}");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon.ico");
    r.set("ProductName", "Initial");
    r.set("FileDescription", "Initial");
    r.set("OriginalFilename", "Initial.exe");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        replace_default_manifest();
    } else {
        r.set_manifest_file(MANIFEST);
    }
    r.compile().expect("no se pudo incluir el ícono");
}

/// MinGW agrega siempre un manifiesto suyo, y con dos no está claro cuál usa Windows.
/// Lo busca por nombre, así que aquí encuentra primero el nuestro.
fn replace_default_manifest() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc = out.join("manifest.rc");
    let file = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join(MANIFEST);
    fs::write(&rc, format!("1 24 \"{}\"\n", file.display().to_string().replace('\\', "/"))).unwrap();
    let ok = Command::new("windres").arg(&rc).args(["-O", "coff", "-o"]).arg(out.join("default-manifest.o")).status().is_ok_and(|s| s.success());
    assert!(ok, "windres no pudo incluir el manifiesto");
    println!("cargo:rustc-link-arg=-B{}", out.display());
}
