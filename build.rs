use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.rgba");
    println!("cargo:rerun-if-changed=assets/swar.ico");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("assets/icon.rgba", dir.join("icon.rgba")).unwrap();
    tauri_winres::WindowsResource::new()
        .set_icon("assets/swar.ico")
        .set("ProductName", "Swar")
        .set("FileDescription", "Swar • Offline dictation")
        .compile()
        .unwrap();
}
