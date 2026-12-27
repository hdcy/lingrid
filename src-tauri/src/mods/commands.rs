use super::{
    install, manage,
    model::{InstalledMod, InstalledModsReport},
    scan, updates,
};
use crate::{
    error::AppError,
    game::{model::GameSource, validation},
};
use std::path::Path;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub async fn list_mods(path: String) -> Result<Vec<InstalledMod>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = crate::game_files();
        let installation = validation::validate(Path::new(&path), GameSource::Manual)?;
        scan::scan(&installation.path)
    })
    .await
    .map_err(|e| AppError::with_detail("modsUnreadable", e))?
}

/// Check a snapshot of the visible list without holding the game-files lock during I/O.
#[tauri::command]
pub async fn check_mod_updates(
    mods: Vec<updates::Query>,
    api_version: Option<String>,
) -> Result<Vec<updates::UpdateResult>, AppError> {
    tauri::async_runtime::spawn_blocking(move || updates::check(mods, api_version.as_deref()))
        .await
        .map_err(|e| AppError::with_detail("modUpdatesUnavailable", e))?
}

/// Resolve a single missing dependency only when the user requests its page.
#[tauri::command]
pub async fn mod_dependency_page(id: String) -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || updates::dependency_page(&id))
        .await
        .map_err(|e| AppError::with_detail("modPageUnavailable", e))?
}

/// Turn a mod on or off. SMAPI skips folders whose name starts with a dot.
#[tauri::command]
pub async fn set_mod_enabled(
    path: String,
    mod_path: String,
    unique_id: Option<String>,
    enabled: bool,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = crate::game_files();
        let installation = validation::validate(Path::new(&path), GameSource::Manual)?;
        manage::set_enabled(
            &installation.path,
            Path::new(&mod_path),
            unique_id.as_deref(),
            enabled,
        )
    })
    .await
    .map_err(|e| AppError::with_detail("modRenameFailed", e))?
}

#[tauri::command]
pub async fn remove_mod(
    path: String,
    mod_path: String,
    unique_id: Option<String>,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = crate::game_files();
        let installation = validation::validate(Path::new(&path), GameSource::Manual)?;
        manage::remove(
            &installation.path,
            Path::new(&mod_path),
            unique_id.as_deref(),
        )
    })
    .await
    .map_err(|e| AppError::with_detail("modRemoveFailed", e))?
}

/// Ask the user for an archive to install from. Mods ship as zips; other formats are
/// rejected when opened, so the filter stays deliberately narrow.
#[tauri::command]
pub async fn pick_mod_archive(app: AppHandle) -> Result<Option<String>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("Mod archive", &["zip"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|e| AppError::with_detail("modArchiveUnreadable", e))?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| AppError::with_detail("modArchiveUnreadable", e))?
}

/// Install every mod found in an archive into the game's `Mods` folder.
#[tauri::command]
pub async fn install_mod(path: String, archive: String) -> Result<InstalledModsReport, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let installation = validation::validate(Path::new(&path), GameSource::Manual)?;
        install::install(&installation.path, Path::new(&archive))
    })
    .await
    .map_err(|e| AppError::with_detail("modInstallFailed", e))?
}
