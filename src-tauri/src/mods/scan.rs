use super::{model::InstalledMod, updates};
use crate::error::AppError;
use serde_json::{Map, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub(super) const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Folders SMAPI itself skips; they are never mods.
const IGNORED: [&str; 3] = [".cache", "__MACOSX", ".DS_Store"];

/// A manifest as far as this application needs it.
#[derive(Default)]
struct Manifest {
    name: String,
    author: String,
    version: String,
    unique_id: Option<String>,
    description: Option<String>,
    update_keys: Vec<String>,
    dependencies: Vec<String>,
}

/// List the mods installed in the game's `Mods` folder.
///
/// Disabled mods are folders whose name starts with a dot; they are reported with
/// `enabled: false` so the UI can offer to turn them back on again.
pub fn scan(game_dir: &Path) -> Result<Vec<InstalledMod>, AppError> {
    let mods = game_dir.join("Mods");
    match fs::symlink_metadata(&mods) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(m) if m.is_dir() => {}
        _ => return Err(AppError::new("modsUnreadable")),
    }
    let mut scanned = Vec::new();
    for top in subdirectories(&mods).map_err(unreadable)? {
        let mut roots = manifest_roots(&top).map_err(unreadable)?;
        if roots.is_empty() && !hidden(&top) {
            // Keep standalone XNB folders visible without listing every asset subdirectory.
            roots.push(top);
        }
        for path in roots {
            let Some(raw) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let folder = raw.trim_start_matches('.').to_owned();
            let enabled_here = !raw.starts_with('.');
            let disabled_by_parent = path
                .ancestors()
                .skip(1)
                .take_while(|p| *p != mods)
                .any(hidden);
            let manifest = read_manifest(&path.join("manifest.json"));
            if folder.is_empty() || (manifest.is_none() && (!enabled_here || disabled_by_parent)) {
                continue;
            }
            let manifest_missing = manifest.is_none();
            let manifest = manifest.unwrap_or_default();
            let name = if manifest.name.is_empty() {
                folder.clone()
            } else {
                manifest.name
            };
            scanned.push((
                InstalledMod {
                    path,
                    folder,
                    disabled_by_parent,
                    enabled: enabled_here && !disabled_by_parent,
                    name,
                    author: manifest.author,
                    version: manifest.version,
                    unique_id: manifest.unique_id,
                    duplicate_id: false,
                    description: manifest.description,
                    nexus_id: nexus_id(&manifest.update_keys),
                    update_keys: manifest.update_keys,
                    missing_dependencies: Vec::new(),
                    disabled_dependencies: Vec::new(),
                    manifest_missing,
                },
                manifest.dependencies,
            ));
        }
    }

    // Zero means installed but disabled. A disabled backup never masks a live copy.
    let mut active = HashMap::<String, usize>::new();
    for (item, _) in &scanned {
        if let Some(id) = &item.unique_id {
            *active.entry(id.to_lowercase()).or_default() += usize::from(item.enabled);
        }
    }
    let mut result: Vec<InstalledMod> = scanned
        .into_iter()
        .map(|(mut item, dependencies)| {
            let own_id = item.unique_id.as_ref().map(|id| id.to_lowercase());
            item.duplicate_id = item.enabled && own_id.as_ref().is_some_and(|id| active[id] > 1);
            for dependency in dependencies {
                let key = dependency.to_lowercase();
                if own_id.as_ref() == Some(&key) {
                    continue;
                }
                match active.get(&key) {
                    None => item.missing_dependencies.push(dependency),
                    Some(0) => item.disabled_dependencies.push(dependency),
                    _ => {}
                }
            }
            item
        })
        .collect();
    result.sort_by_key(|item| item.folder.to_lowercase());
    Ok(result)
}

fn unreadable(error: std::io::Error) -> AppError {
    AppError::with_detail("modsUnreadable", error)
}

fn hidden(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
}

pub(super) fn ignored(name: &str) -> bool {
    IGNORED.iter().any(|skip| name.eq_ignore_ascii_case(skip))
}

fn subdirectories(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && !ignored(&entry.file_name().to_string_lossy()) {
            dirs.push(entry.path());
        }
    }
    Ok(dirs)
}

/// Traverse groups, stopping at each mod root. Never follow directory links.
pub(super) fn manifest_roots(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut pending = vec![dir.to_owned()];
    let mut roots = Vec::new();
    while let Some(path) = pending.pop() {
        match fs::symlink_metadata(path.join("manifest.json")) {
            Ok(m) if m.is_file() => roots.push(path),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => pending.extend(subdirectories(&path)?),
        }
    }
    roots.sort();
    Ok(roots)
}

fn read_manifest(path: &Path) -> Option<Manifest> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let object = value.as_object()?;
    Some(Manifest {
        name: text_field(object, "Name"),
        author: text_field(object, "Author"),
        version: version_field(object),
        unique_id: Some(text_field(object, "UniqueID")).filter(|value| !value.is_empty()),
        description: Some(text_field(object, "Description")).filter(|value| !value.is_empty()),
        update_keys: field(object, "UpdateKeys")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|key| updates::public_key(key))
            .take(16)
            .map(str::to_owned)
            .collect(),
        dependencies: dependencies(object),
    })
}

/// Manifests spell fields inconsistently across versions, so lookups ignore case.
fn field<'a>(object: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    object
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

fn text_field(object: &Map<String, Value>, name: &str) -> String {
    field(object, name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// Older manifests store SMAPI's version components in a JSON object.
fn object_version(map: &Map<String, Value>) -> Option<String> {
    let number = |key| match field(map, key)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    };
    let major = number("MajorVersion")?;
    let minor = number("MinorVersion")?;
    let patch = match field(map, "PatchVersion") {
        None => 0,
        Some(_) => number("PatchVersion")?,
    };
    let tag = text_field(map, "PrereleaseTag");
    let mut version = format!("{major}.{minor}.{patch}");
    if !tag.is_empty() {
        version.push('-');
        version.push_str(&tag);
    }
    Some(version)
}

fn version_field(object: &Map<String, Value>) -> String {
    match field(object, "Version") {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Object(map)) => object_version(map).unwrap_or_else(|| {
            map.iter()
                .filter_map(|(key, value)| value.as_str().map(|text| format!("{key} {text}")))
                .collect::<Vec<_>>()
                .join(", ")
        }),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// A content pack always requires its host, even without an explicit Dependencies list.
fn dependencies(object: &Map<String, Value>) -> Vec<String> {
    let required = field(object, "Dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|item| field(item, "IsRequired").and_then(Value::as_bool) != Some(false));
    let host = field(object, "ContentPackFor").and_then(Value::as_object);
    let mut seen = HashSet::new();
    required
        .chain(host)
        .map(|item| text_field(item, "UniqueID"))
        .filter(|id| !id.is_empty() && seen.insert(id.to_lowercase()))
        .collect()
}

/// `UpdateKeys: ["Nexus:2400", …]` links a folder back to its Nexus page.
fn nexus_id(keys: &[String]) -> Option<u64> {
    keys.iter().find_map(|key| {
        let (kind, id) = key.split_once(':')?;
        let id = id.split('@').next()?;
        kind.eq_ignore_ascii_case("nexus")
            .then(|| id.trim().parse().ok())
            .flatten()
    })
}
