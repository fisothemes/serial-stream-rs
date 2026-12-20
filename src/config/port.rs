use std::fmt;

/// A serial port name, such as `"COM3"`, `"/dev/ttyUSB0"` or
/// `"/dev/cu.usbserial-130"`.
///
/// Generic over the string type, so a `Port<&'static str>` needs no allocation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Port<T: AsRef<str>>(pub T);

impl<T: AsRef<str>> Port<T> {
    /// Wraps a port name.
    pub fn new(port: T) -> Self {
        Self(port)
    }

    /// The port name.
    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }

    /// Unwraps the port name.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T: AsRef<str>> AsRef<str> for Port<T> {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl<T: AsRef<str>> From<T> for Port<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl Port<&str> {
    /// Copies the name into an owned `Port<String>`, as
    /// [`Cow::into_owned`](std::borrow::Cow::into_owned) does. `.into()` works
    /// too.
    pub fn into_owned(self) -> Port<String> {
        Port(self.0.to_owned())
    }
}

impl From<Port<&str>> for Port<String> {
    fn from(port: Port<&str>) -> Self {
        port.into_owned()
    }
}

impl<T: AsRef<str>> fmt::Display for Port<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_ref())
    }
}
