//! The local socket between a bot turn's MCP server and its relay (I28, T27a).
//!
//! macOS: a Unix domain socket in the turn's private folder.
//! Windows (T27a): compiles; binding and connecting answer «not supported yet on Windows».

pub use imp::{LocalListener, LocalStream};

#[cfg(unix)]
mod imp {
    pub type LocalListener = std::os::unix::net::UnixListener;
    pub type LocalStream = std::os::unix::net::UnixStream;
}

#[cfg(windows)]
mod imp {
    use crate::platform::PlatformError;
    use std::io::{Read, Write};
    use std::path::Path;
    use std::time::Duration;

    /// Never bound on Windows yet.
    pub struct LocalListener(());

    impl LocalListener {
        pub fn bind<P: AsRef<Path>>(_path: P) -> std::io::Result<LocalListener> {
            Err(PlatformError::NotSupported.into())
        }

        pub fn incoming(&self) -> std::iter::Empty<std::io::Result<LocalStream>> {
            std::iter::empty()
        }
    }

    /// Never connected on Windows yet.
    pub struct LocalStream(());

    impl LocalStream {
        pub fn connect<P: AsRef<Path>>(_path: P) -> std::io::Result<LocalStream> {
            Err(PlatformError::NotSupported.into())
        }

        pub fn try_clone(&self) -> std::io::Result<LocalStream> {
            Err(PlatformError::NotSupported.into())
        }

        pub fn set_read_timeout(&self, _d: Option<Duration>) -> std::io::Result<()> {
            Err(PlatformError::NotSupported.into())
        }

        pub fn set_write_timeout(&self, _d: Option<Duration>) -> std::io::Result<()> {
            Err(PlatformError::NotSupported.into())
        }

        pub fn shutdown(&self, _how: std::net::Shutdown) -> std::io::Result<()> {
            Err(PlatformError::NotSupported.into())
        }
    }

    impl Read for LocalStream {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(PlatformError::NotSupported.into())
        }
    }

    impl Write for LocalStream {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(PlatformError::NotSupported.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
