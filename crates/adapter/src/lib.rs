//! Agent adapters (`adapter-1`): which AI tool runs in a session, what its adapter can do, and
//! read-only questions to it. The adapter never imitates what a provider cannot do (D-1).

mod ask;
mod background;
mod conversation;
mod features;
mod live;
mod procs;
mod provider;
mod record;
mod tasks;
mod template;

pub use ask::{
    ANSWERING_ENV, Answer, AnswerSource, AskError, Question, ask, command_for, parse_output,
};
pub use background::{Background, Child, Kind};
pub use conversation::{
    claude_conversation, claude_dir, claude_project_dir, conversation_from_args,
};
pub use features::{Feature, Refusal, Support, can_answer, support};
pub use live::{Asked, frame, paste};
pub use procs::{ProcInfo, find_agent, find_program, process_table};
pub use provider::Provider;
pub use record::{Record, Turn};
pub use tasks::ClaudeTasks;
pub use template::{Stage, Template, Templates};
