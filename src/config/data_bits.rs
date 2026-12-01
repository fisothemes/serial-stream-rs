/// Number of data bits in each character. The default is eight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum DataBits {
    /// 8 data bits.
    #[default]
    Eight,
    /// 7 data bits.
    Seven,
    /// 6 data bits.
    Six,
    /// 5 data bits.
    Five,
}
