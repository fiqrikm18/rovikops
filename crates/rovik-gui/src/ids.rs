//! Stable egui identifiers for panels, windows, grids, and custom widgets.
//!
//! Centralizing every literal egui id prevents typos across modules and keeps
//! the identifiers reusable from tests or future widgets.

/// Top toolbar panel id.
pub(crate) const TOOLBAR: &str = "rovik_toolbar";
/// Drag handle for moving the borderless window (title bar replacement).
pub(crate) const TOOLBAR_DRAG: &str = "rovik_toolbar_drag";
/// Outer window resize edge layer id.
pub(crate) const RESIZE_EDGE: &str = "rovik_resize_edge";
/// Status bar panel id.
pub(crate) const STATUS_BAR: &str = "rovik_status";
/// Left project rail panel id.
pub(crate) const RAIL: &str = "rovik_rail";
/// Project navigator island panel id.
pub(crate) const NAVIGATOR: &str = "rovik_navigator";
/// Context inspector island panel id.
pub(crate) const INSPECTOR: &str = "rovik_inspector";
/// Inspector key/value grid id.
pub(crate) const INSPECTOR_GRID: &str = "rovik_inspector_grid";
/// Settings window id.
pub(crate) const SETTINGS_WINDOW: &str = "rovik_settings_window";
/// Prompt dialog modal id.
pub(crate) const PROMPT_DIALOG: &str = "rovik_prompt_dialog";
/// Inventory master-password unlock/setup modal id.
pub(crate) const STORE_UNLOCK_DIALOG: &str = "rovik_store_unlock_dialog";
/// New/edit connection modal id.
pub(crate) const CONNECTION_DIALOG: &str = "rovik_connection_dialog";
/// Delete connection confirmation modal id.
pub(crate) const CONNECTION_DELETE_DIALOG: &str = "rovik_connection_delete_dialog";
/// New project modal id.
pub(crate) const PROJECT_DIALOG: &str = "rovik_project_dialog";
/// Theme preset selector id.
pub(crate) const THEME_PRESET_COMBO: &str = "rovik_theme_preset";
/// UI color swatch grid id.
pub(crate) const UI_COLORS_GRID: &str = "rovik_ui_colors";
/// ANSI color swatch grid id.
pub(crate) const ANSI_COLORS_GRID: &str = "rovik_ansi_colors";
/// Cursor style selector id.
pub(crate) const CURSOR_STYLE_COMBO: &str = "rovik_cursor_style";
/// Terminal widget focus id.
pub(crate) const TERMINAL: &str = "rovik_terminal";
/// Split workspace divider drag id.
pub(crate) const WORKSPACE_SPLITTER: &str = "workspace_splitter";
/// Suffix for the close button inside a tab pill.
pub(crate) const TAB_CLOSE_SUFFIX: &str = "close";
/// Navigator host list scroll area id.
pub(crate) const NAVIGATOR_SCROLL: &str = "rovik_navigator_scroll";
/// Project selector combo id.
pub(crate) const PROJECT_SELECTOR: &str = "rovik_project_selector";
/// Authentication method combo id.
pub(crate) const AUTH_METHOD_COMBO: &str = "rovik_auth_method";
/// Connection editor authentication mode combo id.
pub(crate) const CONNECTION_AUTH_COMBO: &str = "rovik_connection_auth_method";
/// Settings content scroll area id.
pub(crate) const SETTINGS_SCROLL: &str = "rovik_settings_scroll";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_non_empty() {
        let all = [
            TOOLBAR,
            STATUS_BAR,
            RAIL,
            NAVIGATOR,
            INSPECTOR,
            INSPECTOR_GRID,
            SETTINGS_WINDOW,
            PROMPT_DIALOG,
            STORE_UNLOCK_DIALOG,
            CONNECTION_DIALOG,
            PROJECT_DIALOG,
            THEME_PRESET_COMBO,
            UI_COLORS_GRID,
            ANSI_COLORS_GRID,
            CURSOR_STYLE_COMBO,
            TERMINAL,
            WORKSPACE_SPLITTER,
            TAB_CLOSE_SUFFIX,
            NAVIGATOR_SCROLL,
            PROJECT_SELECTOR,
            AUTH_METHOD_COMBO,
            CONNECTION_AUTH_COMBO,
            SETTINGS_SCROLL,
            RESIZE_EDGE,
        ];
        for (index, id) in all.iter().enumerate() {
            assert!(!id.is_empty(), "id must not be empty");
            assert!(
                !all[index + 1..].contains(id),
                "duplicate egui id constant: {id}"
            );
        }
    }
}
