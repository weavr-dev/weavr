//! Agent adapters (`adapter-1`): which AI tool runs in a session, what its adapter can do, and
//! read-only questions to it. The adapter never imitates what a provider cannot do (D-1).

mod ask;
mod background;
mod conversation;
mod features;
mod in_shell;
mod live;
mod opencode;
mod procs;
mod program;
mod record;
mod resume;
mod tasks;
mod template;
mod trial;

pub use ask::{Answer, AskError, Question, ask, command_for, parse_output, version_was_tried};
pub use background::Background;
pub use conversation::{claude_conversation, claude_project_dir, conversation_from_args};
pub use features::{Refusal, can_answer, support};
pub use in_shell::in_shell;
pub use live::{Asked, frame, paste};
pub use procs::{ProcInfo, find_agent, find_program, process_table};
pub use record::{Record, Turn};
pub use resume::{Known, afresh, continues, continuing, named_conversation, naming};
pub use tasks::{ClaudeOpen, ClaudeTasks, claude_open, claude_open_since};
pub use template::{Input, Template, Templates};
pub use weavr_types::{
    ANSWERING_ENV, AnswerSource, Child, Feature, Kind, Provider, Stage, Support, claude_dir,
};
