//! SVG-backed line icons rendered through egui's image loader.
//!
//! Icons use [Lucide](https://lucide.dev) SVG glyphs baked at compile time
//! with `stroke="#fff"`. Each icon is rendered through `egui::Image` with a
//! tint multiply, so the caller's color tint is applied at paint time.
//! `egui_extras`' SVG loader (powered by `resvg`) rasterizes each glyph
//! pixel-perfectly at the target size. The loader is installed once at
//! startup in [`crate::main`].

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
    /// Rename or edit.
    Rename,
    /// Delete or remove.
    Delete,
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
    pub(crate) const ALL: [Self; 24] = [
        Self::Project,
        Self::Terminal,
        Self::Host,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::Plus,
        Self::Close,
        Self::Rename,
        Self::Delete,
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
            Self::Rename => "bytes://rovik-icon-rename.svg",
            Self::Delete => "bytes://rovik-icon-delete.svg",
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
                // Lucide Folder
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"##
            }
            Self::Terminal => {
                // Lucide Terminal
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19h8"/><path d="m4 17 6-6-6-6"/></svg>"##
            }
            Self::Host => {
                // Lucide Server
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="8" x="2" y="2" rx="2" ry="2"/><rect width="20" height="8" x="2" y="14" rx="2" ry="2"/><line x1="6" x2="6.01" y1="6" y2="6"/><line x1="6" x2="6.01" y1="18" y2="18"/></svg>"##
            }
            Self::ChevronRight => {
                // Lucide ChevronRight
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"##
            }
            Self::ChevronDown => {
                // Lucide ChevronDown
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##
            }
            Self::Plus => {
                // Lucide Plus
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>"##
            }
            Self::Close => {
                // Lucide X
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##
            }
            Self::Rename => {
                // Lucide Pencil
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></svg>"##
            }
            Self::Delete => {
                // Lucide Trash2
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/></svg>"##
            }
            Self::Settings => {
                // Lucide Settings
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/></svg>"##
            }
            Self::Lock => {
                // Lucide Lock
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"##
            }
            Self::Search => {
                // Lucide Search
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.34-4.34"/></svg>"##
            }
            Self::Split => {
                // Lucide Split
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M16 3h5v5"/><path d="M8 3H3v5"/><path d="M12 22v-8.3a4 4 0 0 0-1.172-2.872L3 3"/><path d="m15 9 6-6"/></svg>"##
            }
            Self::Copy => {
                // Lucide Copy
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>"##
            }
            Self::Reload => {
                // Lucide RotateCw
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>"##
            }
            Self::PanelLeft => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="6" y1="3" x2="6" y2="21"/></svg>"##
            }
            Self::PanelRight => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="18" y1="3" x2="18" y2="21"/></svg>"##
            }
            Self::Hide => {
                // Lucide EyeOff
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/></svg>"##
            }
            Self::Minimize => {
                // Lucide Minus
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/></svg>"##
            }
            Self::Maximize => {
                // Lucide Maximize
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/></svg>"##
            }
            Self::Restore => {
                // Lucide Minimize (restore: inner corners)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3v3a2 2 0 0 1-2 2H3"/><path d="M21 8h-3a2 2 0 0 1-2-2V3"/><path d="M3 16h3a2 2 0 0 1 2 2v3"/><path d="M16 21v-3a2 2 0 0 1 2-2h3"/></svg>"##
            }
            Self::Dot => {
                // Lucide Circle (dot)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#fff"><circle cx="12" cy="12" r="1"/></svg>"##
            }
            Self::Spinner => {
                // Lucide Loader
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2v4"/><path d="m16.2 7.8 2.9-2.9"/><path d="M18 12h4"/><path d="m16.2 16.2 2.9 2.9"/><path d="M12 18v4"/><path d="m4.9 19.1 2.9-2.9"/><path d="M2 12h4"/><path d="m4.9 4.9 2.9 2.9"/></svg>"##
            }
            Self::Alert => {
                // Lucide AlertTriangle-style alert
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M12 17V13"/><path d="M12 9.25H12.125M12.25 9.25C12.25 9.11193 12.1381 9 12 9C11.8619 9 11.75 9.11193 11.75 9.25C11.75 9.38807 11.8619 9.5 12 9.5C12.1381 9.5 12.25 9.38807 12.25 9.25Z"/></svg>"##
            }
        }
    }
}

/// Paint `icon` inside `rect`, tinted with `color`. If `rotation` is
/// `Some(radians)`, the icon is rotated around `rect.center()` — used for
/// animated spinners. The render size is scaled by `pixels_per_point` so icons
/// stay crisp on high-DPI displays while still filling `rect`. The
/// `egui_extras` SVG loader must be installed on the context (see [`crate::main`]).
pub(crate) fn paint_icon(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    color: Color32,
    rotation: Option<f32>,
) {
    let svg = icon.svg_markup();
    // Render at ppi-scaled resolution so the icon stays crisp on high-DPI
    // screens, then scale down to fill `rect`.
    let ppi = ui.ctx().pixels_per_point();
    let size = rect.size() * ppi;
    let mut image = egui::Image::from_bytes(icon.svg_uri(), svg.as_bytes())
        .fit_to_exact_size(size)
        .tint(color);
    if let Some(angle) = rotation {
        image = image.rotate(angle, rect.center().to_vec2());
    }
    image.paint_at(ui, rect);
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
        assert_eq!(seen.len(), 24);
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
