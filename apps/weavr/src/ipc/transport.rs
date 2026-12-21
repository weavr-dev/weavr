//! Local endpoint: a randomly named pipe on Windows, an owner-only socket on Unix (K-1).

use std::io;

#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows {
    use std::io;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };

    use crate::paths::StatePaths;

    pub type ServerStream = NamedPipeServer;
    pub type ClientStream = NamedPipeClient;

    /// All pipe instances are busy; the client retries.
    const ERROR_PIPE_BUSY: i32 = 231;

    /// A fresh, unguessable pipe name per service start, so nobody can claim it beforehand.
    pub fn endpoint_name(_paths: &StatePaths, random_hex: &str) -> String {
        format!(r"\\.\pipe\weavr-{random_hex}")
    }

    pub struct Listener {
        name: String,
        next: NamedPipeServer,
    }

    pub fn bind(endpoint: &str) -> io::Result<Listener> {
        let next = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(endpoint)?;
        Ok(Listener {
            name: endpoint.to_owned(),
            next,
        })
    }

    impl Listener {
        pub async fn accept(&mut self) -> io::Result<ServerStream> {
            if let Err(e) = self.next.connect().await {
                // The instance may be unusable now; offer a fresh one next time.
                self.next = ServerOptions::new()
                    .reject_remote_clients(true)
                    .create(&self.name)?;
                return Err(e);
            }
            let fresh = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.name)?;
            Ok(std::mem::replace(&mut self.next, fresh))
        }
    }

    /// The process id of the client at the other end (OQ-19).
    pub fn client_pid(stream: &ServerStream) -> Option<u32> {
        use std::os::windows::io::AsRawHandle;
        crate::platform::pipe_client_pid(stream.as_raw_handle())
    }

    pub async fn connect_raw(endpoint: &str) -> io::Result<ClientStream> {
        let mut attempts = 0;
        loop {
            match ClientOptions::new().open(endpoint) {
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 100 => {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                other => return other,
            }
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::Path;

    use tokio::net::{UnixListener, UnixStream};

    use crate::paths::StatePaths;

    pub type ServerStream = UnixStream;
    pub type ClientStream = UnixStream;

    /// The socket lives in the owner-only state directory.
    pub fn endpoint_name(paths: &StatePaths, _random_hex: &str) -> String {
        paths.root.join("weavr.sock").to_string_lossy().into_owned()
    }

    pub struct Listener {
        inner: UnixListener,
        owner_uid: u32,
    }

    pub fn bind(endpoint: &str) -> io::Result<Listener> {
        let path = Path::new(endpoint);
        // Only the instance holding the service lock binds, so an existing file is stale.
        let _ = std::fs::remove_file(path);
        let inner = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let owner_uid = std::fs::metadata(path.parent().unwrap_or(path))?.uid();
        Ok(Listener { inner, owner_uid })
    }

    impl Listener {
        /// Accepts only processes of the user who owns the state directory.
        pub async fn accept(&mut self) -> io::Result<ServerStream> {
            loop {
                let (stream, _) = self.inner.accept().await?;
                if stream.peer_cred()?.uid() == self.owner_uid {
                    return Ok(stream);
                }
            }
        }
    }

    /// The process id of the client at the other end (OQ-19).
    pub fn client_pid(stream: &ServerStream) -> Option<u32> {
        let pid = stream.peer_cred().ok()?.pid()?;
        u32::try_from(pid).ok()
    }

    pub async fn connect_raw(endpoint: &str) -> io::Result<ClientStream> {
        UnixStream::connect(endpoint).await
    }
}

/// Writes `daemon.json` atomically; owner-only on Unix.
pub fn write_private_file(path: &std::path::Path, contents: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        std::io::Write::write_all(&mut file, contents)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}
