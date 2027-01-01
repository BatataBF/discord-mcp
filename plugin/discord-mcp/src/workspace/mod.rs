mod autocomplete;
mod chat_ops;
mod chat_view;
mod commands;
mod events;
mod history;
mod markdown;
mod poll;
mod render;
mod shell;
mod state;
mod summary_view;
mod task_view;

pub(crate) use events::handle_ui_event;
pub(crate) use poll::poll_workspace_tick;
pub(crate) use render::render_workspace;
pub(crate) use shell::{
   on_user_update, open_summary_in_workspace, refresh_profile, toggle_or_open_workspace,
};
pub(crate) use state::{
   has_active_tasks, is_open, notify_digest_updated, notify_message_task_updated,
   on_runtime_capabilities_changed, reading_summary, refresh_digest_tick, visible_digest,
   ChatActionStatus, ChatTurn, MSG_TASKS,
};

use autocomplete::*;
use chat_ops::*;
use chat_view::*;
use commands::*;
use history::*;
use markdown::*;
use poll::{clear_active_chat, load_recent_messages_for_picker, switch_chat_scope_async};
use render::{can_submit, context_control, send_control, update_composer_chrome, update_status};
use shell::{active_channel_blocked, attachment_actions};
use state::*;
use summary_view::*;
use task_view::*;

const DOCK_AT: (f32, f32) = (-1.0, 0.0);
const FLOAT_AT: (f32, f32) = (120.0, 56.0);
const WIDTH_DOCK_DEFAULT: f32 = 440.0;
const WIDTH_FLOAT_DEFAULT: f32 = 560.0;


#[cfg(test)]
mod sidebar_tests;
