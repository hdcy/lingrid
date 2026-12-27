//! SMAPI's public batch API. The wire type deliberately excludes paths, settings and Nexus tokens.
use crate::error::AppError;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{BufReader, Read},
    time::Duration,
};

const ENDPOINT: &str = "https://smapi.io/api/v4.0.0/mods";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    id: String,
    installed_version: String,
    update_keys: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateResult {
    Available {
        version: String,
        url: Option<String>,
        recommended: bool,
    },
    NoUpdate,
    Unknown,
    Failed,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    id: String,
    suggested_update: Option<Release>,
    metadata: Option<Metadata>,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    id: Vec<String>,
    #[serde(rename = "nexusID")]
    nexus_id: Option<u64>,
    main: Option<Release>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
    url: Option<String>,
}

// Ignore custom manifest URLs, which can contain private query strings.
pub(super) fn public_key(key: &str) -> bool {
    let Some((site, value)) = key.split_once(':') else {
        return false;
    };
    if key.len() > 256 {
        return false;
    }
    let (id, subkey) = value.split_once('@').unwrap_or((value, ""));
    let identifier = |s: &str| s.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c));
    if !identifier(subkey) {
        return false;
    }
    match site.to_ascii_lowercase().as_str() {
        "nexus" | "moddrop" | "curseforge" | "chucklefish" => {
            id.trim().parse::<u64>().is_ok_and(|n| n > 0)
        }
        "github" => id.split_once('/').is_some_and(|(owner, repo)| {
            !owner.is_empty() && !repo.is_empty() && identifier(owner) && identifier(repo)
        }),
        _ => false,
    }
}

// Normalize short versions before posting. A single unparseable version can invalidate a batch.
fn version(text: &str) -> Option<Version> {
    if text.len() > 128 {
        return None;
    }
    let text = text.trim().strip_prefix(['v', 'V']).unwrap_or(text.trim());
    let (core, suffix) = text.split_at(text.find(['-', '+']).unwrap_or(text.len()));
    let padding = match core.matches('.').count() {
        0 => ".0.0",
        1 => ".0",
        2 => "",
        _ => return None,
    };
    let value = Version::parse(&format!("{core}{padding}{suffix}")).ok()?;
    // SMAPI reads each component into a signed 32-bit integer.
    (value.major.max(value.minor).max(value.patch) <= i32::MAX as u64).then_some(value)
}

fn classify(local: &Version, reply: Reply, known_api: bool) -> UpdateResult {
    let recommended = reply.suggested_update.is_some();
    let failed = !reply.errors.is_empty();
    if !recommended && failed {
        return UpdateResult::Failed;
    }
    let Some(release) = reply.suggested_update.or_else(|| reply.metadata?.main) else {
        return UpdateResult::Unknown;
    };
    let Some(remote) = version(&release.version) else {
        return UpdateResult::Unknown;
    };
    // With a known SMAPI version, respect the service's compatibility and prerelease decisions.
    if (known_api && !recommended)
        || (local.pre.is_empty() && !remote.pre.is_empty())
        || !remote.cmp_precedence(local).is_gt()
    {
        return UpdateResult::NoUpdate;
    }
    UpdateResult::Available {
        version: release.version,
        url: release.url,
        recommended,
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || "-_. ".contains(c))
}

// A missing dependency has neither an installed version nor its own update keys.
// Never substitute the parent mod's keys or the first result of a name search.
pub fn dependency_page(id: &str) -> Result<Option<String>, AppError> {
    if !valid_id(id) {
        return Ok(None);
    }
    let replies = fetch(&[serde_json::json!({ "id": id })], None)?;
    Ok(dependency_url(id, &replies))
}

fn dependency_url(id: &str, replies: &[Reply]) -> Option<String> {
    let [reply] = replies else { return None };
    let key = id.to_lowercase();
    let metadata = reply.metadata.as_ref()?;
    // The outer ID echoes the request. Only a known manifest ID confirms a match.
    if reply.id.to_lowercase() != key || !metadata.id.iter().any(|s| s.to_lowercase() == key) {
        return None;
    }
    if let Some(nexus) = metadata.nexus_id.filter(|&n| n > 0) {
        return Some(format!(
            "https://www.nexusmods.com/stardewvalley/mods/{nexus}"
        ));
    }
    metadata.main.as_ref()?.url.clone()
}

pub fn check(mods: Vec<Query>, api_version: Option<&str>) -> Result<Vec<UpdateResult>, AppError> {
    resolve(mods, api_version, fetch)
}

fn resolve(
    mods: Vec<Query>,
    api_version: Option<&str>,
    fetch: impl FnOnce(&[Query], Option<&str>) -> Result<Vec<Reply>, AppError>,
) -> Result<Vec<UpdateResult>, AppError> {
    if mods.len() > 100 {
        return Err(AppError::new("invalidResponse"));
    }
    let mut results = vec![UpdateResult::Unknown; mods.len()];
    let mut queries = Vec::new();
    let mut positions = Vec::new();
    for (index, mut query) in mods.into_iter().enumerate() {
        if !valid_id(&query.id) {
            continue;
        }
        let Some(local) = version(&query.installed_version) else {
            continue;
        };
        query.installed_version = local.to_string();
        query.update_keys.retain(|key| public_key(key));
        query.update_keys.truncate(16);
        positions.push((index, local));
        queries.push(query);
    }
    if queries.is_empty() {
        return Ok(results);
    }

    let api = api_version.and_then(version).map(|v| v.to_string());
    let mut replies: HashMap<_, _> = fetch(&queries, api.as_deref())?
        .into_iter()
        .map(|reply| (reply.id.to_lowercase(), reply))
        .collect();
    // SMAPI indexes by ID and can omit a row or return the rows in a different order.
    for ((index, local), query) in positions.into_iter().zip(queries) {
        results[index] = match replies.remove(&query.id.to_lowercase()) {
            Some(reply) => classify(&local, reply, api.is_some()),
            None => UpdateResult::Failed,
        };
    }
    Ok(results)
}

fn fetch<T: Serialize>(mods: &[T], api: Option<&str>) -> Result<Vec<Reply>, AppError> {
    let mut body = serde_json::json!({"mods": mods, "includeExtendedMetadata": true});
    if let Some(version) = api {
        body["apiVersion"] = version.into();
    }
    let unavailable = |e| AppError::with_detail("modUpdatesUnavailable", e);
    let response = reqwest::blocking::Client::builder()
        .user_agent(concat!("Lingrid/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .and_then(|client| client.post(ENDPOINT).json(&body).send())
        .and_then(|response| response.error_for_status())
        .map_err(unavailable)?;
    serde_json::from_reader(BufReader::new(response.take(4 * 1024 * 1024)))
        .map_err(|e| AppError::with_detail("modUpdatesUnavailable", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn query(id: &str, local: &str) -> Query {
        Query {
            id: id.to_owned(),
            installed_version: local.to_owned(),
            update_keys: Vec::new(),
        }
    }

    #[test]
    fn dependency_pages_require_a_known_matching_id() {
        let id = "Example.Framework";
        let mut replies: Vec<Reply> = serde_json::from_value(json!([{
            "id": "example.framework",
            "metadata": {
                "id": ["Old.Framework", "Example.Framework"],
                "nexusID": 123,
                "main": {"version": "1.0", "url": "https://github.com/example/mod/releases"}
            }
        }]))
        .unwrap();
        assert_eq!(
            dependency_url(id, &replies).as_deref(),
            Some("https://www.nexusmods.com/stardewvalley/mods/123")
        );
        replies[0].metadata.as_mut().unwrap().nexus_id = None;
        assert_eq!(
            dependency_url(id, &replies).as_deref(),
            Some("https://github.com/example/mod/releases")
        );
        replies[0].metadata.as_mut().unwrap().id.truncate(1);
        assert_eq!(dependency_url(id, &replies), None);
        assert_eq!(dependency_url(id, &[]), None);
        assert_eq!(dependency_page("/local/path").unwrap(), None);
    }

    #[test]
    fn filters_bad_inputs_and_maps_reordered_partial_replies_by_id() {
        let mut example = query("Test.A", "v1.9");
        example.update_keys = vec!["Nexus:1".into(), "UpdateManifest:https://private".into()];
        let mods = vec![
            example,
            query("Test.B", "bad"),
            query("Test.C", "2.0.1"),
            query("Test.D", "1"),
            query("Test.E", "1"),
            query("Test.F", "1"),
            query("/local/path", "1"),
        ];
        let results = resolve(mods, Some("4.2"), |batch, api| {
            assert_eq!(api, Some("4.2.0"));
            assert_eq!(batch.len(), 5);
            assert_eq!(serde_json::to_value(&batch[0]).unwrap(), json!({
                "id":"Test.A", "installedVersion":"1.9.0", "updateKeys":["Nexus:1"]
            }));
            Ok(serde_json::from_value(json!([
                {"id":"Test.C","metadata":{"main":{"version":"3.0.0"}}},
                {"id":"TEST.A","suggestedUpdate":{"version":"1.10.0","url":"https://www.nexusmods.com/stardewvalley/mods/1"}},
                {"id":"Test.D","errors":["unavailable"]},
                {"id":"Test.E","metadata":{"id":[]}}
            ])).unwrap())
        }).unwrap();
        assert_eq!(
            serde_json::to_value(results).unwrap(),
            json!([
                {"status":"available", "recommended":true, "version":"1.10.0","url":"https://www.nexusmods.com/stardewvalley/mods/1"},
                {"status":"unknown"}, {"status":"noUpdate"}, {"status":"failed"},
                {"status":"unknown"}, {"status":"failed"}, {"status":"unknown"}
            ])
        );
    }

    #[test]
    fn missing_smapi_version_only_flags_newer_releases_without_claiming_compatibility() {
        for (local, remote, newer) in [
            ("1.9", "1.10.0", true),
            ("2.1", "2.1.0+build", false),
            ("1.4.1", "1.4", false),
            ("1.1.0", "2.0.0-beta.2", false),
            ("1.1.0-beta.2", "1.1.0-beta.10", true),
            ("1.1.0-beta", "1.1", true),
        ] {
            let results = resolve(vec![query("A", local)], None, |_, api| {
                assert!(api.is_none());
                Ok(serde_json::from_value(
                    json!([{"id":"A","metadata":{"main":{"version":remote}}}]),
                )
                .unwrap())
            })
            .unwrap();
            let expected = if newer {
                UpdateResult::Available {
                    version: remote.into(),
                    url: None,
                    recommended: false,
                }
            } else {
                UpdateResult::NoUpdate
            };
            assert_eq!(results, [expected], "{local} -> {remote}");
        }
    }

    #[test]
    fn empty_or_invalid_snapshots_never_contact_the_service() {
        for mods in [
            vec![],
            vec![
                query("", "1.2"),
                query("A", "1.2.x"),
                query("B", "9999999999.1"),
            ],
        ] {
            let len = mods.len();
            let results = resolve(mods, None, |_, _| panic!("unexpected request")).unwrap();
            assert_eq!(results, vec![UpdateResult::Unknown; len]);
        }
    }
}
