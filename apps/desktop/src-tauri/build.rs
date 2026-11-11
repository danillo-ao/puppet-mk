fn main() {
    // tauri-build embeds icons/icon.ico in the Windows .exe (taskbar, Explorer) but does not
    // watch it, so a changed icon kept the old one until a clean build.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
