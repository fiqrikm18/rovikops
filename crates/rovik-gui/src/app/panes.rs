//! Pane tree for the tmux-style workspace.
//!
//! The workspace is a binary tree of panes. Every [`PaneNode::Leaf`] shows at
//! most one tab (an index into the app's tab list); every [`PaneNode::Branch`]
//! divides its area into two child nodes with a draggable divider. Splitting a
//! leaf turns it into a branch with a fresh empty leaf, so the workspace grows
//! beyond two panes. The tree owns only tab indices; the tabs themselves live
//! on the app.
//!
//! Invariant: every tab in the app's tab list is shown by exactly one leaf.
//! Empty leaves are viewports awaiting a tab (created by splitting, or left
//! behind when a tab closes). [`PaneTree::place_new_tab`] and
//! [`PaneTree::swap_tab_into_leaf`] maintain the invariant.

/// A node in the workspace pane tree.
pub(crate) enum PaneNode {
    /// A single pane showing at most one tab.
    Leaf {
        /// Stable identity used for focus and drop targeting.
        id: u64,
        /// Index into the app's tab list, or `None` when the pane is empty.
        tab: Option<usize>,
    },
    /// Two child nodes separated by a divider.
    Branch {
        /// Stable identity, used to give each divider's drag handle a unique
        /// egui id so nested splits do not collide.
        id: u64,
        /// `false`: vertical divider, children left/right. `true`: horizontal
        /// divider, children top/bottom.
        horizontal: bool,
        /// Share of the split axis given to the first child, clamped while
        /// rendering so both panes stay usable.
        fraction: f32,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    fn leaf(id: u64, tab: Option<usize>) -> Self {
        Self::Leaf { id, tab }
    }

    /// Recursively count leaves.
    fn leaf_count(&self) -> usize {
        match self {
            Self::Leaf { .. } => 1,
            Self::Branch { first, second, .. } => first.leaf_count() + second.leaf_count(),
        }
    }
}

/// The workspace pane tree plus focus tracking and an id counter.
pub(crate) struct PaneTree {
    pub(crate) root: PaneNode,
    /// Id of the leaf that receives new tabs, keyboard splits, and dropped
    /// tabs. Always refers to an existing leaf; [`Self::new`] and the
    /// collapsing operations keep it valid.
    pub(crate) focused_leaf: u64,
    next_id: u64,
}

impl PaneTree {
    /// A single empty pane.
    pub(crate) fn new() -> Self {
        Self {
            root: PaneNode::leaf(0, None),
            focused_leaf: 0,
            next_id: 1,
        }
    }

    /// A single pane showing `tab`.
    pub(crate) fn single(tab: Option<usize>) -> Self {
        Self {
            root: PaneNode::leaf(0, tab),
            focused_leaf: 0,
            next_id: 1,
        }
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub(crate) fn leaf_count(&self) -> usize {
        self.root.leaf_count()
    }

    /// The tab shown by the focused leaf, if any.
    pub(crate) fn focused_tab(&self) -> Option<usize> {
        self.find_leaf(self.focused_leaf)
            .and_then(|node| match node {
                PaneNode::Leaf { tab, .. } => *tab,
                _ => None,
            })
    }

    /// The tab shown by leaf `id`, if any.
    pub(crate) fn leaf_tab(&self, id: u64) -> Option<usize> {
        self.find_leaf(id).and_then(|node| match node {
            PaneNode::Leaf { tab, .. } => *tab,
            _ => None,
        })
    }

    /// Id of the leaf showing `tab`, if any.
    pub(crate) fn leaf_with_tab(&self, tab: usize) -> Option<u64> {
        fn rec(node: &PaneNode, tab: usize) -> Option<u64> {
            match node {
                PaneNode::Leaf { id, tab: t } if *t == Some(tab) => Some(*id),
                PaneNode::Leaf { .. } => None,
                PaneNode::Branch { first, second, .. } => {
                    rec(first, tab).or_else(|| rec(second, tab))
                }
            }
        }
        rec(&self.root, tab)
    }

    /// Id of the first empty leaf in depth-first order, if any.
    pub(crate) fn first_empty_leaf(&self) -> Option<u64> {
        fn rec(node: &PaneNode) -> Option<u64> {
            match node {
                PaneNode::Leaf { id, tab } if tab.is_none() => Some(*id),
                PaneNode::Leaf { .. } => None,
                PaneNode::Branch { first, second, .. } => rec(first).or_else(|| rec(second)),
            }
        }
        rec(&self.root)
    }

    /// Id of the first leaf showing a tab in depth-first order, if any.
    pub(crate) fn first_tab_leaf(&self) -> Option<u64> {
        fn rec(node: &PaneNode) -> Option<u64> {
            match node {
                PaneNode::Leaf { id, tab } if tab.is_some() => Some(*id),
                PaneNode::Leaf { .. } => None,
                PaneNode::Branch { first, second, .. } => rec(first).or_else(|| rec(second)),
            }
        }
        rec(&self.root)
    }

    fn find_leaf(&self, id: u64) -> Option<&PaneNode> {
        fn rec(node: &PaneNode, id: u64) -> Option<&PaneNode> {
            match node {
                PaneNode::Leaf { id: leaf_id, .. } if *leaf_id == id => Some(node),
                PaneNode::Leaf { .. } => None,
                PaneNode::Branch { first, second, .. } => {
                    rec(first, id).or_else(|| rec(second, id))
                }
            }
        }
        rec(&self.root, id)
    }

    fn find_leaf_mut(&mut self, id: u64) -> Option<&mut PaneNode> {
        fn rec(node: &mut PaneNode, id: u64) -> Option<&mut PaneNode> {
            match node {
                PaneNode::Leaf { id: leaf_id, .. } if *leaf_id == id => Some(node),
                PaneNode::Leaf { .. } => None,
                PaneNode::Branch { first, second, .. } => {
                    rec(first, id).or_else(|| rec(second, id))
                }
            }
        }
        rec(&mut self.root, id)
    }

    /// Split the focused leaf; focus moves to the new empty leaf.
    pub(crate) fn split_focused(&mut self, horizontal: bool) {
        let id = self.focused_leaf;
        self.split_leaf(id, horizontal);
    }

    /// Split leaf `id` into a branch; the leaf keeps its tab in the first
    /// child and focus moves to the new empty leaf.
    pub(crate) fn split_leaf(&mut self, id: u64, horizontal: bool) {
        if self.find_leaf(id).is_none() {
            return;
        }
        let tab = self.leaf_tab(id);
        let branch_id = self.new_id();
        let new_id = self.new_id();
        fn rebuild(
            node: &mut PaneNode,
            id: u64,
            tab: Option<usize>,
            branch_id: u64,
            new_id: u64,
            horizontal: bool,
        ) -> bool {
            match node {
                PaneNode::Leaf { id: leaf_id, .. } if *leaf_id == id => {
                    *node = PaneNode::Branch {
                        id: branch_id,
                        horizontal,
                        fraction: 0.5,
                        first: Box::new(PaneNode::leaf(id, tab)),
                        second: Box::new(PaneNode::leaf(new_id, None)),
                    };
                    true
                }
                PaneNode::Leaf { .. } => false,
                PaneNode::Branch { first, second, .. } => {
                    rebuild(first, id, tab, branch_id, new_id, horizontal)
                        || rebuild(second, id, tab, branch_id, new_id, horizontal)
                }
            }
        }
        if rebuild(&mut self.root, id, tab, branch_id, new_id, horizontal) {
            self.focused_leaf = new_id;
        }
    }

    /// Show `tab` in leaf `id`, displacing whatever it showed.
    pub(crate) fn set_tab_in_leaf(&mut self, id: u64, tab: Option<usize>) {
        if let Some(PaneNode::Leaf { tab: slot, .. }) = self.find_leaf_mut(id) {
            *slot = tab;
        }
    }

    /// Put `tab` in the focused pane when empty, else in the first empty pane,
    /// else split the focused pane to make room. Keeps the invariant that every
    /// tab is placed.
    pub(crate) fn place_new_tab(&mut self, tab: usize) {
        if self.focused_tab().is_none() {
            let id = self.focused_leaf;
            self.set_tab_in_leaf(id, Some(tab));
            return;
        }
        if let Some(id) = self.first_empty_leaf() {
            self.set_tab_in_leaf(id, Some(tab));
            self.focused_leaf = id;
            return;
        }
        self.split_focused(false);
        let id = self.focused_leaf;
        self.set_tab_in_leaf(id, Some(tab));
    }

    /// Swap the tab of leaf `target` with the leaf currently showing `tab`.
    /// A no-op when `target` already shows `tab`.
    pub(crate) fn swap_tab_into_leaf(&mut self, target: u64, tab: usize) {
        if self.leaf_with_tab(tab) == Some(target) {
            return;
        }
        let source = self.leaf_with_tab(tab);
        let displaced = self.leaf_tab(target);
        self.set_tab_in_leaf(target, Some(tab));
        if let Some(source) = source {
            self.set_tab_in_leaf(source, displaced);
        }
    }

    /// Empty the leaf showing `tab`, if any.
    pub(crate) fn clear_tab(&mut self, tab: usize) {
        fn rec(node: &mut PaneNode, tab: usize) {
            match node {
                PaneNode::Leaf { tab: slot, .. } => {
                    if *slot == Some(tab) {
                        *slot = None;
                    }
                }
                PaneNode::Branch { first, second, .. } => {
                    rec(first, tab);
                    rec(second, tab);
                }
            }
        }
        rec(&mut self.root, tab);
    }

    /// Decrement every leaf index greater than `removed` after a tab removal.
    pub(crate) fn shift_indices(&mut self, removed: usize) {
        fn rec(node: &mut PaneNode, removed: usize) {
            match node {
                PaneNode::Leaf {
                    tab: Some(slot), ..
                } => {
                    if *slot > removed {
                        *slot -= 1;
                    }
                }
                PaneNode::Leaf { .. } => {}
                PaneNode::Branch { first, second, .. } => {
                    rec(first, removed);
                    rec(second, removed);
                }
            }
        }
        rec(&mut self.root, removed);
    }

    /// Collapse leaf `id`: remove it and promote its sibling so the branch
    /// disappears. A no-op when the leaf is the root or does not exist.
    pub(crate) fn remove_leaf(&mut self, id: u64) {
        if matches!(self.root, PaneNode::Leaf { id: root_id, .. } if root_id == id) {
            return;
        }
        let old = std::mem::replace(&mut self.root, PaneNode::leaf(u64::MAX, None));
        self.root = remove_leaf_rec(old, id);
        if self.find_leaf(self.focused_leaf).is_none() {
            self.focused_leaf = self
                .first_tab_leaf()
                .unwrap_or_else(|| self.root_leaf_id().unwrap_or(0));
        }
    }

    fn root_leaf_id(&self) -> Option<u64> {
        fn rec(node: &PaneNode) -> Option<u64> {
            match node {
                PaneNode::Leaf { id, .. } => Some(*id),
                PaneNode::Branch { first, .. } => rec(first),
            }
        }
        rec(&self.root)
    }

    /// Add a new empty leaf pane; focus moves to it.
    pub(crate) fn add_empty_tab(&mut self) {
        if self.focused_tab().is_none() {
            // Focused leaf is empty; nothing to do (it's already an empty tab).
            return;
        }
        // Split the focused leaf; focus moves to the new empty leaf.
        self.split_focused(false);
    }
}

/// Rebuild `node` without leaf `id`. Precondition: `id` exists and is not the
/// root leaf, so every leaf reached here is either not the target or a branch
/// child that collapses into its sibling.
fn remove_leaf_rec(node: PaneNode, id: u64) -> PaneNode {
    match node {
        PaneNode::Leaf { .. } => node,
        PaneNode::Branch {
            id: branch_id,
            horizontal,
            fraction,
            first,
            second,
        } => {
            if let PaneNode::Leaf { id: first_id, .. } = &*first {
                if *first_id == id {
                    return *second;
                }
            }
            if let PaneNode::Leaf { id: second_id, .. } = &*second {
                if *second_id == id {
                    return *first;
                }
            }
            PaneNode::Branch {
                id: branch_id,
                horizontal,
                fraction,
                first: Box::new(remove_leaf_rec(*first, id)),
                second: Box::new(remove_leaf_rec(*second, id)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf_tabs(tree: &PaneTree) -> Vec<Option<usize>> {
        fn rec(node: &PaneNode, out: &mut Vec<Option<usize>>) {
            match node {
                PaneNode::Leaf { tab, .. } => out.push(*tab),
                PaneNode::Branch { first, second, .. } => {
                    rec(first, out);
                    rec(second, out);
                }
            }
        }
        let mut out = Vec::new();
        rec(&tree.root, &mut out);
        out
    }

    #[test]
    fn new_tree_is_one_empty_leaf() {
        let tree = PaneTree::new();
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused_tab(), None);
        assert_eq!(tree.first_empty_leaf(), Some(0));
    }

    #[test]
    fn place_new_tab_fills_focused_then_empty_leaf() {
        let mut tree = PaneTree::new();
        tree.place_new_tab(0);
        assert_eq!(tree.focused_tab(), Some(0));
        tree.split_focused(false);
        assert_eq!(tree.leaf_count(), 2);
        // Focused leaf is now empty; place goes there.
        tree.place_new_tab(1);
        assert_eq!(leaf_tabs(&tree), vec![Some(0), Some(1)]);
        // Full tree: placing splits the focused leaf.
        tree.place_new_tab(2);
        assert_eq!(tree.leaf_count(), 3);
        assert_eq!(tree.focused_tab(), Some(2));
    }

    #[test]
    fn split_focuses_new_empty_leaf() {
        let mut tree = PaneTree::single(Some(5));
        let before = tree.focused_leaf;
        tree.split_focused(true);
        assert_ne!(tree.focused_leaf, before);
        assert_eq!(tree.focused_tab(), None);
        assert_eq!(tree.leaf_count(), 2);
    }

    #[test]
    fn swap_moves_tab_and_displaces_old_one() {
        let mut tree = PaneTree::single(Some(0));
        tree.split_focused(false);
        let left = tree.leaf_with_tab(0).unwrap();
        let right = tree.focused_leaf;
        tree.set_tab_in_leaf(right, Some(1));
        // Swap tab 0 into the focused (right) leaf; tab 1 moves to the left.
        tree.swap_tab_into_leaf(right, 0);
        assert_eq!(tree.leaf_tab(right), Some(0));
        assert_eq!(tree.leaf_tab(left), Some(1));
        // Swapping a tab that is already in the target leaf is a no-op.
        tree.swap_tab_into_leaf(right, 0);
        assert_eq!(tree.leaf_tab(right), Some(0));
        assert_eq!(tree.leaf_tab(left), Some(1));
    }

    #[test]
    fn swap_into_empty_leaf_moves_and_empties_source() {
        let mut tree = PaneTree::single(Some(7));
        tree.split_focused(false);
        let empty = tree.focused_leaf;
        let source = tree.leaf_with_tab(7).unwrap();
        tree.swap_tab_into_leaf(empty, 7);
        assert_eq!(tree.leaf_tab(empty), Some(7));
        assert_eq!(tree.leaf_tab(source), None);
    }

    #[test]
    fn clear_and_shift_keep_indices_valid() {
        let mut tree = PaneTree::single(Some(0));
        tree.split_focused(false);
        let first = tree.leaf_with_tab(0).unwrap();
        tree.set_tab_in_leaf(tree.focused_leaf, Some(1));
        tree.split_focused(false); // splits the leaf showing 1
        let third = tree.focused_leaf;
        tree.set_tab_in_leaf(third, Some(2));
        assert_eq!(tree.leaf_count(), 3);
        // Close tab 1: its leaf empties and tab 2 shifts down to 1.
        tree.clear_tab(1);
        tree.shift_indices(1);
        assert_eq!(tree.leaf_tab(first), Some(0));
        assert_eq!(tree.leaf_tab(third), Some(1));
    }

    #[test]
    fn remove_leaf_collapses_branch_and_refocuses() {
        let mut tree = PaneTree::single(Some(0));
        tree.split_focused(false);
        let second = tree.focused_leaf;
        let first = tree.leaf_with_tab(0).unwrap();
        assert_eq!(tree.leaf_count(), 2);
        tree.remove_leaf(second);
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused_leaf, first);
        assert_eq!(tree.focused_tab(), Some(0));
    }

    #[test]
    fn remove_leaf_promotes_nested_sibling() {
        // branch { leaf(0), branch { leaf(1), leaf(2) } }
        let mut tree = PaneTree::single(Some(0));
        tree.split_focused(false); // branch { leaf0, leaf1(new) }
        tree.set_tab_in_leaf(tree.focused_leaf, Some(9));
        let inner = tree.focused_leaf;
        tree.split_focused(false); // splits leaf1 into branch { leaf1, leaf2 }
        let leaf2 = tree.focused_leaf;
        assert_eq!(tree.leaf_count(), 3);
        // Remove leaf1 (the inner first child): its sibling leaf2 promotes.
        tree.remove_leaf(inner);
        assert_eq!(tree.leaf_count(), 2);
        assert!(tree.find_leaf(leaf2).is_some());
        assert!(tree.find_leaf(inner).is_none());
    }

    #[test]
    fn remove_root_leaf_is_noop() {
        let mut tree = PaneTree::single(Some(0));
        let root = tree.focused_leaf;
        tree.remove_leaf(root);
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused_leaf, root);
        assert_eq!(tree.focused_tab(), Some(0));
    }
}
