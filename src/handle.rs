//! `AsHandle` and `AsRawHandle` for every stream, half and `LineControls`.

/// Implements the Windows handle traits by forwarding to `self.inner().handle()`.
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
    };
}

pub(crate) use impl_as_handle;
