//! Tab and pane model for project windows.
//!
//! Each [`WorkspaceTab`] owns a [`pane_grid::State`] of [`PaneSlot`]s. Split,
//! close, zoom, and focus moves are thin wrappers over pane-grid operations so
//! the rest of the GUI works in Rovik terms: stable slot ids, pane content, and
//! a focused pane for keyboard routing.

pub mod layout;

use iced::widget::pane_grid::{Axis, Direction, Node, Pane, Split, State};

use crate::terminal::TerminalSession;

/// Stable, GUI-assigned identifier for a pane slot.
pub type PaneId = u64;

/// What a pane shows right now.
///
/// Only SSH terminals are live; future integrations (SFTP, Kubernetes,
/// containers, databases, workflows) land as new variants without touching
/// the split engine.
pub enum PaneContent {
    /// Nothing connected. The pane shows a placeholder that can start a
    /// connection, optionally hinting a saved target.
    Empty {
        /// Saved target shown on the placeholder, when known.
        target: Option<String>,
    },
    /// An SSH terminal session, connecting or live.
    SshTerminal(Box<TerminalSession>),
}

/// One pane's identity and content.
pub struct PaneSlot {
    /// Stable slot identifier, unique within a project window.
    pub id: PaneId,
    /// What the pane shows.
    pub content: PaneContent,
}

impl PaneSlot {
    /// A blank slot used as a structural placeholder while rebuilding layouts.
    fn placeholder(id: PaneId) -> Self {
        Self {
            id,
            content: PaneContent::Empty { target: None },
        }
    }

    /// Whether the pane shows no session.
    pub fn is_empty(&self) -> bool {
        matches!(self.content, PaneContent::Empty { .. })
    }

    /// The terminal session, when the pane hosts one.
    pub fn terminal(&self) -> Option<&TerminalSession> {
        match &self.content {
            PaneContent::SshTerminal(session) => Some(session),
            PaneContent::Empty { .. } => None,
        }
    }

    /// The terminal session mutably, when the pane hosts one.
    pub fn terminal_mut(&mut self) -> Option<&mut TerminalSession> {
        match &mut self.content {
            PaneContent::SshTerminal(session) => Some(session),
            PaneContent::Empty { .. } => None,
        }
    }
}

/// A workspace tab: a title plus a recursive split tree of panes.
///
/// Slot ids are allocated by the owning project window, never by the tab, so
/// they stay unique across every tab in a window.
pub struct WorkspaceTab {
    /// Tab label shown in the tab bar.
    pub title: String,
    /// The recursive split tree.
    pub panes: State<PaneSlot>,
    /// The pane keyboard shortcuts and terminal input target.
    pub focused: Option<Pane>,
}

impl WorkspaceTab {
    /// A tab with one empty pane carrying the given slot id.
    pub fn new(title: impl Into<String>, slot: PaneId) -> Self {
        let (panes, first) = State::new(PaneSlot::placeholder(slot));
        Self {
            title: title.into(),
            panes,
            focused: Some(first),
        }
    }

    /// The slot of a pane, when the pane exists.
    pub fn slot(&self, pane: Pane) -> Option<&PaneSlot> {
        self.panes.get(pane)
    }

    /// The slot of a pane mutably, when the pane exists.
    pub fn slot_mut(&mut self, pane: Pane) -> Option<&mut PaneSlot> {
        self.panes.get_mut(pane)
    }

    /// Every pane with its slot, in pane-id order.
    pub fn slots(&self) -> impl Iterator<Item = (Pane, &PaneSlot)> + '_ {
        self.panes.iter().map(|(&pane, slot)| (pane, slot))
    }

    /// Every pane with its slot mutably, in pane-id order.
    pub fn slots_mut(&mut self) -> impl Iterator<Item = (Pane, &mut PaneSlot)> + '_ {
        self.panes.iter_mut().map(|(&pane, slot)| (pane, slot))
    }

    /// Number of panes in the tab.
    pub fn pane_count(&self) -> usize {
        self.panes.len()
    }

    /// The slot id of a pane, when the pane exists.
    pub fn slot_id(&self, pane: Pane) -> Option<PaneId> {
        self.panes.get(pane).map(|slot| slot.id)
    }

    /// Split `target` along `axis`; the target keeps side `a` (left/top) and
    /// the new pane takes side `b` (right/bottom) with the given slot id.
    /// Returns the new pane.
    pub fn split(
        &mut self,
        target: Pane,
        axis: Axis,
        content: PaneContent,
        slot: PaneId,
    ) -> Option<Pane> {
        let (pane, _) = self
            .panes
            .split(axis, target, PaneSlot { id: slot, content })?;
        Some(pane)
    }

    /// Close `pane`, returning the removed slot and the sibling that should
    /// take focus. Returns `None` when `pane` is the only pane; callers close
    /// the whole tab instead.
    pub fn close(&mut self, pane: Pane) -> Option<(PaneSlot, Option<Pane>)> {
        let (slot, sibling) = self.panes.close(pane)?;
        Some((slot, Some(sibling)))
    }

    /// Move focus to the pane adjacent to the focused one in `direction`.
    pub fn focus_direction(&mut self, direction: Direction) -> bool {
        let Some(current) = self.focused else {
            return false;
        };
        match self.panes.adjacent(current, direction) {
            Some(pane) => {
                self.focused = Some(pane);
                true
            }
            None => false,
        }
    }

    /// Toggle zoom for the focused pane.
    pub fn toggle_zoom(&mut self) {
        let Some(focused) = self.focused else {
            return;
        };
        if self.panes.maximized() == Some(focused) {
            self.panes.restore();
        } else {
            self.panes.maximize(focused);
        }
    }

    /// The split separating `first` and `second`, in either order, when the
    /// two panes are direct neighbours in the layout tree.
    pub fn split_between(&self, first: Pane, second: Pane) -> Option<Split> {
        fn contains(node: &Node, pane: Pane) -> bool {
            match node {
                Node::Pane(p) => *p == pane,
                Node::Split { a, b, .. } => contains(a, pane) || contains(b, pane),
            }
        }
        fn find(node: &Node, first: Pane, second: Pane) -> Option<Split> {
            match node {
                Node::Pane(_) => None,
                Node::Split { id, a, b, .. } => {
                    if (contains(a, first) && contains(b, second))
                        || (contains(a, second) && contains(b, first))
                    {
                        return Some(*id);
                    }
                    find(a, first, second).or_else(|| find(b, first, second))
                }
            }
        }
        find(self.panes.layout(), first, second)
    }

    /// Resize the split between two neighbouring panes by `delta` ratio.
    ///
    /// A positive delta grows side `a` (left/top). When `first` sits on side
    /// `b`, the delta is inverted so callers can think in terms of "grow the
    /// focused pane".
    pub fn resize_between(&mut self, first: Pane, second: Pane, delta: f32) -> bool {
        let Some(split) = self.split_between(first, second) else {
            return false;
        };
        let ratio = self.split_ratio(split).unwrap_or(0.5);
        let first_on_side_a = self.split_side_a_pane(split) == Some(first);
        let applied = if first_on_side_a {
            ratio + delta
        } else {
            ratio - delta
        };
        self.panes.resize(split, applied.clamp(0.05, 0.95));
        true
    }

    /// The leftmost/topmost pane on side `a` of a split, when it exists.
    fn split_side_a_pane(&self, split: Split) -> Option<Pane> {
        fn leftmost(node: &Node) -> Option<Pane> {
            match node {
                Node::Pane(p) => Some(*p),
                Node::Split { a, .. } => leftmost(a),
            }
        }
        fn find_split(node: &Node, split: Split) -> Option<&Node> {
            match node {
                Node::Pane(_) => None,
                Node::Split { id, a, b, .. } => {
                    if *id == split {
                        return Some(node);
                    }
                    find_split(a, split).or_else(|| find_split(b, split))
                }
            }
        }
        find_split(self.panes.layout(), split).and_then(|node| match node {
            Node::Split { a, .. } => leftmost(a),
            Node::Pane(_) => None,
        })
    }

    /// The current ratio of a split, when it still exists in the layout.
    pub fn split_ratio(&self, split: Split) -> Option<f32> {
        fn ratio_of(node: &Node, split: Split) -> Option<f32> {
            match node {
                Node::Pane(_) => None,
                Node::Split {
                    id, ratio, a, b, ..
                } => {
                    if *id == split {
                        return Some(*ratio);
                    }
                    ratio_of(a, split).or_else(|| ratio_of(b, split))
                }
            }
        }
        ratio_of(self.panes.layout(), split)
    }

    /// Apply a resize ratio to a split, when it still exists.
    pub fn set_split_ratio(&mut self, split: Split, ratio: f32) {
        self.panes.resize(split, ratio.clamp(0.05, 0.95));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab() -> WorkspaceTab {
        WorkspaceTab::new("Terminal 1", 1)
    }

    #[test]
    fn new_tab_has_one_focused_pane() {
        let tab = tab();
        assert_eq!(tab.pane_count(), 1);
        assert!(tab.focused.is_some());
        assert!(tab.slot(tab.focused.unwrap()).unwrap().is_empty());
    }

    #[test]
    fn split_creates_second_pane_and_keeps_ids_distinct() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab.split(
            first,
            Axis::Vertical,
            PaneContent::Empty { target: None },
            2,
        );
        let second = second.unwrap();
        assert_eq!(tab.pane_count(), 2);
        assert_ne!(tab.slot_id(first), tab.slot_id(second));
    }

    #[test]
    fn close_returns_sibling_focus_and_refuses_last_pane() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty { target: None },
                2,
            )
            .unwrap();
        let (_, sibling) = tab.close(second).unwrap();
        assert_eq!(sibling, Some(first));
        assert_eq!(tab.pane_count(), 1);
        assert!(tab.close(first).is_none());
    }

    #[test]
    fn focus_direction_moves_to_adjacent_pane() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty { target: None },
                2,
            )
            .unwrap();
        tab.focused = Some(first);
        assert!(tab.focus_direction(Direction::Right));
        assert_eq!(tab.focused, Some(second));
        assert!(tab.focus_direction(Direction::Left));
        assert_eq!(tab.focused, Some(first));
    }

    #[test]
    fn zoom_toggles_maximized_state() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty { target: None },
                2,
            )
            .unwrap();
        tab.focused = Some(second);
        tab.toggle_zoom();
        assert_eq!(tab.panes.maximized(), Some(second));
        tab.toggle_zoom();
        assert_eq!(tab.panes.maximized(), None);
    }

    #[test]
    fn split_between_finds_neighbouring_split_in_either_order() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty { target: None },
                2,
            )
            .unwrap();
        let split = tab.split_between(first, second);
        assert!(split.is_some());
        assert_eq!(tab.split_ratio(split.unwrap()), Some(0.5));

        let third = tab
            .split(
                second,
                Axis::Horizontal,
                PaneContent::Empty { target: None },
                3,
            )
            .unwrap();
        // first and third sit on opposite sides of the root split, while
        // second and third share the inner one. split_between returns the
        // topmost split separating two panes — the lever a resize moves.
        let root = tab.split_between(first, third).unwrap();
        let inner = tab.split_between(second, third).unwrap();
        assert_ne!(root, inner);
        assert_eq!(tab.split_between(first, second).unwrap(), root);
    }

    #[test]
    fn resize_between_clamps_ratio() {
        let mut tab = tab();
        let first = tab.focused.unwrap();
        let second = tab
            .split(
                first,
                Axis::Vertical,
                PaneContent::Empty { target: None },
                2,
            )
            .unwrap();
        assert!(tab.resize_between(first, second, -1.0));
        let split = tab.split_between(first, second).unwrap();
        assert_eq!(tab.split_ratio(split), Some(0.05));
        assert!(tab.resize_between(first, second, 1.0));
        assert_eq!(tab.split_ratio(split), Some(0.95));
    }
}
