//! Agent adapters (`adapter-1`): which AI tool runs in a session, what its adapter can do, and
//! read-only questions to it. The adapter never imitates what a provider cannot do (D-1).

mod acp;
mod artifacts;
mod ask;
mod background;
mod chat;
mod command_line;
mod conversation;
mod entries;
mod features;
mod going_on;
mod in_shell;
mod live;
mod marks;
mod procs;
mod program;
mod record;
mod shell;
mod shell_command;
mod start;
mod template;
mod tokens;
mod tools;
mod usage;
mod versions;
mod work;

pub use artifacts::{Published, Publishes, publishes};
pub use ask::{Answer, AskError, Question, ask, command_for, parse_output};
pub use background::Background;
pub use chat::{Asking, ChatLine, Heard, Latest, Open, Seen, Speaks, on_screen, speaks};
pub use conversation::conversation_from_args;
pub use entries::{Choices, choices, gives_all, looks_like_a_key, options_for};
pub use features::{Refusal, can_answer, support, support_here};
pub use going_on::{AtRest, afresh, continues, continuing, named_conversation, open_at_rest};
pub use in_shell::in_shell;
pub use live::{Asked, frame, paste};
pub use marks::in_marks;
pub use procs::{
    ProcInfo, find_agent, find_program, front_program, process_table, program_and_args,
};
pub use program::look_on;
pub use record::{Record, Turn};
pub use shell::{is_plain_shell, runs_in_shell, waits_for_commands};
pub use shell_command::{ShellCommand, is_command_name, shell_command};
pub use start::{NewAgent, NoStart, start, start_from, without_task};
pub use template::{Broken, Fitting, Input, Reading, Template, Templates, built_in};
pub use tokens::{Counts, Lines, Used, counts};
pub use tools::claude::{
    CLASSIC_SCREEN, ClaudeOpen, Known, STATUS_LINE_FILE, TELLS_BY_ITSELF, claude_open_since,
    claude_project_dir, has_status_line, limits_told, naming, settings_folder,
    status_line_settings, with_status_line,
};
pub use tools::codex::{from_a_list, on_the_normal_screen};
pub use tools::{Conversations, Recorded, Tasks, conversations, tasks, tasks_with};
pub use usage::{NoUsage, is_installed, says_usage, usage};
pub use versions::{Installed, versions};
pub use weavr_types::{
    ANSWERING_ENV, AnswerSource, Child, Feature, Kind, Provider, Stage, Support, Work, claude_dir,
    claude_dir_of,
};
pub use work::plain_text;
