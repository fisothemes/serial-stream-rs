use super::sys::InnerStream;
use crate::LineChange;
use crate::config::Direction;
use std::io;
use std::sync::Arc;

crate::line_controls::define_line_controls!();

#[allow(private_bounds)]
impl<D: Direction> LineControls<D> {
    /// Waits until a modem line may have changed or a break arrived, then
    /// returns the current state.
    ///
    /// Changes are recorded from the moment the port opens, so none are missed
    /// between calls; a change that happened before the call returns at once.
    /// A wait can also end with nothing visibly changed, so compare
    /// [`LineChange::modem_status`] with the last one you saw.
    ///
    /// Dropping the future cancels the wait at once, so `tokio::time::timeout`
    /// and `tokio::select!` work as usual.
    ///
    /// The OS allows one wait per port at a time, so a second wait, from
    /// another clone or task, starts once the first one ends.
    pub async fn wait_line_change(&self) -> io::Result<LineChange> {
        // The wait is a blocking Win32 call, so it runs on tokio's blocking
        // pool. Dropping this future signals `cancel`, which wakes the blocking
        // call straight away.
        let inner = self.inner().clone();
        let cancel = Arc::new(crate::sys::Cancel::new()?);
        let _cancel_on_drop = CancelOnDrop(Arc::clone(&cancel));

        ::tokio::task::spawn_blocking(move || {
            let _one_at_a_time = inner.lock_line_wait();
            crate::sys::wait_line_change(&inner.port(), None, Some(&cancel))
        })
        .await
        .map_err(io::Error::other)?
    }
}

/// Signals the wait to stop when dropped, including when the future holding
/// it is dropped. Signalling after the wait has finished does nothing.
struct CancelOnDrop(Arc<crate::sys::Cancel>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.signal();
    }
}
