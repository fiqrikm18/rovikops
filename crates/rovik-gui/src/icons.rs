//! SVG-backed line icons rendered through egui's image loader.
//!
//! Icons are Lucide-style SVG glyphs baked at compile time with `stroke="#fff"`.
//! Each icon is rendered through `egui::Image` with a tint multiply, so the
//! caller's color tint is applied at paint time. `egui_extras`' SVG loader
//! (powered by `resvg`) rasterizes each glyph pixel-perfectly at the target
//! size. The loader is installed once at startup in [`crate::main`].

use eframe::egui::{self, Color32, Rect};

/// A line icon available in the Rovik chrome.
///
/// The catalog is the full icon set from the design spec; tests cover every
/// variant even when the current chrome does not construct a given glyph yet.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    /// Project / folder.
    Project,
    /// Terminal prompt.
    Terminal,
    /// Remote host or server.
    Host,
    /// Expand / navigate forward chevron.
    ChevronRight,
    /// Expanded chevron.
    ChevronDown,
    /// Add tab or item.
    Plus,
    /// Dismiss or close.
    Close,
    /// Settings gear.
    Settings,
    /// Vault or credentials.
    Lock,
    /// Search field.
    Search,
    /// Split panes.
    Split,
    /// Copy to clipboard.
    Copy,
    /// Reload configuration.
    Reload,
    /// Toggle left tool window.
    PanelLeft,
    /// Toggle right tool window.
    PanelRight,
    /// Hide a tool window.
    Hide,
    /// Minimize window.
    Minimize,
    /// Maximize window.
    Maximize,
    /// Restore window from maximized.
    Restore,
    /// Status dot.
    Dot,
    /// Loading indicator.
    Spinner,
    /// Warning or error.
    Alert,
}

impl Icon {
    /// Every icon variant, used by geometry tests.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 22] = [
        Self::Project,
        Self::Terminal,
        Self::Host,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::Plus,
        Self::Close,
        Self::Settings,
        Self::Lock,
        Self::Search,
        Self::Split,
        Self::Copy,
        Self::Reload,
        Self::PanelLeft,
        Self::PanelRight,
        Self::Hide,
        Self::Minimize,
        Self::Maximize,
        Self::Restore,
        Self::Dot,
        Self::Spinner,
        Self::Alert,
    ];

    /// Stable image-loader URI for this icon's SVG markup.
    fn svg_uri(&self) -> &'static str {
        match self {
            Self::Project => "bytes://rovik-icon-project.svg",
            Self::Terminal => "bytes://rovik-icon-terminal.svg",
            Self::Host => "bytes://rovik-icon-host.svg",
            Self::ChevronRight => "bytes://rovik-icon-chevron-right.svg",
            Self::ChevronDown => "bytes://rovik-icon-chevron-down.svg",
            Self::Plus => "bytes://rovik-icon-plus.svg",
            Self::Close => "bytes://rovik-icon-close.svg",
            Self::Settings => "bytes://rovik-icon-settings.svg",
            Self::Lock => "bytes://rovik-icon-lock.svg",
            Self::Search => "bytes://rovik-icon-search.svg",
            Self::Split => "bytes://rovik-icon-split.svg",
            Self::Copy => "bytes://rovik-icon-copy.svg",
            Self::Reload => "bytes://rovik-icon-reload.svg",
            Self::PanelLeft => "bytes://rovik-icon-panel-left.svg",
            Self::PanelRight => "bytes://rovik-icon-panel-right.svg",
            Self::Hide => "bytes://rovik-icon-hide.svg",
            Self::Minimize => "bytes://rovik-icon-minimize.svg",
            Self::Maximize => "bytes://rovik-icon-maximize.svg",
            Self::Restore => "bytes://rovik-icon-restore.svg",
            Self::Dot => "bytes://rovik-icon-dot.svg",
            Self::Spinner => "bytes://rovik-icon-spinner.svg",
            Self::Alert => "bytes://rovik-icon-alert.svg",
        }
    }

    /// Raw SVG markup with `stroke="#fff"` (pre-baked for tint multiply).
    fn svg_markup(&self) -> &'static str {
        match self {
            Self::Project => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3h2l1.5 2h5l1.5-2h2v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z"/><path d="M2 10h5"/></svg>"##
            }
            Self::Terminal => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2" width="20" height="20" rx="2"/><polyline points="4 7 4 12 20 12 20 7"/></svg>"##
            }
            Self::Host => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2" width="20" height="20" rx="2"/><rect x="2" y="6" width="8" height="12" rx="2"/><rect x="14" y="6" width="8" height="12" rx="2"/><line x1="4" y1="8" x2="8" y2="8"/><line x1="16" y1="8" x2="20" y2="8"/><line x1="4" y1="16" x2="8" y2="16"/><line x1="16" y1="16" x2="20" y2="16"/></svg>"##
            }
            Self::ChevronRight => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"##
            }
            Self::ChevronDown => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##
            }
            Self::Plus => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>"##
            }
            Self::Close => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18M6 6l12 12"/></svg>"##
            }
            Self::Settings => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M16.4 15.2a2 2 0 0 1 0 2.82 2 2 0 0 1-2.83 0L12 17.4l-1.41 1.41a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.82L9.17 15a2 2 0 0 1 0-2.82 2 2 0 0 1 2.83 0L12 12.59l1.41-1.41a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.82L13.59 15z"/></svg>"##
            }
            Self::Lock => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"##
            }
            Self::Search => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>"##
            }
            Self::Split => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="12" y1="3" x2="12" y2="21"/></svg>"##
            }
            Self::Copy => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"##
            }
            Self::Reload => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 21h5v-5"/></svg>"##
            }
            Self::PanelLeft => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="6" y1="3" x2="6" y2="21"/></svg>"##
            }
            Self::PanelRight => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="18" y1="3" x2="18" y2="21"/></svg>"##
            }
            Self::Hide => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94A9.07 9.07 0 0 1 12 4a9.07 9.07 0 0 1 9 9 10.07 10.07 0 0 1-5.94 5.94"/><line x1="1" y1="1" x2="3" y2="3"/><line x1="1" y1="3" x2="3" y2="1"/></svg>"##
            }
            Self::Minimize => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>"##
            }
            Self::Maximize => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3H5a2 2 0 0 0-2 2v3m18 6V5a2 2 0 0 0-2-2H5m0 0v16a2 2 0 0 0 2 2h16m-6-18v6m0 0h6"/></svg>"##
            }
            Self::Restore => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 3 17 3 17 9"/><polyline points="8 21 3 21 3 15"/><polyline points="23 21 17 21 17 15"/><polyline points="16 3 21 3 21 8"/></svg>"##
            }
            Self::Dot => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#fff"><circle cx="12" cy="12" r="1"/></svg>"##
            }
            Self::Spinner => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20z"/></svg>"##
            }
            Self::Alert => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg>"##
            }
        }
    }
}

/// Paint `icon` inside `rect`, tinted with `color`.
///
/// The SVG is baked with `stroke="#fff"` so `egui::Image::tint` multiplies
/// white by `color`, reproducing the caller's tint exactly. The `egui_extras`
/// SVG loader must be installed on the context (see [`crate::main`]).
pub(crate) fn paint_icon(ui: &mut egui::Ui, rect: Rect, icon: Icon, color: Color32) {
    let svg = icon.svg_markup();
    egui::Image::from_bytes(icon.svg_uri(), svg.as_bytes())
        .fit_to_exact_size(rect.size())
        .tint(color)
        .paint_at(ui, rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_set_has_unique_variants() {
        let mut seen = Vec::new();
        for icon in Icon::ALL {
            assert!(!seen.contains(&icon), "duplicate icon {icon:?}");
            seen.push(icon);
        }
        assert_eq!(seen.len(), 22);
    }

    #[test]
    fn every_icon_has_svg_markup() {
        for icon in Icon::ALL {
            let svg = icon.svg_markup();
            assert!(!svg.is_empty(), "icon {icon:?} has empty SVG");
            assert!(svg.contains("svg"), "icon {icon:?} markup is not valid SVG");
        }
    }

    #[test]
    fn every_icon_has_unique_uri() {
        let mut seen = Vec::new();
        for icon in Icon::ALL {
            let uri = icon.svg_uri();
            assert!(!seen.contains(&uri), "duplicate URI {uri} for {icon:?}");
            seen.push(uri);
        }
    }
}
