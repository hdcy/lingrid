use super::{install, manage, scan};
use std::{fs, path::Path};
use tempfile::TempDir;

fn write(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

/// A game directory holding just a `Mods` folder.
fn game() -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::create_dir_all(temp.path().join("Mods")).unwrap();
    temp
}

#[test]
fn reads_manifest_fields_and_the_nexus_id() {
    let temp = game();
    write(
        &temp.path().join("Mods/Alpha/manifest.json"),
        r#"{
            "Name": "Alpha Mod",
            "Author": "Someone",
            "Version": "1.2.3",
            "Description": "Does things",
            "UniqueID": "Someone.Alpha",
            "UpdateKeys": ["Nexus:1234", "GitHub:someone/alpha"]
        }"#,
    );

    let mods = scan::scan(temp.path()).unwrap();

    assert_eq!(mods.len(), 1);
    let alpha = &mods[0];
    assert_eq!(alpha.folder, "Alpha");
    assert_eq!(alpha.name, "Alpha Mod");
    assert_eq!(alpha.author, "Someone");
    assert_eq!(alpha.version, "1.2.3");
    assert_eq!(alpha.unique_id.as_deref(), Some("Someone.Alpha"));
    assert_eq!(alpha.description.as_deref(), Some("Does things"));
    assert_eq!(alpha.nexus_id, Some(1234));
    assert_eq!(alpha.update_keys, ["Nexus:1234", "GitHub:someone/alpha"]);
    assert!(alpha.enabled);
    assert!(!alpha.manifest_missing);
}

#[test]
fn reads_legacy_version_components_for_update_checks() {
    let temp = game();
    write(
        &temp.path().join("Mods/Legacy/manifest.json"),
        r#"{"Version":{"majorversion":1,"MinorVersion":"10","PatchVersion":2,"PrereleaseTag":"rc.1"}}"#,
    );
    assert_eq!(scan::scan(temp.path()).unwrap()[0].version, "1.10.2-rc.1");
}

#[test]
fn update_keys_keep_public_subkeys_and_omit_private_urls() {
    let temp = game();
    write(
        &temp.path().join("Mods/Alpha/manifest.json"),
        r#"{"updatekeys":[null," NEXUS:42@Pack ","ModDrop:10","CurseForge:3",
            "Nexus:0","GitHub:invalid","UpdateManifest:https://example.org/private?token=abc"]}"#,
    );
    let mods = scan::scan(temp.path()).unwrap();
    assert_eq!(mods[0].nexus_id, Some(42));
    assert_eq!(
        mods[0].update_keys,
        ["NEXUS:42@Pack", "ModDrop:10", "CurseForge:3"]
    );
}

#[test]
fn disabled_mods_are_reported_without_the_leading_dot() {
    let temp = game();
    write(
        &temp.path().join("Mods/.Sleepy/manifest.json"),
        r#"{"Name":"Sleepy","Author":"A","Version":"1.0.0","UniqueID":"A.Sleepy"}"#,
    );

    let mods = scan::scan(temp.path()).unwrap();

    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].folder, "Sleepy");
    assert!(!mods[0].enabled);
    assert_eq!(mods[0].name, "Sleepy");
}

#[test]
fn wrapped_packs_and_manifest_less_folders_are_handled() {
    let temp = game();
    // A pack that wraps its content in an extra directory (common on Nexus).
    write(
        &temp.path().join("Mods/Wrapped/inner/manifest.json"),
        r#"{"Name":"Wrapped","Author":"A","Version":"2.0.0"}"#,
    );
    // An XNB-style folder with no manifest at all.
    write(&temp.path().join("Mods/Plain/content.xnb"), "binary");
    // SMAPI's own scratch folder, which must never show up as a mod.
    write(&temp.path().join("Mods/.cache/whatever"), "cache");

    let mods = scan::scan(temp.path()).unwrap();

    let folders: Vec<&str> = mods.iter().map(|item| item.folder.as_str()).collect();
    assert_eq!(folders, ["inner", "Plain"]);
    let wrapped = mods.iter().find(|item| item.folder == "inner").unwrap();
    assert_eq!(wrapped.name, "Wrapped");
    assert_eq!(wrapped.path, temp.path().join("Mods/Wrapped/inner"));
    assert!(!wrapped.manifest_missing);
    let plain = mods.iter().find(|item| item.folder == "Plain").unwrap();
    assert!(plain.manifest_missing);
    assert_eq!(plain.name, "Plain", "falls back to the folder name");
}

#[test]
fn a_missing_mods_folder_is_not_an_error() {
    let temp = TempDir::new().unwrap();
    assert!(scan::scan(temp.path()).unwrap().is_empty());
}

#[test]
fn toggling_renames_the_folder_and_never_clobbers() {
    let temp = game();
    let mods = temp.path().join("Mods");
    let active = mods.join("Alpha");
    let disabled = mods.join(".Alpha");
    fs::create_dir_all(&active).unwrap();
    fs::write(active.join("manifest.json"), ALPHA).unwrap();

    manage::set_enabled(temp.path(), &active, Some("A.Alpha"), false).unwrap();
    assert!(!active.exists());
    assert!(disabled.is_dir());
    manage::set_enabled(temp.path(), &disabled, Some("A.Alpha"), true).unwrap();
    assert!(active.is_dir());
    assert!(!disabled.exists());

    fs::create_dir_all(&disabled).unwrap();
    assert_eq!(
        manage::set_enabled(temp.path(), &active, Some("A.Alpha"), false)
            .unwrap_err()
            .code,
        "modFolderTaken"
    );
    assert!(active.is_dir(), "the original stays put");
}

#[test]
fn removal_rejects_traversal_foreign_and_stale_targets() {
    let temp = game();
    let mods = temp.path().join("Mods");
    let outside = temp.path().join("Outside");
    fs::create_dir_all(&outside).unwrap();
    for bad in [
        mods.join("../Outside"),
        mods.join(".."),
        mods.clone(),
        mods.join("."),
        outside.clone(),
        "nested/Path".into(),
    ] {
        assert_eq!(
            manage::remove(temp.path(), &bad, None).unwrap_err().code,
            "modFolderInvalid"
        );
        assert_eq!(
            manage::set_enabled(temp.path(), &bad, None, false)
                .unwrap_err()
                .code,
            "modFolderInvalid"
        );
    }
    assert!(outside.is_dir());
    let path = mods.join("Alpha");
    write(&path.join("manifest.json"), r#"{"UniqueID":"New.Alpha"}"#);
    assert_eq!(
        manage::remove(temp.path(), &path, Some("Old.Alpha"))
            .unwrap_err()
            .code,
        "modNotFound"
    );
    assert!(path.is_dir());
    assert_eq!(
        manage::remove(temp.path(), &mods.join("Missing"), None)
            .unwrap_err()
            .code,
        "modNotFound"
    );
    manage::remove(temp.path(), &path, Some("New.Alpha")).unwrap();
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn removal_does_not_follow_a_group_link() {
    let temp = game();
    let outside = temp.path().join("Outside");
    write(
        &outside.join("Alpha/manifest.json"),
        r#"{"UniqueID":"A.Alpha"}"#,
    );
    let group = temp.path().join("Mods/Group");
    std::os::unix::fs::symlink(&outside, &group).unwrap();
    assert!(manage::remove(temp.path(), &group.join("Alpha"), Some("A.Alpha")).is_err());
    assert!(outside.join("Alpha/manifest.json").is_file());
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut buffer);
        for (name, contents) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap();
    }
    buffer.into_inner()
}

fn archive(temp: &TempDir, name: &str, entries: &[(&str, &[u8])]) -> std::path::PathBuf {
    let path = temp.path().join(name);
    fs::write(&path, zip_bytes(entries)).unwrap();
    path
}

const ALPHA: &[u8] = br#"{"Name":"Alpha","Author":"A","Version":"1.0.0","UniqueID":"A.Alpha"}"#;
const BETA: &[u8] = br#"{"Name":"Beta","Author":"B","Version":"2.0.0","UniqueID":"B.Beta"}"#;

#[test]
fn installs_a_pack_that_wraps_its_mod_in_a_folder() {
    let temp = game();
    let file = archive(
        &temp,
        "SomeMod-1.0.zip",
        &[
            ("SomeMod/manifest.json", ALPHA),
            ("SomeMod/Mod.dll", b"binary"),
            ("readme.txt", b"hello"),
        ],
    );

    let report = install::install(temp.path(), &file).unwrap();

    assert_eq!(report.folders, ["SomeMod"]);
    assert!(temp.path().join("Mods/SomeMod/manifest.json").is_file());
    assert!(temp.path().join("Mods/SomeMod/Mod.dll").is_file());
    // The mod list picks it up straight away.
    let mods = scan::scan(temp.path()).unwrap();
    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].name, "Alpha");
    assert_eq!(mods[0].unique_id.as_deref(), Some("A.Alpha"));
}

#[test]
fn installs_a_mod_that_sits_at_the_archive_root() {
    let temp = game();
    let file = archive(
        &temp,
        "Root Mod-2.0.0.zip",
        &[("manifest.json", BETA), ("Beta.dll", b"binary")],
    );

    let report = install::install(temp.path(), &file).unwrap();

    // The archive name is used, with the extension stripped.
    assert_eq!(report.folders, ["Root Mod-2.0.0"]);
    assert!(temp
        .path()
        .join("Mods/Root Mod-2.0.0/manifest.json")
        .is_file());
}

#[test]
fn installs_every_mod_in_a_multi_mod_archive() {
    let temp = game();
    let file = archive(
        &temp,
        "Pack.zip",
        &[
            ("First/manifest.json", ALPHA),
            ("Second/nested/manifest.json", BETA),
        ],
    );

    let report = install::install(temp.path(), &file).unwrap();

    assert_eq!(report.folders, ["First", "Second"]);
    assert_eq!(scan::scan(temp.path()).unwrap().len(), 2);
}

#[test]
fn refuses_archives_without_a_manifest_and_colliding_names() {
    let temp = game();
    let not_a_mod = archive(&temp, "Notes.zip", &[("readme.txt", b"nothing here")]);
    assert_eq!(
        install::install(temp.path(), &not_a_mod).unwrap_err().code,
        "modArchiveInvalid"
    );

    let file = archive(&temp, "Mod.zip", &[("Alpha/manifest.json", ALPHA)]);
    install::install(temp.path(), &file).unwrap();
    assert_eq!(
        install::install(temp.path(), &file).unwrap_err().code,
        "modFolderTaken"
    );
    assert!(
        temp.path().join("Mods/Alpha/manifest.json").is_file(),
        "the installed copy is untouched"
    );
}

#[test]
fn install_rejects_traversal_and_never_disables_what_it_installs() {
    let temp = game();
    let escaping = archive(&temp, "Evil.zip", &[("../escaped/manifest.json", ALPHA)]);
    assert_eq!(
        install::install(temp.path(), &escaping).unwrap_err().code,
        "modArchiveInvalid"
    );
    assert!(!temp.path().join("escaped").exists());

    // A leading dot in the archive name must not produce a disabled folder.
    let dotted = archive(&temp, ".Hidden.zip", &[("manifest.json", BETA)]);
    let report = install::install(temp.path(), &dotted).unwrap();
    assert_eq!(report.folders, ["Hidden"]);
    assert!(scan::scan(temp.path()).unwrap()[0].enabled);
}

#[test]
fn refuses_manifests_that_smapi_would_reject() {
    let temp = game();

    // SMAPI requires Name, Author, Version and UniqueID; installing a mod without them
    // would only break the next game launch.
    let incomplete = archive(
        &temp,
        "Incomplete.zip",
        &[(
            "Incomplete/manifest.json",
            br#"{"Name":"Incomplete","Author":"A"}"#,
        )],
    );
    assert_eq!(
        install::install(temp.path(), &incomplete).unwrap_err().code,
        "modManifestInvalid"
    );
    assert!(!temp.path().join("Mods/Incomplete").exists());

    let not_json = archive(
        &temp,
        "NotJson.zip",
        &[("NotJson/manifest.json", b"not json at all")],
    );
    assert_eq!(
        install::install(temp.path(), &not_json).unwrap_err().code,
        "modManifestInvalid"
    );
}

#[test]
fn refuses_a_second_copy_of_an_installed_mod() {
    let temp = game();
    install::install(
        temp.path(),
        &archive(&temp, "Alpha-1.zip", &[("Alpha/manifest.json", ALPHA)]),
    )
    .unwrap();

    // The same UniqueID under a different folder name makes SMAPI drop the mod entirely,
    // so the copy is rejected instead of being written.
    let copy = archive(&temp, "Alpha-2.zip", &[("Alpha Copy/manifest.json", ALPHA)]);
    let error = install::install(temp.path(), &copy).unwrap_err();
    assert_eq!(error.code, "modDuplicate");
    assert_eq!(error.detail.as_deref(), Some("A.Alpha"));
    assert!(!temp.path().join("Mods/Alpha Copy").exists());

    // Two copies inside one archive are the same problem.
    let doubled = archive(
        &temp,
        "Double.zip",
        &[("One/manifest.json", BETA), ("Two/manifest.json", BETA)],
    );
    assert_eq!(
        install::install(temp.path(), &doubled).unwrap_err().code,
        "modDuplicate"
    );
    assert!(!temp.path().join("Mods/Two").exists());
}

#[test]
fn required_dependencies_are_checked_against_installed_mods() {
    let temp = game();
    write(
        &temp.path().join("Mods/Framework/manifest.json"),
        r#"{"Name":"Framework","Author":"A","Version":"1.0.0","UniqueID":"A.Framework"}"#,
    );
    write(
        &temp.path().join("Mods/UsesFramework/manifest.json"),
        r#"{"Name":"Uses","Author":"A","Version":"1.0.0","UniqueID":"A.Uses",
            "Dependencies":[
                {"UniqueID":"A.Framework","IsRequired":true},
                {"UniqueID":"A.Missing","IsRequired":true},
                {"UniqueID":"A.Optional","IsRequired":false}
            ]}"#,
    );
    write(
        &temp.path().join("Mods/.DisabledDep/manifest.json"),
        r#"{"Name":"Dep","Author":"A","Version":"1.0.0","UniqueID":"A.DisabledDep"}"#,
    );
    // `IsRequired` is missing here; SMAPI treats that as required.
    write(
        &temp.path().join("Mods/NeedsDisabled/manifest.json"),
        r#"{"Name":"Needs","Author":"A","Version":"1.0.0","UniqueID":"A.Needs",
            "Dependencies":[{"UniqueID":"A.DisabledDep"}]}"#,
    );

    let mods = scan::scan(temp.path()).unwrap();
    let by_folder = |folder: &str| mods.iter().find(|item| item.folder == folder).unwrap();

    let uses = by_folder("UsesFramework");
    assert_eq!(uses.missing_dependencies, ["A.Missing"]);
    assert!(uses.disabled_dependencies.is_empty());

    let needs = by_folder("NeedsDisabled");
    assert!(needs.missing_dependencies.is_empty());
    assert_eq!(needs.disabled_dependencies, ["A.DisabledDep"]);

    // An installed and enabled dependency is silent.
    assert!(by_folder("Framework").missing_dependencies.is_empty());
    assert!(by_folder("Framework").disabled_dependencies.is_empty());
}

#[test]
fn removing_a_disabled_copy_preserves_its_active_namesake() {
    let temp = game();
    let mods = temp.path().join("Mods");
    write(
        &mods.join("Alpha/manifest.json"),
        r#"{"Name":"Current","UniqueID":"A.Current"}"#,
    );
    write(
        &mods.join(".Alpha/manifest.json"),
        r#"{"Name":"Old","UniqueID":"A.Old"}"#,
    );
    let rows = scan::scan(temp.path()).unwrap();
    let old = rows.iter().find(|m| !m.enabled).unwrap();
    // Mirror ModsPage: the IPC argument comes from the selected row.
    manage::remove(temp.path(), &old.path, old.unique_id.as_deref()).unwrap();
    assert!(
        mods.join("Alpha/manifest.json").exists(),
        "deleting Old removed Current"
    );
    assert!(!mods.join(".Alpha/manifest.json").exists());
    assert!(manage::remove(temp.path(), &old.path, old.unique_id.as_deref()).is_err());
    assert!(mods.join("Alpha/manifest.json").exists());
}

#[test]
fn removing_one_listed_mod_preserves_its_sibling() {
    let temp = game();
    let mods = temp.path().join("Mods");
    write(
        &mods.join("Group/One/manifest.json"),
        r#"{"Name":"One","UniqueID":"A.One"}"#,
    );
    write(
        &mods.join("Group/Two/manifest.json"),
        r#"{"Name":"Two","UniqueID":"B.Two"}"#,
    );
    let rows = scan::scan(temp.path()).unwrap();
    assert_eq!(rows.len(), 2);
    let one = rows.iter().find(|m| m.name == "One").unwrap();
    let id = one.unique_id.as_deref();
    assert!(manage::remove(temp.path(), &mods.join("Group"), None).is_err());
    manage::set_enabled(temp.path(), &one.path, id, false).unwrap();
    assert!(mods.join("Group/.One/manifest.json").is_file());
    assert!(mods.join("Group/Two/manifest.json").is_file());
    // Like the UI, use the refreshed row with its native path separators.
    let refreshed = scan::scan(temp.path()).unwrap();
    let disabled = refreshed
        .iter()
        .find(|m| m.unique_id.as_deref() == id)
        .unwrap();
    assert!(!disabled.enabled);
    assert_eq!(disabled.path, one.path.with_file_name(".One"));
    manage::remove(temp.path(), &disabled.path, id).unwrap();
    assert!(mods.join("Group/Two/manifest.json").is_file());
}

#[test]
fn a_disabled_ancestor_does_not_get_renamed_by_a_child_action() {
    let temp = game();
    let path = temp.path().join("Mods/.Group/More/Child");
    write(&path.join("manifest.json"), r#"{"UniqueID":"A.Child"}"#);
    let child = scan::scan(temp.path()).unwrap().pop().unwrap();
    assert!(child.disabled_by_parent && !child.enabled);
    assert!(
        manage::set_enabled(temp.path(), &child.path, child.unique_id.as_deref(), true).is_err()
    );
    assert!(path.exists());
}

#[test]
fn wrapped_mods_are_not_merged_when_installing() {
    let temp = game();
    let file = archive(
        &temp,
        "Collection.zip",
        &[
            ("Collection/Alpha/manifest.json", ALPHA),
            ("Collection/Alpha/settings.json", b"one"),
            ("Collection/Beta/manifest.json", BETA),
            ("Collection/Beta/settings.json", b"two"),
        ],
    );
    let report = install::install(temp.path(), &file).unwrap();
    assert_eq!(report.folders, ["Alpha", "Beta"]);
    let mods = temp.path().join("Mods");
    assert_eq!(fs::read(mods.join("Alpha/settings.json")).unwrap(), b"one");
    assert_eq!(fs::read(mods.join("Beta/settings.json")).unwrap(), b"two");
    let rows = scan::scan(temp.path()).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].unique_id.as_deref(), Some("A.Alpha"));
    assert_eq!(rows[1].unique_id.as_deref(), Some("B.Beta"));
}

#[test]
fn archive_destination_collisions_are_rejected_before_committing() {
    let temp = game();
    let file = archive(
        &temp,
        "Collision.zip",
        &[
            ("MyMod/manifest.json", ALPHA),
            (".mymod/manifest.json", BETA),
        ],
    );
    assert_eq!(
        install::install(temp.path(), &file).unwrap_err().code,
        "modFolderTaken"
    );
    assert_eq!(fs::read_dir(temp.path().join("Mods")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
}

#[test]
fn nexus_root_archives_use_distinct_mod_ids() {
    let temp = game();
    for (bytes, expected) in [(ALPHA, "A.Alpha"), (BETA, "B.Beta")] {
        let file = archive(&temp, "mod.zip", &[("manifest.json", bytes)]);
        let report = install::install_nexus(temp.path(), &file).unwrap();
        assert_eq!(report.folders, [expected]);
    }
    assert_eq!(scan::scan(temp.path()).unwrap().len(), 2);
}

#[test]
fn oversized_manifest_leaves_no_install_or_staging_directory() {
    let temp = TempDir::new().unwrap();
    let large = vec![0; scan::MAX_MANIFEST_BYTES as usize + 1];
    let file = archive(&temp, "Large.zip", &[("manifest.json", &large)]);
    assert_eq!(
        install::install(temp.path(), &file).unwrap_err().code,
        "modArchiveLimit"
    );
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
fn content_pack_for_is_required_even_without_a_dependencies_array() {
    let temp = game();
    write(
        &temp.path().join("Mods/Pack/manifest.json"),
        r#"{"Name":"Pack","Version":"1.0.0","Author":"A","UniqueID":"A.Pack",
            "ContentPackFor":{"UniqueID":"Pathoschild.ContentPatcher"}}"#,
    );
    let rows = scan::scan(temp.path()).unwrap();
    assert_eq!(rows[0].missing_dependencies, ["Pathoschild.ContentPatcher"]);
}

#[test]
fn nested_disabled_provider_is_not_counted_as_enabled() {
    let temp = game();
    write(
        &temp.path().join("Mods/Tools/.Provider/manifest.json"),
        r#"{"Name":"Provider","UniqueID":"A.Provider"}"#,
    );
    write(
        &temp.path().join("Mods/Consumer/manifest.json"),
        r#"{"Name":"Consumer","UniqueID":"A.Consumer","Dependencies":[{"UniqueID":"A.Provider"}]}"#,
    );
    let rows = scan::scan(temp.path()).unwrap();
    let consumer = rows.iter().find(|m| m.name == "Consumer").unwrap();
    assert_eq!(consumer.disabled_dependencies, ["A.Provider"]);
}

#[test]
fn an_active_provider_is_not_masked_by_a_disabled_backup() {
    let temp = game();
    let root = temp.path().join("Mods");
    write(
        &root.join("Consumer/manifest.json"),
        r#"{"Name":"Consumer","UniqueID":"A.Consumer","Dependencies":[{"UniqueID":"A.Provider"}]}"#,
    );
    // The two roots under Group are sorted by path. Exercise both orders.
    for (active, disabled) in [("A", "B"), ("B", "A")] {
        let group = root.join("Group");
        write(
            &group.join(active).join("Provider/manifest.json"),
            r#"{"UniqueID":"A.Provider"}"#,
        );
        write(
            &group.join(disabled).join(".Backup/manifest.json"),
            r#"{"UniqueID":"a.provider"}"#,
        );
        let rows = scan::scan(temp.path()).unwrap();
        let consumer = rows.iter().find(|m| m.name == "Consumer").unwrap();
        assert!(consumer.disabled_dependencies.is_empty());
        assert!(consumer.missing_dependencies.is_empty());
        assert!(rows.iter().all(|item| !item.duplicate_id));
        fs::remove_dir_all(group).unwrap();
    }
}

#[test]
fn duplicate_warnings_only_mark_active_copies_and_required_ids_are_unique() {
    let temp = game();
    let mods = temp.path().join("Mods");
    for folder in ["One", "Two", ".Old"] {
        write(
            &mods.join(folder).join("manifest.json"),
            r#"{"UniqueID":"A.Provider"}"#,
        );
    }
    write(
        &mods.join("Pack/manifest.json"),
        r#"{"UniqueID":"A.Pack","contentpackfor":{"uniqueid":"a.host"},
            "Dependencies":[{"UniqueID":"A.Host"},{"UniqueID":"A.HOST"},
            {"UniqueID":"a.pack"},{"UniqueID":"A.Other","IsRequired":false}]}"#,
    );
    let rows = scan::scan(temp.path()).unwrap();
    let duplicates: Vec<_> = rows
        .iter()
        .filter(|m| m.duplicate_id)
        .map(|m| m.folder.as_str())
        .collect();
    assert_eq!(duplicates, ["One", "Two"]);
    assert_eq!(
        rows.iter()
            .find(|m| m.folder == "Pack")
            .unwrap()
            .missing_dependencies,
        ["A.Host"]
    );
}

#[test]
fn disabling_without_a_manifest_must_be_reversible_from_the_list() {
    let temp = game();
    let root = temp.path().join("Mods");
    write(&root.join("Plain/content.xnb"), "asset");
    let row = scan::scan(temp.path()).unwrap().pop().unwrap();
    assert!(manage::set_enabled(temp.path(), &row.path, None, false).is_err());
    assert!(root.join("Plain/content.xnb").exists());
}
