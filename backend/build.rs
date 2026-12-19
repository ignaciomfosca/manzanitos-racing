// Runs before the backend is compiled. It lists every file in dashboard/ so
// the release build can carry the page inside the program (one file to share,
// nothing to unpack). Add a file to dashboard/ and it is included by itself.
use std::{env, fs, path::Path};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dashboard");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    let mut names: Vec<_> = fs::read_dir(&root)
        .expect("dashboard/ folder not found")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    for name in names {
        let full = root.join(&name).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", full.display());
        code += &format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            full.display().to_string()
        );
    }
    code += "];\n";
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("dashboard_files.rs"),
        code,
    )
    .unwrap();
}
