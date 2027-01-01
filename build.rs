//! Puts everything in web/ into the program, so that one file is the whole app.
use std::{env, fs, path::Path};
fn walk(d: &Path, root: &Path, o: &mut String) { let mut v: Vec<_> = fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect(); v.sort(); for p in v { if p.is_dir() { walk(&p, root, o) } else { let n = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"); o.push_str(&format!("({n:?}, include_bytes!({:?})),", p.to_string_lossy())); } } }
fn main() { let r = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("web"); println!("cargo:rerun-if-changed=web"); let mut o = String::from("static FILES: &[(&str, &[u8])] = &["); walk(&r, &r, &mut o); o.push_str("];"); fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), o).unwrap(); }
