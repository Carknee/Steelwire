fn main() {
    // Cargo would otherwise keep a stale embedded .ico after the artwork changes (the exe, taskbar and shortcuts all read it).
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=windows/hooks.nsh");
    tauri_build::build()
}
