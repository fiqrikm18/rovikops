//! Semantic icon mapping over the bundled Lucide icon font.
//!
//! Views ask for a [`Glyph`] role instead of a raw character, so every icon
//! comes from a real icon font (never an emoji or Unicode symbol) and can be
//! resized and tinted like text. The bundled font bytes are registered once
//! in `main` via [`iced_fonts::LUCIDE_FONT_BYTES`].

use iced::Color;
use iced::widget::Text;
use iced_fonts::lucide;

/// Semantic icon roles used across the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// Add or create.
    Plus,
    /// Close, dismiss, or remove a pane/tab.
    Close,
    /// Expand a section or drawer.
    ChevronDown,
    /// Collapse a section or drawer.
    ChevronUp,
    /// Navigate forward or into a section.
    ChevronRight,
    /// Previous item in a list.
    ArrowUp,
    /// Next item in a list.
    ArrowDown,
    /// A terminal or SSH shell.
    Terminal,
    /// A creation action that opens a new tab.
    SquarePlus,
    /// A server or saved connection.
    Server,
    /// Command palette shortcut trigger.
    Command,
    /// Search or filter.
    Search,
    /// Edit a saved connection.
    Edit,
    /// Delete a saved connection.
    Trash,
    /// Clear the jobs log.
    Clear,
    /// Split a pane side by side.
    SplitRight,
    /// Split a pane top and bottom.
    SplitBottom,
    /// Zoom a pane.
    Maximize,
    /// Restore a zoomed pane.
    Restore,
    /// Toggle the jobs drawer.
    PanelBottom,
    /// An open terminal connection.
    Connected,
    /// A connection handshake in progress.
    Connecting,
    /// An empty pane or disconnected target.
    Disconnected,
    /// A failed connection or operation.
    Failed,
    /// A completed operation.
    Success,
    /// Informational job entry.
    Info,
    /// Compact status ring used as a connection or environment indicator.
    Dot,
    /// Move the active tab to a new native window.
    Window,
    /// Locked or password-protected item.
    Lock,
    /// Project or file group.
    Folder,
    /// Database connection type.
    Database,
    /// Container connection type.
    Container,
    /// Kubernetes or cluster connection type.
    Boxes,
    /// Workflow connection type.
    Workflow,
    /// Retry or refresh.
    Refresh,
    /// Credential or password prompt.
    Key,
    /// Layer group for project context.
    Layers,
}

impl Glyph {
    /// The Lucide icon widget for this role, at the default text size.
    fn text<'a>(self) -> Text<'a> {
        match self {
            Self::Plus => lucide::plus(),
            Self::Close => lucide::x(),
            Self::ChevronDown => lucide::chevron_down(),
            Self::ChevronUp => lucide::chevron_up(),
            Self::ChevronRight => lucide::chevron_right(),
            Self::ArrowUp => lucide::arrow_up(),
            Self::ArrowDown => lucide::arrow_down(),
            Self::Terminal => lucide::terminal(),
            Self::SquarePlus => lucide::square_plus(),
            Self::Server => lucide::server(),
            Self::Command => lucide::command(),
            Self::Search => lucide::search(),
            Self::Edit => lucide::pencil(),
            Self::Trash => lucide::trash(),
            Self::Clear => lucide::eraser(),
            Self::SplitRight => lucide::columns_two(),
            Self::SplitBottom => lucide::rows_two(),
            Self::Maximize => lucide::maximize(),
            Self::Restore => lucide::minimize(),
            Self::PanelBottom => lucide::panel_bottom(),
            Self::Connected => lucide::plug(),
            Self::Connecting => lucide::loader_circle(),
            Self::Disconnected => lucide::unplug(),
            Self::Failed => lucide::circle_alert(),
            Self::Success => lucide::circle_check(),
            Self::Info => lucide::info(),
            Self::Dot => lucide::circle_small(),
            Self::Window => lucide::external_link(),
            Self::Lock => lucide::lock(),
            Self::Folder => lucide::folder(),
            Self::Database => lucide::database(),
            Self::Container => lucide::container(),
            Self::Boxes => lucide::boxes(),
            Self::Workflow => lucide::workflow(),
            Self::Refresh => lucide::refresh_cw(),
            Self::Key => lucide::key(),
            Self::Layers => lucide::layers(),
        }
    }
}

/// Render an icon in the inherited text colour, so a button's hover, pressed,
/// and disabled styles tint it automatically.
pub fn raw<'a>(glyph: Glyph, size: f32) -> Text<'a> {
    glyph.text().size(size)
}

/// Render an icon with an explicit colour for standalone status indicators.
pub fn icon<'a>(glyph: Glyph, size: f32, color: Color) -> Text<'a> {
    raw(glyph, size).color(color)
}
