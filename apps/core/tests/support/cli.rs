//! The command that these tests drive the service with. It is a program of another repository
//! (ADR-0014): `WEAVR_TEST_CLI` names it, and without that the one built beside the service is
//! taken (`cargo build -p weavr-cli`).

use std::path::Path;
use std::sync::OnceLock;

/// The service under test.
pub const CORE: &str = env!("CARGO_BIN_EXE_weavr-core");

/// The path of `weavr`.
pub fn cli() -> &'static str {
    static CLI: OnceLock<String> = OnceLock::new();
    CLI.get_or_init(|| {
        let exe = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let built = Path::new(CORE).with_file_name(exe("weavr"));
        let named = std::env::var("WEAVR_TEST_CLI").ok();
        let named = named.filter(|v| !v.is_empty());
        let cli = named.unwrap_or_else(|| built.display().to_string());
        assert!(
            Path::new(&cli).is_file(),
            "there is no {cli}: build it, or name one with WEAVR_TEST_CLI"
        );
        // It starts the service that lies beside it before any other.
        let beside = Path::new(&cli).with_file_name(exe("weavr-core"));
        assert!(
            !beside.exists() || beside.canonicalize().unwrap() == real(CORE),
            "{} would be tested instead of {CORE}",
            beside.display()
        );
        cli
    })
}

fn real(path: &str) -> std::path::PathBuf {
    Path::new(path).canonicalize().unwrap()
}
