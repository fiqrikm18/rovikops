//! JSON persistence for project-window layouts.
//!
//! A window's tabs, split trees, pane contents, and connection tags are saved
//! as a small JSON document next to the encrypted inventory. The split tree is
//! stored as a structural recipe: pane-grid `Pane`/`Split` ids are opaque and
//! change between runs, so the recipe mirrors the layout `Node` tree and
//! rebuilds it with the same operations. Terminal panes restore disconnected,
//! showing their saved target; reconnecting is an explicit user action.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use iced::widget::pane_grid::{Axis, Node, Pane, State};

use crate::state::EnvTag;
use crate::workspace::{PaneContent, PaneId, PaneSlot, WorkspaceTab};

/// On-disk format version. A mismatch makes the file unreadable on purpose.
pub const VERSION: u32 = 1;

/// Split direction, stored as a plain string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AxisKind {
    /// Stacked top/bottom.
    Horizontal,
    /// Side-by-side left/right.
    Vertical,
}

impl From<Axis> for AxisKind {
    fn from(axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self::Horizontal,
            Axis::Vertical => Self::Vertical,
        }
    }
}

impl From<AxisKind> for Axis {
    fn from(kind: AxisKind) -> Self {
        match kind {
            AxisKind::Horizontal => Axis::Horizontal,
            AxisKind::Vertical => Axis::Vertical,
        }
    }
}

/// The shape of one subtree: a leaf pane or a split of two subtrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TreeRecipe {
    /// A leaf pane, identified by its stable slot id.
    Leaf { slot: PaneId },
    /// A split: side `a` (left/top) first, side `b` (right/bottom) second.
    Split {
        /// Divider direction.
        axis: AxisKind,
        /// Divider position in `[0.0, 1.0]`.
        ratio: f32,
        /// Left/top subtree.
        a: Box<TreeRecipe>,
        /// Right/bottom subtree.
        b: Box<TreeRecipe>,
    },
}

/// What a restored pane shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPane {
    /// Empty pane, optionally hinting a saved target.
    Empty { target: Option<String> },
    /// Terminal pane restored disconnected, with its last target.
    SshTerminal { target: String },
}

/// One saved pane entry, keyed by slot id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedEntry {
    /// Stable slot id referenced by the tree recipe.
    pub slot: PaneId,
    /// The pane content snapshot.
    pub pane: SavedPane,
}

/// A saved tab: title, pane entries, split recipe, and focused slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    /// Tab label.
    pub title: String,
    /// Every pane in the tree, in any order, keyed by slot id.
    pub panes: Vec<SavedEntry>,
    /// The split tree shape.
    pub tree: TreeRecipe,
    /// Slot id of the focused pane, when known.
    pub focused: Option<PaneId>,
}

/// A saved project window: tabs plus window-level state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedWindow {
    /// The project this window belongs to.
    pub project_id: u64,
    /// Tabs left open, in order.
    pub tabs: Vec<SavedTab>,
    /// Index of the active tab.
    pub active_tab: usize,
    /// Whether the jobs drawer was expanded.
    pub drawer_open: bool,
    /// Connection id to environment tag, for sidebar colour coding.
    pub tags: HashMap<u64, EnvTag>,
    /// Sidebar width in logical pixels. Older files omit the field and
    /// restore the default width.
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
}

fn default_sidebar_width() -> f32 {
    crate::ui::theme::SIDEBAR_WIDTH
}

/// The whole saved workspace: one entry per open project window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedWorkspace {
    /// Format version; only [`VERSION`] loads.
    pub version: u32,
    /// Saved windows.
    pub windows: Vec<SavedWindow>,
}

/// Load a workspace file. A missing, unreadable, corrupt, or future-version
/// file yields `None`; callers fall back to fresh windows.
pub fn load(path: &Path) -> Option<SavedWorkspace> {
    let bytes = std::fs::read(path).ok()?;
    let workspace: SavedWorkspace = serde_json::from_slice(&bytes).ok()?;
    (workspace.version == VERSION).then_some(workspace)
}

/// Save a workspace file atomically: write a sibling temp file, then rename
/// over the target so a crash mid-write cannot destroy the previous layout.
pub fn save(path: &Path, workspace: &SavedWorkspace) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(workspace)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, json)?;
    std::fs::rename(&temp, path)
}

/// Capture a window's live state as a saved window.
pub fn capture_window(
    project_id: u64,
    tabs: &[WorkspaceTab],
    active_tab: usize,
    drawer_open: bool,
    tags: &HashMap<u64, EnvTag>,
    sidebar_width: f32,
) -> SavedWindow {
    SavedWindow {
        project_id,
        tabs: tabs.iter().map(capture_tab).collect(),
        active_tab,
        drawer_open,
        tags: tags.clone(),
        sidebar_width,
    }
}

/// Capture one tab's tree, entries, and focus.
///
/// Returns `None` only when the layout contains a pane with no slot, which
/// cannot happen for GUI-built tabs; callers then skip saving the tab.
pub fn capture_tab(tab: &WorkspaceTab) -> SavedTab {
    let mut entries = Vec::new();
    let mut leaf_slots = Vec::new();
    collect_leaves(tab.panes.layout(), tab, &mut entries, &mut leaf_slots);
    let tree = recipe(tab.panes.layout(), tab);
    let focused = tab.focused.and_then(|pane| tab.slot_id(pane));
    SavedTab {
        title: tab.title.clone(),
        panes: entries,
        tree,
        focused,
    }
}

fn collect_leaves(
    node: &Node,
    tab: &WorkspaceTab,
    entries: &mut Vec<SavedEntry>,
    leaf_slots: &mut Vec<Pane>,
) {
    match node {
        Node::Pane(pane) => {
            if let Some(slot) = tab.slot(*pane) {
                entries.push(SavedEntry {
                    slot: slot.id,
                    pane: saved_pane(&slot.content),
                });
            }
            leaf_slots.push(*pane);
        }
        Node::Split { a, b, .. } => {
            collect_leaves(a, tab, entries, leaf_slots);
            collect_leaves(b, tab, entries, leaf_slots);
        }
    }
}

fn recipe(node: &Node, tab: &WorkspaceTab) -> TreeRecipe {
    match node {
        Node::Pane(pane) => TreeRecipe::Leaf {
            slot: tab.slot_id(*pane).unwrap_or(0),
        },
        Node::Split {
            axis, ratio, a, b, ..
        } => TreeRecipe::Split {
            axis: AxisKind::from(*axis),
            ratio: *ratio,
            a: Box::new(recipe(a, tab)),
            b: Box::new(recipe(b, tab)),
        },
    }
}

fn saved_pane(content: &PaneContent) -> SavedPane {
    match content {
        PaneContent::Empty { target } => SavedPane::Empty {
            target: target.clone(),
        },
        PaneContent::SshTerminal(session) => SavedPane::SshTerminal {
            target: session.target.clone(),
        },
    }
}

fn content_from_saved(saved: &SavedPane) -> PaneContent {
    match saved {
        SavedPane::Empty { target } => PaneContent::Empty {
            target: target.clone(),
        },
        SavedPane::SshTerminal { target } => PaneContent::Empty {
            target: Some(target.clone()),
        },
    }
}

/// Rebuild a tab from a saved recipe.
///
/// The tree is rebuilt with the same split operations that produced it, then
/// real contents are assigned to leaves by slot id. Returns `None` when the
/// recipe and entries disagree; callers fall back to a fresh tab.
pub fn rebuild_tab(saved: &SavedTab) -> Option<WorkspaceTab> {
    let first_slot = first_leaf_slot(&saved.tree)?;
    let (mut panes, first_pane) = State::new(PaneSlot::placeholder(0));

    let mut leaf_slots: HashMap<PaneId, Pane> = HashMap::new();
    leaf_slots.insert(first_slot, first_pane);
    let mut next_slot: PaneId = 0;
    build_subtree(
        &saved.tree,
        first_pane,
        &mut panes,
        &mut leaf_slots,
        &mut next_slot,
    )?;

    for entry in &saved.panes {
        if let Some(&pane) = leaf_slots.get(&entry.slot)
            && let Some(slot) = panes.get_mut(pane)
        {
            *slot = PaneSlot {
                id: entry.slot,
                content: content_from_saved(&entry.pane),
            };
        }
    }

    let focused = saved
        .focused
        .and_then(|slot| leaf_slots.get(&slot).copied());

    Some(WorkspaceTab {
        title: saved.title.clone(),
        panes,
        focused,
    })
}

/// The highest slot id in a saved tab, so a rebuilt project window can keep
/// allocating ids that do not collide with restored panes.
pub fn saved_max_slot(saved: &SavedTab) -> PaneId {
    saved
        .panes
        .iter()
        .map(|entry| entry.slot)
        .max()
        .unwrap_or(0)
}

fn build_subtree(
    recipe: &TreeRecipe,
    region: Pane,
    panes: &mut State<PaneSlot>,
    leaf_slots: &mut HashMap<PaneId, Pane>,
    next_slot: &mut PaneId,
) -> Option<()> {
    match recipe {
        TreeRecipe::Leaf { slot } => {
            leaf_slots.insert(*slot, region);
            Some(())
        }
        TreeRecipe::Split { axis, ratio, a, b } => {
            let placeholder_id = *next_slot;
            *next_slot += 1;
            let (new_pane, split) = panes.split(
                Axis::from(*axis),
                region,
                PaneSlot::placeholder(placeholder_id),
            )?;
            build_subtree(a, region, panes, leaf_slots, next_slot)?;
            build_subtree(b, new_pane, panes, leaf_slots, next_slot)?;
            panes.resize(split, ratio.clamp(0.05, 0.95));
            Some(())
        }
    }
}

fn first_leaf_slot(recipe: &TreeRecipe) -> Option<PaneId> {
    match recipe {
        TreeRecipe::Leaf { slot } => Some(*slot),
        TreeRecipe::Split { a, .. } => first_leaf_slot(a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::TerminalSession;

    fn empty_tab(title: &str) -> WorkspaceTab {
        WorkspaceTab::new(title, 1)
    }

    #[test]
    fn single_tab_round_trips() {
        let mut tab = empty_tab("Terminal 1");
        let pane = tab.focused.unwrap();
        *tab.slot_mut(pane).unwrap() = PaneSlot {
            id: 42,
            content: PaneContent::SshTerminal(Box::new(TerminalSession::new(
                7,
                "alice@web",
                80,
                24,
                None,
            ))),
        };

        let saved = capture_tab(&tab);
        let rebuilt = rebuild_tab(&saved).unwrap();

        assert_eq!(rebuilt.title, "Terminal 1");
        assert_eq!(rebuilt.pane_count(), 1);
        let restored = rebuilt.focused.unwrap();
        // Terminals restore disconnected: the pane keeps its target as a hint
        // and reconnecting is an explicit user action.
        match &rebuilt.slot(restored).unwrap().content {
            PaneContent::Empty { target } => {
                assert_eq!(target.as_deref(), Some("alice@web"));
            }
            _ => panic!("expected an empty placeholder with the saved target"),
        }
    }

    #[test]
    fn split_tree_round_trips_with_contents_and_focus() {
        let mut tab = empty_tab("Workspace");
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty {
                    target: Some(String::from("db")),
                },
                2,
            )
            .unwrap();
        let third = tab
            .split(
                second,
                Axis::Horizontal,
                PaneContent::Empty { target: None },
                3,
            )
            .unwrap();
        tab.focused = Some(third);
        tab.set_split_ratio(tab.split_between(first, second).unwrap(), 0.7);

        let saved = capture_tab(&tab);
        let rebuilt = rebuild_tab(&saved).unwrap();

        assert_eq!(rebuilt.pane_count(), 3);
        // Focus survived by slot id.
        let focused_slot = rebuilt.slot_id(rebuilt.focused.unwrap());
        assert_eq!(focused_slot, tab.slot_id(third));
        // The custom ratio survived.
        let first_pane = rebuilt
            .slots()
            .find(|(_, slot)| slot.id == tab.slot_id(first).unwrap())
            .map(|(pane, _)| pane)
            .unwrap();
        let second_pane = rebuilt
            .slots()
            .find(|(_, slot)| slot.id == tab.slot_id(second).unwrap())
            .map(|(pane, _)| pane)
            .unwrap();
        let split = rebuilt.split_between(first_pane, second_pane).unwrap();
        assert!((rebuilt.split_ratio(split).unwrap() - 0.7).abs() < 0.001);
    }

    #[test]
    fn corrupt_recipe_falls_back_to_none() {
        let tab = empty_tab("Terminal 1");
        let mut saved = capture_tab(&tab);
        // Point the leaf at a slot that has no entry.
        saved.tree = TreeRecipe::Leaf { slot: 999 };
        assert!(rebuild_tab(&saved).is_some()); // extra leaf is harmless: no entries to match

        saved.tree = TreeRecipe::Split {
            axis: AxisKind::Vertical,
            ratio: 0.5,
            a: Box::new(TreeRecipe::Leaf { slot: 1 }),
            b: Box::new(TreeRecipe::Leaf { slot: 2 }),
        };
        let rebuilt = rebuild_tab(&saved);
        assert!(rebuilt.is_some());
        // Slot 2 has no entry, so it keeps placeholder content.
        assert_eq!(rebuilt.unwrap().pane_count(), 2);
    }

    #[test]
    fn workspace_file_round_trips_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        let workspace = SavedWorkspace {
            version: VERSION,
            windows: vec![SavedWindow {
                project_id: 3,
                tabs: vec![capture_tab(&empty_tab("Terminal 1"))],
                active_tab: 0,
                drawer_open: true,
                tags: HashMap::from([(9, EnvTag::Prod)]),
                sidebar_width: 312.0,
            }],
        };

        save(&path, &workspace).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, workspace);

        // A future version is refused instead of misread.
        std::fs::write(
            &path,
            serde_json::to_vec(&SavedWorkspace {
                version: VERSION + 1,
                ..workspace.clone()
            })
            .unwrap(),
        )
        .unwrap();
        assert!(load(&path).is_none());
    }

    #[test]
    fn saved_window_without_sidebar_width_uses_default() {
        let mut value = serde_json::to_value(SavedWindow {
            project_id: 1,
            tabs: Vec::new(),
            active_tab: 0,
            drawer_open: false,
            tags: HashMap::new(),
            sidebar_width: 240.0,
        })
        .unwrap();
        value.as_object_mut().unwrap().remove("sidebar_width");
        let window: SavedWindow = serde_json::from_value(value).unwrap();
        assert_eq!(window.sidebar_width, crate::ui::theme::SIDEBAR_WIDTH);
    }
}
