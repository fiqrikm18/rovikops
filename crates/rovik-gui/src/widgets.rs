//! Shared JetBrains New UI (Islands) styled components.
//!
//! Buttons, icon buttons, inputs, tabs, badges, captions, and island frames
//! are painted here so chrome modules stay declarative and every state uses
//! the tokens from [`crate::design`].

mod buttons;
mod inputs;
mod surfaces;
mod tabs;

pub(crate) use buttons::{ButtonKind, IconButton, button, button_size};
pub(crate) use inputs::{text_input, text_input_password};
pub(crate) use surfaces::{
    EmptyState, badge, dialog_frame, empty_state, hairline, island_frame, modal_frame, paint_dot,
    paint_focus_ring, section_caption, tool_window_header,
};
pub(crate) use tabs::tab_pill;
