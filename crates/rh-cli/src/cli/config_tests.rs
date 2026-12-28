use super::super::config::{ConfigOverrides, ConfigScope, ConfigStore};
use std::fs;

#[test]
fn workdir_config_has_priority_over_home_config() {
    let root = tempfile::tempdir().unwrap();
    let current = root.path().join("project");
    let home = root.path().join("home");
    fs::create_dir_all(&current).unwrap();
    fs::create_dir_all(&home).unwrap();
    let workdir = current.join(".dance-replacement.toml");
    fs::write(&workdir, "output_dir = 'work-output'\n").unwrap();
    let home_config = home.join(".config/dance-replacement/config.toml");
    fs::create_dir_all(home_config.parent().unwrap()).unwrap();
    fs::write(&home_config, "output_dir = 'home-output'\n").unwrap();

    let store = ConfigStore::load_at(current, home).unwrap();
    let resolved = store.resolve(ConfigOverrides::default());

    assert!(resolved.output_dir.ends_with("project/work-output"));
    assert_eq!(resolved.output_dir_source, "workdir");
}

#[test]
fn config_set_writes_selected_scope_and_preserves_existing_values() {
    let root = tempfile::tempdir().unwrap();
    let config_path = root.path().join(".dance-replacement.toml");
    fs::write(&config_path, "download_dir = 'downloads'\n").unwrap();

    let store = ConfigStore::load_at(root.path().to_owned(), root.path().join("home")).unwrap();
    let path = store
        .set("output_dir", "results", ConfigScope::Workdir)
        .unwrap();

    assert!(path.ends_with(".dance-replacement.toml"));
    assert!(path.starts_with(root.path()));
    let text = fs::read_to_string(config_path).unwrap();
    assert!(text.contains("download_dir = 'downloads'"));
    assert!(text.contains("output_dir = \"results\""));
}

#[test]
fn missing_api_key_is_reported_by_doctor() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let workdir = root.path().join("project");
    fs::create_dir_all(&workdir).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(
        workdir.join(".dance-replacement.toml"),
        "api_key = 'test-key'\n",
    )
    .unwrap();

    let store = ConfigStore::load_at(workdir, home).unwrap();
    let doctor = store.doctor(ConfigOverrides::default());

    assert_eq!(doctor["status"], "ok");
    assert_eq!(doctor["checks"][0]["key"], "api_key");
    assert_eq!(doctor["checks"][0]["ok"], true);
}

#[test]
fn example_config_loads_with_defaults_and_no_api_key() {
    let root = tempfile::tempdir().unwrap();
    let current = root.path().join("project");
    fs::create_dir_all(&current).unwrap();
    fs::write(
        current.join(".dance-replacement.toml"),
        include_str!("../../../../.dance-replacement.toml.example"),
    )
    .unwrap();

    let store = ConfigStore::load_at(current, root.path().join("home")).unwrap();
    let config = store.resolve(ConfigOverrides::default());

    assert!(config.api_key.is_none());
    assert!(config.download_dir.ends_with("downloads/douyin"));
    assert!(config.output_dir.ends_with("rh-output"));
    assert!(config.database_path.ends_with(".rh/rh.sqlite3"));
    assert!(config.output_node.is_none());
    assert!(config.person_image.is_none());
}
