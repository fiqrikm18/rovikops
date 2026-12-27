//! SVG-backed line icons rendered through egui's image loader.
//!
//! Icons use [Hugeicons](https://hugeicons.com) free Stroke Rounded SVG glyphs
//! (MIT licensed), baked at compile time with `stroke="#fff"`. Each icon is
//! rendered through `egui::Image` with a tint multiply, so the caller's color
//! tint is applied at paint time. `egui_extras`' SVG loader (powered by
//! `resvg`) rasterizes each glyph pixel-perfectly at the target size. The
//! loader is installed once at startup in [`crate::main`].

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
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3h2l1.5 2h5l1.5-2h2v14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z"/><path d="M2 10h5"/></svg>"##
            }
            Self::Terminal => {
                // Hugeicons ComputerTerminal01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M7.5 7.5L8.72654 8.55719C9.24218 9.00163 9.5 9.22386 9.5 9.5C9.5 9.77614 9.24218 9.99836 8.72654 10.4428L7.5 11.5"/><path d="M11.5 12.5H15.5"/><path d="M12 21C15.7497 21 17.6246 21 18.9389 20.0451C19.3634 19.7367 19.7367 19.3634 20.0451 18.9389C21 17.6246 21 15.7497 21 12C21 8.25027 21 6.3754 20.0451 5.06107C19.7367 4.6366 19.3634 4.26331 18.9389 3.95491C17.6246 3 15.7497 3 12 3C8.25027 3 6.3754 3 5.06107 3.95491C4.6366 4.26331 4.26331 4.6366 3.95491 5.06107C3 6.3754 3 8.25027 3 12C3 15.7497 3 17.6246 3.95491 18.9389C4.26331 19.3634 4.6366 19.7367 5.06107 20.0451C6.3754 21 8.25027 21 12 21Z"/></svg>"##
            }
            Self::Host => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2" width="20" height="20" rx="2"/><rect x="2" y="6" width="8" height="12" rx="2"/><rect x="14" y="6" width="8" height="12" rx="2"/><line x1="4" y1="8" x2="8" y2="8"/><line x1="16" y1="8" x2="20" y2="8"/><line x1="4" y1="16" x2="8" y2="16"/><line x1="16" y1="16" x2="20" y2="16"/></svg>"##
            }
            Self::ChevronRight => {
                // Hugeicons ArrowRight01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M9 6C9 6 15 10.4189 15 12C15 13.5812 9 18 9 18"/></svg>"##
            }
            Self::ChevronDown => {
                // Hugeicons ArrowDown01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M18 9C18 9 13.5811 15 12 15C10.4188 15 6 9 6 9"/></svg>"##
            }
            Self::Plus => {
                // Hugeicons Add01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12.001 4.00101V20.001"/><path d="M20.001 12.001L4.00098 12.001"/></svg>"##
            }
            Self::Close => {
                // Hugeicons Cancel01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M18.9991 19L5 5.00098"/><path d="M19 5L5.00092 18.999"/></svg>"##
            }
            Self::Settings => {
                // Hugeicons Settings01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.95631 10.5829L3.03254 9.07084C2.74505 8.60024 2.7389 8.00978 3.01652 7.5333L3.63533 6.47124C3.90953 6.00064 4.41721 5.71571 4.96162 5.7269L6.69131 5.76245C6.92616 5.76728 7.15379 5.68727 7.34333 5.54846C7.79531 5.21745 8.28334 4.93276 8.80042 4.70139C9.01191 4.60675 9.19222 4.45165 9.30469 4.24903L10.1203 2.77965C10.3847 2.30328 10.8865 2.00781 11.4312 2.00781H12.6937C13.2384 2.00781 13.7403 2.30329 14.0047 2.77966L14.8202 4.24902C14.9327 4.45165 15.113 4.60675 15.3245 4.70139C15.8416 4.93274 16.3296 5.2174 16.7815 5.54838C16.9711 5.68718 17.1987 5.76718 17.4336 5.76235L19.1634 5.72676C19.7078 5.71557 20.2155 6.00049 20.4897 6.47111L21.1085 7.53314C21.3862 8.00963 21.38 8.60009 21.0925 9.07068L20.1687 10.5828C20.0481 10.7803 20.002 11.0134 20.0235 11.2439C20.0707 11.7486 20.0707 12.267 20.0235 12.7717C20.002 13.0022 20.0481 13.2353 20.1687 13.4329L21.0924 14.9448C21.3799 15.4154 21.3861 16.0058 21.1084 16.4823L20.4896 17.5444C20.2154 18.015 19.7077 18.2999 19.1633 18.2887L17.4338 18.2531C17.1989 18.2483 16.9713 18.3283 16.7817 18.4671C16.3297 18.7982 15.8416 19.0829 15.3245 19.3142C15.113 19.4089 14.9327 19.564 14.8202 19.7666L14.0047 21.236C13.7403 21.7123 13.2384 22.0078 12.6937 22.0078H11.4312C10.8866 22.0078 10.3847 21.7123 10.1203 21.236L9.30468 19.7665C9.19222 19.5639 9.01191 19.4088 8.80042 19.3142C8.28329 19.0828 7.79519 18.798 7.34316 18.467C7.15362 18.3282 6.92597 18.2482 6.69111 18.253L4.96175 18.2886C4.41733 18.2998 3.90963 18.0148 3.63543 17.5442L3.01663 16.4822C2.739 16.0057 2.74515 15.4152 3.03264 14.9446L3.95631 13.4327C4.07699 13.2351 4.12309 13.002 4.10154 12.7715C4.05437 12.267 4.05438 11.7486 4.10154 11.244C4.12308 11.0135 4.07699 10.7805 3.95631 10.5829Z"/><circle cx="12.0625" cy="12.0078" r="3.5" stroke="#fff" stroke-width="1.5"/></svg>"##
            }
            Self::Lock => {
                // Hugeicons LockIcon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M22 12C22 17.5228 17.5228 22 12 22C6.47715 22 2 17.5228 2 12C2 6.47715 6.47715 2 12 2C17.5228 2 22 6.47715 22 12Z"/><path d="M12 13C13.1046 13 14 12.1046 14 11C14 9.89543 13.1046 9 12 9C10.8954 9 10 9.89543 10 11C10 12.1046 10.8954 13 12 13ZM12 13L12 16"/></svg>"##
            }
            Self::Search => {
                // Hugeicons Search02Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5"><path d="M17 10C17 13.866 13.866 17 10 17C6.13401 17 3 13.866 3 10C3 6.13401 6.13401 3 10 3C13.866 3 17 6.13401 17 10Z"/><path d="M20.4697 21.5303C20.7626 21.8232 21.2374 21.8232 21.5303 21.5303C21.8232 21.2374 21.8232 20.7626 21.5303 20.4697L21 21L20.4697 21.5303ZM15 15L14.4697 15.5303L20.4697 21.5303L21 21L21.5303 20.4697L15.5303 14.4697L15 15Z" fill="#fff"/></svg>"##
            }
            Self::Split => {
                // Hugeicons SplitIcon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 8.5V6.6C21 4.90294 21 4.05442 20.4728 3.52721C19.9456 3 19.0971 3 17.4 3H15.5"/><path d="M20 4L14.5 9.5"/><path d="M3 8.5V6.6C3 4.90294 3 4.05442 3.52721 3.52721C4.05442 3 4.90294 3 6.6 3H8.5"/><path d="M4 4L9.65686 9.65686C10.813 10.813 11.391 11.391 11.6955 12.1261C12 12.8612 12 13.6787 12 15.3137V21"/></svg>"##
            }
            Self::Copy => {
                // Hugeicons Copy01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M7.5 14.5C7.5 11.2002 7.5 9.55025 8.52513 8.52513C9.55025 7.5 11.2002 7.5 14.5 7.5C17.7998 7.5 19.4497 7.5 20.4749 8.52513C21.5 9.55025 21.5 11.2002 21.5 14.5C21.5 17.7998 21.5 19.4497 20.4749 20.4749C19.4497 21.5 17.7998 21.5 14.5 21.5C11.2002 21.5 9.55025 21.5 8.52513 20.4749C7.5 19.4497 7.5 17.7998 7.5 14.5Z"/><path d="M7.5 16.5C6.10355 16.5 5.40533 16.5 4.84402 16.3036C3.83866 15.9518 3.0482 15.1613 2.69641 14.156C2.5 13.5947 2.5 12.8964 2.5 11.5V9.5C2.5 6.20017 2.5 4.55025 3.52513 3.52513C4.55025 2.5 6.20017 2.5 9.5 2.5H11.5C12.8964 2.5 13.5947 2.5 14.156 2.69641C15.1613 3.0482 15.9518 3.83866 16.3036 4.84402C16.5 5.40533 16.5 6.10355 16.5 7.5"/></svg>"##
            }
            Self::Reload => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 21h5v-5"/></svg>"##
            }
            Self::PanelLeft => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="6" y1="3" x2="6" y2="21"/></svg>"##
            }
            Self::PanelRight => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/><line x1="18" y1="3" x2="18" y2="21"/></svg>"##
            }
            Self::Hide => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94A9.07 9.07 0 0 1 12 4a9.07 9.07 0 0 1 9 9 10.07 10.07 0 0 1-5.94 5.94"/><line x1="1" y1="1" x2="3" y2="3"/><line x1="1" y1="3" x2="3" y2="1"/></svg>"##
            }
            Self::Minimize => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>"##
            }
            Self::Maximize => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18"/></svg>"##
            }
            Self::Restore => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2" width="14" height="14"/><rect x="8" y="8" width="14" height="14"/></svg>"##
            }
            Self::Dot => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#fff"><circle cx="12" cy="12" r="1"/></svg>"##
            }
            Self::Spinner => {
                // Hugeicons Loading01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5"><path d="M17.2014 2H6.79876C5.341 2 4.06202 2.9847 4.0036 4.40355C3.93009 6.18879 5.18564 7.37422 6.50435 8.4871C8.32861 10.0266 9.24075 10.7964 9.33642 11.7708C9.35139 11.9233 9.35139 12.0767 9.33642 12.2292C9.24075 13.2036 8.32862 13.9734 6.50435 15.5129C5.14932 16.6564 3.9263 17.7195 4.0036 19.5964C4.06202 21.0153 5.341 22 6.79876 22L17.2014 22C18.6591 22 19.9381 21.0153 19.9965 19.5964C20.043 18.4668 19.6244 17.342 18.7352 16.56C18.3298 16.2034 17.9089 15.8615 17.4958 15.5129C15.6715 13.9734 14.7594 13.2036 14.6637 12.2292C14.6487 12.0767 14.6487 11.9233 14.6637 11.7708C14.7594 10.7964 15.6715 10.0266 17.4958 8.4871C18.8366 7.35558 20.0729 6.25809 19.9965 4.40355C19.9381 2.9847 18.6591 2 17.2014 2Z"/><path d="M9 21.6381C9 21.1962 9 20.9752 9.0876 20.7821C9.10151 20.7514 9.11699 20.7214 9.13399 20.6923C9.24101 20.509 9.42211 20.3796 9.78432 20.1208C10.7905 19.4021 11.2935 19.0427 11.8652 19.0045C11.955 18.9985 12.045 18.9985 12.1348 19.0045C12.7065 19.0427 13.2095 19.4021 14.2157 20.1208C14.5779 20.3796 14.759 20.509 14.866 20.6923C14.883 20.7214 14.8985 20.7514 14.9124 20.7821C15 20.9752 15 21.1962 15 21.6381V22H9V21.6381Z"/></svg>"##
            }
            Self::Alert => {
                // Hugeicons Alert01Icon (Stroke Rounded)
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M13.9248 21H10.0752C5.44476 21 3.12955 21 2.27636 19.4939C1.42317 17.9879 2.60736 15.9914 4.97574 11.9985L6.90057 8.75333C9.17559 4.91778 10.3131 3 12 3C13.6869 3 14.8244 4.91777 17.0994 8.75332L19.0243 11.9985C21.3926 15.9914 22.5768 17.9879 21.7236 19.4939C20.8704 21 18.5552 21 13.9248 21Z"/><path d="M12 17V13"/><path d="M12 9.25H12.125M12.25 9.25C12.25 9.11193 12.1381 9 12 9C11.8619 9 11.75 9.11193 11.75 9.25C11.75 9.38807 11.8619 9.5 12 9.5C12.1381 9.5 12.25 9.38807 12.25 9.25Z"/></svg>"##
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
