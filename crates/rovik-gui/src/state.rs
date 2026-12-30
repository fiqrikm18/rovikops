//! Application state for the Rovik GUI.
//!
//! [`AppState`] owns the store session, the launcher window, and every open
//! project window. Project windows own their tabs, panes, overlays, and job
//! log. The state is plain data: every mutation happens in `app::update`, and
//! async work is represented by the iced tasks the update functions return.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use iced::window;

use rovik_store::{AuthMode, Inventory, Project, Store, Unlocked};

use crate::bridge::PromptRequest;
use crate::terminal::TerminalSession;
use crate::ui::theme;
use crate::workspace::layout::{self, SavedWindow};
use crate::workspace::{PaneId, WorkspaceTab};

/// Environment colour tag for a saved connection.
///
/// Tags are GUI metadata keyed by connection id and persisted in the layout
/// file; the encrypted inventory stays protocol-agnostic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvTag {
    /// Production; rendered red.
    #[default]
    Prod,
    /// Staging; rendered amber.
    Staging,
    /// Development; rendered green.
    Dev,
}

/// Measured terminal cell metrics in logical pixels, from the probe widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    /// Advance width of one cell.
    pub width: f32,
    /// Height of one line.
    pub height: f32,
}

/// Where startup got to with the encrypted store.
#[derive(Debug)]
pub enum Startup {
    /// The store is unlocked and ready.
    Ready,
    /// A password-mode file exists; ask for the master password.
    NeedsMasterPassword,
    /// The keychain is unavailable and no file exists yet (or a legacy
    /// plaintext file needs protecting); ask the user to set a master
    /// password. `legacy` says whether an inventory awaits protection.
    NeedsSetup { legacy: bool },
    /// A keychain-mode file exists but the keychain entry is missing or the
    /// keychain is unreachable; there is no password fallback.
    KeychainUnavailable(String),
    /// A read, parse, or crypto error prompting cannot fix.
    Error(String),
}

/// What the launcher window is showing.
#[derive(Debug)]
pub enum LauncherMode {
    /// The project list.
    Projects,
    /// Create a new project.
    NewProject,
    /// Unlock a password-protected project before opening it.
    ProjectPassword { project_id: u64 },
}

/// The launcher window's state.
#[derive(Debug)]
pub struct LauncherState {
    /// Current screen.
    pub mode: LauncherMode,
    /// Error text from the last failed action.
    pub error: Option<String>,
    /// Master or project password being typed.
    pub password: String,
    /// Master password confirmation while setting up.
    pub confirm: String,
    /// Name being typed for a new project.
    pub new_project_name: String,
}

impl LauncherState {
    /// The initial launcher screen for an unlocked store.
    pub fn projects() -> Self {
        Self {
            mode: LauncherMode::Projects,
            error: None,
            password: String::new(),
            confirm: String::new(),
            new_project_name: String::new(),
        }
    }
}

/// Something the user chose to connect to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectTarget {
    /// A saved connection by id.
    Saved(u64),
    /// An `~/.ssh/config` host alias.
    Alias(String),
}

/// Which sidebar row is highlighted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarSelection {
    /// Nothing selected.
    None,
    /// A saved connection.
    Connection(u64),
    /// An `~/.ssh/config` host alias.
    Alias(String),
}

/// A tool window shown in the resizable sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarSection {
    /// Saved connections.
    #[default]
    Connections,
    /// Literal `Host` aliases from `~/.ssh/config`.
    SshConfig,
    /// Workflows (placeholder until the feature lands).
    Workflows,
}

/// Whether keystrokes go to the focused terminal or to the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    /// The focused pane is a terminal; typing is terminal input.
    Terminal,
    /// Shortcuts and text input belong to the UI.
    Ui,
}

/// One connection-creation wizard step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardStep {
    /// Pick the connection type.
    Type,
    /// Fill in the SSH form.
    Form,
}

/// Result of the wizard's Test Connection button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestState {
    /// Not tested yet.
    Idle,
    /// A test is running.
    Testing,
    /// The last test connected, with handshake latency in milliseconds.
    Ok(u128),
    /// The last test failed with this message.
    Failed(String),
}

/// Editable fields of the connection form.
#[derive(Clone, Debug)]
pub struct ConnectionForm {
    /// Display name.
    pub name: String,
    /// SSH target: a config alias or `[user@]host[:port]`.
    pub target: String,
    /// Authentication mode.
    pub auth_mode: AuthMode,
    /// Private key path (public-key mode).
    pub key_path: String,
    /// OpenSSH certificate path (public-key mode).
    pub cert_path: String,
    /// Environment colour tag.
    pub env: Option<EnvTag>,
    /// Password for this attempt only; never persisted.
    pub password: String,
    /// Test Connection outcome.
    pub test: TestState,
}

impl Default for ConnectionForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            target: String::new(),
            auth_mode: AuthMode::Auto,
            key_path: String::new(),
            cert_path: String::new(),
            env: None,
            password: String::new(),
            test: TestState::Idle,
        }
    }
}

/// The new/edit connection wizard.
#[derive(Clone, Debug)]
pub struct WizardState {
    /// Current step.
    pub step: WizardStep,
    /// Connection id being edited; `None` creates a new one.
    pub editing: Option<u64>,
    /// The form fields.
    pub form: ConnectionForm,
    /// Validation or test error shown in the form.
    pub error: Option<String>,
}

/// A command palette action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    /// Open the connection wizard.
    NewConnection,
    /// Open a new terminal tab.
    NewTab,
    /// Close the active tab.
    CloseTab,
    /// Split the focused pane side-by-side.
    SplitRight,
    /// Split the focused pane top/bottom.
    SplitBottom,
    /// Zoom or unzoom the focused pane.
    Zoom,
    /// Close the focused pane.
    ClosePane,
    /// Expand or collapse the jobs drawer.
    ToggleDrawer,
    /// Move the active tab to a new window.
    MoveTabToWindow,
    /// Connect to a saved connection or SSH config alias.
    Connect(ConnectTarget),
}

impl PaletteAction {
    /// The keyboard shortcut that runs this action, shown right-aligned in
    /// the palette. `None` for actions without a global binding.
    pub fn shortcut_hint(&self) -> Option<&'static str> {
        if cfg!(target_os = "macos") {
            match self {
                Self::SplitRight => Some("Cmd+D"),
                Self::SplitBottom => Some("Cmd+Shift+D"),
                Self::Zoom => Some("Cmd+Shift+Enter"),
                Self::ClosePane => Some("Cmd+W"),
                _ => None,
            }
        } else {
            match self {
                Self::SplitRight => Some("Ctrl+Shift+D"),
                Self::SplitBottom => Some("Ctrl+Shift+E"),
                Self::Zoom => Some("Ctrl+Shift+Z"),
                Self::ClosePane => Some("Ctrl+Shift+W"),
                _ => None,
            }
        }
    }

    /// The action's static label.
    ///
    /// `Connect` actions have no static label: their text names a connection
    /// and is built by the palette's action list, which needs the inventory.
    pub fn static_label(&self) -> Option<&'static str> {
        match self {
            Self::NewConnection => Some("New connection"),
            Self::NewTab => Some("New tab"),
            Self::CloseTab => Some("Close tab"),
            Self::SplitRight => Some("Split right"),
            Self::SplitBottom => Some("Split bottom"),
            Self::Zoom => Some("Zoom pane"),
            Self::ClosePane => Some("Close pane"),
            Self::ToggleDrawer => Some("Toggle jobs drawer"),
            Self::MoveTabToWindow => Some("Move tab to new window"),
            Self::Connect(_) => None,
        }
    }
}

/// The command palette (`Ctrl+K`).
#[derive(Clone, Debug, Default)]
pub struct PaletteState {
    /// Current query text.
    pub query: String,
    /// Highlighted action index.
    pub selected: usize,
}

/// A bridge prompt awaiting an answer.
#[derive(Clone, Debug)]
pub struct PromptState {
    /// The pending request.
    pub request: PromptRequest,
    /// One input per keyboard-interactive prompt; single entry otherwise.
    pub inputs: Vec<String>,
}

/// Pick a connection or alias for an empty pane.
#[derive(Clone, Debug, Default)]
pub struct ConnectionPickerState {
    /// Filter text.
    pub filter: String,
    /// Highlighted entry index.
    pub selected: usize,
}

/// Which overlay a project window shows.
///
/// Bridge prompts are not overlays: they queue in [`ProjectState::prompts`]
/// so a prompt can interrupt a wizard without destroying it.
pub enum Overlay {
    /// Connection wizard.
    Wizard(WizardState),
    /// Command palette.
    Palette(PaletteState),
    /// Empty-pane connection picker.
    Picker(ConnectionPickerState),
}

/// Severity of a job log entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    /// Neutral progress information.
    Info,
    /// Something succeeded.
    Success,
    /// Something failed.
    Error,
}

/// One line of the jobs drawer.
#[derive(Clone, Debug)]
pub struct JobEntry {
    /// Message text.
    pub text: String,
    /// Severity.
    pub kind: JobKind,
}

/// Everything one project window owns.
pub struct ProjectState {
    /// The project this window shows.
    pub project_id: u64,
    /// Project display name, for the title and top bar.
    pub project_name: String,
    /// Open tabs, in order.
    pub tabs: Vec<WorkspaceTab>,
    /// Index of the active tab.
    pub active_tab: usize,
    /// The modal overlay, when one is open.
    pub overlay: Option<Overlay>,
    /// Keyboard routing.
    pub input_mode: InputMode,
    /// Whether the jobs drawer is expanded.
    pub drawer_open: bool,
    /// Recent connection activity, newest last.
    pub jobs: Vec<JobEntry>,
    /// Literal `Host` aliases from `~/.ssh/config`.
    pub ssh_aliases: Vec<String>,
    /// Connection id to environment tag.
    pub tags: HashMap<u64, EnvTag>,
    /// Highlighted sidebar row.
    pub selection: SidebarSelection,
    /// Active sidebar tool window. Per-window UI state; defaults to
    /// [`SidebarSection::Connections`] and is not persisted.
    pub active_section: SidebarSection,
    /// Total sidebar width in logical pixels, including the tool-window stripe,
    /// clamped to the theme's allowed range and persisted in the layout file.
    pub sidebar_width: f32,
    /// Whether the sidebar resize handle is being dragged.
    pub sidebar_resizing: bool,
    /// The pane the empty-pane picker targets, by slot id.
    pub picker_slot: Option<PaneId>,
    /// Pending bridge prompts, oldest first. The first entry is shown.
    pub prompts: Vec<PromptState>,
    /// Source of window-unique pane slot ids.
    next_slot_id: PaneId,
}

impl ProjectState {
    /// A fresh project window state, restoring the saved layout when present.
    pub fn new(project: &Project, saved: Option<SavedWindow>) -> Self {
        let mut tabs = Vec::new();
        let mut active_tab = 0;
        let mut drawer_open = false;
        let mut tags = HashMap::new();
        let mut next_slot_id = 1;
        let mut sidebar_width = theme::SIDEBAR_WIDTH;

        if let Some(saved) = saved {
            for saved_tab in &saved.tabs {
                if let Some(tab) = layout::rebuild_tab(saved_tab) {
                    next_slot_id = next_slot_id.max(layout::saved_max_slot(saved_tab) + 1);
                    tabs.push(tab);
                }
            }
            active_tab = saved.active_tab.min(saved.tabs.len().saturating_sub(1));
            drawer_open = saved.drawer_open;
            tags = saved.tags;
            sidebar_width = theme::clamp_sidebar_width(saved.sidebar_width);
        }
        if tabs.is_empty() {
            tabs.push(WorkspaceTab::new("Terminal 1", next_slot_id));
            next_slot_id += 1;
        }
        active_tab = active_tab.min(tabs.len() - 1);

        Self {
            project_id: project.id,
            project_name: project.name.clone(),
            tabs,
            active_tab,
            overlay: None,
            input_mode: InputMode::Ui,
            drawer_open,
            jobs: Vec::new(),
            ssh_aliases: Vec::new(),
            tags,
            selection: SidebarSelection::None,
            active_section: SidebarSection::default(),
            sidebar_width,
            sidebar_resizing: false,
            picker_slot: None,
            prompts: Vec::new(),
            next_slot_id,
        }
    }

    /// Allocates the next window-unique pane slot id.
    pub fn alloc_slot(&mut self) -> PaneId {
        let slot = self.next_slot_id;
        self.next_slot_id += 1;
        slot
    }

    /// The active tab, when one exists.
    pub fn tab(&self) -> Option<&WorkspaceTab> {
        self.tabs.get(self.active_tab)
    }

    /// Whether the focused pane hosts a terminal.
    pub fn focused_pane_is_terminal(&self) -> bool {
        self.tab().is_some_and(|tab| {
            tab.focused
                .and_then(|pane| tab.slot(pane))
                .is_some_and(|slot| slot.terminal().is_some())
        })
    }

    /// The active tab mutably, when one exists.
    pub fn tab_mut(&mut self) -> Option<&mut WorkspaceTab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// Append a job line, keeping the log bounded.
    pub fn push_job(&mut self, text: impl Into<String>, kind: JobKind) {
        const JOB_LIMIT: usize = 200;
        self.jobs.push(JobEntry {
            text: text.into(),
            kind,
        });
        if self.jobs.len() > JOB_LIMIT {
            let excess = self.jobs.len() - JOB_LIMIT;
            self.jobs.drain(..excess);
        }
    }

    /// Every terminal session in this window, paired with its tab index and
    /// pane slot id.
    pub fn terminals(&self) -> Vec<(usize, PaneId, &TerminalSession)> {
        self.tabs
            .iter()
            .enumerate()
            .flat_map(|(tab_index, tab)| {
                tab.slots().filter_map(move |(_, slot)| {
                    slot.terminal().map(|session| (tab_index, slot.id, session))
                })
            })
            .collect()
    }
}

/// One open project window.
pub struct ProjectWindow {
    /// The native window id.
    pub id: window::Id,
    /// The window's state.
    pub state: ProjectState,
}

/// The whole application state.
pub struct AppState {
    /// Store unlock status.
    pub startup: Startup,
    /// The unlocked session (key plus decrypted inventory) once ready.
    pub store: Option<Unlocked>,
    /// The store handle, kept for unlock and setup flows.
    pub store_handle: Option<Store>,
    /// A legacy plaintext inventory awaiting master-password protection.
    pub pending_inventory: Option<Inventory>,
    /// Open project windows.
    pub windows: Vec<ProjectWindow>,
    /// The launcher window's state, while it is open.
    pub launcher: Option<LauncherState>,
    /// The launcher window's native id.
    pub launcher_window: Option<window::Id>,
    /// Measured terminal cell metrics, once the probe widget has laid out.
    pub cell_metrics: Option<CellMetrics>,
    /// Where the layout file lives, next to the inventory.
    pub workspace_path: Option<PathBuf>,
    /// Last layout save failure, shown in the status bar.
    pub save_error: Option<String>,
    /// The window global shortcuts and the command palette target.
    pub focused_window: Option<window::Id>,
    /// Source of the next bridge key.
    next_bridge_key: u64,
}

impl AppState {
    /// An application state before the store resolves.
    pub fn new() -> Self {
        Self {
            startup: Startup::Ready,
            store: None,
            store_handle: None,
            pending_inventory: None,
            windows: Vec::new(),
            launcher: None,
            launcher_window: None,
            cell_metrics: None,
            workspace_path: None,
            save_error: None,
            focused_window: None,
            next_bridge_key: 1,
        }
    }

    /// Allocate the next bridge subscription key.
    pub fn next_bridge_key(&mut self) -> u64 {
        let key = self.next_bridge_key;
        self.next_bridge_key += 1;
        key
    }

    /// The projects in the unlocked inventory.
    pub fn projects(&self) -> &[Project] {
        self.store
            .as_ref()
            .map(|unlocked| unlocked.inventory.projects())
            .unwrap_or(&[])
    }

    /// The mutable inventory, when unlocked.
    pub fn inventory_mut(&mut self) -> Option<&mut Inventory> {
        self.store.as_mut().map(|unlocked| &mut unlocked.inventory)
    }

    /// A project window by native id, immutably.
    pub fn window(&self, id: window::Id) -> Option<&ProjectWindow> {
        self.windows.iter().find(|window| window.id == id)
    }

    /// The launcher state, when the launcher window is open.
    pub fn launcher_mut(&mut self) -> Option<&mut LauncherState> {
        self.launcher.as_mut()
    }

    /// Persist every open window's layout. Failures are recorded for the
    /// status bar instead of interrupting the user.
    pub fn save_workspace(&mut self) {
        let Some(path) = self.workspace_path.clone() else {
            return;
        };
        let workspace = crate::workspace::layout::SavedWorkspace {
            version: crate::workspace::layout::VERSION,
            windows: self
                .windows
                .iter()
                .map(|window| {
                    crate::workspace::layout::capture_window(
                        window.state.project_id,
                        &window.state.tabs,
                        window.state.active_tab,
                        window.state.drawer_open,
                        &window.state.tags,
                        window.state.sidebar_width,
                    )
                })
                .collect(),
        };
        match crate::workspace::layout::save(&path, &workspace) {
            Ok(()) => self.save_error = None,
            Err(error) => self.save_error = Some(error.to_string()),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_section_defaults_to_connections() {
        assert_eq!(SidebarSection::default(), SidebarSection::Connections);
    }
}
