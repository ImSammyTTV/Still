use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Every capture lives in its own folder: the original, the latest export and an editable project.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub file_name: String,
    pub original_name: String,
    pub created: i64,
    #[serde(default)] pub modified: Option<i64>,
    #[serde(default)] pub width: u32,
    #[serde(default)] pub height: u32,
    #[serde(default)] pub text: String,
    #[serde(default)] pub duration: f64,
    /// Describe Image: what the picture shows, in words, so search can find it.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub description: String,
    /// Starred in History, to find it again quickly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub starred: bool,
}

pub struct Library { dir: PathBuf, pub items: Vec<Item>, /** Settings → Screenshots → File names. */ pub name_pattern: String, /** Settings → General → Keep history, in days; 0 keeps everything. */ pub keep_days: u32,
    /** Captures a new capture took with it (Keep history), for the app to close any window still showing them. */ pub pruned: Vec<String>,
    /** An index that couldn't be read is still on disk and not yet kept aside: nothing is saved over it until it is. */ unkept: AtomicBool }

/// A thumbnail lives in its capture's folder, so deleting the capture removes it too.
const THUMBS: [&str; 2] = ["thumb.jpg", "thumb.png"];

pub fn now_ms() -> i64 { chrono::Utc::now().timestamp_millis() }

/// "Still 2026-10-25 at 15.04.12" — sortable and safe for every file system.
pub fn capture_name(kind: &str) -> String {
    format!("{} {}", kind, chrono::Local::now().format("%Y-%m-%d at %H.%M.%S"))
}

/// The pattern a new install starts with: "Screenshot 2026-10-31 at 13.05.22", as on the Mac.
pub const DEFAULT_NAME: &str = "{type} {date} at {time}";

/// A capture's name from a pattern. Tokens: {date} 2026-10-31, {time} 13.05.22, {type} Screenshot or Recording,
/// {width} and {height} in pixels (empty when not known yet, as for a recording), {n} its number among today's
/// captures. Characters no file system accepts become "-", and an empty result falls back to the default.
pub fn name_from(pattern: &str, kind: &str, now: chrono::DateTime<chrono::Local>, width: u32, height: u32, n: usize) -> String {
    let size = |v: u32| if v > 0 { v.to_string() } else { String::new() };
    let fill = |p: &str| p.replace("{date}", &now.format("%Y-%m-%d").to_string()).replace("{time}", &now.format("%H.%M.%S").to_string())
        .replace("{type}", if kind == "recording" { "Recording" } else { "Screenshot" }).replace("{width}", &size(width)).replace("{height}", &size(height))
        .replace("{n}", &n.to_string());
    let clean = |s: String| s.chars().map(|c| if "\\/:*?\"<>|\n\r\t".contains(c) { '-' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = clean(fill(pattern)).chars().take(180).collect();
    if name.trim_matches(['-', ' ', '.']).is_empty() { clean(fill(DEFAULT_NAME)) } else { name }
}

impl Library {
    /// The name a new capture gets when nothing else names it.
    pub fn default_title(&self, kind: &str, width: u32, height: u32) -> String {
        let now = chrono::Local::now();
        let today = now.date_naive();
        let n = 1 + self.items.iter().filter(|i| chrono::DateTime::from_timestamp_millis(i.created).map(|t| t.with_timezone(&chrono::Local).date_naive() == today).unwrap_or(false)).count();
        name_from(&self.name_pattern, kind, now, width, height, n)
    }
    pub fn open(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        let items: Option<Vec<Item>> = match read_index(&dir.join("library.json")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
            Err(_) => None,
            Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        };
        // Captures whose files have gone are dropped later, off the start (see `missing` and `forget`): checking every
        // file here held up Still's start with a long history.
        if let Some(items) = items { return Library { dir, items, name_pattern: DEFAULT_NAME.to_string(), keep_days: 0, pruned: Vec::new(), unkept: AtomicBool::new(false) }; }
        // A damaged or unreadable index is kept aside, never overwritten, and the list is rebuilt from the capture
        // folders so nothing is orphaned. Saving keeps it aside first, and waits if it can't be yet (another program
        // holding it), so the titles, stars and descriptions in it are never lost.
        let lib = Library { items: rebuild(&dir), dir, name_pattern: DEFAULT_NAME.to_string(), keep_days: 0, pruned: Vec::new(), unkept: AtomicBool::new(true) };
        let _ = lib.save();
        lib
    }
    /// The ids of captures whose file is no longer on disk. Takes a copy of the list so it can run without the lock.
    pub fn missing(paths: &Library, items: &[Item]) -> Vec<String> { items.iter().filter(|i| !lib_file(&paths.dir, i).exists()).map(|i| i.id.clone()).collect() }
    /// Drops these captures from the list, saving it only if anything went.
    pub fn forget(&mut self, ids: &[String]) -> bool {
        let before = self.items.len();
        self.items.retain(|i| !ids.contains(&i.id));
        let changed = self.items.len() != before;
        if changed { let _ = self.save(); }
        changed
    }
    /// Writes the index to a temporary file and renames it over the old one, so a crash or a full disk
    /// never leaves a half-written library.json.
    fn save(&self) -> Result<(), String> {
        if self.unkept.load(Ordering::Relaxed) {
            if !keep_aside(&self.dir) { return Err("History’s list couldn’t be read, and Still won’t write over it. Close any program using Still’s files and try again.".into()); }
            self.unkept.store(false, Ordering::Relaxed);
        }
        let text = serde_json::to_string_pretty(&self.items).map_err(|e| e.to_string())?;
        let temp = self.dir.join("library.json.tmp");
        fs::write(&temp, text).map_err(|e| e.to_string())?;
        fs::rename(&temp, self.dir.join("library.json")).map_err(|e| e.to_string())
    }
    /// The same folder without the list, for working out paths (and checking files on disk) outside the lock.
    pub fn paths(&self) -> Library { Library { dir: self.dir.clone(), items: Vec::new(), name_pattern: String::new(), keep_days: 0, pruned: Vec::new(), unkept: AtomicBool::new(false) } }
    pub fn folder(&self, item: &Item) -> PathBuf { self.dir.join(&item.id) }
    pub fn file(&self, item: &Item) -> PathBuf { lib_file(&self.dir, item) }
    pub fn original(&self, item: &Item) -> PathBuf { self.folder(item).join(&item.original_name) }
    pub fn thumb(&self, item: &Item) -> Option<PathBuf> { THUMBS.iter().map(|name| self.folder(item).join(name)).find(|f| f.exists()) }
    /// Screenshots that should have a thumbnail and don't, newest first.
    pub fn missing_thumbs(&self) -> Vec<Item> { self.items.iter().filter(|i| wants_thumb(i) && self.thumb(i).is_none()).cloned().collect() }
    /// Keeps a thumbnail made from `item`, unless the capture was edited or deleted while it was being made.
    pub fn store_thumb(&self, item: &Item, bytes: &[u8], ext: &str) -> Option<PathBuf> {
        if self.get(&item.id)?.modified != item.modified { return None; }
        let (temp, file) = (self.folder(item).join("thumb.tmp"), self.folder(item).join(format!("thumb.{ext}")));
        fs::write(&temp, bytes).ok()?;
        self.remove_thumbs(item);
        fs::rename(&temp, &file).ok()?;
        Some(file)
    }
    fn remove_thumbs(&self, item: &Item) { for name in THUMBS { let _ = fs::remove_file(self.folder(item).join(name)); } }

    pub fn add(&mut self, bytes: &[u8], kind: &str, ext: &str, title: Option<String>, width: u32, height: u32) -> Result<Item, String> {
        let item = Item {
            id: uuid::Uuid::new_v4().to_string(), kind: kind.into(),
            title: title.unwrap_or_else(|| self.default_title(kind, width, height)),
            file_name: format!("capture.{ext}"), original_name: format!("original.{ext}"),
            created: now_ms(), modified: None, width, height, text: String::new(), duration: 0.0, starred: false, description: String::new(),
        };
        let written = fs::create_dir_all(self.folder(&item)).and_then(|_| fs::write(self.file(&item), bytes))
            .and_then(|_| if kind != "recording" { fs::write(self.original(&item), bytes) } else { Ok(()) });
        if let Err(e) = written { let _ = fs::remove_dir_all(self.folder(&item)); return Err(e.to_string()); }
        self.items.insert(0, item.clone());
        if let Err(e) = self.save() { self.items.remove(0); let _ = fs::remove_dir_all(self.folder(&item)); return Err(e); }
        let gone = self.prune(item.created);
        self.pruned.extend(gone);
        Ok(item)
    }
    /// Like `add`, for a file already on disk (a recording): it's moved into the library rather than read into memory
    /// and written again, which for a long recording meant gigabytes held at once.
    pub fn add_file(&mut self, source: &Path, kind: &str, ext: &str, title: Option<String>, width: u32, height: u32) -> Result<Item, String> {
        let item = Item {
            id: uuid::Uuid::new_v4().to_string(), kind: kind.into(),
            title: title.unwrap_or_else(|| self.default_title(kind, width, height)),
            file_name: format!("capture.{ext}"), original_name: format!("original.{ext}"),
            created: now_ms(), modified: None, width, height, text: String::new(), duration: 0.0, starred: false, description: String::new(),
        };
        let target = self.file(&item);
        // A move is instant on the same drive; across drives it falls back to a copy, and the source stays until the
        // list is saved too, so there is never a moment when a failure could take the only copy.
        let moved = fs::create_dir_all(self.folder(&item))
            .and_then(|_| match fs::rename(source, &target) { Ok(()) => Ok(true), Err(_) => fs::copy(source, &target).map(|_| false) });
        let moved = match moved { Ok(moved) => moved, Err(e) => { let _ = fs::remove_dir_all(self.folder(&item)); return Err(e.to_string()); } };
        self.items.insert(0, item.clone());
        if let Err(e) = self.save() {
            self.items.remove(0);
            // Put back where it came from. If even that fails the folder stays, with the recording in it.
            if !moved || fs::rename(&target, source).is_ok() { let _ = fs::remove_dir_all(self.folder(&item)); }
            return Err(e);
        }
        if !moved { let _ = fs::remove_file(source); }
        let gone = self.prune(item.created);
        self.pruned.extend(gone);
        Ok(item)
    }
    /// Removes captures older than `keep_days` that aren't starred, and answers which went. Runs after every new
    /// capture, so History never holds more than the setting asks for.
    pub fn prune(&mut self, now: i64) -> Vec<String> {
        if self.keep_days == 0 { return vec![]; }
        let cutoff = now - self.keep_days as i64 * 86_400_000;
        let old: Vec<String> = self.items.iter().filter(|i| i.created < cutoff && !i.starred).map(|i| i.id.clone()).collect();
        for id in &old { if let Some(item) = self.get(id) { let _ = fs::remove_dir_all(self.folder(&item)); } }
        if !old.is_empty() { self.items.retain(|i| !old.contains(&i.id)); let _ = self.save(); }
        old
    }
    pub fn get(&self, id: &str) -> Option<Item> { self.items.iter().find(|i| i.id == id).cloned() }
    /// Changes a capture and saves the list. When the list can't be saved the change is undone and the error comes
    /// back, so History never shows a rename or star that would be gone after a restart. None if the capture's gone.
    pub fn update(&mut self, id: &str, f: impl FnOnce(&mut Item)) -> Result<Option<Item>, String> {
        let Some(at) = self.items.iter().position(|i| i.id == id) else { return Ok(None) };
        let before = self.items[at].clone();
        f(&mut self.items[at]);
        let out = self.items[at].clone();
        if let Err(e) = self.save() { self.items[at] = before; return Err(e); }
        Ok(Some(out))
    }
    pub fn replace_file(&mut self, id: &str, bytes: &[u8], ext: &str) -> Result<Item, String> {
        let item = self.get(id).ok_or("That capture no longer exists.")?;
        let name = format!("capture.{ext}");
        // The new file is written beside the old one and renamed into place, so a full disk or a crash mid-write
        // never leaves the capture empty or half written.
        let (temp, target) = (self.folder(&item).join("edit.tmp"), self.folder(&item).join(&name));
        fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, &target)).map_err(|e| { let _ = fs::remove_file(&temp); e.to_string() })?;
        self.remove_thumbs(&item);
        let updated = self.update(id, |i| { i.file_name = name.clone(); i.modified = Some(now_ms()); });
        if name != item.file_name {
            // The old file goes only once the list points at the new one; if the list couldn't be saved, it stays.
            match &updated { Ok(Some(_)) => { let _ = fs::remove_file(self.file(&item)); } _ => { let _ = fs::remove_file(&target); } }
        }
        updated?.ok_or_else(|| "That capture no longer exists.".to_string())
    }
    pub fn project(&self, id: &str) -> Option<Value> {
        let item = self.get(id)?;
        serde_json::from_str(&fs::read_to_string(self.folder(&item).join("project.json")).ok()?).ok()
    }
    pub fn save_project(&self, id: &str, project: &Value) -> Result<(), String> {
        let item = self.get(id).ok_or("That capture no longer exists.")?;
        // Written beside the old one and renamed into place: a crash mid-save mustn't lose the editor's work.
        let (temp, file) = (self.folder(&item).join("project.json.tmp"), self.folder(&item).join("project.json"));
        fs::write(&temp, project.to_string()).and_then(|_| fs::rename(&temp, &file)).map_err(|e| { let _ = fs::remove_file(&temp); e.to_string() })
    }
    pub fn remove(&mut self, id: &str) {
        if let Some(item) = self.get(id) { let _ = fs::remove_dir_all(self.folder(&item)); }
        self.items.retain(|i| i.id != id);
        let _ = self.save();
    }
    pub fn search(&self, query: &str, kind: &str) -> Vec<Item> {
        let q = query.trim().to_lowercase();
        self.items.iter().filter(|i| (kind == "all" || i.kind == kind || (kind == "screenshot" && i.kind != "recording") || (kind == "starred" && i.starred))
            && (q.is_empty() || i.title.to_lowercase().contains(&q) || i.text.to_lowercase().contains(&q) || i.description.to_lowercase().contains(&q))).cloned().collect()
    }
}

/// Screenshots too big to show as they are. A size of 0 means it isn't known, as with a recovered capture.
pub fn wants_thumb(item: &Item) -> bool { item.kind != "recording" && (item.width == 0 || item.width.max(item.height) > crate::capture::THUMB_MAX) }
fn lib_file(dir: &Path, item: &Item) -> PathBuf { dir.join(&item.id).join(&item.file_name) }

/// Reads the index, asking again a few times when another program has it open for a moment (a virus scan, say).
fn read_index(index: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match fs::read(index) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 3 => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(200)); }
            done => return done,
        }
    }
}

/// Puts an index Still can't use beside the list as library-damaged-<time>.json (moved, or copied when it can't be
/// moved). True once nothing is left to write over.
fn keep_aside(dir: &Path) -> bool {
    let index = dir.join("library.json");
    if matches!(fs::symlink_metadata(&index), Err(e) if e.kind() == std::io::ErrorKind::NotFound) { return true; }
    let kept = dir.join(format!("library-damaged-{}.json", now_ms()));
    fs::rename(&index, &kept).is_ok() || fs::copy(&index, &kept).is_ok()
}

/// The captures on disk, newest first, for when library.json can't be read.
fn rebuild(dir: &Path) -> Vec<Item> {
    let mut items: Vec<Item> = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|entry| {
        let folder = entry.path();
        let files: Vec<String> = fs::read_dir(&folder).ok()?.flatten().map(|f| f.file_name().to_string_lossy().to_string()).collect();
        let file_name = files.iter().find(|f| f.starts_with("capture."))?.clone();
        let ext = file_name.rsplit('.').next().unwrap_or("png").to_string();
        let original_name = files.iter().find(|f| f.starts_with("original.")).cloned().unwrap_or_else(|| file_name.clone());
        let created = entry.metadata().ok().and_then(|m| m.created().or_else(|_| m.modified()).ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or_else(now_ms);
        Some(Item { id: entry.file_name().to_string_lossy().to_string(), kind: if ["mp4", "webm"].contains(&ext.as_str()) { "recording".into() } else { "screenshot".into() },
            // Starred, because which ones were isn't known any more: History's time limit would delete the ones to keep.
            title: "Recovered capture".into(), file_name, original_name, created, modified: None, width: 0, height: 0, text: String::new(), duration: 0.0, starred: true, description: String::new() })
    }).collect();
    items.sort_by(|a, b| b.created.cmp(&a.created));
    items
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_recording_file_is_moved_into_the_library() {
        let dir = std::env::temp_dir().join(format!("still-lib-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("recording.part");
        std::fs::write(&source, b"video bytes").unwrap();
        let mut lib = super::Library::open(dir.join("library"));
        let item = lib.add_file(&source, "recording", "mp4", None, 0, 0).unwrap();
        assert!(!source.exists(), "the temporary file is gone");
        assert_eq!(std::fs::read(lib.file(&item)).unwrap(), b"video bytes");
        assert_eq!(lib.items[0].id, item.id);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn names_follow_the_file_name_pattern() {
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 10, 31, 9, 5, 7).unwrap();
        assert_eq!(name_from(DEFAULT_NAME, "screenshot", now, 800, 600, 1), "Screenshot 2026-10-31 at 09.05.07");
        assert_eq!(name_from("{type} #{n} {width}x{height}", "recording", now, 0, 0, 12), "Recording #12 x");
        assert_eq!(name_from("Bug: {date}/{time}?", "screenshot", now, 1, 1, 1), "Bug- 2026-10-31-09.05.07-");
        // Nothing usable left: the default instead of an empty or dot-only name.
        assert_eq!(name_from(" ... ", "screenshot", now, 1, 1, 1), "Screenshot 2026-10-31 at 09.05.07");
        assert_eq!(name_from(&"x".repeat(300), "screenshot", now, 1, 1, 1).chars().count(), 180);
    }

    use super::*;
    #[test]
    fn starred_captures_have_their_own_filter_and_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let a = lib.add(b"a", "screenshot", "png", Some("Keep".into()), 1, 1).unwrap();
        lib.add(b"b", "screenshot", "png", Some("Other".into()), 1, 1).unwrap();
        lib.update(&a.id, |i| i.starred = true).unwrap();
        assert_eq!(lib.search("", "starred").iter().map(|i| i.title.clone()).collect::<Vec<_>>(), vec!["Keep"]);
        let lib = Library::open(dir.clone());
        assert_eq!(lib.search("", "starred").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_captures_go_unless_starred() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let old = lib.add(b"a", "screenshot", "png", Some("Old".into()), 1, 1).unwrap();
        let kept = lib.add(b"b", "screenshot", "png", Some("Old but starred".into()), 1, 1).unwrap();
        let day = 86_400_000;
        lib.update(&old.id, |i| i.created -= 10 * day).unwrap();
        lib.update(&kept.id, |i| { i.created -= 10 * day; i.starred = true; }).unwrap();
        assert!(lib.prune(now_ms()).is_empty(), "keeps everything by default");
        lib.keep_days = 7;
        let fresh = lib.add(b"c", "screenshot", "png", Some("New".into()), 1, 1).unwrap();
        let titles: Vec<String> = lib.items.iter().map(|i| i.title.clone()).collect();
        assert_eq!(titles, vec!["New", "Old but starred"]);
        assert!(!dir.join(&old.id).exists() && dir.join(&fresh.id).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_original_edits_and_project() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let item = lib.add(b"original", "screenshot", "png", Some("Bug report".into()), 10, 5).unwrap();
        lib.replace_file(&item.id, b"edited", "jpg").unwrap();
        lib.save_project(&item.id, &serde_json::json!({ "marks": [{ "type": "arrow" }] })).unwrap();
        let again = Library::open(dir);
        let reloaded = again.get(&item.id).unwrap();
        assert_eq!(fs::read(again.original(&reloaded)).unwrap(), b"original");
        assert_eq!(fs::read(again.file(&reloaded)).unwrap(), b"edited");
        assert_eq!(reloaded.file_name, "capture.jpg");
        assert_eq!(again.project(&item.id).unwrap()["marks"][0]["type"], "arrow");
    }
    #[test]
    fn thumbnails_follow_their_capture() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir);
        let big = lib.add(b"a", "screenshot", "png", None, 3840, 2160).unwrap();
        lib.add(b"b", "screenshot", "png", None, 300, 200).unwrap();
        lib.add(b"c", "recording", "mp4", None, 0, 0).unwrap();
        assert_eq!(lib.missing_thumbs().iter().map(|i| i.id.clone()).collect::<Vec<_>>(), vec![big.id.clone()]);
        let file = lib.store_thumb(&big, b"small", "jpg").unwrap();
        assert_eq!(lib.thumb(&big), Some(file.clone()));
        assert!(lib.missing_thumbs().is_empty());
        // A different format replaces the old thumbnail rather than sitting beside it.
        let png = lib.store_thumb(&big, b"small", "png").unwrap();
        assert!(!file.exists() && png.exists());
        // Editing drops the thumbnail, and one made from the old picture can't come back afterwards.
        lib.replace_file(&big.id, b"edited", "png").unwrap();
        assert_eq!(lib.thumb(&big), None);
        assert_eq!(lib.store_thumb(&big, b"stale", "jpg"), None);
        assert_eq!(lib.thumb(&big), None);
        // Deleting takes the thumbnail with it.
        let edited = lib.get(&big.id).unwrap();
        let file = lib.store_thumb(&edited, b"fresh", "jpg").unwrap();
        lib.remove(&big.id);
        assert!(!file.exists());
        assert_eq!(lib.store_thumb(&edited, b"late", "jpg"), None);
        assert!(!lib.folder(&edited).exists());
    }
    #[test]
    fn a_thumbnail_is_not_mistaken_for_the_capture_when_rebuilding() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let item = lib.add(b"png", "screenshot", "png", None, 3840, 2160).unwrap();
        lib.store_thumb(&item, b"small", "jpg").unwrap();
        fs::write(dir.join("library.json"), "{ not json").unwrap();
        let again = Library::open(dir);
        assert_eq!(again.items[0].file_name, "capture.png");
    }
    /// cargo test --lib --release -- --ignored --nocapture library_timings
    #[test]
    #[ignore]
    fn library_timings() {
        let mut lib = Library::open(std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4())));
        for _ in 0..1000 { lib.add(b"png", "screenshot", "png", None, 3840, 2160).unwrap(); }
        let time = |name: &str, f: &dyn Fn()| { let t = std::time::Instant::now(); for _ in 0..20 { f(); } println!("  {name:28} {:7.2} ms", t.elapsed().as_secs_f64() * 50.0); };
        println!("1000 captures");
        time("write library.json", &|| lib.save().unwrap());
        time("look for every thumbnail", &|| { lib.missing_thumbs(); });
        let _ = fs::remove_dir_all(&lib.dir);
    }
    #[test]
    fn search_filters_kind_title_and_text() {
        let mut lib = Library::open(std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4())));
        let a = lib.add(b"a", "screenshot", "png", Some("Invoice".into()), 1, 1).unwrap();
        lib.update(&a.id, |i| i.text = "total due".into()).unwrap();
        lib.add(b"b", "recording", "mp4", Some("Demo".into()), 0, 0).unwrap();
        assert_eq!(lib.search("due", "all").len(), 1);
        assert_eq!(lib.search("", "recording")[0].title, "Demo");
        lib.remove(&a.id);
        assert_eq!(lib.items.len(), 1);
    }
    #[test]
    fn damaged_index_is_kept_and_rebuilt() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let item = lib.add(b"png", "screenshot", "png", None, 1, 1).unwrap();
        fs::write(dir.join("library.json"), "{ not json").unwrap();
        let again = Library::open(dir.clone());
        assert_eq!(again.items.len(), 1);
        assert_eq!(again.items[0].id, item.id);
        assert!(fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("library-damaged-")));
        // The rebuilt list is saved, so it's still there next time.
        assert_eq!(Library::open(dir.clone()).items.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn an_unreadable_index_is_kept_aside_too() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let item = lib.add(b"png", "screenshot", "png", None, 1, 1).unwrap();
        // Something that is there but can't be read as a file stands in for one another program holds.
        fs::remove_file(dir.join("library.json")).unwrap();
        fs::create_dir(dir.join("library.json")).unwrap();
        fs::write(dir.join("library.json").join("inside"), b"kept").unwrap();
        let mut again = Library::open(dir.clone());
        assert_eq!(again.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), vec![item.id]);
        assert!(fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("library-damaged-")));
        again.add(b"new", "screenshot", "png", None, 1, 1).unwrap();
        assert_eq!(Library::open(dir.clone()).items.len(), 2);
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn edits_and_projects_leave_no_temporary_files() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let item = lib.add(b"original", "screenshot", "png", None, 1, 1).unwrap();
        lib.replace_file(&item.id, b"edited", "png").unwrap();
        lib.save_project(&item.id, &serde_json::json!({ "marks": [] })).unwrap();
        let names: Vec<String> = fs::read_dir(lib.folder(&item)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
        assert_eq!(fs::read(lib.file(&item)).unwrap(), b"edited");
        let _ = fs::remove_dir_all(dir);
    }
    #[test]
    fn captures_a_new_capture_prunes_are_handed_on() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let old = lib.add(b"a", "screenshot", "png", None, 1, 1).unwrap();
        lib.update(&old.id, |i| i.created -= 10 * 86_400_000).unwrap();
        lib.keep_days = 7;
        lib.add(b"b", "screenshot", "png", None, 1, 1).unwrap();
        assert_eq!(std::mem::take(&mut lib.pruned), vec![old.id]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn captures_whose_files_went_are_forgotten() {
        let dir = std::env::temp_dir().join(format!("still-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = Library::open(dir.clone());
        let kept = lib.add(b"a", "screenshot", "png", None, 1, 1).unwrap();
        let gone = lib.add(b"b", "screenshot", "png", None, 1, 1).unwrap();
        fs::remove_file(lib.file(&gone)).unwrap();
        let mut again = Library::open(dir.clone());
        let missing = Library::missing(&again.paths(), &again.items);
        assert_eq!(missing, vec![gone.id.clone()]);
        assert!(again.forget(&missing));
        assert_eq!(again.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), vec![kept.id]);
        assert_eq!(Library::open(dir.clone()).items.len(), 1, "saved");
        let _ = fs::remove_dir_all(dir);
    }
}
