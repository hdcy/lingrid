use super::{model::InstalledModsReport, scan};
use crate::error::AppError;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use zip::ZipArchive;

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_EXPANDED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

pub fn install(game_dir: &Path, archive: &Path) -> Result<InstalledModsReport, AppError> {
    install_archive(
        game_dir,
        archive,
        archive.file_stem().and_then(|name| name.to_str()),
    )
}

/// Nexus uses a temporary filename. A manifest at the ZIP root must use the mod's ID.
pub fn install_nexus(game_dir: &Path, archive: &Path) -> Result<InstalledModsReport, AppError> {
    install_archive(game_dir, archive, None)
}

fn install_error(e: std::io::Error) -> AppError {
    AppError::with_detail("modInstallFailed", e)
}

fn install_archive(
    game_dir: &Path,
    archive: &Path,
    root_name: Option<&str>,
) -> Result<InstalledModsReport, AppError> {
    // Stage outside Mods on the game's filesystem so complete roots can be renamed.
    let workspace = tempfile::Builder::new()
        .prefix(".lingrid-mod-")
        .tempdir_in(game_dir)
        .map_err(install_error)?;
    let payload = workspace.path().join("payload");
    fs::create_dir(&payload).map_err(install_error)?;
    extract(archive, &payload)?;
    let roots = scan::manifest_roots(&payload)
        .map_err(|e| AppError::with_detail("modArchiveInvalid", e))?;
    if roots.is_empty() {
        return Err(AppError::new("modArchiveInvalid"));
    }

    // Keep a single mod's outer wrapper name. If multiple mods share that wrapper
    // use each manifest's own directory instead.
    let mut wrappers = BTreeMap::new();
    for root in &roots {
        if let Some(first) = root.strip_prefix(&payload).unwrap().iter().next() {
            *wrappers.entry(first).or_insert(0usize) += 1;
        }
    }
    let mods_dir = game_dir.join("Mods");
    let _guard = crate::game_files();
    let mut ids: BTreeSet<String> = scan::scan(game_dir)?
        .into_iter()
        .filter_map(|item| item.unique_id)
        .map(|id| id.to_lowercase())
        .collect();
    let mut folders = BTreeSet::new();
    let mut planned = Vec::new();
    for root in &roots {
        let id = manifest_unique_id(root)?;
        let name = match root.strip_prefix(&payload).unwrap().iter().next() {
            None => root_name.unwrap_or(&id),
            Some(first) if wrappers[first] == 1 => first.to_str().unwrap_or_default(),
            Some(_) => root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default(),
        };
        let folder = sanitize(name)
            .filter(|name| !scan::ignored(name))
            .ok_or_else(|| AppError::new("modArchiveInvalid"))?;
        if !folders.insert(folder.to_lowercase()) {
            return Err(AppError::with_detail("modFolderTaken", folder));
        }
        let dest = mods_dir.join(&folder);
        vacant(&dest)?;
        if !ids.insert(id.to_lowercase()) {
            return Err(AppError::with_detail("modDuplicate", id));
        }
        planned.push((root.clone(), dest));
    }
    let existed = mods_dir.is_dir();
    if !existed {
        fs::create_dir(&mods_dir).map_err(install_error)?;
    }
    if let Err(error) = commit(&planned) {
        if !existed {
            let _ = fs::remove_dir(&mods_dir);
        }
        return Err(error);
    }
    Ok(InstalledModsReport {
        folders: planned
            .iter()
            .map(|(_, dest)| dest.file_name().unwrap().to_string_lossy().into_owned())
            .collect(),
    })
}

fn vacant(dest: &Path) -> Result<(), AppError> {
    match fs::symlink_metadata(dest) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(install_error(e)),
        Ok(_) => Err(AppError::with_detail("modFolderTaken", dest.display())),
    }
}

/// If a later move fails, move only this batch's completed entries back into staging.
fn commit(planned: &[(PathBuf, PathBuf)]) -> Result<(), AppError> {
    for (index, (source, dest)) in planned.iter().enumerate() {
        let moved = vacant(dest).and_then(|_| fs::rename(source, dest).map_err(install_error));
        if let Err(error) = moved {
            let mut remaining = Vec::new();
            for (source, dest) in planned[..index].iter().rev() {
                if let Err(e) = fs::rename(dest, source) {
                    remaining.push(format!("{}: {e}", dest.display()));
                }
            }
            return if remaining.is_empty() {
                Err(error)
            } else {
                Err(AppError::with_detail(
                    "modRollbackIncomplete",
                    remaining.join("\n"),
                ))
            };
        }
    }
    Ok(())
}

/// Read a mod's `manifest.json` and check the fields SMAPI requires.
///
/// Field names are matched case-insensitively because manifests in the wild spell them
/// inconsistently; `Version` may be a string or an object.
fn manifest_unique_id(root: &Path) -> Result<String, AppError> {
    let path = root.join("manifest.json");
    let text =
        fs::read_to_string(&path).map_err(|e| AppError::with_detail("modManifestInvalid", e))?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| AppError::with_detail("modManifestInvalid", e))?;
    let object = value
        .as_object()
        .ok_or_else(|| AppError::with_detail("modManifestInvalid", path.display()))?;
    for field in ["Name", "Author", "UniqueID"] {
        let present = object
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(field))
            .and_then(|(_, value)| value.as_str())
            .is_some_and(|value| !value.trim().is_empty());
        if !present {
            return Err(AppError::with_detail(
                "modManifestInvalid",
                format!("{} has no {field}", path.display()),
            ));
        }
    }
    let version = object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("Version"))
        .map(|(_, value)| value);
    match version {
        Some(Value::String(text)) if !text.trim().is_empty() => {}
        Some(Value::Object(_)) => {}
        _ => {
            return Err(AppError::with_detail(
                "modManifestInvalid",
                format!("{} has no Version", path.display()),
            ));
        }
    }
    object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("UniqueID"))
        .and_then(|(_, value)| value.as_str())
        .map(|id| id.trim().to_owned())
        .ok_or_else(|| AppError::with_detail("modManifestInvalid", path.display()))
}

/// Extract an archive, rejecting entries that escape the destination or are symlinks.
fn extract(archive: &Path, dest: &Path) -> Result<(), AppError> {
    let file =
        fs::File::open(archive).map_err(|e| AppError::with_detail("modArchiveUnreadable", e))?;
    let mut zip =
        ZipArchive::new(file).map_err(|e| AppError::with_detail("modArchiveInvalid", e))?;
    if zip.len() > MAX_ENTRIES {
        return Err(AppError::new("modArchiveLimit"));
    }
    let mut remaining = MAX_EXPANDED_BYTES;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|e| AppError::with_detail("modArchiveInvalid", e))?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(AppError::with_detail(
                "modArchiveInvalid",
                format!("unsafe path {}", entry.name()),
            ));
        };
        if entry.is_symlink() {
            return Err(AppError::with_detail(
                "modArchiveInvalid",
                format!("unexpected symlink {}", entry.name()),
            ));
        }
        let target = dest.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)
                .map_err(|e| AppError::with_detail("modInstallFailed", e))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::with_detail("modInstallFailed", e))?;
        }
        let limit = if target
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("manifest.json"))
        {
            scan::MAX_MANIFEST_BYTES
        } else {
            MAX_FILE_BYTES
        }
        .min(remaining);
        if entry.size() > limit {
            return Err(AppError::new("modArchiveLimit"));
        }
        let mut file = fs::File::create_new(&target).map_err(install_error)?;
        // Count actual output as well as checking the sizes advertised by the archive.
        let written = std::io::copy(&mut entry.take(limit + 1), &mut file)
            .map_err(|e| AppError::with_detail("modArchiveInvalid", e))?;
        if written > limit {
            return Err(AppError::new("modArchiveLimit"));
        }
        remaining -= written;
    }
    Ok(())
}

/// Turn an archive name into a folder name SMAPI will load.
fn sanitize(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .map(|c| if r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    // A leading dot would disable the mod the moment it is installed.
    let trimmed = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[test]
fn failed_batch_restores_earlier_moves_and_keeps_existing_files() {
    let temp = tempfile::TempDir::new().unwrap();
    let stage = temp.path().join("staging");
    let mods = temp.path().join("Mods");
    let plan = ["Alpha", "Beta"].map(|name| (stage.join(name), mods.join(name)));
    for (source, _) in &plan {
        fs::create_dir_all(source).unwrap();
    }
    fs::create_dir_all(mods.join("Beta")).unwrap();
    fs::write(mods.join("Beta/keep"), b"user").unwrap();
    assert_eq!(commit(&plan).unwrap_err().code, "modFolderTaken");
    assert!(stage.join("Alpha").is_dir());
    assert!(!mods.join("Alpha").exists());
    assert_eq!(fs::read(mods.join("Beta/keep")).unwrap(), b"user");
}
