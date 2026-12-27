use std::sync::{Mutex, MutexGuard};
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

mod error;
mod game;
mod mods;
mod nexus;
mod smapi;

// Local installs, Nexus downloads and SMAPI run on independent workers. Keep the
// final filesystem checks and the corresponding mutations together, outside network I/O.
fn game_files() -> MutexGuard<'static, ()> {
    static FILES: Mutex<()> = Mutex::new(());
    FILES.lock().unwrap_or_else(|err| err.into_inner())
}

/// Event the frontend listens on when the system hands us an `nxm://` link.
const NXM_EVENT: &str = "nxm://received";

// The webview may not have a listener during setup. Keep download URLs in
// memory until it asks for them, and only broadcast a wake-up event.
#[derive(Default)]
struct PendingLinks(Mutex<Vec<String>>);

impl PendingLinks {
    fn enqueue(&self, urls: Vec<tauri::Url>) {
        let mut pending = self.0.lock().unwrap_or_else(|err| err.into_inner());
        for url in urls {
            if url.scheme() == "nxm" && !pending.iter().any(|item| item == url.as_str()) {
                pending.push(url.into());
            }
        }
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|err| err.into_inner()))
    }
}

#[tauri::command]
fn take_nxm_links(links: tauri::State<'_, PendingLinks>) -> Vec<String> {
    links.take()
}

#[test]
fn startup_and_runtime_links_are_delivered_once_in_order() {
    let links = PendingLinks::default();
    let first = "nxm://stardewvalley/mods/1/files/2";
    let second = "nxm://stardewvalley/mods/3/files/4";
    links.enqueue(vec![first.parse().unwrap()]);
    links.enqueue(vec![
        first.parse().unwrap(),
        second.parse().unwrap(),
        "https://example.com".parse().unwrap(),
    ]);
    assert_eq!(links.take(), [first, second]);
    assert!(links.take().is_empty());
}

// WebKitGTK 2.54.6 sets up the GL context before the initial Wayland DMA-BUF
// paint. Keep the NVIDIA grey-window workaround on older builds and Xwayland.
#[cfg(wayland_frames)]
fn nvidia_dmabuf_supported(backend: gtk::gdk::Backend, webkit: &str) -> bool {
    backend.is_wayland()
        && semver::Version::parse(webkit).is_ok_and(|v| v >= semver::Version::new(2, 54, 6))
}

#[cfg(wayland_frames)]
#[test]
fn nvidia_acceleration_requires_a_supported_wayland_backend() {
    use gtk::gdk::Backend::{Wayland, X11};
    assert!(!nvidia_dmabuf_supported(X11, "2.54.6"));
    assert!(!nvidia_dmabuf_supported(Wayland, "2.54.5"));
    assert!(!nvidia_dmabuf_supported(Wayland, ""));
    assert!(nvidia_dmabuf_supported(Wayland, "2.54.6"));
    assert!(nvidia_dmabuf_supported(Wayland, "2.56.0"));
}

#[cfg(target_os = "linux")]
fn apply_linux_graphics_fallbacks() {
    use std::env;

    let is_appimage = env::var_os("APPIMAGE").is_some();
    // linuxdeploy pins Adwaita even when KDE's GTK module paints Breeze title
    // buttons. Drop only the hook's default before GTK initializes.
    if is_appimage
        && env::var_os("APPIMAGE_GTK_THEME").is_none()
        && matches!(
            env::var("GTK_THEME").as_deref(),
            Ok("Adwaita:dark" | "Adwaita:light")
        )
    {
        env::remove_var("GTK_THEME");
    }

    if env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_some() {
        return;
    }
    // linuxdeploy's GTK hook forces X11 even in a native Wayland session.
    #[cfg(wayland_frames)]
    if is_appimage
        && env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
        && env::var("GDK_BACKEND").as_deref() == Ok("x11")
    {
        env::set_var("GDK_BACKEND", "wayland,x11");
    }

    if std::path::Path::new("/proc/driver/nvidia/version").is_file() {
        // Check which display GTK actually opened, including a fallback to X11.
        #[cfg(wayland_frames)]
        if gtk::init().is_ok() {
            use gtk::gdk::prelude::DisplayExtManual;
            if let (Some(display), Ok(version)) =
                (gtk::gdk::Display::default(), tauri::webview_version())
            {
                if nvidia_dmabuf_supported(display.backend(), &version) {
                    return;
                }
            }
        }
        env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    apply_linux_graphics_fallbacks();

    tauri::Builder::default()
        .manage(PendingLinks::default())
        // Registered first on purpose: a second launch (which is what a browser does when
        // the user clicks "Mod Manager Download") hands its arguments to the running
        // instance instead of starting a second copy.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            #[cfg(wayland_frames)]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.with_webview(|webview| {
                    use gtk::glib::object::ObjectType;
                    extern "C" {
                        fn lingrid_sync_webview(view: *mut std::ffi::c_void);
                    }
                    // SAFETY: Wry supplies a live WebKitWebView on the GTK thread.
                    unsafe { lingrid_sync_webview(webview.inner().as_ptr().cast()) };
                });
            }
            let handle = app.handle().clone();
            // Links that arrive while the app is running are delivered as an event.
            app.deep_link().on_open_url(move |event| {
                handle.state::<PendingLinks>().enqueue(event.urls());
                let _ = handle.emit(NXM_EVENT, ());
            });
            // Registering at runtime makes the scheme work for a running-from-source or
            // AppImage build too, not just an installed package. Failing here must not
            // stop the app; the worst case is that clicking a link does nothing.
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            if let Err(error) = app.deep_link().register_all() {
                eprintln!("deep-link registration failed: {error}");
            }
            // A link that *started* the app arrives as a command-line argument instead.
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                app.state::<PendingLinks>().enqueue(urls);
                let _ = app.emit(NXM_EVENT, ());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            take_nxm_links,
            game::commands::discover_game_installations,
            game::commands::validate_game_directory,
            game::commands::pick_game_directory,
            smapi::commands::smapi_status,
            smapi::commands::fetch_smapi_release,
            smapi::commands::smapi_log,
            smapi::commands::install_smapi,
            smapi::commands::uninstall_smapi,
            mods::commands::list_mods,
            mods::commands::check_mod_updates,
            mods::commands::mod_dependency_page,
            mods::commands::set_mod_enabled,
            mods::commands::remove_mod,
            mods::commands::pick_mod_archive,
            mods::commands::install_mod,
            nexus::commands::search_nexus_mods,
            nexus::commands::nexus_api_key_status,
            nexus::commands::set_nexus_api_key,
            nexus::commands::install_mod_from_nxm,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
