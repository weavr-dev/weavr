//! Test double for an AI tool's command line (adapter-1 tests). Copied under a provider's
//! program name (`claude.exe`, `agy.exe`, `opencode.exe`): without `-p`/`run`/`exec` it waits
//! like an interactive agent; with them it prints that provider's JSON answer. No model runs.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(log) = std::env::var_os("FAKE_PROVIDER_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
    {
        // Arguments joined by U+001F, each call ended by U+001E (prompts span lines).
        let _ = write!(file, "{}\u{1e}", args.join("\u{1f}"));
    }
    let name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let asks = args.iter().any(|a| a == "-p" || a == "run" || a == "exec");
    if !asks {
        // `--fake-screen <text>` draws an agent's screen (lines split at `|`) for state tests.
        if let Some(screen) = args
            .iter()
            .position(|a| a == "--fake-screen")
            .and_then(|i| args.get(i + 1))
        {
            let mut out = std::io::stdout();
            for line in screen.split('|') {
                let _ = writeln!(out, "{line}");
            }
            let _ = out.flush();
        }
        // `--fake-stages <a> <b> …`: a screen every three seconds; the last one stays. `~` is
        // a space, so that the typed command itself does not look like an agent's screen.
        if let Some(i) = args.iter().position(|a| a == "--fake-stages") {
            for screen in &args[i + 1..] {
                let mut out = std::io::stdout();
                let _ = write!(
                    out,
                    "\x1b[2J\x1b[H{}",
                    screen.replace('|', "\r\n").replace('~', " ")
                );
                let _ = out.flush();
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    let prompt = args
        .iter()
        .position(|a| a == "-p" || a == "run")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_default();
    let question = prompt.lines().last().unwrap_or_default();
    // A question the "model" is still working on, for tests that interrupt it.
    if question.contains("[slow]") {
        std::thread::sleep(std::time::Duration::from_secs(120));
    }
    // A question whose work is seen in steps, as Claude Code streams them.
    if question.contains("[stages]") {
        for kind in ["thinking", "tool_use", "text"] {
            let block =
                serde_json::json!({"type": "content_block_start", "content_block": {"type": kind}});
            println!(
                "{}",
                serde_json::json!({"type": "stream_event", "event": block})
            );
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
    }
    let text = format!("FAKE ANSWER: {question}");
    let out = if name.starts_with("claude") {
        serde_json::json!({"type": "result", "is_error": false, "result": text, "session_id": "fork-1"})
    } else if name.starts_with("agy") {
        serde_json::json!({"conversation_id": "c-1", "status": "SUCCESS", "response": text})
    } else {
        serde_json::json!({"type": "error", "error": {"message": "fake provider cannot answer"}})
    };
    println!("{out}");
}
