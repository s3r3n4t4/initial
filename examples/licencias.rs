//! Reúne en `assets/licencias.txt` las licencias de todo lo que va dentro del programa.
//! Hay que correrlo después de cambiar una dependencia: `cargo run --example licencias`.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

/// Para los paquetes que se publican sin el archivo.
const MIT: &str = r#"Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."#;

/// Texto de la licencia que se elige: con doble licencia, la MIT, que es la más corta, y nunca la GPL.
/// Si el paquete pide cumplir varias a la vez ("AND"), van todas.
fn license(dir: &Path, kind: &str) -> Option<String> {
    let mut found: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|f| f.path()).filter(|p| p.is_file()).collect();
    found.retain(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
        ["LICENSE", "LICENCE", "COPYING", "UNLICENSE"].iter().any(|w| n.starts_with(w)) && !n.ends_with(".SPDX") && !n.contains("GPL")
    });
    found.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
        (!n.contains("MIT"), n.contains("APACHE"), n)
    });
    found.truncate(if kind.contains(" AND ") { found.len() } else { 1 });
    let texts: Vec<_> = found.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| {
        let text = String::from_utf8_lossy(&b).replace('\r', "");
        text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
    }).collect();
    (!texts.is_empty()).then(|| texts.join("\n\n\n"))
}

fn main() {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline", "--filter-platform", "x86_64-pc-windows-gnu"])
        .output()
        .expect("cargo no respondió");
    let meta: Value = serde_json::from_slice(&out.stdout).expect("cargo no entregó datos");
    let root = meta["resolve"]["root"].as_str().unwrap().to_string();
    let nodes: HashMap<&str, &Value> = meta["resolve"]["nodes"].as_array().unwrap().iter().map(|n| (n["id"].as_str().unwrap(), n)).collect();
    // Solo lo que llega al programa, no lo que se usa para compilarlo o probarlo.
    let (mut seen, mut left) = (BTreeSet::new(), vec![root.clone()]);
    while let Some(id) = left.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        for d in nodes[id.as_str()]["deps"].as_array().unwrap() {
            if d["dep_kinds"].as_array().unwrap().iter().any(|k| k["kind"].is_null()) {
                left.push(d["pkg"].as_str().unwrap().into());
            }
        }
    }
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in meta["packages"].as_array().unwrap() {
        let id = p["id"].as_str().unwrap();
        if id == root || !seen.contains(id) {
            continue;
        }
        let title = format!("{} {} ({})", p["name"].as_str().unwrap(), p["version"].as_str().unwrap(), p["license"].as_str().unwrap_or("sin dato"));
        let dir = Path::new(p["manifest_path"].as_str().unwrap()).parent().unwrap();
        let kind = p["license"].as_str().unwrap_or_default();
        let text = license(dir, kind).unwrap_or_else(|| {
            let authors: Vec<_> = p["authors"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
            let who = if authors.is_empty() { format!("Los autores de {}", p["name"].as_str().unwrap()) } else { authors.join(", ") };
            assert!(kind.contains("MIT") || kind.contains("Apache-2.0"), "revisar a mano: {title}");
            let body = if kind.contains("MIT") { MIT } else { "Apache License, Version 2.0. El texto completo está en este mismo archivo." };
            format!("Copyright (c) {who}\n{}\n\n{body}", p["repository"].as_str().unwrap_or_default())
        });
        texts.entry(text).or_default().push(title);
    }
    let mut all: Vec<_> = texts.into_iter().map(|(t, mut who)| { who.sort(); (who, t) }).collect();
    all.sort();
    let n: usize = all.iter().map(|a| a.0.len()).sum();
    let line = "-".repeat(72);
    let mut doc = String::from("Initial incluye trabajo de otras personas. Estas son sus licencias.\n");
    let font = std::fs::read_to_string("assets/Geist-OFL.txt").unwrap().replace('\r', "");
    doc += &format!("\n{line}\nTipografía Geist\n{line}\n\n{}\n", font.trim());
    doc += &format!("\n{line}\nBiblioteca estándar de Rust (MIT OR Apache-2.0)\n{line}\n\nCopyright (c) The Rust Project Contributors. https://www.rust-lang.org/policies/licenses\n");
    for (who, text) in all {
        doc += &format!("\n{line}\n{}\n{line}\n\n{text}\n", who.join("\n"));
    }
    assert!(!doc.contains("GNU GENERAL PUBLIC LICENSE"), "hay una licencia GPL: revisar a mano");
    assert!(doc.contains("TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION"), "falta el texto de Apache 2.0");
    std::fs::write("assets/licencias.txt", &doc).unwrap();
    println!("{n} bibliotecas, {} KB", doc.len() / 1024);
}
