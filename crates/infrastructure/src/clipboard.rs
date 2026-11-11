//! Clipboard sync: text with `sync_clipboard` (spec 3), images and files with `file_transfer`
//! (spec 8). Text travels in one message; an image (as PNG) or files in chunks, written to a
//! temp folder on the receiver and put on its clipboard from there, like ShareMouse
//! ("Set Remote Files to Pasteboard", `clearClipboardTempFolder`).
// shortcut: copied folders are skipped (files only); zip them if users ask for folders.

use std::{
    borrow::Cow,
    collections::HashSet,
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

use puppet_application::session::{ClipKind, Msg};

/// Raw bytes per chunk: ~1.4 MB once base64'd, far under the session's frame cap, and small
/// enough that mouse moves to the same client slip in between.
const CHUNK: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(String),
    Image { width: usize, height: usize, rgba: Vec<u8> },
    Files(Vec<PathBuf>),
}

impl Content {
    pub fn is_text(&self) -> bool {
        matches!(self, Content::Text(_))
    }

    /// Tells whether the other side already has it.
    pub fn fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        match self {
            Content::Text(t) => (0u8, t).hash(&mut h),
            Content::Image { width, height, rgba } => (1u8, width, height, rgba).hash(&mut h),
            Content::Files(paths) => {
                2u8.hash(&mut h);
                for p in paths {
                    let meta = fs::metadata(p).ok();
                    (p, meta.as_ref().map(|m| m.len()), meta.and_then(|m| m.modified().ok())).hash(&mut h);
                }
            }
        }
        h.finish()
    }
}

/// What is on the clipboard: files, then text, then an image (an office app's copy carries a
/// picture of the text too). `text` / `rich` say which kinds are synced.
pub fn read(text: bool, rich: bool) -> Option<Content> {
    if !text && !rich {
        return None;
    }
    let mut c = arboard::Clipboard::new().ok()?;
    if rich && let Ok(files) = c.get().file_list() && !files.is_empty() {
        return Some(Content::Files(files));
    }
    if text && let Ok(t) = c.get_text() && !t.is_empty() {
        return Some(Content::Text(t));
    }
    if rich && let Ok(img) = c.get_image() {
        return Some(Content::Image { width: img.width, height: img.height, rgba: img.bytes.into_owned() });
    }
    None
}

/// Puts `content` on this machine's clipboard and returns what the OS actually holds now
/// (an image may come back re-encoded), so reading it later is not mistaken for a new copy.
pub fn put(content: &Content, text: bool, rich: bool) -> Option<Content> {
    let mut c = arboard::Clipboard::new().ok()?;
    let done = match content {
        Content::Text(t) => c.set_text(t.as_str()),
        Content::Image { width, height, rgba } => {
            c.set_image(arboard::ImageData { width: *width, height: *height, bytes: Cow::Borrowed(rgba) })
        }
        Content::Files(paths) => c.set().file_list(paths),
    };
    if let Err(e) = done {
        eprintln!("clipboard: {e}");
        return None;
    }
    drop(c);
    read(text, rich)
}

/// Hands `send` the messages that carry `content`, until it returns `false`. `limit`: bytes;
/// a bigger image or set of files is not sent.
pub fn send(content: &Content, id: u64, limit: u64, mut send: impl FnMut(Msg) -> bool) {
    match content {
        Content::Text(t) => {
            send(Msg::Clipboard(t.clone()));
        }
        Content::Image { width, height, rgba } => {
            let mut png = Vec::new();
            let encoded = image::RgbaImage::from_raw(*width as u32, *height as u32, rgba.clone())
                .map(|img| img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png));
            if !matches!(encoded, Some(Ok(()))) || png.len() as u64 > limit {
                return eprintln!("clipboard: image not sent ({} bytes, limit {limit})", png.len());
            }
            if send(Msg::ClipboardData { id, kind: ClipKind::Image, size: png.len() as u64 }) {
                png.chunks(CHUNK).all(|c| send(Msg::ClipboardChunk { id, data: c.to_vec() }));
            }
        }
        Content::Files(paths) => {
            let files: Vec<(&PathBuf, String, u64)> = paths
                .iter()
                .filter_map(|p| {
                    let meta = fs::metadata(p).ok().filter(|m| m.is_file())?;
                    Some((p, p.file_name()?.to_string_lossy().into_owned(), meta.len()))
                })
                .collect();
            let size: u64 = files.iter().map(|f| f.2).sum();
            if files.is_empty() || size > limit {
                return eprintln!("clipboard: {} file(s) not sent ({size} bytes, limit {limit})", files.len());
            }
            let kind = ClipKind::Files(files.iter().map(|(_, name, len)| (name.clone(), *len)).collect());
            // Only empty files: one empty chunk still tells the other side it is complete.
            if !send(Msg::ClipboardData { id, kind, size }) || (size == 0 && !send(Msg::ClipboardChunk { id, data: Vec::new() })) {
                return;
            }
            let mut buf = vec![0u8; CHUNK];
            for (path, _, len) in files {
                // Exactly the announced length, even if the file changes meanwhile.
                let Ok(mut f) = File::open(path).map(|f| f.take(len)) else { return };
                loop {
                    match f.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) if send(Msg::ClipboardChunk { id, data: buf[..n].to_vec() }) => {}
                        _ => return,
                    }
                }
            }
        }
    }
}

/// An image or files being received (`Msg::ClipboardData`, then its chunks).
pub struct Incoming {
    id: u64,
    left: u64,
    /// The PNG so far (image).
    png: Vec<u8>,
    /// Where each file goes and how many bytes it still expects (files).
    files: Vec<(PathBuf, u64)>,
}

impl Incoming {
    /// `limit`: this machine's own `file_transfer` limit in bytes. `None` when refused.
    pub fn begin(id: u64, kind: ClipKind, size: u64, limit: u64) -> Option<Self> {
        if size > limit {
            eprintln!("clipboard: refused {size} bytes (limit {limit})");
            return None;
        }
        let mut files = Vec::new();
        if let ClipKind::Files(list) = kind {
            if list.iter().map(|f| f.1).sum::<u64>() != size {
                return None;
            }
            // One transfer at a time: the previous one's files go (ShareMouse clears it too).
            let base = std::env::temp_dir().join("puppet-mk-clipboard");
            let _ = fs::remove_dir_all(&base);
            let dir = base.join(id.to_string());
            fs::create_dir_all(&dir).ok()?;
            let mut used = HashSet::new();
            for (i, (name, len)) in list.into_iter().enumerate() {
                let path = dir.join(safe_name(&name, i, &mut used));
                File::create(&path).ok()?;
                files.push((path, len));
            }
        }
        Some(Self { id, left: size, png: Vec::new(), files })
    }

    /// The finished content once the last chunk is in. Chunks of another transfer are ignored.
    pub fn chunk(&mut self, id: u64, mut data: &[u8]) -> Option<Content> {
        if id != self.id || data.len() as u64 > self.left {
            return None;
        }
        self.left -= data.len() as u64;
        if self.files.is_empty() {
            self.png.extend_from_slice(data);
        }
        for (path, want) in self.files.iter_mut().filter(|f| f.1 > 0) {
            if data.is_empty() {
                break;
            }
            let n = (*want).min(data.len() as u64) as usize;
            if let Err(e) = OpenOptions::new().append(true).open(&*path).and_then(|mut f| f.write_all(&data[..n])) {
                eprintln!("clipboard: {}: {e}", path.display());
            }
            *want -= n as u64;
            data = &data[n..];
        }
        if self.left > 0 {
            return None;
        }
        if !self.files.is_empty() {
            return Some(Content::Files(self.files.iter().map(|f| f.0.clone()).collect()));
        }
        let img = image::load_from_memory_with_format(&self.png, image::ImageFormat::Png).ok()?.into_rgba8();
        Some(Content::Image { width: img.width() as usize, height: img.height() as usize, rgba: img.into_raw() })
    }
}

/// Trust boundary: a name from the other side, reduced to a plain file name in our folder.
fn safe_name(name: &str, i: usize, used: &mut HashSet<String>) -> String {
    let base = Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "." && n != "..")
        .unwrap_or_else(|| format!("file{i}"));
    let name = if used.contains(&base) { format!("{i}-{base}") } else { base };
    used.insert(name.clone());
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(m: Msg) -> Msg {
        serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap()
    }

    fn receive(content: &Content, id: u64) -> Option<Content> {
        let mut incoming = None;
        let mut done = None;
        send(content, id, u64::MAX, |m| {
            match wire(m) {
                Msg::ClipboardData { id, kind, size } => incoming = Incoming::begin(id, kind, size, u64::MAX),
                Msg::ClipboardChunk { id, data } => done = incoming.as_mut().and_then(|i| i.chunk(id, &data)),
                _ => {}
            }
            true
        });
        done
    }

    #[test]
    fn files_and_images_arrive_whole() {
        let src = std::env::temp_dir().join(format!("pmk-clip-src-{}", std::process::id()));
        fs::create_dir_all(&src).unwrap();
        let big: Vec<u8> = (0..CHUNK * 2 + 7).map(|i| (i % 251) as u8).collect();
        let (a, b, empty) = (src.join("a.bin"), src.join("b.txt"), src.join("empty"));
        fs::write(&a, &big).unwrap();
        fs::write(&b, b"hello").unwrap();
        fs::write(&empty, b"").unwrap();
        let Some(Content::Files(got)) = receive(&Content::Files(vec![a, empty, b]), 42) else { panic!("no files") };
        let names: Vec<_> = got.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.bin", "empty", "b.txt"]);
        assert_eq!(fs::read(&got[0]).unwrap(), big);
        assert_eq!(fs::read(&got[1]).unwrap(), b"");
        assert_eq!(fs::read(&got[2]).unwrap(), b"hello");
        let _ = fs::remove_dir_all(src);

        let img = Content::Image { width: 3, height: 2, rgba: (0..24).collect() };
        assert_eq!(receive(&img, 43), Some(img));
    }

    #[test]
    fn over_the_limit_or_other_ids_are_refused() {
        assert!(Incoming::begin(1, ClipKind::Image, 11, 10).is_none());
        // Sizes that do not add up are refused before any file is written.
        assert!(Incoming::begin(1, ClipKind::Files(vec![("a".into(), 3)]), 4, 10).is_none());
        let mut i = Incoming::begin(1, ClipKind::Image, 4, 10).unwrap();
        assert_eq!(i.chunk(2, b"ab"), None);
        assert_eq!(i.left, 4);
    }

    #[test]
    fn names_from_the_wire_stay_in_the_folder() {
        let mut used = HashSet::new();
        assert_eq!(safe_name("../../etc/passwd", 0, &mut used), "passwd");
        assert_eq!(safe_name("..", 1, &mut used), "file1");
        assert_eq!(safe_name("/x/passwd", 2, &mut used), "2-passwd");
    }
}
