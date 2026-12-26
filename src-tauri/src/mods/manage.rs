use super::{model::InstalledMod, scan};
use crate::error::AppError;
use std::{
    fs,
    path::{Component, Path},
};

/// Only act on an exact row from a fresh scan of this game. A display name is ambiguous
/// for disabled copies and grouped mods, and a replaced mod may have a different ID.
fn selected(game: &Path, path: &Path, unique_id: Option<&str>) -> Result<InstalledMod, AppError> {
    let root = game.join("Mods");
    if !path.strip_prefix(&root).is_ok_and(|relative| {
        !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
    }) {
        return Err(AppError::new("modFolderInvalid"));
    }
    scan::scan(game)?
        .into_iter()
        .find(|item| {
            item.path.as_os_str() == path.as_os_str() && item.unique_id.as_deref() == unique_id
        })
        .ok_or_else(|| AppError::new("modNotFound"))
}

/// Only rename the selected leaf. Renaming a disabled parent could enable its siblings.
pub fn set_enabled(
    game: &Path,
    path: &Path,
    unique_id: Option<&str>,
    enabled: bool,
) -> Result<(), AppError> {
    let item = selected(game, path, unique_id)?;
    if item.manifest_missing || item.disabled_by_parent || item.enabled == enabled {
        return Err(AppError::new("modFolderInvalid"));
    }
    let name = if enabled {
        item.folder
    } else {
        format!(".{}", item.folder)
    };
    if scan::ignored(&name) {
        return Err(AppError::new("modFolderInvalid"));
    }
    let destination = item.path.with_file_name(&name);
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(AppError::with_detail("modFolderTaken", name)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(AppError::with_detail("modRenameFailed", e)),
    }
    fs::rename(item.path, destination).map_err(|e| AppError::with_detail("modRenameFailed", e))
}

pub fn remove(game: &Path, path: &Path, unique_id: Option<&str>) -> Result<(), AppError> {
    let item = selected(game, path, unique_id)?;
    fs::remove_dir_all(item.path).map_err(|e| AppError::with_detail("modRemoveFailed", e))
}
