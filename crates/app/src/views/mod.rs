//! Rendering of the shell: `root` composes the layout and the `impl Render for MailApp`; `rail`,
//! `header`, `sidebar`, `thread_list` (toolbar, rows, drafts/snoozed panels) and `toasts` render the
//! individual regions as `impl MailApp` methods; `widgets` holds the shared building blocks.

mod header;
mod rail;
mod root;
mod sidebar;
mod thread_list;
mod toasts;
pub mod widgets;
