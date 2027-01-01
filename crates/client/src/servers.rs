//! The service of another computer over the person's own `ssh` (`session-21`): one program carries
//! every connection to it. On the other side `weavr relay-stdio` joins them to the service there.
//!
//! What goes between the two: after [`MARK`] pieces of a kind, the number of a connection and a length,
//! all numbers with the highest byte first, and so many bytes. What a login shell prints stands before
//! the mark and is passed over.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, watch};

use weavr_types::{SessionId, Stage};

use crate::connection::{ConnectError, Connection, Stream, greet_over_ssh, welcomed};
use crate::messages::Response;
use crate::paths::StatePaths;
use crate::{connect_or_start, send_control};

/// A service that knows what came over `ssh` (H-7). An earlier one would take it for a person.
const KNOWS: u32 = 35;

const MARK: &[u8] = b"\nweavr-relay/1\n";
/// So much may stand before the mark.
const MOST_BEFORE: usize = 256 * 1024;
const LARGEST: usize = 32 * 1024;
/// What one connection holds while nobody reads it.
const HELD: usize = 256 * 1024;
const PIECES: usize = 32;
/// At the same time, so that a mistake does not fill the other computer.
const MOST_CONNECTIONS: usize = 200;
const BEGINS: Duration = Duration::from_secs(40);
const LONGEST_NAME: usize = 255;
/// What `ssh` said is kept in memory only, to tell why it ended.
const MOST_SAID: u64 = 16 * 1024;

const OPEN: u8 = 0;
const DATA: u8 = 1;
const CLOSE: u8 = 2;

struct Piece {
    kind: u8,
    of: u32,
    bytes: Vec<u8>,
}

async fn write_piece(to: &mut (impl AsyncWrite + Unpin), piece: &Piece) -> io::Result<()> {
    let length = u32::try_from(piece.bytes.len()).map_err(io::Error::other)?;
    let mut all = Vec::with_capacity(9 + piece.bytes.len());
    all.push(piece.kind);
    all.extend(piece.of.to_be_bytes());
    all.extend(length.to_be_bytes());
    all.extend(&piece.bytes);
    to.write_all(&all).await?;
    to.flush().await
}

async fn read_piece(from: &mut (impl AsyncRead + Unpin)) -> io::Result<Piece> {
    let kind = from.read_u8().await?;
    let of = from.read_u32().await?;
    let length = from.read_u32().await? as usize;
    if kind > CLOSE || length > LARGEST {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a piece"));
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes).await?;
    Ok(Piece { kind, of, bytes })
}

/// Whether the mark came, within what may stand before it.
async fn find_mark(from: &mut (impl AsyncRead + Unpin)) -> io::Result<()> {
    // The first line has nothing before it where no shell printed anything.
    let mut last: Vec<u8> = vec![b'\n'];
    for _ in 0..MOST_BEFORE {
        last.push(from.read_u8().await?);
        if last.ends_with(MARK) {
            return Ok(());
        }
        if last.len() > MARK.len() {
            last.remove(0);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "no mark"))
}

async fn write_all_pieces(
    mut to: impl AsyncWrite + Unpin,
    mut pieces: mpsc::Receiver<Piece>,
) -> io::Result<()> {
    while let Some(piece) = pieces.recv().await {
        write_piece(&mut to, &piece).await?;
    }
    Ok(())
}

/// Carries one connection between `stream` and the pieces of it, until either ends.
async fn carry(
    of: u32,
    stream: impl AsyncRead + AsyncWrite + Send + 'static,
    mut pieces: mpsc::Receiver<Vec<u8>>,
    out: mpsc::Sender<Piece>,
) {
    let (mut reader, mut writer) = tokio::io::split(stream);
    let there = async {
        let mut bytes = vec![0; LARGEST];
        while let Ok(read @ 1..) = reader.read(&mut bytes).await {
            let (kind, bytes) = (DATA, bytes[..read].to_vec());
            if out.send(Piece { kind, of, bytes }).await.is_err() {
                return;
            }
        }
    };
    let here = async {
        while let Some(bytes) = pieces.recv().await {
            if writer.write_all(&bytes).await.is_err() || writer.flush().await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = there => {}
        () = here => {}
    }
    let (kind, bytes) = (CLOSE, Vec::new());
    let _ = out.send(Piece { kind, of, bytes }).await;
}

/// `weavr relay-stdio` (H-3): joins what comes from `input` to the service of this user here, and
/// starts that if none runs. Ends with `input`.
pub async fn relay(
    paths: &StatePaths,
    program: &Path,
    mut input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin + Send + 'static,
) -> io::Result<()> {
    output.write_all(MARK).await?;
    output.flush().await?;
    let (out, pieces) = mpsc::channel(PIECES);
    let writes = tokio::spawn(write_all_pieces(output, pieces));
    let mut open: HashMap<u32, mpsc::Sender<Vec<u8>>> = HashMap::new();
    while let Ok(piece) = read_piece(&mut input).await {
        match piece.kind {
            OPEN => {
                open.retain(|_, one| !one.is_closed());
                let (kind, bytes) = (CLOSE, Vec::new());
                let refused = Piece {
                    kind,
                    bytes,
                    of: piece.of,
                };
                if open.len() >= MOST_CONNECTIONS {
                    let _ = out.send(refused).await;
                    continue;
                }
                let (to, from) = mpsc::channel(PIECES);
                open.insert(piece.of, to);
                let (paths, program, out) = (paths.clone(), program.to_owned(), out.clone());
                tokio::spawn(async move {
                    join(&paths, &program, piece.of, from, out).await;
                });
            }
            DATA => {
                if let Some(one) = open.get(&piece.of) {
                    let _ = one.send(piece.bytes).await;
                }
            }
            _ => drop(open.remove(&piece.of)),
        }
    }
    drop(open);
    writes.abort();
    Ok(())
}

async fn join(
    paths: &StatePaths,
    program: &Path,
    of: u32,
    pieces: mpsc::Receiver<Vec<u8>>,
    out: mpsc::Sender<Piece>,
) {
    let (mut near, far) = tokio::io::duplex(HELD);
    let joined = async {
        // The usual way starts the service; what is carried says where it came from.
        connect_or_start(paths, program).await?;
        greet_over_ssh(paths).await
    };
    let code = match joined.await {
        Ok((stream, welcome)) => {
            let knows =
                matches!(&welcome, Response::Welcome { contract, .. } if *contract >= KNOWS);
            if knows {
                if send_control(&mut near, &welcome).await.is_ok() {
                    tokio::spawn(async move {
                        let mut stream = stream;
                        let _ = tokio::io::copy_bidirectional(&mut near, &mut stream).await;
                    });
                    carry(of, far, pieces, out).await;
                }
                return;
            }
            "service_too_old"
        }
        Err(ConnectError::Incompatible { .. }) => "service_too_old",
        Err(_) => "service_not_there",
    };
    let code = code.to_owned();
    let _ = send_control(&mut near, &Response::Error { code }).await;
    drop(near);
    carry(of, far, pieces, out).await;
}

impl ServerTrouble {
    /// The stable code of it.
    pub fn code(self) -> &'static str {
        match self {
            ServerTrouble::NoSsh => "ssh_missing",
            ServerTrouble::Asks => "ssh_asks",
            ServerTrouble::NoWeavr => "ssh_no_weavr",
            ServerTrouble::TooOld => "ssh_old_weavr",
            ServerTrouble::Away => "ssh_away",
        }
    }
}

/// Why a server cannot be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTrouble {
    /// This computer has no `ssh`.
    NoSsh,
    /// `ssh` would have to ask its person something, or was refused (H-2).
    Asks,
    /// `weavr` was not found there (H-4).
    NoWeavr,
    /// What is there is from before this.
    TooOld,
    /// It could not be reached, or was lost.
    Away,
}

/// Whether `name` may be given to `ssh` (H-1).
pub fn is_server_name(name: &str) -> bool {
    let plain = |c: char| weavr_types::is_shown(c) && !c.is_whitespace();
    let fits = !name.is_empty() && name.len() <= LONGEST_NAME;
    fits && !name.starts_with('-') && name.chars().all(plain)
}

/// What runs on the server. A command over `ssh` often has a shorter `PATH` than a terminal.
fn there(what: &str) -> String {
    let path = "$PATH:$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin";
    format!("sh -c 'PATH=\"{path}\" exec weavr {what}'")
}

/// The arguments of `ssh` for the server `name`; `None` for one that it is not to get.
pub fn ssh_arguments(name: &str) -> Option<Vec<String>> {
    let options = [
        "-T",
        "-a",
        "-x",
        "-o",
        "BatchMode=yes",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "ConnectTimeout=15",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
        "--",
    ];
    let options = options.into_iter().chain([name]).map(str::to_owned);
    is_server_name(name).then(|| options.chain([there("relay-stdio")]).collect())
}

/// What stands before the name in a terminal that shows a server. Nobody writes it like this by hand.
const SHOWS: [&str; 6] = ["-t", "-a", "-x", "-o", "ServerAliveInterval=15", "--"];

/// Whether a terminal with these arguments shows a server (H-9).
pub(crate) fn shows_a_server(args: &[String]) -> bool {
    args.len() > SHOWS.len() && args.iter().zip(SHOWS).all(|(one, known)| one == known)
}

/// The same for a terminal in which its person sees the server: one session of Weavr there, or the
/// shell. Here `ssh` may ask.
pub fn ssh_shows(name: &str, session: Option<&SessionId>) -> Option<Vec<String>> {
    let options = SHOWS.into_iter().chain([name]);
    let shows = session.map(|id| there(&format!("session attach {id}")));
    let options = options.map(str::to_owned).chain(shows);
    is_server_name(name).then(|| options.collect())
}

/// A terminal on a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSession {
    pub id: String,
    pub alias: String,
    pub workspace: PathBuf,
    /// The agent in it, by the name for people.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub stage: Option<Stage>,
    /// The session here that shows it.
    #[serde(default)]
    pub view: Option<String>,
}

/// A server as it was seen last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerView {
    pub name: String,
    /// It answered, and the rest is from there.
    #[serde(default)]
    pub here: bool,
    /// The code of why it does not answer; with neither it is being asked.
    #[serde(default)]
    pub trouble: Option<String>,
    #[serde(default)]
    pub workspaces: Vec<PathBuf>,
    #[serde(default)]
    pub sessions: Vec<ServerSession>,
}

/// The system's own `ssh`, by its whole path: never one that lies in the folder of the moment.
/// `WEAVR_SSH` names another one.
pub fn ssh_program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("WEAVR_SSH") {
        return Some(named.into());
    }
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot")?;
        let own = Path::new(&system)
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe");
        if own.is_file() {
            return Some(own);
        }
    }
    let name = format!("ssh{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH")?;
    let mut all = std::env::split_paths(&path).filter(|folder| folder.is_absolute());
    all.find_map(|folder| Some(folder.join(&name)).filter(|file| file.is_file()))
}

type Open = Arc<Mutex<HashMap<u32, mpsc::Sender<Vec<u8>>>>>;

/// One server, as long as this is there.
pub struct Server {
    out: mpsc::Sender<Piece>,
    open: Open,
    next: AtomicU32,
    gone: watch::Receiver<bool>,
    program: Mutex<Child>,
}

impl Server {
    /// Reaches the server `name` with the system's `ssh`.
    pub async fn reach(name: &str) -> Result<Server, ServerTrouble> {
        let arguments = ssh_arguments(name).ok_or(ServerTrouble::Away)?;
        let mut command = Command::new(ssh_program().ok_or(ServerTrouble::NoSsh)?);
        command.args(arguments);
        Server::with(command).await
    }

    /// The same with any program that ends in `weavr relay-stdio`.
    pub async fn with(mut command: Command) -> Result<Server, ServerTrouble> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        command.stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut program = command.spawn().map_err(|_| ServerTrouble::NoSsh)?;
        let pipes = (
            program.stdin.take(),
            program.stdout.take(),
            program.stderr.take(),
        );
        let (Some(input), Some(mut output), Some(mut errors)) = pipes else {
            return Err(ServerTrouble::NoSsh);
        };
        let said = tokio::spawn(async move {
            let mut said = Vec::new();
            let _ = (&mut errors).take(MOST_SAID).read_to_end(&mut said).await;
            // The rest is read as well, so that the program never waits for it.
            let drains = tokio::spawn(async move {
                let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
            });
            drop(drains);
            String::from_utf8_lossy(&said).into_owned()
        });
        match tokio::time::timeout(BEGINS, find_mark(&mut output)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                let ended = tokio::time::timeout(Duration::from_secs(5), program.wait()).await;
                let code = ended
                    .ok()
                    .and_then(Result::ok)
                    .and_then(|ended| ended.code());
                let said = tokio::time::timeout(Duration::from_secs(1), said).await;
                let said = said.ok().and_then(Result::ok).unwrap_or_default();
                return Err(why(code, &said));
            }
            Err(_) => return Err(ServerTrouble::Away),
        }
        let (out, pieces) = mpsc::channel(PIECES);
        let open = Open::default();
        let (lost, gone) = watch::channel(false);
        tokio::spawn(write_all_pieces(input, pieces));
        tokio::spawn(hear(output, open.clone(), lost));
        Ok(Server {
            out,
            open,
            next: AtomicU32::new(1),
            gone,
            program: Mutex::new(program),
        })
    }

    /// Ends the way to it. What runs there goes on.
    pub fn cut(&self) {
        let mut program = self.program.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = program.start_kill();
    }

    pub fn is_gone(&self) -> bool {
        *self.gone.borrow()
    }

    /// Returns when it was lost.
    pub async fn lost(&self) {
        let _ = self.gone.clone().wait_for(|gone| *gone).await;
    }

    /// A connection to the service there, like the one that [`crate::connect`] makes here.
    pub async fn connect(&self) -> Result<Connection, ConnectError> {
        if self.is_gone() {
            return Err(ConnectError::NotRunning);
        }
        let of = self.next.fetch_add(1, Ordering::Relaxed);
        let (near, far): (DuplexStream, DuplexStream) = tokio::io::duplex(HELD);
        let (to, from) = mpsc::channel(PIECES);
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(of, to);
        let (kind, bytes) = (OPEN, Vec::new());
        let sent = self.out.send(Piece { kind, of, bytes }).await;
        sent.map_err(|_| ConnectError::NotRunning)?;
        tokio::spawn(carry(of, far, from, self.out.clone()));
        let stream: Stream = Box::new(near);
        tokio::time::timeout(BEGINS, welcomed(stream))
            .await
            .map_err(|_| ConnectError::NotRunning)?
    }
}

/// Hands each piece to its connection. At the end all of them end.
async fn hear(mut output: impl AsyncRead + Unpin, open: Open, lost: watch::Sender<bool>) {
    let of = |id: u32| {
        let all = open.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(&id).cloned()
    };
    while let Ok(piece) = read_piece(&mut output).await {
        let keeps = match piece.kind {
            DATA => match of(piece.of) {
                Some(one) => one.send(piece.bytes).await.is_ok(),
                None => false,
            },
            _ => false,
        };
        if !keeps {
            open.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&piece.of);
        }
    }
    let _ = lost.send(true);
    open.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// What ended it before the mark. `ssh` ends with 255 when it is its own trouble, a shell with 127
/// when it does not find a program, and `weavr` with 2 when it does not know a command.
fn why(code: Option<i32>, said: &str) -> ServerTrouble {
    let asks = [
        "Permission denied",
        "Host key verification failed",
        "authentication failures",
    ];
    match code {
        Some(255) if asks.iter().any(|words| said.contains(words)) => ServerTrouble::Asks,
        Some(126 | 127) => ServerTrouble::NoWeavr,
        Some(2) => ServerTrouble::TooOld,
        _ => ServerTrouble::Away,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    /// AC-2.
    #[test]
    fn ssh_gets_only_a_name_and_never_asks() {
        for name in [
            "üretim",
            "elif@10.0.0.7",
            "web-1.example.test",
            "ssh://elif@web:2222",
        ] {
            let all = ssh_arguments(name).unwrap();
            let end = all.iter().position(|one| one == "--").unwrap();
            assert_eq!((all[end + 1].as_str(), all.len()), (name, end + 3));
            assert!(all[..end].iter().any(|one| one == "BatchMode=yes"));
        }
        let long = "a".repeat(LONGEST_NAME + 1);
        for name in [
            "",
            "-oProxyCommand=calc",
            "a b",
            "a\nb",
            "a\u{202e}b",
            "a\0b",
            &long,
        ] {
            assert_eq!(ssh_arguments(name), None, "{name:?}");
        }
    }

    #[test]
    fn the_reason_is_told_from_how_it_ended() {
        use ServerTrouble::*;
        let denied = "elif@web: Permission denied (publickey).";
        assert_eq!(why(Some(255), denied), Asks);
        assert_eq!(why(Some(255), "Host key verification failed."), Asks);
        assert_eq!(
            why(Some(255), "connect to host web port 22: timed out"),
            Away
        );
        assert_eq!(why(Some(127), "sh: 1: exec: weavr: not found"), NoWeavr);
        assert_eq!((why(Some(2), ""), why(None, "")), (TooOld, Away));
    }

    #[tokio::test]
    async fn what_a_shell_prints_before_the_mark_is_passed_over() {
        let said = [
            b"Ho\xc5\x9f geldin\n\nweavr-relay\n".as_slice(),
            MARK,
            b"rest",
        ]
        .concat();
        let mut from = said.as_slice();
        find_mark(&mut from).await.unwrap();
        assert_eq!(from, b"rest");
        let mut first = &MARK[1..];
        find_mark(&mut first).await.unwrap();
        assert!(find_mark(&mut b"no mark".as_slice()).await.is_err());
    }

    #[tokio::test]
    async fn a_piece_that_is_none_ends_it() {
        let mut to = Vec::new();
        let bytes = "şu".as_bytes().to_vec();
        write_piece(
            &mut to,
            &Piece {
                kind: DATA,
                of: 7,
                bytes: bytes.clone(),
            },
        )
        .await
        .unwrap();
        let piece = read_piece(&mut to.as_slice()).await.unwrap();
        assert_eq!((piece.kind, piece.of, piece.bytes), (DATA, 7, bytes));
        assert!(
            read_piece(&mut [9, 0, 0, 0, 1, 0, 0, 0, 0].as_slice())
                .await
                .is_err()
        );
        assert!(
            read_piece(&mut [1, 0, 0, 0, 1, 255, 0, 0, 0].as_slice())
                .await
                .is_err()
        );
    }
}
