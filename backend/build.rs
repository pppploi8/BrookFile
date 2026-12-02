use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=builtin-apps");
    println!("cargo:rerun-if-changed=../frontend/dist");
    let dist = Path::new("../frontend/dist");
    if !dist.exists() {
        let _ = std::fs::create_dir_all(dist);
    }
}
