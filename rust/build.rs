// Embeds the asset files (feature "bundled"): writes $OUT_DIR/bundled.rs, a lookup from file name to the bytes of
// that file. The files come from rust/assets when present (the packaged crate carries a copy there), else from
// the repository's assets/ folder.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_BUNDLED").is_none() {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = [manifest.join("assets"), manifest.join("../assets")]
        .into_iter()
        .find(|d| d.join("places.bin").is_file())
        .expect("feature `bundled`: no assets folder (rust/assets or ../assets) with places.bin");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "bin" || e == "json" || e == "txt"))
        .collect();
    files.sort();
    let mut code =
        String::from("/// Every embedded asset file: (name, bytes).\npub(crate) static FILES: &[(&str, &[u8])] = &[\n");
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let name = f.file_name().unwrap().to_str().unwrap();
        let path = f.canonicalize().unwrap();
        code += &format!("    ({name:?}, include_bytes!({:?})),\n", path.to_str().unwrap());
    }
    code += "];\n";
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("bundled.rs"), code).unwrap();
}
