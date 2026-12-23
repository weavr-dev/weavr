//! The conversation a tool was started with, read from its command line.

/// Options that name a conversation on a provider's command line.
const CONVERSATION_OPTIONS: [&str; 6] = [
    "--resume",
    "-r",
    "--session-id",
    "--conversation",
    "-s",
    "--session",
];

/// A conversation id given on the provider's command line (`--resume <id>`, `-r <id>`,
/// `--session-id <id>`, `--conversation <id>`, `-s <id>`).
pub fn conversation_from_args(command_line: &str) -> Option<String> {
    let words: Vec<&str> = command_line.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        for option in CONVERSATION_OPTIONS {
            if let Some(value) = word
                .strip_prefix(option)
                .and_then(|rest| rest.strip_prefix('='))
            {
                return (!value.is_empty()).then(|| value.trim_matches('"').to_owned());
            }
            if *word == option {
                return words
                    .get(i + 1)
                    .filter(|next| !next.starts_with('-'))
                    .map(|next| next.trim_matches('"').to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn conversation_ids_on_command_lines() {
        assert_eq!(
            conversation_from_args("claude --resume abc-1 --x").as_deref(),
            Some("abc-1")
        );
        assert_eq!(
            conversation_from_args("claude.exe -r abc-2").as_deref(),
            Some("abc-2")
        );
        assert_eq!(
            conversation_from_args("\"C:\\a b\\claude.exe\" --session-id=abc-3").as_deref(),
            Some("abc-3")
        );
        assert_eq!(
            conversation_from_args("agy --conversation c-4").as_deref(),
            Some("c-4")
        );
        assert_eq!(
            conversation_from_args("opencode -s ses_5").as_deref(),
            Some("ses_5")
        );
        assert_eq!(conversation_from_args("claude"), None);
        assert_eq!(conversation_from_args("claude --resume"), None);
    }
}
