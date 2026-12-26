use super::{archive, release};
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

/// Version of the on-disk record format; bump when the shape changes.
///
/// Records written by version 1 lack `created` and are still read: the field defaults to
/// an empty list, which simply means an uninstall has less to clean up.
const RECORD_VERSION: u32 = 3;

#[derive(Default, Deserialize, Serialize)]
struct RecordFile {
    version: u32,
    /// Keyed by the canonical game directory path.
    games: BTreeMap<String, GameRecord>,
}

#[derive(Deserialize, Serialize)]
struct GameRecord {
    smapi_version: String,
    /// Paths relative to the game directory that the install created.
    #[serde(default)]
    created: Vec<String>,
    /// Uninstall only files whose contents still match what we wrote.
    #[serde(default)]
    hashes: BTreeMap<String, String>,
}

fn key(game_dir: &Path) -> String {
    fs::canonicalize(game_dir)
        .unwrap_or_else(|_| game_dir.into())
        .to_string_lossy()
        .into_owned()
}

fn record_error(error: std::io::Error) -> AppError {
    AppError::with_detail("smapiRecordFailed", error)
}

fn load(path: &Path) -> Result<RecordFile, AppError> {
    // An unreadable file may still contain other games' records. Never overwrite it.
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(RecordFile::default()),
        Err(e) => return Err(record_error(e)),
    };
    match serde_json::from_slice(&bytes) {
        Ok(records) => Ok(records),
        Err(_) => {
            // Keep the damaged file instead of overwriting it: it still lists the paths an
            // earlier install created, which an uninstall would otherwise leave behind.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default();
            let aside = path.with_extension(format!("json.corrupt-{stamp}"));
            fs::rename(path, aside).map_err(record_error)?;
            Ok(RecordFile::default())
        }
    }
}

fn store(path: &Path, records: &RecordFile) -> Result<(), AppError> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new("smapiRecordFailed"))?;
    fs::create_dir_all(parent).map_err(record_error)?;
    let text = serde_json::to_string_pretty(records)
        .map_err(|e| AppError::with_detail("smapiRecordFailed", e))?;
    // Write beside the target, then rename, so a failure never leaves a partial file.
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(record_error)?;
    temporary.write_all(text.as_bytes()).map_err(record_error)?;
    temporary.persist(path).map_err(|e| record_error(e.error))?;
    Ok(())
}

pub fn version_of(path: &Path, game_dir: &Path) -> Option<String> {
    load(path)
        .ok()?
        .games
        .get(&key(game_dir))
        .map(|record| record.smapi_version.clone())
}

/// Never reclaim a path that the user has since replaced. Old records have no
/// hashes, so only recognise the known Steam app ID file and empty directories.
fn still_owned(game_dir: &Path, record: &GameRecord, name: &str) -> bool {
    if !archive::is_simple_name(Path::new(name)) {
        return false;
    }
    let file = game_dir.join(name);
    let Ok(meta) = fs::symlink_metadata(&file) else {
        return false;
    };
    match record.hashes.get(name) {
        Some(expected) => {
            meta.is_file() && release::hash_file(&file).is_ok_and(|hash| hash == *expected)
        }
        None => {
            meta.is_dir()
                || (name == "steam_appid.txt"
                    && meta.is_file()
                    && meta.len() < 32
                    && fs::read_to_string(file).is_ok_and(|id| id.trim() == "413150"))
        }
    }
}

/// Paths the recorded install created, used to clean up on uninstall.
pub fn created_of(path: &Path, game_dir: &Path) -> Result<Vec<String>, AppError> {
    Ok(load(path)?
        .games
        .get(&key(game_dir))
        .map(|record| {
            record
                .created
                .iter()
                .filter(|name| still_owned(game_dir, record, name))
                .cloned()
                .collect()
        })
        .unwrap_or_default())
}

pub fn remember(
    path: &Path,
    game_dir: &Path,
    version: &str,
    added: &[String],
) -> Result<(), AppError> {
    let mut records = load(path)?;
    let game = key(game_dir);
    let mut created = added.to_vec();
    if let Some(previous) = records.games.get(&game) {
        created.extend(
            previous
                .created
                .iter()
                .filter(|name| still_owned(game_dir, previous, name))
                .cloned(),
        );
    }
    created.sort();
    created.dedup();
    let mut hashes = BTreeMap::new();
    for name in &created {
        let file = game_dir.join(name);
        if file.is_file() {
            let digest = release::hash_file(&file)
                .map_err(|_| AppError::with_detail("smapiRecordFailed", file.display()))?;
            hashes.insert(name.clone(), digest);
        }
    }
    records.version = RECORD_VERSION;
    records.games.insert(
        game,
        GameRecord {
            smapi_version: version.to_owned(),
            created,
            hashes,
        },
    );
    store(path, &records)
}

pub fn forget(path: &Path, game_dir: &Path) -> Result<(), AppError> {
    let mut records = load(path)?;
    if records.games.remove(&key(game_dir)).is_none() {
        return Ok(());
    }
    store(path, &records)
}
