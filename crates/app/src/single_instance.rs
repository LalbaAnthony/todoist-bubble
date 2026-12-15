//! Single instance (docs/specs.md, section 4.1). The first instance listens on a per-user named
//! pipe on Windows, or a per-user abstract Unix socket on Linux, which the kernel releases even
//! after a crash; a second launch finds it taken, connects, asks the first instance to show itself
//! and exits.

use std::io;

use tokio::io::AsyncReadExt as _;
use tracing::{debug, warn};

pub use imp::Listener;

/// What a second launch sends.
const SHOW: &[u8] = b"show\n";
/// A longer message is not ours.
const MAX_MESSAGE: usize = 64;

pub enum Instance {
    /// This process is the only instance: it keeps the listener.
    First(Listener),
    /// Another instance runs and was asked to show itself.
    Second,
}

/// Must run inside the tokio runtime that will serve the listener.
pub async fn acquire() -> io::Result<Instance> {
    imp::acquire().await
}

/// Reads one message and calls `on_show` when it is a show request. The sender closes its end
/// after writing, which a named pipe reports as a broken pipe rather than an end of file.
async fn handle(mut stream: impl tokio::io::AsyncRead + Unpin, on_show: &(impl Fn() + Sync)) {
    let mut message = Vec::new();
    let mut chunk = [0u8; 16];
    while !message.contains(&b'\n') && message.len() < MAX_MESSAGE {
        match stream.read(&mut chunk).await {
            Ok(0) => break,
            Ok(read) => message.extend_from_slice(&chunk[..read]),
            Err(err) if err.kind() == io::ErrorKind::BrokenPipe => break,
            Err(err) => {
                warn!("cannot read from a second launch: {err}");
                return;
            }
        }
    }
    if message == SHOW {
        debug!("a second launch asked to show the app");
        on_show();
    } else {
        warn!(
            "unexpected message on the single-instance channel: {} bytes",
            message.len()
        );
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::time::Duration;

    use tokio::io::AsyncWriteExt as _;
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use tracing::error;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY};
    use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

    use super::{Instance, SHOW, handle};

    /// The first instance may be busy between two pipe instances for a moment.
    const CONNECT_ATTEMPTS: u32 = 20;
    const CONNECT_RETRY: Duration = Duration::from_millis(50);

    pub struct Listener {
        name: String,
        server: NamedPipeServer,
    }

    pub(super) async fn acquire() -> io::Result<Instance> {
        let name = pipe_name()?;
        // The first-instance flag fails while any instance of the pipe exists, connected or not.
        match ServerOptions::new().first_pipe_instance(true).create(&name) {
            Ok(server) => Ok(Instance::First(Listener { name, server })),
            Err(err) if err.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                signal(&name).await?;
                Ok(Instance::Second)
            }
            Err(err) => Err(err),
        }
    }

    async fn signal(name: &str) -> io::Result<()> {
        // Lets the first instance bring its window to the foreground.
        // SAFETY: plain call without pointers.
        if unsafe { AllowSetForegroundWindow(ASFW_ANY) } == 0 {
            tracing::debug!(
                "AllowSetForegroundWindow failed: {}",
                io::Error::last_os_error()
            );
        }
        let mut attempts = 0;
        let mut client = loop {
            match ClientOptions::new().open(name) {
                Ok(client) => break client,
                Err(err)
                    if err.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && attempts < CONNECT_ATTEMPTS =>
                {
                    attempts += 1;
                    tokio::time::sleep(CONNECT_RETRY).await;
                }
                Err(err) => return Err(err),
            }
        };
        client.write_all(SHOW).await?;
        client.shutdown().await
    }

    impl Listener {
        pub async fn serve(mut self, on_show: impl Fn() + Send + Sync + 'static) {
            loop {
                if let Err(err) = self.server.connect().await {
                    error!("the single-instance pipe failed: {err}");
                    return;
                }
                // A new instance exists before the connected one is handed over, so the pipe
                // never has none and a later launch keeps finding this instance.
                let next = match ServerOptions::new().create(&self.name) {
                    Ok(next) => next,
                    Err(err) => {
                        error!("cannot reopen the single-instance pipe: {err}");
                        return;
                    }
                };
                let connected = std::mem::replace(&mut self.server, next);
                handle(connected, &on_show).await;
            }
        }
    }

    fn pipe_name() -> io::Result<String> {
        Ok(format!(r"\\.\pipe\todoist-bubble-{}", user_name()?))
    }

    fn user_name() -> io::Result<String> {
        let mut buffer = [0u16; 257];
        let mut length = buffer.len() as u32;
        // SAFETY: `buffer` holds `length` UTF-16 units; `length` receives the size written.
        if unsafe { GetUserNameW(buffer.as_mut_ptr(), &mut length) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // `length` counts the terminating null.
        let name = String::from_utf16_lossy(&buffer[..(length as usize).saturating_sub(1)]);
        Ok(super::sanitized(&name))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io::{self, Write as _};
    use std::os::linux::net::SocketAddrExt as _;
    use std::os::unix::fs::MetadataExt as _;
    use std::os::unix::net::{SocketAddr, UnixListener as StdListener, UnixStream};

    use tokio::net::UnixListener;
    use tracing::error;

    use super::{Instance, SHOW, handle};

    pub struct Listener {
        listener: UnixListener,
    }

    pub(super) async fn acquire() -> io::Result<Instance> {
        let address = SocketAddr::from_abstract_name(socket_name()?.as_bytes())?;
        match StdListener::bind_addr(&address) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
                Ok(Instance::First(Listener {
                    listener: UnixListener::from_std(listener)?,
                }))
            }
            Err(err) if err.kind() == io::ErrorKind::AddrInUse => {
                let mut stream = UnixStream::connect_addr(&address)?;
                stream.write_all(SHOW)?;
                Ok(Instance::Second)
            }
            Err(err) => Err(err),
        }
    }

    impl Listener {
        pub async fn serve(self, on_show: impl Fn() + Send + Sync + 'static) {
            loop {
                match self.listener.accept().await {
                    Ok((stream, _)) => handle(stream, &on_show).await,
                    Err(err) => {
                        error!("the single-instance socket failed: {err}");
                        return;
                    }
                }
            }
        }
    }

    /// Abstract sockets are shared by every user of the machine: the name holds the user id.
    fn socket_name() -> io::Result<String> {
        let uid = std::fs::metadata("/proc/self")?.uid();
        Ok(format!("todoist-bubble-{uid}"))
    }
}

/// Keeps the characters a pipe or socket name accepts everywhere.
#[cfg(any(windows, test))]
fn sanitized(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_names_keep_safe_characters_only() {
        assert_eq!(sanitized("jean.dupont"), "jean.dupont");
        assert_eq!(sanitized("DOMAIN\\Zoé Martin"), "DOMAIN_Zo__Martin");
    }
}
