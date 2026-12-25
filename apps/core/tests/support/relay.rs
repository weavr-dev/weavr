//! The relay the tests of two sides speak to. It is a program of its own and not part of this
//! repository (ADR-0014): `WEAVR_TEST_RELAY` names it, `WEAVR_TEST_DATABASE_URL` a PostgreSQL
//! on which the tests may create databases. Without them such a test prints one line that starts
//! with `SKIPPED:` and passes; with `WEAVR_TEST_RELAY_REQUIRED=1` it fails instead.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// How long a relay may take to prepare its database and to listen.
const READY_WITHIN: Duration = Duration::from_secs(60);

/// A relay with development login on a fresh database.
pub async fn fresh() -> Option<String> {
    fresh_with(&[]).await
}

/// The same with settings of its own.
pub async fn fresh_with(settings: &'static [(&str, &str)]) -> Option<String> {
    let (program, admin) = (
        setting("WEAVR_TEST_RELAY")?,
        setting("WEAVR_TEST_DATABASE_URL")?,
    );
    let database = fresh_database(&admin).await;
    let address = tokio::task::spawn_blocking(move || start(&program, &database, settings));
    Some(format!("http://{}", address.await.unwrap()))
}

fn setting(name: &str) -> Option<String> {
    let value = std::env::var(name).ok().filter(|v| !v.is_empty());
    if value.is_none() {
        let required = std::env::var("WEAVR_TEST_RELAY_REQUIRED").as_deref() == Ok("1");
        assert!(
            !required,
            "{name} is not set, and this run requires the relay"
        );
        super::skipped(&format!("{name} is not set"));
    }
    value
}

async fn fresh_database(admin: &str) -> String {
    let mut name = [0u8; 6];
    getrandom::fill(&mut name).unwrap();
    let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("weavr_ct_{name}");
    let (client, conn) = tokio_postgres::connect(admin, tokio_postgres::NoTls)
        .await
        .unwrap();
    tokio::spawn(conn);
    let create = format!("CREATE DATABASE {name}");
    client.batch_execute(&create).await.unwrap();
    let (server, _) = admin.rsplit_once('/').unwrap();
    format!("{server}/{name}")
}

/// Starts the relay and gives its address. It ends when its input closes, and that happens at
/// the latest when this test program ends, however it does.
#[allow(clippy::zombie_processes)]
fn start(program: &str, database: &str, settings: &[(&str, &str)]) -> String {
    let mut relay = Command::new(program)
        .env("WEAVR_RELAY_FOR_TESTS", "1")
        .env("WEAVR_RELAY_LISTEN", "127.0.0.1:0")
        .env("WEAVR_DATABASE_URL", database)
        .env("WEAVR_PUBLIC_URL", "http://localhost")
        .env("WEAVR_DEV_LOGIN", "1")
        .env("WEAVR_GITHUB_WEB", "http://127.0.0.1:9")
        .env("WEAVR_GITHUB_API", "http://127.0.0.1:9")
        .env("NO_COLOR", "1")
        .envs(settings.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("WEAVR_TEST_RELAY: {program}: {e}"));
    // Never closed by this program.
    std::mem::forget(relay.stdin.take());
    let said = BufReader::new(relay.stdout.take().unwrap());
    let (tell, address) = mpsc::channel();
    // Goes on reading, so that the relay can go on writing.
    std::thread::spawn(move || {
        for line in said.lines().map_while(Result::ok) {
            if line.contains("listening")
                && let Some((_, address)) = line.split_once("addr=")
            {
                let _ = tell.send(address.trim().to_owned());
            }
        }
    });
    let address = address.recv_timeout(READY_WITHIN);
    address.unwrap_or_else(|_| {
        let _ = relay.kill();
        panic!("the relay of WEAVR_TEST_RELAY does not listen")
    })
}
