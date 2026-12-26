fn main() {
    println!("cargo:rustc-check-cfg=cfg(wayland_frames)");
    #[cfg(target_os = "linux")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        build_wayland_frames();
    }
    tauri_build::build()
}

#[cfg(target_os = "linux")]
fn build_wayland_frames() {
    println!("cargo:rerun-if-changed=src/wayland_frames.c");
    let mut build = cc::Build::new();
    for package in ["gdk-wayland-3.0", "wayland-client", "webkit2gtk-4.1"] {
        let Ok(lib) = pkg_config::Config::new()
            .cargo_metadata(false)
            .probe(package)
        else {
            println!("cargo:warning={package} unavailable, using standard GTK frame scheduling");
            return;
        };
        build.includes(lib.include_paths);
        for path in lib.link_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
    }
    build.file("src/wayland_frames.c").compile("wayland_frames");
    println!("cargo:rustc-link-lib=wayland-client");
    println!("cargo:rustc-cfg=wayland_frames");
}
