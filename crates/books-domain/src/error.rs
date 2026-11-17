/// A stable, machine-readable name for an error.
///
/// The engine never sends prose to the interface as the thing to display. It sends a code
/// such as `transaction.unbalanced`, which the interface looks up in the reader's own
/// language. The `Display` text of an error is an English fallback for logs and the
/// command line.
pub trait ErrorCode {
    fn code(&self) -> &'static str;
}
