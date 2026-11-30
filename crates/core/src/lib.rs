//! Domain types, pure logic and the UI/backend contract shared by every
//! Gmail Native crate. No I/O lives here.

pub mod address;
pub mod address_list;
pub mod backend;
pub mod scope;
pub mod search;
pub mod send_as;
pub mod settings;
pub mod shortcuts;
pub mod sound;
pub mod theme;
pub mod types;
pub mod view;

pub mod translate;
pub mod reply;
pub mod undo;
pub mod attachment_limits;
pub mod forward;
pub mod mailto;
pub mod html;
pub mod quoted_text;
pub mod filters;
pub mod label_colors;
pub mod notify_gate;
pub mod vacation;
pub mod changelog;
pub mod hash_color;
pub mod label_color;
pub mod label_color_names;
pub mod unread_badge;
pub mod attachment_label;
pub mod format_size;
pub mod preview_kind;
pub mod undo_send;
pub mod loading_state;
pub mod drop_targets;
pub mod merge_suggestions;
pub mod signature_link;
pub mod label_drag;
pub mod selection;
pub mod search_query;
pub mod date_groups;
pub mod snooze_presets;
pub mod context_menu;
pub mod move_to;
pub mod thread_menu;
pub mod label_menu;
pub mod folder_chip;
pub mod refresh_kind;
pub mod reconnect_state;
pub mod print_document;
pub mod shortcut_engine;

pub use backend::{BackendEvent, MailBackend};
pub use types::*;
