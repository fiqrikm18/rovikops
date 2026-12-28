//! Design system tokens for Rovik.
//!
//! Every spacing, sizing, and radius value follows the 4px base grid from
//! `DESIGN.md`. No arbitrary pixel values are permitted in the UI chrome; all
//! component dimensions come from the constants below so the layout stays on
//! the grid by construction.
//!
//! Colors are the JetBrains New UI (Islands) dark palette from
//! `DESIGN.md` section 3.1. These constants are the shipped defaults. The
//! runtime editable palette lives in [`crate::theme::Palette`] and is applied
//! to egui each frame.

// This module mirrors the DESIGN.md token catalog. Some reference tokens are
// declared ahead of a consumer so the table stays complete; UI code should
// still reference tokens instead of literal values.
#![allow(dead_code)]

use eframe::egui::Color32;

/// Opaque RGB triple shared by the design tokens and the editable palette.
pub(crate) type Rgb = [u8; 3];

/// 4px base grid unit. All spatial tokens are multiples of this value.
pub const GRID: f32 = 4.0;

/// Spacing scale tokens (DESIGN.md section 2.1).
///
/// Each token maps to an egui construction: `item_spacing`, `Frame::margin`,
/// or `ui.add_space`. Use these instead of literal pixel values.
pub mod space {
    use super::GRID;

    /// `space-1` = 4px — icon-to-label gap, inline badge padding, tight stacking.
    pub const ONE: f32 = GRID;
    /// `space-2` = 8px — default gap between controls, list row gap.
    pub const TWO: f32 = GRID * 2.0;
    /// `space-3` = 12px — panel header padding, form field horizontal padding.
    pub const THREE: f32 = GRID * 3.0;
    /// `space-4` = 16px — standard panel/pane padding, modal body padding.
    pub const FOUR: f32 = GRID * 4.0;
    /// `space-6` = 24px — major section separation, dialog padding.
    pub const SIX: f32 = GRID * 6.0;
}

/// Standard component heights, radii, and padding (DESIGN.md section 2.2).
pub mod dim {
    /// Main toolbar — 40px tall, flush.
    pub const TOOLBAR_HEIGHT: f32 = 40.0;
    /// Tab strip — 40px tall with 32px tab pills.
    pub const TAB_BAR_HEIGHT: f32 = 40.0;
    pub const TAB_BAR_PADDING_H: f32 = 8.0;
    pub const TAB_HEIGHT: f32 = 32.0;
    pub const TAB_RADIUS: f32 = 8.0;
    pub const TAB_PADDING_H: f32 = 12.0;
    /// Tool window header — 40px tall with 28px action buttons.
    pub const TOOL_WINDOW_HEADER_HEIGHT: f32 = 40.0;
    pub const TOOL_WINDOW_ACTION_SIZE: f32 = 28.0;
    /// Pane header — 36px tall, flush.
    pub const PANE_HEADER_HEIGHT: f32 = 36.0;
    /// Status bar — 24px tall.
    pub const STATUS_BAR_HEIGHT: f32 = 24.0;
    /// Standard button — 28px tall, 6px radius, 12px horizontal padding.
    pub const BUTTON_HEIGHT: f32 = 28.0;
    pub const BUTTON_RADIUS: f32 = 6.0;
    pub const BUTTON_PADDING_H: f32 = 12.0;
    /// Compact / icon button — 24px tall, 4px radius.
    pub const COMPACT_BUTTON_HEIGHT: f32 = 24.0;
    pub const COMPACT_BUTTON_RADIUS: f32 = 4.0;
    /// Tab close button hit area.
    pub const TAB_CLOSE_SIZE: f32 = 20.0;
    /// Text input / search — 28px tall, 6px radius, 8px horizontal padding.
    pub const TEXT_INPUT_HEIGHT: f32 = 28.0;
    pub const TEXT_INPUT_RADIUS: f32 = 6.0;
    pub const TEXT_INPUT_PADDING_H: f32 = 8.0;
    /// Tree / table row — 28px tall, 4px radius, 8px horizontal padding.
    pub const TREE_ROW_HEIGHT: f32 = 28.0;
    pub const TREE_ROW_RADIUS: f32 = 4.0;
    pub const TREE_ROW_PADDING_H: f32 = 8.0;
    /// Status badge / pill — 20px tall, fully rounded, 8px horizontal padding.
    pub const BADGE_HEIGHT: f32 = 20.0;
    pub const BADGE_RADIUS: f32 = 9999.0;
    pub const BADGE_PADDING_H: f32 = 8.0;
    /// Cards, islands, and modals — 8px radius.
    pub const CARD_RADIUS: f32 = 8.0;
    pub const ISLAND_RADIUS: f32 = 8.0;
    /// Settings window and prompt dialog width limits.
    pub const MODAL_WIDTH: f32 = 400.0;
    pub const MODAL_MIN_WIDTH: f32 = 320.0;
    pub const DIALOG_MIN_WIDTH: f32 = 380.0;
    pub const DIALOG_MAX_WIDTH: f32 = 520.0;
    /// Line icons.
    pub const ICON_SMALL: f32 = 12.0;
    pub const ICON_MEDIUM: f32 = 16.0;
    pub const ICON_LARGE: f32 = 20.0;
    pub const ICON_STROKE: f32 = 0.5;
    /// Status indicator dot.
    pub const STATUS_DOT_SIZE: f32 = 8.0;
    /// Hairline borders and separators.
    pub const HAIRLINE: f32 = 1.0;
    /// Focus ring stroke and the gap between a control and its ring.
    pub const FOCUS_RING_WIDTH: f32 = 1.0;
    pub const FOCUS_RING_OFFSET: f32 = 1.0;
    /// Scrollbar.
    pub const SCROLLBAR_WIDTH: f32 = 8.0;
    /// Terminal viewport inner padding.
    pub const TERMINAL_PADDING: f32 = 12.0;
    /// Invisible grab area around the 1px split divider.
    pub const SPLIT_HANDLE_WIDTH: f32 = 8.0;
    /// Invisible grab area around the window border.
    pub const WINDOW_RESIZE_BORDER: f32 = 8.0;
    /// Initial window bounds.
    pub const WINDOW_DEFAULT_WIDTH: f32 = 1200.0;
    pub const WINDOW_DEFAULT_HEIGHT: f32 = 800.0;
    pub const WINDOW_MIN_WIDTH: f32 = 720.0;
    pub const WINDOW_MIN_HEIGHT: f32 = 480.0;
}

/// Panel geometry (DESIGN.md section 4.1).
pub mod panel {
    /// Project / tool window stripe — fixed 56px.
    pub const RAIL_WIDTH: f32 = 56.0;
    /// Project icon in the rail — 36x36px, rounded 8px.
    pub const RAIL_ICON_SIZE: f32 = 36.0;
    pub const RAIL_ICON_RADIUS: f32 = 8.0;
    /// Project navigator — default 240px, resizable 200px..=360px.
    pub const NAV_WIDTH: f32 = 240.0;
    pub const NAV_MIN: f32 = 200.0;
    pub const NAV_MAX: f32 = 360.0;
    /// Context inspector — default 260px, resizable 220px..=380px.
    pub const INSPECTOR_WIDTH: f32 = 260.0;
    pub const INSPECTOR_MIN: f32 = 220.0;
    pub const INSPECTOR_MAX: f32 = 380.0;
    /// Multi-pane workspace minimum width.
    pub const WORKSPACE_MIN: f32 = 480.0;
    /// Split divider width.
    pub const DIVIDER_WIDTH: f32 = 1.0;
    /// Canvas gutter around tool window islands.
    pub const ISLAND_GUTTER: f32 = 4.0;
}

/// Typography sizes (DESIGN.md section 3.2).
///
/// UI uses the proportional Inter family; terminals use JetBrains Mono.
pub mod text {
    /// Section title — 13px / weight 600.
    pub const SECTION_TITLE: f32 = 13.0;
    /// Body / nav / button — 12px / weight 500.
    pub const BODY: f32 = 12.0;
    /// Meta / badge / caption — 11px / weight 400.
    pub const META: f32 = 11.0;
    /// Small secondary text — 10px / weight 400.
    pub const SMALL: f32 = 10.0;
    /// Terminal output — 13px monospace.
    pub const TERMINAL: f32 = 13.0;
}

/// JetBrains New UI Dark palette (DESIGN.md section 3.1).
///
/// Hex values are stored as RGB triples and converted to `Color32` at use
/// time through [`to_color32`].
pub mod color {
    use super::Rgb;
    /// Main window canvas, editor/workspace, toolbar, rail, status bar.
    pub const BG_BASE: Rgb = [0x1E, 0x1F, 0x22];
    /// Tool window islands, modals, inputs on the canvas.
    pub const BG_PANEL: Rgb = [0x2B, 0x2D, 0x30];
    /// Row, button, and tab hover state.
    pub const BG_HOVER: Rgb = [0x39, 0x3B, 0x40];
    /// Selected rows, active tab, selected tool window icon.
    pub const BG_SELECTED: Rgb = [0x2E, 0x43, 0x6E];
    /// Pressed button and row state.
    pub const BG_PRESSED: Rgb = [0x43, 0x45, 0x4A];
    /// 1px panel outlines, input borders, and dividers.
    pub const BORDER_SUBTLE: Rgb = [0x39, 0x3B, 0x40];
    /// Primary action, focus ring, and active indicator.
    pub const ACCENT_BLUE: Rgb = [0x35, 0x74, 0xF0];
    /// 1px focus ring and active control outline.
    pub const BORDER_FOCUS: Rgb = ACCENT_BLUE;
    /// Primary text and active labels.
    pub const TEXT_PRIMARY: Rgb = [0xDF, 0xE1, 0xE5];
    /// Inactive tabs and secondary labels.
    pub const TEXT_SECONDARY: Rgb = [0xB4, 0xB8, 0xBF];
    /// Metadata, section captions, placeholders.
    pub const TEXT_MUTED: Rgb = [0x86, 0x8A, 0x91];
    /// SSH status, online nodes, active tunnels.
    pub const ACCENT_SSH: Rgb = [0x22, 0xC5, 0x5E];
    /// Kubernetes context, cluster/pod status.
    pub const ACCENT_K8S: Rgb = [0x38, 0xBD, 0xF8];
    /// File transfers, SFTP endpoints.
    pub const ACCENT_SFTP: Rgb = [0xA8, 0x55, 0xF7];
    /// Pending states, warnings, high latency.
    pub const ACCENT_WARN: Rgb = [0xF5, 0x9E, 0x0B];
    /// Errors, failed states, destructive actions.
    pub const ACCENT_ALERT: Rgb = [0xEF, 0x44, 0x44];
}

/// JetBrains New UI Light palette (mirrors the dark palette in light tones).
pub mod light_color {
    use super::Rgb;
    /// Main window canvas, editor/workspace, toolbar, rail, status bar.
    pub const BG_BASE: Rgb = [0xF5, 0xF5, 0xF5];
    /// Tool window islands, modals, inputs on the canvas.
    pub const BG_PANEL: Rgb = [0xEE, 0xEE, 0xEE];
    /// Row, button, and tab hover state.
    pub const BG_HOVER: Rgb = [0xE5, 0xE5, 0xE5];
    /// Selected rows, active tab, selected tool window icon.
    pub const BG_SELECTED: Rgb = [0xBB, 0xDE, 0xFB];
    /// Pressed button and row state.
    pub const BG_PRESSED: Rgb = [0xD0, 0xD0, 0xD0];
    /// 1px panel outlines, input borders, and dividers.
    pub const BORDER_SUBTLE: Rgb = [0xCF, 0xCF, 0xCF];
    /// Primary action, focus ring, and active indicator.
    pub const ACCENT_BLUE: Rgb = [0x35, 0x74, 0xF0];
    /// 1px focus ring and active control outline.
    pub const BORDER_FOCUS: Rgb = ACCENT_BLUE;
    /// Primary text and active labels.
    pub const TEXT_PRIMARY: Rgb = [0x1F, 0x1F, 0x1F];
    /// Inactive tabs and secondary labels.
    pub const TEXT_SECONDARY: Rgb = [0x66, 0x66, 0x66];
    /// Metadata, section captions, placeholders.
    pub const TEXT_MUTED: Rgb = [0x99, 0x99, 0x99];
    /// SSH status, online nodes, active tunnels.
    pub const ACCENT_SSH: Rgb = [0x22, 0xC5, 0x5E];
    /// Kubernetes context, cluster/pod status.
    pub const ACCENT_K8S: Rgb = [0x38, 0xBD, 0xF8];
    /// File transfers, SFTP endpoints.
    pub const ACCENT_SFTP: Rgb = [0xA8, 0x55, 0xF7];
    /// Pending states, warnings, high latency.
    pub const ACCENT_WARN: Rgb = [0xF5, 0x9E, 0x0B];
    /// Errors, failed states, destructive actions.
    pub const ACCENT_ALERT: Rgb = [0xEF, 0x44, 0x44];
}

/// Convert an RGB triple to an egui `Color32`.
pub fn to_color32(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// Margin with the same rounded value on every side.
pub(crate) fn margin_all(value: f32) -> eframe::egui::Margin {
    eframe::egui::Margin::same(value.round() as i8)
}

/// Margin with the same rounded horizontal and vertical values.
pub(crate) fn margin_xy(x: f32, y: f32) -> eframe::egui::Margin {
    eframe::egui::Margin::symmetric(x.round() as i8, y.round() as i8)
}

/// Linearly interpolate between two RGB triples by `amount`, clamped to
/// `[0, 1]`. Each channel is rounded independently.
pub fn mix_rgb(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let amount = amount.clamp(0.0, 1.0);
    let blend = |start: u8, end: u8| -> u8 {
        (f32::from(start) + (f32::from(end) - f32::from(start)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        blend(from[0], to[0]),
        blend(from[1], to[1]),
        blend(from[2], to[2]),
    ]
}

/// Relative luminance of an RGB triple (Rec. 709), used to decide dark vs
/// light text on a background.
pub fn luminance(rgb: Rgb) -> f32 {
    0.299 * f32::from(rgb[0]) + 0.587 * f32::from(rgb[1]) + 0.114 * f32::from(rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_tokens_are_multiples_of_the_base_grid() {
        for value in [
            space::ONE,
            space::TWO,
            space::THREE,
            space::FOUR,
            space::SIX,
        ] {
            assert_eq!(value % GRID, 0.0, "{value} is not on the 4px grid");
        }
    }

    #[test]
    fn component_heights_and_paddings_are_multiples_of_the_base_grid() {
        for value in [
            dim::TOOLBAR_HEIGHT,
            dim::TAB_BAR_HEIGHT,
            dim::TAB_BAR_PADDING_H,
            dim::TAB_HEIGHT,
            dim::TAB_PADDING_H,
            dim::TOOL_WINDOW_HEADER_HEIGHT,
            dim::TOOL_WINDOW_ACTION_SIZE,
            dim::PANE_HEADER_HEIGHT,
            dim::STATUS_BAR_HEIGHT,
            dim::BUTTON_HEIGHT,
            dim::BUTTON_PADDING_H,
            dim::COMPACT_BUTTON_HEIGHT,
            dim::TAB_CLOSE_SIZE,
            dim::TEXT_INPUT_HEIGHT,
            dim::TEXT_INPUT_PADDING_H,
            dim::TREE_ROW_HEIGHT,
            dim::TREE_ROW_PADDING_H,
            dim::BADGE_HEIGHT,
            dim::BADGE_PADDING_H,
            dim::ICON_SMALL,
            dim::ICON_MEDIUM,
            dim::ICON_LARGE,
            dim::STATUS_DOT_SIZE,
            dim::SCROLLBAR_WIDTH,
            dim::TERMINAL_PADDING,
            dim::SPLIT_HANDLE_WIDTH,
            dim::WINDOW_RESIZE_BORDER,
            dim::WINDOW_DEFAULT_WIDTH,
            dim::WINDOW_DEFAULT_HEIGHT,
            dim::WINDOW_MIN_WIDTH,
            dim::WINDOW_MIN_HEIGHT,
            panel::ISLAND_GUTTER,
        ] {
            assert_eq!(value % GRID, 0.0, "{value} is not on the 4px grid");
        }
        // The split divider is a 1px hairline, not a grid-spaced dimension.
        assert_eq!(panel::DIVIDER_WIDTH, dim::HAIRLINE);
    }

    #[test]
    fn design_colors_are_valid_rgb() {
        for rgb in [
            color::BG_BASE,
            color::BG_PANEL,
            color::BG_HOVER,
            color::BG_SELECTED,
            color::BG_PRESSED,
            color::BORDER_SUBTLE,
            color::BORDER_FOCUS,
            color::TEXT_PRIMARY,
            color::TEXT_SECONDARY,
            color::TEXT_MUTED,
            color::ACCENT_BLUE,
            color::ACCENT_SSH,
            color::ACCENT_K8S,
            color::ACCENT_SFTP,
            color::ACCENT_WARN,
            color::ACCENT_ALERT,
        ] {
            assert_eq!(to_color32(rgb).r(), rgb[0]);
            assert_eq!(to_color32(rgb).g(), rgb[1]);
            assert_eq!(to_color32(rgb).b(), rgb[2]);
        }
    }

    #[test]
    fn mix_rgb_clamps_and_interpolates() {
        assert_eq!(mix_rgb([0, 0, 0], [255, 255, 255], 0.0), [0, 0, 0]);
        assert_eq!(mix_rgb([0, 0, 0], [255, 255, 255], 1.0), [255, 255, 255]);
        assert_eq!(mix_rgb([0, 0, 0], [100, 100, 100], 0.5), [50, 50, 50]);
        assert_eq!(mix_rgb([0, 0, 0], [10, 10, 10], 2.0), [10, 10, 10]);
        assert_eq!(mix_rgb([255, 255, 255], [0, 0, 0], -1.0), [255, 255, 255]);
    }

    #[test]
    fn to_color32_preserves_channels() {
        assert_eq!(
            to_color32(color::BG_BASE),
            Color32::from_rgb(0x1E, 0x1F, 0x22)
        );
        assert_eq!(
            to_color32(color::ACCENT_BLUE),
            Color32::from_rgb(0x35, 0x74, 0xF0)
        );
        assert_eq!(
            to_color32(color::BG_PANEL),
            Color32::from_rgb(0x2B, 0x2D, 0x30)
        );
        assert_eq!(
            to_color32(color::BG_SELECTED),
            Color32::from_rgb(0x2E, 0x43, 0x6E)
        );
    }

    #[test]
    fn margin_helpers_round_to_whole_pixels() {
        assert_eq!(margin_all(8.0), eframe::egui::Margin::same(8));
        assert_eq!(margin_xy(12.0, 4.0), eframe::egui::Margin::symmetric(12, 4));
    }
}
