//! JSON file persistence for the local project and connection inventory.

use std::path::{Path, PathBuf};

use crate::{Inventory, Result};

/// A local JSON-backed inventory store.
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// Create a store that reads and writes `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Default inventory file for the current user and platform.
    ///
    /// Returns `None` only when the platform data directory cannot be
    /// determined.
    pub fn default_path() -> Option<PathBuf> {
        default_data_dir().map(|dir| dir.join("inventory.json"))
    }

    /// Path of the backing JSON file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Load the inventory, creating a default project when the file is absent.
    ///
    /// A missing file is not an error. Unreadable or malformed files return an
    /// error so callers can surface the problem instead of overwriting it.
    pub fn load(&self) -> Result<Inventory> {
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                let inventory: Inventory = serde_json::from_slice(&bytes)?;
                Ok(inventory)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Inventory::with_default_project())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Write the inventory as pretty-printed JSON, creating parent directories.
    pub fn save(&self, inventory: &Inventory) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(inventory)?;
        std::fs::write(&self.path, bytes)?;
        Ok(())
    }
}

fn default_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| home::home_dir().map(|home| home.join("AppData").join("Roaming")))?;
        Some(base.join("Rovik"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = home::home_dir()?;
        Some(
            home.join("Library")
                .join("Application Support")
                .join("Rovik"),
        )
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(xdg).join("rovik"));
        }
        let home = home::home_dir()?;
        Some(home.join(".local").join("share").join("rovik"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let home = home::home_dir()?;
        Some(home.join(".rovik"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthMode, ConnectionAuth, ConnectionDraft};
    use tempfile::tempdir;

    #[test]
    fn missing_file_loads_default_project() {
        let directory = tempdir().expect("temp dir");
        let store = Store::new(directory.path().join("nested").join("inventory.json"));

        let inventory = store.load().expect("missing file is not an error");

        let project = inventory.active_project().expect("default project");
        assert_eq!(project.name, crate::DEFAULT_PROJECT_NAME);
        assert!(!store.path().exists());
    }

    #[test]
    fn save_and_load_round_trip_projects_connections_and_active_project() {
        let directory = tempdir().expect("temp dir");
        let store = Store::new(directory.path().join("data").join("inventory.json"));
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project("Production")
            .expect("project creates");
        let connection = inventory
            .create_connection(
                project.id,
                ConnectionDraft {
                    name: "web-01".into(),
                    target: "deploy@web-01.example.com:2222".into(),
                    auth: ConnectionAuth {
                        mode: AuthMode::PublicKey,
                        key_path: Some("C:/keys/id_ed25519".into()),
                        openssh_cert_path: Some("C:/keys/id_ed25519-cert.pub".into()),
                    },
                },
            )
            .expect("connection creates");

        store.save(&inventory).expect("inventory saves");
        let loaded = store.load().expect("inventory loads");

        assert_eq!(loaded, inventory);
        assert_eq!(loaded.active_project_id(), Some(project.id));
        assert_eq!(loaded.connection(connection.id), Some(&connection));
        assert_eq!(loaded.connections_for(project.id).len(), 1);
        assert_eq!(loaded.connections_for(1).len(), 0);
    }

    #[test]
    fn malformed_file_reports_parse_error() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("inventory.json");
        std::fs::write(&path, "{ not json").expect("fixture writes");
        let store = Store::new(path);

        let error = store.load().expect_err("malformed JSON must fail");

        assert!(matches!(error, crate::Error::Parse(_)));
    }

    #[test]
    fn save_replaces_previous_contents() {
        let directory = tempdir().expect("temp dir");
        let store = Store::new(directory.path().join("inventory.json"));
        let mut inventory = Inventory::with_default_project();
        store.save(&inventory).expect("initial save");

        inventory
            .rename_project(1, "Renamed")
            .expect("project renames");
        store.save(&inventory).expect("second save");
        let loaded = store.load().expect("inventory loads");

        assert_eq!(
            loaded.project(1).map(|project| project.name.as_str()),
            Some("Renamed")
        );
    }

    #[test]
    fn default_path_ends_with_inventory_json() {
        if let Some(path) = Store::default_path() {
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some("inventory.json")
            );
        }
    }
}
