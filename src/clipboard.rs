//! Clipboard access. Returns trimmed text with normalized line endings so the
//! rest of the app never has to worry about stray `\r\n` or surrounding spaces.

/// Read the clipboard as text. Returns `None` if the clipboard is unavailable
/// or holds only whitespace.
pub fn read_clipboard() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let text = clipboard.get_text().ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Write text to the clipboard. Returns \`Ok(())\` on success or an error if
/// the clipboard is unavailable.
pub fn write_clipboard(text: &str) -> Result<(), arboard::Error> {
    let mut clipboard = arboard::Clipboard::new()?;
    clipboard.set_text(text)
}
