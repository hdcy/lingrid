use super::{
    archive,
    model::{
        InstallReport, SmapiInstallOutcome, SmapiStatus, SmapiUninstallReport, UninstallOptions,
    },
    records,
};
use crate::{
    error::AppError,
    game::{
        model::{GameRuntime, GameSource},
        validation,
    },
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// Bundled mods the official installer is willing to ship with SMAPI.
const BUNDLED_MOD_IDS: [&str; 2] = ["SMAPI.SaveBackup", "SMAPI.ConsoleCommands"];

const DEPS_JSON: &str = "Stardew Valley.deps.json";
const SMAPI_DEPS_JSON: &str = "StardewModdingAPI.deps.json";
const LAUNCHER: &str = "StardewValley";
const LAUNCHER_BACKUP: &str = "StardewValley-original";
const LAUNCHER_SCRIPT: &str = "unix-launcher.sh";
const MODS: &str = "Mods";
const USER_CONFIG: &str = "smapi-internal/config.user.json";

/// Files this application writes when installing SMAPI.
///
/// Narrower than the official uninstall list on purpose: the official installer also
/// removes legacy leftovers (`0Harmony.dll`, `Newtonsoft.Json.dll`, `steam_appid.txt`, …)
/// whose names collide with files the game itself ships. Deleting those risks damaging a
/// working installation, so they are reported rather than touched.
const MANAGED_FILES: [&str; 10] = [
    "StardewModdingAPI",
    "StardewModdingAPI.deps.json",
    "StardewModdingAPI.dll",
    "StardewModdingAPI.exe",
    "StardewModdingAPI.exe.config",
    "StardewModdingAPI.exe.mdb",
    "StardewModdingAPI.pdb",
    "StardewModdingAPI.runtimeconfig.json",
    "StardewModdingAPI.xml",
    "unix-launcher.sh",
];

/// Directories this application writes; `Mods` itself is never removed, only entries in it.
const MANAGED_DIRS: [&str; 2] = ["smapi-internal", "Mods/.cache"];

fn executable_name(runtime: GameRuntime) -> &'static str {
    match runtime {
        GameRuntime::Windows => "StardewModdingAPI.exe",
        GameRuntime::Linux => "StardewModdingAPI",
    }
}

/// Report whether SMAPI is present. The version is filled in by the caller from its records.
pub fn detect(game_dir: &Path, runtime: GameRuntime) -> Result<SmapiStatus, AppError> {
    let executable = game_dir.join(executable_name(runtime));
    let installed = executable.is_file();
    Ok(SmapiStatus {
        installed,
        version: None,
        executable: installed.then_some(executable),
    })
}

/// Copy an already extracted SMAPI bundle into the game directory.
///
/// The file set mirrors the official installer flow: back up user settings, remove files
/// from a previous install, copy the bundle, replace the launcher on Linux, derive
/// `StardewModdingAPI.deps.json` from the game's own deps file, then add bundled mods.
///
/// Alongside the outcome it reports which paths did not exist before, so a later
/// uninstall can remove every trace without touching files the game shipped.
pub fn install(
    game_dir: &Path,
    bundle_dir: &Path,
    runtime: GameRuntime,
    version: &str,
    record: Option<&Path>,
) -> Result<InstallReport, AppError> {
    let game_dir =
        fs::canonicalize(game_dir).map_err(|e| AppError::with_detail("directoryUnreadable", e))?;
    // Refuse to touch anything that is not a recognisable game directory.
    validation::validate(&game_dir, GameSource::Manual)?;

    let deps = game_dir.join(DEPS_JSON);
    if !deps.is_file() {
        return Err(AppError::with_detail(
            "smapiGameFilesMissing",
            format!("missing {}", deps.display()),
        ));
    }

    let unix = runtime == GameRuntime::Linux;
    check_mods_root(&game_dir)?;
    let mut entries = archive::bundle_entries(bundle_dir)?;
    // Steam may already supply this file. A user may have edited it since our last install.
    if existing_file(&game_dir.join("steam_appid.txt"))? {
        entries.retain(|name| name != Path::new("steam_appid.txt"));
    }
    for name in &entries {
        if !archive::is_simple_name(name)
            || [LAUNCHER, LAUNCHER_BACKUP, MODS]
                .iter()
                .any(|reserved| name.to_string_lossy().eq_ignore_ascii_case(reserved))
        {
            return Err(AppError::with_detail(
                "smapiArchiveInvalid",
                format!("unexpected bundle entry {}", name.display()),
            ));
        }
    }
    let bundled_mods = bundled_mod_dirs(bundle_dir)?;
    for name in &bundled_mods {
        let dest = game_dir.join(MODS).join(name);
        match fs::symlink_metadata(&dest) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(install_error(e)),
            Ok(meta)
                if meta.is_dir()
                    && mod_id(&dest).is_some_and(|id| {
                        mod_id(&bundle_dir.join(MODS).join(name))
                            .is_some_and(|expected| id.eq_ignore_ascii_case(&expected))
                    }) => {}
            Ok(_) => return Err(AppError::with_detail("smapiModConflict", dest.display())),
        }
    }
    // Do not follow a relocated configuration into another directory during upgrade.
    let internal = game_dir.join("smapi-internal");
    if internal
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_symlink())
    {
        return Err(AppError::with_detail(
            "smapiInstallFailed",
            internal.display(),
        ));
    }
    let settings = game_dir.join(USER_CONFIG);
    let user_config = if existing_file(&settings)? {
        Some(fs::read(&settings).map_err(install_error)?)
    } else {
        None
    };

    // Everything the install can touch is backed up first so a failure can be undone.
    let mut targets: BTreeSet<PathBuf> = BTreeSet::new();
    for name in MANAGED_FILES {
        targets.insert(game_dir.join(name));
    }
    for name in MANAGED_DIRS {
        targets.insert(game_dir.join(name));
    }
    for name in &entries {
        targets.insert(game_dir.join(name));
    }
    targets.insert(game_dir.join(SMAPI_DEPS_JSON));
    for name in &bundled_mods {
        targets.insert(game_dir.join(MODS).join(name));
    }
    // On upgrades keep the actual previous launcher script in the transaction too.
    // On first install replace_launcher moves the game launcher to its permanent backup.
    let upgrading = unix && existing_file(&game_dir.join(LAUNCHER_BACKUP))?;
    if unix && !existing_file(&game_dir.join(LAUNCHER))? {
        return Err(AppError::with_detail("smapiGameFilesMissing", LAUNCHER));
    }
    if upgrading {
        targets.insert(game_dir.join(LAUNCHER));
    }
    let targets: Vec<PathBuf> = targets.into_iter().collect();
    let mods_existed = game_dir.join(MODS).is_dir();
    let backup = Backup::create(&game_dir, &targets)?;
    let result = (|| {
        apply(
            &game_dir,
            bundle_dir,
            &entries,
            &bundled_mods,
            unix,
            user_config,
        )?;
        // Managed files and bundled mods already have dedicated uninstall rules.
        let created = backup
            .entries
            .iter()
            .filter_map(|(target, kind)| {
                let relative = target.strip_prefix(&game_dir).ok()?;
                let name = relative.to_str()?;
                (matches!(kind, BackupKind::Missing)
                    && target.exists()
                    && !relative.starts_with(MODS)
                    && !MANAGED_FILES.contains(&name)
                    && !MANAGED_DIRS.contains(&name))
                .then(|| name.to_owned())
            })
            .collect();
        let report = InstallReport {
            outcome: SmapiInstallOutcome {
                version: version.to_owned(),
                executable: game_dir.join(executable_name(runtime)),
                launcher_replaced: unix,
            },
            created,
        };
        if let Some(record) = record {
            records::remember(record, &game_dir, version, &report.created)?;
        }
        Ok(report)
    })();
    match result {
        Ok(report) => {
            backup.discard();
            Ok(report)
        }
        Err(error) => {
            let launcher_error = if unix && !upgrading {
                restore_launcher(&game_dir).err().map(|err| {
                    format!(
                        "{}: {}",
                        game_dir.join(LAUNCHER_BACKUP).display(),
                        err.detail.unwrap_or_default()
                    )
                })
            } else {
                None
            };
            let rollback_error = backup.rollback().err().and_then(|err| err.detail);
            if !mods_existed {
                let _ = fs::remove_dir(game_dir.join(MODS));
            }
            let failures: Vec<_> = [launcher_error, rollback_error]
                .into_iter()
                .flatten()
                .collect();
            if failures.is_empty() {
                Err(error)
            } else {
                Err(AppError::with_detail(
                    "smapiRollbackIncomplete",
                    format!(
                        "{} ({})\n{}",
                        error.code,
                        error.detail.unwrap_or_default(),
                        failures.join("\n")
                    ),
                ))
            }
        }
    }
}

fn install_error(error: std::io::Error) -> AppError {
    AppError::with_detail("smapiInstallFailed", error)
}

/// Only genuine absence is optional. Never overwrite an unexpected directory or link.
fn existing_file(path: &Path) -> Result<bool, AppError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(AppError::with_detail("smapiInstallFailed", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(install_error(e)),
    }
}

fn check_mods_root(game_dir: &Path) -> Result<(), AppError> {
    match fs::symlink_metadata(game_dir.join(MODS)) {
        Ok(m) if m.is_dir() => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(AppError::new("modsUnreadable")),
    }
}

/// Remove SMAPI from the game directory, restoring the original launcher on Linux.
///
/// Beyond the files this application manages, it removes the bundled mods it installed
/// and the paths recorded at install time. The user's own mods are only removed when
/// `options.remove_mods` is set.
pub fn uninstall(
    game_dir: &Path,
    runtime: GameRuntime,
    options: &UninstallOptions,
) -> Result<SmapiUninstallReport, AppError> {
    let game_dir =
        fs::canonicalize(game_dir).map_err(|e| AppError::with_detail("directoryUnreadable", e))?;
    if !detect(&game_dir, runtime)?.installed {
        return Err(AppError::new("smapiNotInstalled"));
    }

    check_mods_root(&game_dir)?;
    let launcher_restored = runtime == GameRuntime::Linux && restore_launcher(&game_dir)?;
    let mut removed: u32 = 0;
    for name in MANAGED_FILES {
        removed += u32::from(remove_path(&game_dir.join(name))?);
    }
    for name in MANAGED_DIRS {
        removed += u32::from(remove_path(&game_dir.join(name))?);
    }
    // Bundled mods are recognised by their manifest ID, so a mod the user installed
    // under a similar folder name is left alone.
    for name in mods_with_ids(&game_dir.join(MODS), &BUNDLED_MOD_IDS, "smapiInstallFailed")? {
        removed += u32::from(remove_path(&game_dir.join(MODS).join(name))?);
    }
    // Paths that exist only because of the install, such as a `steam_appid.txt` the game
    // did not ship itself.
    for relative in &options.created {
        if archive::is_simple_name(Path::new(relative)) {
            removed += u32::from(remove_created(&game_dir, relative)?);
        }
    }

    let mods_removed = if options.remove_mods {
        clear_mods(&game_dir.join(MODS))?
    } else {
        0
    };
    Ok(SmapiUninstallReport {
        removed,
        mods_removed,
        launcher_restored,
    })
}

fn apply(
    game_dir: &Path,
    bundle_dir: &Path,
    entries: &[PathBuf],
    bundled_mods: &[String],
    unix: bool,
    user_config: Option<Vec<u8>>,
) -> Result<(), AppError> {
    // Backup::create has already moved the old files out of the way.
    for name in entries {
        let source = bundle_dir.join(name);
        let dest = game_dir.join(name);
        copy_entry(&source, &dest)?;
    }

    if unix {
        replace_launcher(game_dir)?;
    }

    // SMAPI resolves native libraries through a copy of the game's own deps file.
    fs::copy(game_dir.join(DEPS_JSON), game_dir.join(SMAPI_DEPS_JSON))
        .map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;

    if let Some(contents) = user_config {
        let path = game_dir.join(USER_CONFIG);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
        }
        fs::write(&path, contents).map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
    }

    fs::create_dir_all(game_dir.join(MODS))
        .map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
    for name in bundled_mods {
        let dest = game_dir.join(MODS).join(name);
        copy_entry(&bundle_dir.join(MODS).join(name), &dest)?;
    }
    Ok(())
}

/// Point the game launcher at SMAPI, keeping the original as `StardewValley-original`.
fn replace_launcher(game_dir: &Path) -> Result<(), AppError> {
    let launcher = game_dir.join(LAUNCHER);
    let backup = game_dir.join(LAUNCHER_BACKUP);
    let script = game_dir.join(LAUNCHER_SCRIPT);
    if !script.is_file() {
        return Err(AppError::with_detail(
            "smapiArchiveInvalid",
            format!("missing {LAUNCHER_SCRIPT}"),
        ));
    }
    // On an upgrade the previous script has already moved into the transaction.
    if !existing_file(&backup)? {
        fs::rename(&launcher, &backup).map_err(install_error)?;
    }
    fs::rename(&script, &launcher).map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [&launcher, &game_dir.join("StardewModdingAPI")] {
            if path.is_file() {
                fs::set_permissions(path, fs::Permissions::from_mode(0o755))
                    .map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
            }
        }
    }
    Ok(())
}

/// Undo `replace_launcher`, restoring the game's own launcher when a backup exists.
fn restore_launcher(game_dir: &Path) -> Result<bool, AppError> {
    let launcher = game_dir.join(LAUNCHER);
    let backup = game_dir.join(LAUNCHER_BACKUP);
    if !existing_file(&backup)? {
        return Ok(false);
    }
    remove_path(&launcher)?;
    fs::rename(&backup, &launcher).map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
    Ok(true)
}

/// Bundled mod folders from the installer's `Mods/`.
fn bundled_mod_dirs(bundle_dir: &Path) -> Result<Vec<String>, AppError> {
    mods_with_ids(
        &bundle_dir.join(MODS),
        &BUNDLED_MOD_IDS,
        "smapiArchiveInvalid",
    )
}

fn mod_id(dir: &Path) -> Option<String> {
    let path = dir.join("manifest.json");
    if !fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let value = read_json(&path)?;
    value
        .as_object()?
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("uniqueid"))
        .and_then(|(_, id)| id.as_str())
        .map(|id| id.trim().to_owned())
}

/// Folder names inside `dir` whose manifest declares one of `ids`.
fn mods_with_ids(dir: &Path, ids: &[&str], code: &'static str) -> Result<Vec<String>, AppError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let failure = |e: std::io::Error| AppError::with_detail(code, e);
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(failure)? {
        let entry = entry.map_err(failure)?;
        if !entry.file_type().map_err(failure)?.is_dir() {
            continue;
        }
        if mod_id(&entry.path())
            .is_some_and(|id| ids.iter().any(|expected| id.eq_ignore_ascii_case(expected)))
        {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// Delete one recorded path.
///
/// Directories are removed only when empty: content added after the install (for example
/// the user's own mods) is never deleted by this path.
fn remove_created(game_dir: &Path, relative: &str) -> Result<bool, AppError> {
    let path = game_dir.join(relative);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(AppError::with_detail("smapiInstallFailed", error)),
        Ok(metadata) if metadata.is_dir() => Ok(fs::remove_dir(&path).is_ok()),
        Ok(_) => {
            fs::remove_file(&path).map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
            Ok(true)
        }
    }
}

/// Remove every entry inside `Mods`; the folder itself is kept.
fn clear_mods(mods: &Path) -> Result<u32, AppError> {
    if !mods.is_dir() {
        return Ok(0);
    }
    let failure = |e: std::io::Error| AppError::with_detail("smapiInstallFailed", e);
    let mut removed = 0;
    for entry in fs::read_dir(mods).map_err(failure)? {
        let entry = entry.map_err(failure)?;
        if remove_path(&entry.path())? {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Read a JSON file, tolerating a byte order mark.
fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = String::from_utf8(fs::read(path).ok()?).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn copy_entry(source: &Path, dest: &Path) -> Result<(), AppError> {
    let failure = |e: std::io::Error| AppError::with_detail("smapiInstallFailed", e);
    if source.is_dir() {
        fs::create_dir_all(dest).map_err(failure)?;
        for entry in fs::read_dir(source).map_err(failure)? {
            let entry = entry.map_err(failure)?;
            copy_entry(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(failure)?;
        }
        fs::copy(source, dest).map_err(failure)?;
        Ok(())
    }
}

/// Remove a path if it is there; reports whether anything was removed.
fn remove_path(path: &Path) -> Result<bool, AppError> {
    let failure = |e: std::io::Error| AppError::with_detail("smapiInstallFailed", e);
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {
            fs::remove_dir_all(path).map_err(failure)?;
            Ok(true)
        }
        Ok(_) => {
            fs::remove_file(path).map_err(failure)?;
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(failure(e)),
    }
}

/// The paths an install may overwrite, moved aside so a failed attempt can be undone.
///
/// Targets are *renamed* into a scratch folder inside the game directory: that is a cheap
/// metadata operation even for a large `Mods/SMAPI.SaveBackup`, and staying on the same
/// filesystem is what makes the rename atomic. A copy-based snapshot doubled the size of
/// the largest targets and could fail on a nearly full disk before the install even ran.
struct Backup {
    dir: PathBuf,
    entries: Vec<(PathBuf, BackupKind)>,
}

enum BackupKind {
    Missing,
    Moved,
}

impl Backup {
    fn create(game_dir: &Path, targets: &[PathBuf]) -> Result<Self, AppError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let dir = game_dir.join(format!(".lingrid-install-{stamp}"));
        fs::create_dir(&dir).map_err(|e| AppError::with_detail("smapiInstallFailed", e))?;
        let mut backup = Self {
            dir,
            entries: Vec::new(),
        };
        for target in targets {
            // Preserve relative names so an interrupted restore can be recovered by hand.
            let relative = target
                .strip_prefix(game_dir)
                .expect("install target inside game");
            let stored = backup.dir.join(relative);
            let kind = match fs::symlink_metadata(target) {
                Ok(_) => fs::create_dir_all(stored.parent().unwrap())
                    .and_then(|_| fs::rename(target, &stored))
                    .map(|_| BackupKind::Moved),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(BackupKind::Missing)
                }
                Err(error) => Err(error),
            };
            match kind {
                Ok(kind) => backup.entries.push((target.clone(), kind)),
                Err(error) => {
                    backup.rollback()?;
                    return Err(install_error(error));
                }
            }
        }
        Ok(backup)
    }

    /// Restore as much as possible even if a single file is locked. Never discard a
    /// remaining original. The error tells the user where to find the recoverable tree.
    fn rollback(self) -> Result<(), AppError> {
        let game_dir = self.dir.parent().unwrap();
        let mut failures = Vec::new();
        for (target, kind) in &self.entries {
            let result = remove_path(target).and_then(|_| {
                if matches!(kind, BackupKind::Moved) {
                    let stored = self.dir.join(target.strip_prefix(game_dir).unwrap());
                    fs::rename(stored, target).map_err(install_error)?;
                }
                Ok(())
            });
            if let Err(error) = result {
                failures.push(format!(
                    "{}: {}",
                    target.display(),
                    error.detail.unwrap_or_default()
                ));
            }
        }
        if !failures.is_empty() {
            return Err(AppError::with_detail(
                "smapiRollbackIncomplete",
                format!("{}\n{}", self.dir.display(), failures.join("\n")),
            ));
        }
        self.discard();
        Ok(())
    }

    fn discard(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
#[test]
fn incomplete_rollback_keeps_the_unrestored_backup() {
    let temp = tempfile::TempDir::new().unwrap();
    let parent = temp.path().join("Mods");
    let target = parent.join("SaveBackup");
    fs::create_dir(&parent).unwrap();
    fs::write(&target, b"original").unwrap();
    let other = temp.path().join("other.txt");
    fs::write(&other, b"second").unwrap();
    let backup = Backup::create(temp.path(), &[target, other.clone()]).unwrap();
    let scratch = backup.dir.clone();
    // Simulate an inaccessible destination after an install has moved the original aside.
    fs::remove_dir(&parent).unwrap();
    fs::write(&parent, b"blocked").unwrap();
    let error = backup.rollback().unwrap_err();
    assert_eq!(error.code, "smapiRollbackIncomplete");
    assert!(error.detail.unwrap().contains(scratch.to_str().unwrap()));
    assert_eq!(fs::read(other).unwrap(), b"second");
    assert!(
        scratch.join("Mods/SaveBackup").is_file(),
        "rollback deleted the only recoverable original"
    );
    assert_eq!(
        fs::read(scratch.join("Mods/SaveBackup")).unwrap(),
        b"original"
    );
}
