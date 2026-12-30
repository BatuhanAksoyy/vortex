//! The agent chat panel: transcript, permission prompts and the composer.

mod agent_setup;
mod agent_state;
pub mod alert;
mod assets;
mod attachment;
mod backends;
mod browser_step;
mod chat_view;
mod clock;
mod code_block;
pub mod contrast;
mod decided;
mod drafts;
mod edit_diff;
mod entry_view;
mod escape_codes;
mod failure;
mod hook_list;
mod kept_notes;
mod last_models;
mod literal;
mod look;
mod mention;
mod permission_prompt;
mod pictures;
mod plan_limits;
mod processes;
mod prompt_cache;
mod question_form;
mod question_prompt;
pub mod scale;
mod skill_menu;
mod slash;
mod spent;
mod spinner;
mod subagent_view;
mod tool_format;
mod transcript;
mod usage_share;

pub use agent_setup::{AgentSetup, Setup, is_not_found as is_not_installed};
pub use assets::Assets;
pub use attachment::{Attachment, Quote, extent};
pub use backends::{Backends, title as agent_title};
pub use chat_view::{
    COMPACT_BELOW, ChatEvent, ChatView, Reading, Stored,
    accounts_state::SignIn,
    asking::Question,
    pasted::PasteAsText,
    remote::{Facts, Standing},
    remote_accounts::{RemoteAccount, RemoteHarnessAccounts},
    remote_agents::RemoteAgent,
    remote_ask::{Ask, RemoteAnswer},
    remote_controls::{
        RemoteChoice, RemoteControls, RemoteHarness, RemoteModel, RemoteQuestion, harnesses,
    },
    remote_meters::RemoteMeter,
    remote_rows::{Row, RowKind, RowStatus},
    scroll::{GoToEnd, GoToStart, NextMessage, PageDown, PageUp, PreviousMessage},
};
pub use drafts::Drafts;
pub use entry_view::links::{FileLink, LinkTarget, decoded, link_target};
pub use last_models::LastModels;
pub use look::{ChatLook, HARNESS_COLORS, Item as ChatItem, Spot as ChatSpot, UsageShown};
pub use permission_prompt::allows as rule_allows;
pub use processes::{
    AgentProcesses, ProcessMeter, ProcessMeterEvent, Processes, ProcessesDialog,
    ProcessesDialogEvent, RemoteProcess, format_cpu, format_memory,
};
pub use spinner::Brand;
pub use transcript::Status;
