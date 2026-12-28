//! Project and saved-connection model with create, read, update, and delete
//! operations.

use serde::{Deserialize, Serialize};

use crate::{Error, Result, crypto};

/// Name given to the first project created when no inventory file exists yet.
pub const DEFAULT_PROJECT_NAME: &str = "Default project";

/// Authentication method recorded for a saved connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// Try public key, password, and keyboard-interactive in that order.
    #[default]
    Auto,
    /// Public key or OpenSSH user certificate authentication.
    PublicKey,
    /// Account password authentication.
    Password,
    /// Server-driven keyboard-interactive prompts.
    KeyboardInteractive,
}

impl AuthMode {
    /// Every authentication mode in display order.
    pub const ALL: [Self; 4] = [
        Self::Auto,
        Self::PublicKey,
        Self::Password,
        Self::KeyboardInteractive,
    ];
}

/// Non-secret authentication settings saved with a connection.
///
/// Public-key fields keep file paths only; passwords and passphrases are never
/// persisted. Modes other than [`AuthMode::PublicKey`] clear both paths when
/// normalized.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionAuth {
    /// Authentication method to request when connecting.
    pub mode: AuthMode,
    /// Explicit private key path for public-key authentication.
    pub key_path: Option<String>,
    /// Optional OpenSSH user certificate path paired with `key_path`.
    pub openssh_cert_path: Option<String>,
}

impl ConnectionAuth {
    /// Trim paths, drop empty values, and enforce the certificate/key pairing.
    pub fn normalized(&self) -> Result<Self> {
        if self.mode != AuthMode::PublicKey {
            return Ok(Self {
                mode: self.mode,
                key_path: None,
                openssh_cert_path: None,
            });
        }
        let key_path = normalize_optional(self.key_path.as_deref());
        let openssh_cert_path = normalize_optional(self.openssh_cert_path.as_deref());
        if openssh_cert_path.is_some() && key_path.is_none() {
            return Err(Error::Validation(String::from(
                "certificate path requires a private key path",
            )));
        }
        Ok(Self {
            mode: self.mode,
            key_path,
            openssh_cert_path,
        })
    }
}

/// User-editable fields for creating or updating a saved connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionDraft {
    /// Display name shown in the project navigator.
    pub name: String,
    /// SSH target: an SSH config alias or `[user@]host[:port]`.
    pub target: String,
    /// Non-secret authentication settings.
    pub auth: ConnectionAuth,
}

/// A project that groups saved connections.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Stable project identifier.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Optional Argon2id password hash protecting the project.
    ///
    /// When `Some`, the project cannot be opened without supplying the
    /// correct password. Stored as `<base64(salt)>.<base64(derived_key)>`.
    pub password_hash: Option<String>,
}

/// A saved SSH connection owned by one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    /// Stable connection identifier.
    pub id: u64,
    /// Project that owns this connection.
    pub project_id: u64,
    /// Display name shown in the navigator and connection editor.
    pub name: String,
    /// SSH target: an SSH config alias or `[user@]host[:port]`.
    pub target: String,
    /// Non-secret authentication settings.
    pub auth: ConnectionAuth,
}

/// All projects, saved connections, and active-project state for a workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inventory {
    projects: Vec<Project>,
    connections: Vec<Connection>,
    active_project: Option<u64>,
    next_project_id: u64,
    next_connection_id: u64,
    /// When true, the last opened project is opened automatically on startup.
    open_last_project_on_startup: bool,
    /// Id of the most recently opened project, for startup restore.
    last_opened_project_id: Option<u64>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            connections: Vec::new(),
            active_project: None,
            next_project_id: 1,
            next_connection_id: 1,
            open_last_project_on_startup: true,
            last_opened_project_id: None,
        }
    }
}

impl Inventory {
    /// An inventory containing one active [`DEFAULT_PROJECT_NAME`] project.
    pub fn with_default_project() -> Self {
        Self {
            projects: vec![Project {
                id: 1,
                name: String::from(DEFAULT_PROJECT_NAME),
                password_hash: None,
            }],
            connections: Vec::new(),
            active_project: Some(1),
            next_project_id: 2,
            next_connection_id: 1,
            open_last_project_on_startup: true,
            last_opened_project_id: Some(1),
        }
    }

    /// All projects in creation order.
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    /// Id of the active project, if any.
    pub fn active_project_id(&self) -> Option<u64> {
        self.active_project
    }

    /// The active project, if it still exists.
    pub fn active_project(&self) -> Option<&Project> {
        let id = self.active_project?;
        self.project(id)
    }

    /// Project with `id`, if it exists.
    pub fn project(&self, id: u64) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }

    /// Saved connections belonging to `project_id` in creation order.
    pub fn connections_for(&self, project_id: u64) -> Vec<&Connection> {
        self.connections
            .iter()
            .filter(|connection| connection.project_id == project_id)
            .collect()
    }

    /// Saved connection with `id`, if it exists.
    pub fn connection(&self, id: u64) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }

    /// Select an existing project as active and record it as last opened.
    pub fn set_active_project(&mut self, id: u64) -> Result<()> {
        if self.project(id).is_none() {
            return Err(Error::ProjectNotFound(id));
        }
        self.active_project = Some(id);
        self.last_opened_project_id = Some(id);
        Ok(())
    }

    /// Create a project with an optional password and make it active.
    pub fn create_project_with_password(
        &mut self,
        name: &str,
        password: Option<&str>,
    ) -> Result<Project> {
        let name = validate_required("project name", name)?;
        let password_hash = match password {
            Some(password) if !password.is_empty() => {
                Some(crypto::hash_password(password.as_bytes())?)
            }
            _ => None,
        };
        let project = Project {
            id: self.next_project_id,
            name,
            password_hash,
        };
        self.next_project_id += 1;
        self.projects.push(project.clone());
        self.active_project = Some(project.id);
        self.last_opened_project_id = Some(project.id);
        Ok(project)
    }

    /// Set or clear the password for an existing project.
    pub fn set_project_password(&mut self, id: u64, password: Option<&str>) -> Result<Project> {
        let project = self
            .projects
            .iter_mut()
            .find(|project| project.id == id)
            .ok_or(Error::ProjectNotFound(id))?;
        project.password_hash = match password {
            Some(password) if !password.is_empty() => {
                Some(crypto::hash_password(password.as_bytes())?)
            }
            _ => None,
        };
        Ok(project.clone())
    }

    /// Verify a password against a project's stored hash.
    ///
    /// Returns `Ok(true)` when the project has no password or the password
    /// matches; `Ok(false)` when the project has a password and it does not
    /// match.
    pub fn verify_project_password(&self, id: u64, password: &str) -> Result<bool> {
        let project = self.project(id).ok_or(Error::ProjectNotFound(id))?;
        match &project.password_hash {
            None => Ok(true),
            Some(hash) => crypto::verify_password(password.as_bytes(), hash),
        }
    }

    /// Whether the last opened project is opened automatically on startup.
    pub fn open_last_project_on_startup(&self) -> bool {
        self.open_last_project_on_startup
    }

    /// Set whether the last opened project is opened automatically on startup.
    pub fn set_open_last_project_on_startup(&mut self, enabled: bool) {
        self.open_last_project_on_startup = enabled;
    }

    /// Id of the most recently opened project, for startup restore.
    pub fn last_opened_project_id(&self) -> Option<u64> {
        self.last_opened_project_id
    }

    /// Rename an existing project.
    pub fn rename_project(&mut self, id: u64, name: &str) -> Result<Project> {
        let name = validate_required("project name", name)?;
        let project = self
            .projects
            .iter_mut()
            .find(|project| project.id == id)
            .ok_or(Error::ProjectNotFound(id))?;
        project.name = name;
        Ok(project.clone())
    }

    /// Delete a project and every saved connection it owns.
    ///
    /// When the active project is deleted, the first remaining project becomes
    /// active, or none when no projects remain.
    pub fn delete_project(&mut self, id: u64) -> Result<Project> {
        let index = self
            .projects
            .iter()
            .position(|project| project.id == id)
            .ok_or(Error::ProjectNotFound(id))?;
        let removed = self.projects.remove(index);
        self.connections
            .retain(|connection| connection.project_id != id);
        if self.active_project == Some(id) {
            self.active_project = self.projects.first().map(|project| project.id);
        }
        Ok(removed)
    }

    /// Create a saved connection in an existing project.
    pub fn create_connection(
        &mut self,
        project_id: u64,
        draft: ConnectionDraft,
    ) -> Result<Connection> {
        if self.project(project_id).is_none() {
            return Err(Error::ProjectNotFound(project_id));
        }
        let name = validate_required("connection name", &draft.name)?;
        let target = validate_required("target", &draft.target)?;
        let auth = draft.auth.normalized()?;
        let connection = Connection {
            id: self.next_connection_id,
            project_id,
            name,
            target,
            auth,
        };
        self.next_connection_id += 1;
        self.connections.push(connection.clone());
        Ok(connection)
    }

    /// Replace the editable fields of an existing saved connection.
    pub fn update_connection(&mut self, id: u64, draft: ConnectionDraft) -> Result<Connection> {
        let name = validate_required("connection name", &draft.name)?;
        let target = validate_required("target", &draft.target)?;
        let auth = draft.auth.normalized()?;
        let connection = self
            .connections
            .iter_mut()
            .find(|connection| connection.id == id)
            .ok_or(Error::ConnectionNotFound(id))?;
        connection.name = name;
        connection.target = target;
        connection.auth = auth;
        Ok(connection.clone())
    }

    /// Delete a saved connection and return the removed record.
    pub fn delete_connection(&mut self, id: u64) -> Result<Connection> {
        let index = self
            .connections
            .iter()
            .position(|connection| connection.id == id)
            .ok_or(Error::ConnectionNotFound(id))?;
        Ok(self.connections.remove(index))
    }
}

fn normalize_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn validate_required(field: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Error::Validation(format!("{field} must not be empty")));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str, target: &str, auth: ConnectionAuth) -> ConnectionDraft {
        ConnectionDraft {
            name: name.to_owned(),
            target: target.to_owned(),
            auth,
        }
    }

    #[test]
    fn default_inventory_seeds_an_active_default_project() {
        let inventory = Inventory::with_default_project();

        assert_eq!(inventory.projects().len(), 1);
        let project = inventory.active_project().expect("default project active");
        assert_eq!(project.id, 1);
        assert_eq!(project.name, DEFAULT_PROJECT_NAME);
        assert!(inventory.connections_for(project.id).is_empty());
    }

    #[test]
    fn project_crud_tracks_active_project_and_cascades_delete() {
        let mut inventory = Inventory::with_default_project();
        let staging = inventory
            .create_project_with_password("  Staging  ", None)
            .expect("project creates");
        assert_eq!(staging.name, "Staging");
        assert_eq!(inventory.active_project_id(), Some(staging.id));

        let connection = inventory
            .create_connection(
                staging.id,
                draft("web-01", "deploy@10.0.0.5:2222", ConnectionAuth::default()),
            )
            .expect("connection creates");
        assert_eq!(inventory.connections_for(staging.id), vec![&connection]);
        assert!(inventory.connections_for(1).is_empty());

        let renamed = inventory
            .rename_project(staging.id, "Production")
            .expect("project renames");
        assert_eq!(renamed.name, "Production");
        assert_eq!(
            inventory
                .project(staging.id)
                .map(|project| project.name.as_str()),
            Some("Production")
        );

        inventory.set_active_project(1).expect("default exists");
        assert_eq!(inventory.active_project_id(), Some(1));
        assert!(matches!(
            inventory.set_active_project(999),
            Err(Error::ProjectNotFound(999))
        ));

        inventory
            .delete_project(staging.id)
            .expect("project deletes");
        assert!(inventory.project(staging.id).is_none());
        assert!(inventory.connection(connection.id).is_none());
        assert_eq!(inventory.active_project_id(), Some(1));

        let default = inventory.delete_project(1).expect("last project deletes");
        assert_eq!(default.id, 1);
        assert_eq!(inventory.active_project_id(), None);
        assert!(inventory.projects().is_empty());
    }

    #[test]
    fn deleting_the_active_project_selects_the_first_remaining() {
        let mut inventory = Inventory::with_default_project();
        let second = inventory
            .create_project_with_password("Second", None)
            .expect("project creates");
        inventory
            .create_project_with_password("Third", None)
            .expect("project creates");
        inventory
            .set_active_project(second.id)
            .expect("project exists");

        inventory
            .delete_project(second.id)
            .expect("active project deletes");

        assert_eq!(inventory.active_project_id(), Some(1));
    }

    #[test]
    fn connection_crud_validates_and_keeps_projects_isolated() {
        let mut inventory = Inventory::with_default_project();
        let second = inventory
            .create_project_with_password("Second", None)
            .expect("project creates");
        let first = inventory
            .create_project_with_password("First", None)
            .expect("project creates");

        assert!(matches!(
            inventory.create_connection(999, draft("web", "host", ConnectionAuth::default())),
            Err(Error::ProjectNotFound(999))
        ));
        assert!(matches!(
            inventory.create_connection(first.id, draft("  ", "host", ConnectionAuth::default())),
            Err(Error::Validation(_))
        ));
        assert!(matches!(
            inventory.create_connection(first.id, draft("web", " ", ConnectionAuth::default())),
            Err(Error::Validation(_))
        ));

        let created = inventory
            .create_connection(
                first.id,
                draft(
                    "  web-01 ",
                    " deploy@example.com ",
                    ConnectionAuth::default(),
                ),
            )
            .expect("connection creates");
        assert_eq!(created.name, "web-01");
        assert_eq!(created.target, "deploy@example.com");
        assert_eq!(created.project_id, first.id);

        let other = inventory
            .create_connection(
                second.id,
                draft("web-02", "example.org", ConnectionAuth::default()),
            )
            .expect("second connection creates");
        assert_eq!(inventory.connections_for(first.id), vec![&created]);
        assert_eq!(inventory.connections_for(second.id), vec![&other]);

        let updated = inventory
            .update_connection(
                created.id,
                draft(
                    "web-01 renamed",
                    "alice@example.com:2200",
                    ConnectionAuth {
                        mode: AuthMode::PublicKey,
                        key_path: Some("  /keys/id_ed25519  ".into()),
                        openssh_cert_path: Some(" /keys/id_ed25519-cert.pub ".into()),
                    },
                ),
            )
            .expect("connection updates");
        assert_eq!(updated.name, "web-01 renamed");
        assert_eq!(updated.target, "alice@example.com:2200");
        assert_eq!(updated.project_id, first.id);
        assert_eq!(updated.auth.key_path.as_deref(), Some("/keys/id_ed25519"));
        assert_eq!(
            updated.auth.openssh_cert_path.as_deref(),
            Some("/keys/id_ed25519-cert.pub")
        );

        assert!(matches!(
            inventory.update_connection(999, draft("x", "y", ConnectionAuth::default())),
            Err(Error::ConnectionNotFound(999))
        ));
        assert!(matches!(
            inventory.delete_connection(999),
            Err(Error::ConnectionNotFound(999))
        ));

        let removed = inventory
            .delete_connection(created.id)
            .expect("connection deletes");
        assert_eq!(removed.id, created.id);
        assert!(inventory.connections_for(first.id).is_empty());
        assert_eq!(inventory.connections_for(second.id), vec![&other]);
    }

    #[test]
    fn connection_auth_normalization_enforces_key_and_cert_pairing() {
        let mut inventory = Inventory::with_default_project();

        let error = inventory
            .create_connection(
                1,
                draft(
                    "web",
                    "host",
                    ConnectionAuth {
                        mode: AuthMode::PublicKey,
                        key_path: None,
                        openssh_cert_path: Some("id_ed25519-cert.pub".into()),
                    },
                ),
            )
            .expect_err("certificate without key must fail");
        assert!(matches!(error, Error::Validation(_)));
        assert!(error.to_string().contains("certificate path requires"));

        let with_key = inventory
            .create_connection(
                1,
                draft(
                    "web",
                    "host",
                    ConnectionAuth {
                        mode: AuthMode::PublicKey,
                        key_path: Some("id_ed25519".into()),
                        openssh_cert_path: Some("  ".into()),
                    },
                ),
            )
            .expect("blank certificate is omitted");
        assert_eq!(with_key.auth.key_path.as_deref(), Some("id_ed25519"));
        assert_eq!(with_key.auth.openssh_cert_path, None);

        let password = inventory
            .create_connection(
                1,
                draft(
                    "db",
                    "host",
                    ConnectionAuth {
                        mode: AuthMode::Password,
                        key_path: Some("ignored".into()),
                        openssh_cert_path: Some("ignored.pub".into()),
                    },
                ),
            )
            .expect("non-key modes drop paths");
        assert_eq!(password.auth.mode, AuthMode::Password);
        assert_eq!(password.auth.key_path, None);
        assert_eq!(password.auth.openssh_cert_path, None);
    }

    #[test]
    fn create_project_with_password_hashes_and_stores() {
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project_with_password("Secret", Some("hunter2"))
            .expect("project creates");
        assert_eq!(project.name, "Secret");
        assert!(project.password_hash.is_some());
        let hash = project.password_hash.unwrap();
        assert!(hash.contains('.'));
        // The plaintext password must not be stored.
        assert!(!hash.contains("hunter2"));
    }

    #[test]
    fn create_project_without_password_has_no_hash() {
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project_with_password("Open", None)
            .expect("project creates");
        assert_eq!(project.password_hash, None);
    }

    #[test]
    fn set_project_password_and_verify() {
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project_with_password("Vault", None)
            .expect("project creates");
        assert!(project.password_hash.is_none());

        inventory
            .set_project_password(project.id, Some("secret"))
            .expect("password sets");
        let updated = inventory.project(project.id).expect("project exists");
        assert!(updated.password_hash.is_some());
        assert!(
            inventory
                .verify_project_password(project.id, "secret")
                .expect("verify"),
            "correct password should verify"
        );
        assert!(
            !inventory
                .verify_project_password(project.id, "wrong")
                .expect("verify"),
            "wrong password should not verify"
        );
    }

    #[test]
    fn clear_project_password_removes_hash() {
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project_with_password("Vault", Some("secret"))
            .expect("project creates");
        assert!(project.password_hash.is_some());

        inventory
            .set_project_password(project.id, None)
            .expect("password clears");
        let updated = inventory.project(project.id).expect("project exists");
        assert_eq!(updated.password_hash, None);
        assert!(
            inventory
                .verify_project_password(project.id, "anything")
                .expect("verify"),
            "no password means any password verifies"
        );
    }

    #[test]
    fn verify_project_password_nonexistent_project_errors() {
        let inventory = Inventory::with_default_project();
        assert!(matches!(
            inventory.verify_project_password(999, "x"),
            Err(Error::ProjectNotFound(999))
        ));
    }

    #[test]
    fn open_last_project_startup_toggle() {
        let mut inventory = Inventory::with_default_project();
        assert!(inventory.open_last_project_on_startup());
        inventory.set_open_last_project_on_startup(false);
        assert!(!inventory.open_last_project_on_startup());
    }

    #[test]
    fn last_opened_project_tracked_on_activate() {
        let mut inventory = Inventory::with_default_project();
        assert_eq!(inventory.last_opened_project_id(), Some(1));
        let second = inventory
            .create_project_with_password("Second", None)
            .expect("project creates");
        inventory
            .set_active_project(second.id)
            .expect("project activates");
        assert_eq!(inventory.last_opened_project_id(), Some(second.id));
    }
}
