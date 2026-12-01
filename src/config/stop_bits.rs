/// Number of stop bits after each character. The default is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum StopBits {
    /// 1 stop bit.
    #[default]
    One,
    /// 1.5 stop bits. Usually only valid with 5 data bits.
    OnePointFive,
    /// 2 stop bits.
    Two,
}
