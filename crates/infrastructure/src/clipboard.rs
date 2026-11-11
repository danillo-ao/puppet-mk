//! Text clipboard (spec 3 `sync_clipboard`).
// shortcut: text only; images and files (`file_transfer`, 200 MB) need their own transfer.

pub fn get() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub fn set(text: &str) {
    if let Ok(mut c) = arboard::Clipboard::new()
        && let Err(e) = c.set_text(text)
    {
        eprintln!("clipboard: {e}");
    }
}
