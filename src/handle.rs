//! The OS handle traits for every stream, half and `LineControls`:
//! `AsHandle` and `AsRawHandle` on Windows, `AsFd` and `AsRawFd` on Unix.

/// Implements the OS handle traits by forwarding to `self.inner().handle()`.
macro_rules! impl_as_handle {
    ($ty:ident $(<$d:ident>)?) => {
        /// The port handle, for Win32 calls this crate doesn't wrap.
        ///
        /// Split halves share one handle. Changing settings or timeouts through
        /// it bypasses the stream, which may then misreport them.
        #[cfg(windows)]
        impl$(<$d: crate::config::Direction>)? std::os::windows::io::AsHandle for $ty$(<$d>)? {
            fn as_handle(&self) -> std::os::windows::io::BorrowedHandle<'_> {
                self.inner().handle()
            }
        }

        /// The raw port handle. See the `AsHandle` impl.
        #[cfg(windows)]
        impl$(<$d: crate::config::Direction>)? std::os::windows::io::AsRawHandle for $ty$(<$d>)? {
            fn as_raw_handle(&self) -> std::os::windows::io::RawHandle {
                std::os::windows::io::AsRawHandle::as_raw_handle(&self.inner().handle())
            }
        }

        /// The port's file descriptor, for `ioctl`s this crate doesn't wrap.
        ///
        /// Split halves share one descriptor. Changing settings through it
        /// bypasses the stream, which may then misreport them. It's
        /// non-blocking; keep it that way, as the stream relies on it.
        #[cfg(unix)]
        impl$(<$d: crate::config::Direction>)? std::os::fd::AsFd for $ty$(<$d>)? {
            fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
                self.inner().handle()
            }
        }

        /// The raw file descriptor. See the `AsFd` impl.
        #[cfg(unix)]
        impl$(<$d: crate::config::Direction>)? std::os::fd::AsRawFd for $ty$(<$d>)? {
            fn as_raw_fd(&self) -> std::os::fd::RawFd {
                std::os::fd::AsRawFd::as_raw_fd(&self.inner().handle())
            }
        }
    };
}

pub(crate) use impl_as_handle;
