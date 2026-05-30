pub fn read_clipboard() -> Option<String> {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        clipboard.get_text().ok()
    } else {
        None
    }
}
