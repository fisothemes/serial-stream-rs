use super::sys::InnerStream;
use crate::LineChange;
use crate::config::Direction;
use std::io;
use std::time::Duration;

crate::line_controls::define_line_controls!();

#[allow(private_bounds)]
impl<D: Direction> LineControls<D> {
    /// Blocks until a modem line may have changed or a break arrived, then
    /// returns the current state.
    ///
    /// Changes are recorded from the moment the port opens, so none are missed
    /// between calls; a change that happened before the call returns at once.
    /// A wait can also end with nothing visibly changed, so compare
    /// [`LineChange::modem_status`] with the last one you saw.
    ///
    /// `timeout` ends the wait with [`ErrorKind::TimedOut`](io::ErrorKind::TimedOut);
    /// use it to check for shutdown in a loop. A zero timeout is rejected.
    ///
    /// The OS allows one wait per port at a time, so a second wait, from
    /// another clone or thread, starts once the first one ends.
    pub fn wait_line_change(&self, timeout: impl Into<Option<Duration>>) -> io::Result<LineChange> {
        let timeout = timeout.into();
        crate::sys::check_timeout(timeout)?;
        let _one_at_a_time = self.inner().lock_line_wait();
        crate::sys::wait_line_change(&self.inner().port(), timeout, None)
    }
}
