mod capture;
mod clipboard;
mod combine;
mod desktop;
mod library;
mod marks;
mod mcpb;
mod previous;
mod qr;
mod record;
mod scroll;
mod settings;
mod similar;
mod describe;
mod transcribe;
mod trash;
mod mcp;
mod video;
mod diag;

use capture::Grab;
use image::RgbaImage;
use library::{Item, Library};
use serde_json::{json, Value};
use settings::Settings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{IconMenuItem, IconMenuItemBuilder, Menu, MenuBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

// ---- State ------------------------------------------------------------------------------------

/// Where the running recording is on the desktop, for the windows that float over it.
#[derive(Clone, Copy)]
struct Recorded { area: marks::Area, display: marks::Area, scale: f64 }

#[derive(Default)]
struct Session {
    busy: bool,
    /// The capture under way is one with an overlay to choose from, and whether that has appeared yet.
    selecting: bool,
    shown: bool,
    /// When the capture was asked for, to note in the log one that was slow to appear.
    began: Option<std::time::Instant>,
    purpose: String,
    grabs: Vec<Grab>,
    overlays: Vec<String>,
    /// Hidden overlay pages that have loaded and are waiting for a capture.
    warm: Vec<String>,
    /// The pre-warmed page that has just been given a screen and hasn't answered yet.
    handing: Option<String>,
    /// Overlays waiting to show until their page has drawn the frozen screen, and the one that takes the keyboard.
    unshown: Vec<String>,
    /// Overlays whose page had drawn before the capture got round to waiting for it.
    drawn: Vec<String>,
    focus_overlay: Option<String>,
    /// Counts selections, so one that was cancelled while its overlays were still being built can tell.
    generation: u64,
    /// Timer: seconds between choosing what to capture and taking it from the live screen; 0 = straight away.
    timer: u64,
    previews: Vec<(String, String)>,
    recording: Option<Value>,
    recorded: Option<Recorded>,
    /// The container of the recording being written chunk by chunk, and when it started, so that a recording whose
    /// controls stop answering can still be saved with a sensible name and duration.
    recording_ext: String,
    recording_began: Option<std::time::Instant>,
    /// Still's own recorder, when it is the one recording (Windows). Held outside any work done under this lock:
    /// stopping it waits for the video file to be finished.
    recorder: Option<Arc<record::Handle>>,
    marks: Option<marks::Options>,
    listener: Option<marks::Listener>,
    /// The pointer's path and clicks for the video editor's zooms, kept with the recording when it's saved.
    trail: Option<marks::Trail>,
    /// Still's own recorder is leaving the pointer out, for the video editor to draw from the trail.
    cursor_separate: bool,
    failed_shortcuts: Vec<String>,
    update: Value,
    pending_update: Option<Arc<tauri_plugin_updater::Update>>,
    selftest: Option<PathBuf>,
    stop_item: Option<IconMenuItem<tauri::Wry>>,
    export_targets: HashMap<String, PathBuf>,
    scroll: Option<Arc<scroll::Control>>,
    /// Keeps the desktop icons hidden for as long as a recording runs.
    icons: Option<desktop::Hidden>,
    /// QR scans waiting for the text from their OCR page, by page.
    qr: std::collections::HashMap<String, std::sync::mpsc::Receiver<Vec<String>>>,
}

/// Runs slow work (decoding and encoding pictures, writing files, waiting on a file dialog) on a thread of its own.
/// Commands share a few worker threads with the pages' picture loads, so slow work there held up the capture overlay
/// and every other window.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tauri::async_runtime::spawn_blocking(work).await.expect("background work stopped")
}
fn occupied(s: &Session) -> bool { s.busy || s.recording.is_some() || s.scroll.is_some() }

struct State { settings: Mutex<Settings>, library: Mutex<Library>, session: Mutex<Session> }

fn st(app: &AppHandle) -> &State { app.state::<State>().inner() }

/// Still's own temporary folder: screen grabs, OCR input and drag files go here rather than the shared
/// system temp folder, readable only by this account (0700 on Linux), and emptied at start and exit.
static PRIVATE_TEMP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
fn private_temp() -> PathBuf { PRIVATE_TEMP.get().cloned().unwrap_or_else(std::env::temp_dir) }
fn init_private_temp(cache: PathBuf) {
    let dir = cache.join("still-tmp");
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)); }
    let _ = PRIVATE_TEMP.set(dir);
}
fn clear_private_temp() {
    if let Ok(entries) = std::fs::read_dir(private_temp()) { for e in entries.flatten() { let _ = std::fs::remove_file(e.path()); } }
}

fn setting(app: &AppHandle, path: &str) -> Value { st(app).settings.lock().unwrap().get(path).clone() }
// Every notice also goes in the problem log (see diag), so a report shows what the user was told and when.
fn notify(app: &AppHandle, title: &str, body: &str) { diag::notice(title, body); let _ = app.notification().builder().title(title).body(body).show(); }
fn broadcast(app: &AppHandle, event: &str, payload: Value) {
    // A new capture can take old ones with it (Settings → General → Keep history): their windows close rather than
    // stay open on files that are gone.
    if event == "library:changed" { let gone = st(app).library.try_lock().map(|mut l| std::mem::take(&mut l.pruned)).unwrap_or_default(); close_removed(app, &gone); }
    let _ = app.emit(event, payload);
}
fn platform() -> &'static str { if cfg!(windows) { "win32" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" } }
/// Whether the desktop is a Wayland session. Most of them run X11 apps too (DISPLAY is set), but capture still goes
/// through the desktop's picker and global shortcuts only fire while an X11 app is in front, so the hints apply.
fn is_wayland() -> bool {
    let set = |name: &str| std::env::var(name).map(|v| !v.is_empty()).unwrap_or(false);
    cfg!(target_os = "linux") && (std::env::var("XDG_SESSION_TYPE").map(|v| v == "wayland").unwrap_or(false) || set("WAYLAND_DISPLAY"))
}
/// Whether Still's own windows are on Wayland itself (see `run`), where the desktop, not Still, decides where each
/// window goes and whether it stays on top.
fn wayland_windows() -> bool {
    let set = |name: &str| std::env::var(name).map(|v| !v.is_empty()).unwrap_or(false);
    cfg!(target_os = "linux") && set("WAYLAND_DISPLAY") && match std::env::var("GDK_BACKEND") { Ok(b) => !b.trim_start().starts_with("x11"), Err(_) => !set("DISPLAY") }
}

// ---- Windows ----------------------------------------------------------------------------------

fn builder<'a>(app: &'a AppHandle, label: &str, page: &str, params: Value) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let script = format!("window.__STILL_PARAMS__ = {}; window.__STILL_PLATFORM__ = {:?};", params, platform());
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())).initialization_script(script).visible(false)
}

/// Settings, History and the editor use Windows' Acrylic glass (see-through and blurred) behind a translucent page. Elsewhere the
/// window stays solid (Linux has no system glass; on Windows 10 Mica is ignored and the page background shows).
fn glass<'a>(builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    #[cfg(windows)] { return builder.transparent(true).effects(tauri::window::EffectsBuilder::new().effect(tauri::window::Effect::Acrylic).build()); }
    #[allow(unreachable_code)] builder
}

/// While an overlay is open, Escape cancels the capture even if the overlay never got keyboard focus.
/// The shortcut lives only as long as the selection: end_selection removes it. Both happen on the main thread, one after
/// the other, and neither is waited for: a capture that waited here while a window was being built could hang.
fn watch_escape(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !st(&handle).session.lock().unwrap().selecting { return; } // Over before it got this far.
        WATCHING_ESCAPE.store(true, std::sync::atomic::Ordering::SeqCst);
        if handle.global_shortcut().is_registered("Escape") { return; }
        let watched = handle.global_shortcut().on_shortcut("Escape", |app, _shortcut, event| {
            if event.state != ShortcutState::Pressed { return; }
            let app = app.clone();
            // Off the handler's thread, so removing the shortcut inside end_selection never waits on the handler itself.
            std::thread::spawn(move || { let open = st(&app).session.lock().unwrap().selecting; if open { end_selection(&app); } else { unwatch_escape(&app); } });
        });
        if let Err(e) = watched { diag::log("warning", &format!("Escape couldn’t be watched for this capture (another app may hold it): {e}")); }
    });
}
/// Whether Escape is held for an open selection, so shortcuts registered again meanwhile (Settings closing, a
/// shortcut being recorded) don't take away the way out of the capture.
static WATCHING_ESCAPE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn unwatch_escape(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if st(&handle).session.lock().unwrap().selecting { return; } // The next capture has begun and needs it.
        WATCHING_ESCAPE.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = handle.global_shortcut().unregister("Escape");
    });
}

fn focus_or<F: FnOnce() -> Option<WebviewWindow>>(app: &AppHandle, label: &str, make: F) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); return Some(w); }
    let w = make()?;
    let _ = w.show(); let _ = w.set_focus();
    Some(w)
}

fn open_settings(app: &AppHandle, page: Option<&str>) {
    let params = json!({ "page": page.unwrap_or("") });
    if let Some(w) = focus_or(app, "settings", || glass(builder(app, "settings", "settings.html", params)).title("Still Settings").inner_size(760.0, 600.0).min_inner_size(700.0, 540.0).decorations(false).build().ok()) {
        if let Some(p) = page { let _ = w.emit("settings:page", p); }
    }
}
fn open_history(app: &AppHandle) {
    focus_or(app, "history", || glass(builder(app, "history", "history.html", json!({}))).title("Capture History").inner_size(980.0, 660.0).min_inner_size(640.0, 420.0).decorations(false).build().ok());
}
fn open_editor(app: &AppHandle, id: Option<&str>, recognize: bool) { open_editor_with(app, id, recognize, ""); }
/// `sheet` "size" opens it with Save for Size up (from the Floating Preview or History, without opening it first).
fn open_editor_with(app: &AppHandle, id: Option<&str>, recognize: bool, sheet: &str) {
    let label = format!("editor-{}", id.unwrap_or("demo"));
    let title = id.and_then(|i| st(app).library.lock().unwrap().get(i)).map(|i| i.title).unwrap_or_else(|| "Still — Annotate".into());
    close_preview(app, id.unwrap_or(""));
    // Fit the editor inside the work area of the screen the pointer is on, and open it there.
    let monitor = pointer_monitor(app);
    let (w, h) = monitor.as_ref()
        .map(|m| { let a = m.work_area(); let s = m.scale_factor(); ((a.size.width as f64 / s - 40.0).min(1180.0), (a.size.height as f64 / s - 40.0).min(800.0)) })
        .unwrap_or((1180.0, 800.0));
    // Already open: the sheet goes up in that window.
    if !sheet.is_empty() { if let Some(w) = app.get_webview_window(&label) { let _ = w.emit("editor:sheet", sheet); } }
    focus_or(app, &label, || place_on(glass(builder(app, &label, "editor.html", json!({ "id": id.unwrap_or(""), "demo": if id.is_none() { "1" } else { "0" }, "recognize": if recognize { "1" } else { "0" }, "sheet": sheet })))
        .title(title).inner_size(w, h).min_inner_size(w.min(900.0), h.min(520.0)).decorations(false), monitor.as_ref(), w, h));
}
/// The screen the pointer is on, or the main screen when that can't be told.
fn pointer_monitor(app: &AppHandle) -> Option<tauri::Monitor> {
    app.cursor_position().ok().and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten()).or_else(|| app.primary_monitor().ok().flatten())
}
/// Builds a window and centres it on `monitor` before it shows. Centring it in the builder used the main screen
/// instead, so a window sized for a bigger second screen opened on the main one with its top edge off screen.
fn place_on(builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>, monitor: Option<&tauri::Monitor>, w: f64, h: f64) -> Option<WebviewWindow> {
    let Some(m) = monitor else { return builder.center().build().ok() };
    let win = builder.build().ok()?;
    let (a, s) = (m.work_area(), m.scale_factor());
    let (pw, ph) = ((w * s) as i32, (h * s) as i32);
    let _ = win.set_position(PhysicalPosition::new(a.position.x + (a.size.width as i32 - pw).max(0) / 2, a.position.y + (a.size.height as i32 - ph).max(0) / 2));
    // Moving to a screen with a different scale can change the window's size; this keeps it as asked.
    let _ = win.set_size(tauri::LogicalSize::new(w, h));
    Some(win)
}

/// Recordings open here rather than in the image editor.
fn open_video(app: &AppHandle, id: &str) {
    let label = format!("video-{id}");
    let title = st(app).library.lock().unwrap().get(id).map(|i| i.title).unwrap_or_else(|| "Still — Video Editor".into());
    close_preview(app, id);
    let monitor = pointer_monitor(app);
    let (w, h) = monitor.as_ref().map(|m| { let a = m.work_area(); let s = m.scale_factor(); ((a.size.width as f64 / s - 40.0).min(960.0), (a.size.height as f64 / s - 40.0).min(700.0)) }).unwrap_or((960.0, 700.0));
    // Exporting an edited video records it again, which WebKitGTK only allows with media capture switched on.
    focus_or(app, &label, || {
        let win = place_on(glass(builder(app, &label, "video.html", json!({ "id": id }))).title(title).inner_size(w, h).min_inner_size(w.min(720.0), h.min(560.0)).decorations(false), monitor.as_ref(), w, h)?;
        media_on(&win);
        Some(win)
    });
}

// ---- Floating Preview -------------------------------------------------------------------------------

fn preview_size(app: &AppHandle) -> (f64, f64) {
    match setting(app, "quickAccess.size").as_str() { Some("small") => (250.0, 160.0), Some("large") => (340.0, 236.0), _ => (290.0, 196.0) }
}

fn layout_previews(app: &AppHandle) {
    let Ok(pos) = app.cursor_position() else { return };
    let Some(monitor) = app.monitor_from_point(pos.x, pos.y).ok().flatten().or_else(|| app.primary_monitor().ok().flatten()) else { return };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (w, h) = preview_size(app);
    let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
    let left = setting(app, "quickAccess.side").as_str() != Some("right");
    let mut y = area.position.y + area.size.height as i32 - ph - (16.0 * scale) as i32;
    let previews = st(app).session.lock().unwrap().previews.clone();
    for (label, _) in previews {
        if let Some(win) = app.get_webview_window(&label) {
            let x = if left { area.position.x + (16.0 * scale) as i32 } else { area.position.x + area.size.width as i32 - pw - (16.0 * scale) as i32 };
            let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
            let _ = win.set_position(PhysicalPosition::new(x, y));
            y -= ph + (12.0 * scale) as i32;
        }
    }
}

fn show_preview(app: &AppHandle, item: &Item, sound: bool) {
    let label = format!("quick-{}", uuid::Uuid::new_v4().simple());
    let (w, h) = preview_size(app);
    let sound = sound && setting(app, "playSounds").as_bool().unwrap_or(true);
    let built = builder(app, &label, "quick.html", json!({ "id": item.id, "sound": if sound { "1" } else { "0" } }))
        .title("Floating Preview").inner_size(w, h).decorations(false).transparent(true).shadow(false).resizable(false)
        .always_on_top(true).skip_taskbar(true).focusable(false).focused(false).visible_on_all_workspaces(true).build();
    let Ok(win) = built else { return };
    {
        let mut s = st(app).session.lock().unwrap();
        s.previews.insert(0, (label.clone(), item.id.clone()));
        while s.previews.len() > 5 { if let Some((old, _)) = s.previews.pop() { if let Some(w) = app.get_webview_window(&old) { let _ = w.close(); } } }
    }
    layout_previews(app);
    let _ = win.show();
    let handle = app.clone();
    win.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e {
        handle.state::<State>().session.lock().unwrap().previews.retain(|(l, _)| l != &label);
        layout_previews(&handle);
    });
}

fn close_preview(app: &AppHandle, id: &str) {
    let labels: Vec<String> = st(app).session.lock().unwrap().previews.iter().filter(|(_, i)| i == id).map(|(l, _)| l.clone()).collect();
    for l in labels { if let Some(w) = app.get_webview_window(&l) { let _ = w.close(); } }
}
/// Closes every window showing these captures (Floating Previews, the editor, the video editor): they've been removed.
fn close_removed(app: &AppHandle, ids: &[String]) {
    for id in ids {
        close_preview(app, id);
        for label in [format!("editor-{id}"), format!("video-{id}")] { if let Some(w) = app.get_webview_window(&label) { let _ = w.close(); } }
    }
}

/// Returns whether there was anything to hide or show.
fn hide_floating(app: &AppHandle, hidden: bool) -> bool {
    let mut any = false;
    for (label, win) in app.webview_windows() {
        if label.starts_with("quick-") || label.starts_with("pin-") { let _ = if hidden { win.hide() } else { win.show() }; any = true; }
    }
    any
}

// ---- Capture ------------------------------------------------------------------------------------

fn overlay_window<'a>(app: &'a AppHandle, label: &str, params: Value) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    builder(app, label, "overlay.html", params).title("Capture Selection").decorations(false).resizable(false)
        .always_on_top(true).skip_taskbar(true).shadow(false).visible_on_all_workspaces(true)
}
fn place_overlay(win: &WebviewWindow, g: &Screen) {
    let _ = win.set_position(PhysicalPosition::new(g.x, g.y));
    let _ = win.set_size(PhysicalSize::new(g.w, g.h));
    // Wayland ignores both and doesn't keep the window above the panels: filling the screen is the one way to cover it.
    if wayland_windows() { let _ = win.set_fullscreen(true); }
}

/// Starting a webview is the slowest part of opening the overlay, so one page per display is loaded ahead of time and
/// waits hidden. Each is used once, for one capture, then replaced.
static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn warm_overlays(app: &AppHandle) {
    use std::sync::atomic::Ordering::Relaxed;
    if WARMING.swap(true, Relaxed) { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        // Let the windows of the capture that just ended go first, and stay out of the way of saving it.
        std::thread::sleep(Duration::from_millis(500));
        let waiting = { let s = st(&app).session.lock().unwrap(); app.webview_windows().keys().filter(|l| l.starts_with("overlay-warm-") && !s.overlays.contains(l)).count() };
        let mut loading = Vec::new();
        for m in app.available_monitors().unwrap_or_default().iter().skip(waiting) {
            if st(&app).session.lock().unwrap().busy { break; }
            let label = format!("overlay-warm-{}", uuid::Uuid::new_v4().simple());
            // Not focused: this window is hidden, and must not take the keyboard from the one in use.
            match overlay_window(&app, &label, json!({})).focused(false).build() {
                Ok(win) => { let _ = win.set_position(*m.position()); let _ = win.set_size(*m.size()); loading.push(label); }
                Err(e) => diag::log("error", &format!("A capture overlay couldn’t be prepared ahead of time: {e}")),
            }
        }
        WARMING.store(false, Relaxed);
        // A page that never loads would count as waiting for ever, and every capture after it would have to start its
        // own page from nothing. It's closed instead, so the next one is prepared afresh.
        for _ in 0..100 {
            { let s = st(&app).session.lock().unwrap(); loading.retain(|l| !s.warm.contains(l) && !s.overlays.contains(l)); }
            loading.retain(|l| app.get_webview_window(l).is_some());
            if loading.is_empty() { return; }
            std::thread::sleep(Duration::from_millis(100));
        }
        diag::log("warning", "A capture overlay prepared ahead of time never loaded, so it was closed.");
        for label in loading { if let Some(w) = app.get_webview_window(&label) { let _ = app.run_on_main_thread(move || { let _ = w.destroy(); }); } }
    });
}

/// Gives a waiting page this display. A page can't be trusted just because it loaded earlier, so it has to answer;
/// if it doesn't, the capture goes on with a fresh page rather than leaving a blank window over the screen.
fn warm_overlay(app: &AppHandle, g: &Screen, init: &Value, generation: u64) -> Option<String> {
    // A page that has gone meanwhile is passed over, so a good one waiting under it is still used.
    let (label, win) = loop {
        let label = st(app).session.lock().unwrap().warm.pop()?;
        if let Some(win) = app.get_webview_window(&label) { break (label, win); }
    };
    {
        let mut s = st(app).session.lock().unwrap();
        if s.generation != generation || !s.busy { s.warm.push(label); return None; } // Cancelled: left for the next one.
        s.handing = Some(label.clone());
        // On the list before it's asked: it can have drawn, or failed to, before its answer is noticed here.
        s.overlays.push(label.clone());
    }
    place_overlay(&win, g);
    let mut init = init.clone();
    init["warm"] = json!(true);
    let _ = app.emit_to(label.as_str(), "overlay:init", init);
    for _ in 0..150 {
        if st(app).session.lock().unwrap().handing.is_none() { return Some(label); }
        std::thread::sleep(Duration::from_millis(2));
    }
    { let mut s = st(app).session.lock().unwrap(); s.handing = None; s.overlays.retain(|l| *l != label); s.drawn.retain(|l| *l != label); }
    // On the main thread, and finished before going on: a webview destroyed from here while another is being built can leave both stuck.
    let _ = app.run_on_main_thread(move || { let _ = win.destroy(); });
    for _ in 0..50 { if app.get_webview_window(&label).is_none() { break; } std::thread::sleep(Duration::from_millis(2)); }
    None
}

fn start_selection(app: &AppHandle, purpose: &str, delay: u64, window_mode: bool) { begin_selection(app, purpose, delay, window_mode, false); }

/// How many overlays had to be shown without their page saying it was ready. The self-test expects none.
static SHOWN_ANYWAY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether this capture is still the one under way: it can be cancelled, and another begun, while it's still opening.
fn under_way(app: &AppHandle, generation: u64) -> bool { let s = st(app).session.lock().unwrap(); s.busy && s.generation == generation }

/// Lets go of a capture that hasn't got anywhere. Without this, a screen that never arrives leaves Still busy for good,
/// answering every shortcut with "Finish the current capture". Waits on nothing but its own clock, so it works however
/// stuck the rest is.
fn give_up_if_stuck(app: &AppHandle, generation: u64) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        let stuck = { let s = st(&app).session.lock().unwrap(); s.busy && s.generation == generation && !s.shown };
        if !stuck { return; }
        diag::log("error", "A capture got nowhere in 10 seconds and was given up.");
        end_selection(&app);
        notify(&app, "Capture failed", "Still couldn’t read the screen in time. Try again.");
    });
}

/// Takes the capture for something with no overlay (the whole screen, the previous area, a timed one), or None when
/// one is already under way. `release` ends it, and answers whether it still was this one's to end.
fn claim(app: &AppHandle) -> Option<u64> {
    let mut s = st(app).session.lock().unwrap();
    if occupied(&s) { return None; }
    s.busy = true; s.shown = false; s.generation += 1;
    Some(s.generation)
}
fn release(app: &AppHandle, generation: u64) -> bool {
    let mut s = st(app).session.lock().unwrap();
    if s.generation != generation { return false; }
    s.busy = false;
    true
}

/// A display and where it is, in physical pixels.
struct Screen { id: u32, x: i32, y: i32, w: u32, h: u32 }
impl Screen {
    fn holds(&self, p: PhysicalPosition<f64>) -> bool { p.x >= self.x as f64 && p.x < (self.x + self.w as i32) as f64 && p.y >= self.y as f64 && p.y < (self.y + self.h as i32) as f64 }
}

/// The overlay's pictures are named for their capture, so one that's ending never touches the next one's.
fn picture_prefix(generation: u64) -> String { format!("still-overlay-{}-{generation}-", std::process::id()) }
fn remove_pictures(generation: u64) {
    let prefix = picture_prefix(generation);
    for entry in std::fs::read_dir(private_temp()).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) { let _ = std::fs::remove_file(entry.path()); }
    }
}

fn begin_selection(app: &AppHandle, purpose: &str, delay: u64, window_mode: bool, from_shortcut: bool) {
    let generation = {
        let mut s = st(app).session.lock().unwrap();
        // The shortcut pressed again while the overlay opens or is up: bring it forward rather than complain.
        if s.selecting {
            let front = if s.shown { s.focus_overlay.clone() } else { None };
            drop(s);
            if let Some(label) = front { show_overlay(app, &label); }
            return;
        }
        if occupied(&s) { drop(s); notify(app, "Still", "Finish the current capture or recording first."); return; }
        s.busy = true; s.selecting = true; s.shown = false; s.drawn.clear(); s.purpose = purpose.to_string(); s.generation += 1; s.timer = 0;
        s.generation
    };
    let app = app.clone();
    let purpose = purpose.to_string();
    std::thread::spawn(move || {
        if delay > 0 && !countdown(&app, delay) { if under_way(&app, generation) { end_selection(&app); } return; }
        { st(&app).session.lock().unwrap().began = Some(std::time::Instant::now()); }
        // First of all, before anything that waits on the system or on Still's own main thread.
        give_up_if_stuck(&app, generation);
        // Escape works from before the screen is read, so a slow one can still be cancelled.
        watch_escape(&app);
        let floating = hide_floating(&app, true);
        // The overlay shows a frozen picture, so the icons only need to be gone for the grab itself.
        let _icons = desktop::hide(&app);
        // Floating windows take a moment to leave the screen, and so does a tray menu or the desktop icons. A shortcut with nothing to clear has nothing to wait for.
        if floating || !from_shortcut || _icons.is_some() { std::thread::sleep(Duration::from_millis(80)); }
        let result = capture::grab_all();
        // Cancelled, and perhaps begun again, while the screen was being read: this one stops here and touches nothing.
        if !under_way(&app, generation) { return; }
        let grabs = match result { Ok(g) => g, Err(e) => { end_selection(&app); notify(&app, "Capture failed", &e); return; } };
        let factor = grabs.first().map(|g| g.factor).unwrap_or(1.0);
        let found = app.cursor_position().ok();
        let cursor = found.unwrap_or(PhysicalPosition::new(0.0, 0.0));
        // Where the pointer is, for the page: a new window hears nothing of the mouse until it moves, and window
        // selection should light up the window under it straight away. Wayland doesn't say where it is.
        let pointer_known = found.is_some() && !is_wayland();
        let last = setting(&app, "lastSelection");
        let remember = setting(&app, "rememberSelection").as_bool().unwrap_or(false);
        let temp = private_temp();
        // Every display at once, each split across the processor's cores, with the window list read alongside, so
        // the overlay waits as little as possible. Each display's picture arrives as strips the page joins again.
        let cores = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);
        let strips = (cores / grabs.len().max(1) as u32).clamp(1, 8);
        let (pictures, windows) = std::thread::scope(|scope| {
            let listing = scope.spawn(|| if purpose == "screenshot" || purpose == "record" { capture::list_windows(factor) } else { vec![] });
            let jobs: Vec<_> = grabs.iter().map(|g| scope.spawn(move || capture::jpeg_strips(&g.image, 90, strips))).collect();
            let pictures: Vec<Vec<(u32, u32, Vec<u8>)>> = jobs.into_iter().map(|job| job.join().unwrap_or_default()).collect();
            (pictures, listing.join().unwrap_or_default())
        });
        let screens: Vec<Screen> = grabs.iter().map(|g| { let (w, h) = g.image.dimensions(); Screen { id: g.id, x: g.x, y: g.y, w, h } }).collect();
        // Kept before the first overlay shows: a quick click on it can choose an area while the others are still opening.
        {
            let mut s = st(&app).session.lock().unwrap();
            if s.generation != generation || !s.busy { return; }
            s.grabs = grabs;
        }
        let mut labels = Vec::new();
        for (i, g) in screens.iter().enumerate() {
            if !under_way(&app, generation) { break; }
            let parts: Vec<Value> = pictures[i].iter().enumerate().map(|(k, (y, rows, bytes))| {
                let file = temp.join(format!("{}{i}-{k}.jpg", picture_prefix(generation)));
                if let Err(e) = std::fs::write(&file, bytes) { diag::log("error", &format!("The picture of the screen couldn’t be written: {e}")); }
                json!({ "path": file, "y": y, "h": rows })
            }).collect();
            let (w, h) = (g.w, g.h);
            let mine: Vec<Value> = windows.iter().filter(|r| r.x < (g.x + w as i32) as f64 && r.y < (g.y + h as i32) as f64 && r.x + r.w > g.x as f64 && r.y + r.h > g.y as f64)
                .map(|r| json!({ "id": r.id, "x": r.x - g.x as f64, "y": r.y - g.y as f64, "w": r.w, "h": r.h,
                    "parts": r.parts.iter().map(|p| json!({ "x": p.x - g.x as f64, "y": p.y - g.y as f64, "w": p.w, "h": p.h })).collect::<Vec<_>>() })).collect();
            let under_cursor = g.holds(cursor);
            let init = json!({
                "displayId": g.id, "purpose": purpose, "windowMode": window_mode && !mine.is_empty(), "canSelectWindows": !mine.is_empty(), "wayland": is_wayland(), "canScroll": scroll::supported(),
                "imageParts": parts, "imageWidth": w, "imageHeight": h, "windows": mine,
                "crosshair": setting(&app, "crosshair"), "magnifier": setting(&app, "magnifier"), "adjust": setting(&app, "adjustAreaBeforeCapture").as_bool().unwrap_or(false),
                "last": if remember && last["displayId"] == json!(g.id) { last["rect"].clone() } else { Value::Null },
                "pointer": if under_cursor && pointer_known { json!({ "x": cursor.x - g.x as f64, "y": cursor.y - g.y as f64 }) } else { Value::Null },
                "primary": under_cursor || (i == 0 && !screens.iter().any(|o| o.holds(cursor)))
            });
            let label = match warm_overlay(&app, g, &init, generation) {
                Some(label) => label,
                None => {
                    // Named for this capture, so a cancelled one still closing its windows never closes this one's.
                    let label = format!("overlay-{generation}-{i}");
                    // On the list before it's built: its page can answer before the build comes back.
                    {
                        let mut s = st(&app).session.lock().unwrap();
                        if s.generation != generation || !s.busy { break; }
                        s.overlays.push(label.clone());
                    }
                    match overlay_window(&app, &label, json!({ "init": init })).build() {
                        Ok(win) => place_overlay(&win, g),
                        Err(e) => {
                            diag::log("error", &format!("The capture overlay for display {} couldn’t be opened: {e}", i + 1));
                            st(&app).session.lock().unwrap().overlays.retain(|l| *l != label);
                            continue;
                        }
                    }
                    label
                }
            };
            // Shown by overlay_drawn once its page has the picture on it, or here if the page was quicker than this.
            // Once this capture has been cancelled (and perhaps a new one started) its windows are only closed below.
            let drawn = {
                let mut s = st(&app).session.lock().unwrap();
                if s.generation != generation || !s.busy { None } else {
                    if under_cursor { s.focus_overlay = Some(label.clone()); }
                    match s.drawn.iter().position(|l| *l == label) { Some(at) => { s.drawn.remove(at); Some(true) } None => { s.unshown.push(label.clone()); Some(false) } }
                }
            };
            if drawn == Some(true) { show_overlay(&app, &label); }
            labels.push(label);
            if drawn.is_none() { break; }
        }
        // Cancelled while the overlays were being built (Escape on one that had already appeared): nothing else may
        // stay on screen, or a frozen picture would sit over everything with nothing left to close it.
        if !under_way(&app, generation) {
            for l in labels { if let Some(w) = app.get_webview_window(&l) { let _ = w.destroy(); } }
            remove_pictures(generation);
            return;
        }
        // Not one overlay could be opened: say so and let go of the capture, rather than leave it waiting invisibly
        // and refusing every new one.
        if labels.is_empty() {
            end_selection(&app);
            notify(&app, "Capture failed", "The capture overlay couldn’t be opened.");
            return;
        }
        // A page that never says it has drawn is shown anyway, so the capture isn't stuck invisible.
        std::thread::sleep(Duration::from_millis(800));
        let late: Vec<String> = { let mut s = st(&app).session.lock().unwrap(); if s.generation != generation { vec![] } else { std::mem::take(&mut s.unshown) } };
        for label in late { SHOWN_ANYWAY.fetch_add(1, std::sync::atomic::Ordering::SeqCst); diag::log("warning", "A capture overlay never said it was ready, so it was shown without waiting any longer."); show_overlay(&app, &label); }
    });
}
/// Puts an overlay on screen, with the keyboard if the pointer is on its display.
fn show_overlay(app: &AppHandle, label: &str) {
    let Some(win) = app.get_webview_window(label) else { return };
    let (focus, began) = {
        let mut s = st(app).session.lock().unwrap();
        if !s.overlays.iter().any(|l| l == label) { return; } // Cancelled just now.
        s.shown = true;
        (s.focus_overlay.as_deref() == Some(label), s.began.take())
    };
    let _ = win.show();
    if let Some(took) = began.map(|b| b.elapsed()).filter(|t| t.as_millis() > 600) { diag::log("info", &format!("The capture overlay took {} ms to appear.", took.as_millis())); }
    if focus {
        let _ = win.set_focus();
        // The page may not be ready for keys on the first try; a second attempt a moment later is cheap.
        let win = win.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(60)); let _ = win.set_focus(); });
    }
}
/// The overlay page has drawn the frozen screen, so its window can appear without a flash.
#[tauri::command]
async fn overlay_drawn(app: AppHandle, window: tauri::Window) {
    let label = window.label().to_string();
    let waiting = {
        let mut s = st(&app).session.lock().unwrap();
        match s.unshown.iter().position(|l| *l == label) {
            Some(at) => { s.unshown.remove(at); true }
            // Quicker than the capture itself, which shows it as soon as it gets there (see begin_selection).
            None => { if s.overlays.contains(&label) && !s.drawn.contains(&label) { s.drawn.push(label.clone()); } false }
        }
    };
    if waiting { show_overlay(&app, &label); }
}

/// Set by a click on the countdown, which calls the timed capture off.
static COUNTDOWN_CANCELLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The countdown before a timed capture: a large number in the middle of the screen the pointer is on, so it's clear
/// the capture is coming and when. Runs on the capture's own thread and answers whether it ran to the end. The window
/// is gone before the screen is grabbed, so it is never in the picture.
fn countdown(app: &AppHandle, seconds: u64) -> bool {
    use std::sync::atomic::Ordering;
    COUNTDOWN_CANCELLED.store(false, Ordering::SeqCst);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window("countdown") { let _ = w.destroy(); }
        let Ok(win) = builder(&a, "countdown", "countdown.html", json!({ "seconds": seconds })).title("Capture Countdown").inner_size(180.0, 180.0)
            .decorations(false).transparent(true).shadow(false).resizable(false).always_on_top(true).skip_taskbar(true).focused(false).visible_on_all_workspaces(true).build() else { return };
        let monitor = a.cursor_position().ok().and_then(|p| a.monitor_from_point(p.x, p.y).ok().flatten()).or_else(|| a.primary_monitor().ok().flatten());
        if let Some(m) = monitor {
            let side = (180.0 * m.scale_factor()) as i32;
            let _ = win.set_position(PhysicalPosition::new(m.position().x + (m.size().width as i32 - side) / 2, m.position().y + (m.size().height as i32 - side) / 2));
        }
        let _ = win.show();
    });
    for _ in 0..seconds * 10 {
        if COUNTDOWN_CANCELLED.load(Ordering::SeqCst) { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    let a = app.clone();
    let _ = app.run_on_main_thread(move || { if let Some(w) = a.get_webview_window("countdown") { let _ = w.destroy(); } });
    if COUNTDOWN_CANCELLED.load(Ordering::SeqCst) { return false; }
    // A moment for the window to leave the screen before it's grabbed.
    std::thread::sleep(Duration::from_millis(150));
    true
}
#[tauri::command]
async fn countdown_cancel() { COUNTDOWN_CANCELLED.store(true, std::sync::atomic::Ordering::SeqCst); }

fn end_selection(app: &AppHandle) {
    // Still is free again before anything else, so nothing below can leave it busy.
    let (labels, ended) = {
        let mut s = st(app).session.lock().unwrap();
        let ended = s.generation;
        s.busy = false; s.selecting = false; s.shown = false; s.generation += 1; s.grabs.clear(); s.unshown.clear(); s.drawn.clear(); s.focus_overlay = None;
        (std::mem::take(&mut s.overlays), ended)
    };
    unwatch_escape(app);
    for l in labels { if let Some(w) = app.get_webview_window(&l) { let _ = w.destroy(); } }
    // The overlay's frozen pictures of every screen aren't needed once the selection is over.
    remove_pictures(ended);
    hide_floating(app, false);
    warm_overlays(app);
}

fn finish_selection(app: &AppHandle, payload: Value) {
    let display = payload["displayId"].as_u64().unwrap_or(0) as u32;
    let purpose = payload["purpose"].as_str().unwrap_or("screenshot").to_string();
    let px = &payload["px"];
    let (x, y, w, h) = (px["x"].as_f64().unwrap_or(0.0), px["y"].as_f64().unwrap_or(0.0), px["w"].as_f64().unwrap_or(0.0), px["h"].as_f64().unwrap_or(0.0));
    let (grab, delay) = {
        let mut s = st(app).session.lock().unwrap();
        let grabs = std::mem::take(&mut s.grabs);
        (grabs.into_iter().find(|g| g.id == display), s.timer)
    };
    end_selection(app);
    let Some(grab) = grab else { return };
    if w < 2.0 || h < 2.0 { return; }
    if delay > 0 && (purpose == "screenshot" || purpose == "text") {
        // Timer: the area was chosen first. After the countdown it's taken from the live screen, so whatever was
        // opened meanwhile (a menu, a hover) is in the picture.
        if setting(app, "rememberSelection").as_bool().unwrap_or(false) && payload["windowId"].is_null() {
            st(app).settings.lock().unwrap().update(&json!({ "lastSelection": { "displayId": display, "rect": payload["rect"] } }));
        }
        let Some(generation) = claim(app) else { return }; // Another capture has begun meanwhile.
        let go = countdown(app, delay);
        let fresh = if go {
            give_up_if_stuck(app, generation);
            let floating = hide_floating(app, true);
            let icons = desktop::hide(app);
            if floating || icons.is_some() { std::thread::sleep(Duration::from_millis(80)); }
            let result = capture::grab_all();
            drop(icons); hide_floating(app, false);
            result.ok().and_then(|grabs| grabs.into_iter().find(|g| g.id == display))
        } else { None };
        if !release(app, generation) || !go { return; }
        let Some(fresh) = fresh else { notify(app, "Capture failed", "The screen couldn’t be captured after the countdown."); return; };
        previous::remember(app, &payload, &fresh);
        complete_image(app, capture::crop(&fresh.image, x, y, w, h), purpose == "text");
        return;
    }
    if setting(app, "rememberSelection").as_bool().unwrap_or(false) && payload["windowId"].is_null() {
        st(app).settings.lock().unwrap().update(&json!({ "lastSelection": { "displayId": display, "rect": payload["rect"] } }));
    }
    previous::remember(app, &payload, &grab);
    if purpose == "record" { start_recording(app, &grab, x, y, w, h, !payload["windowId"].is_null()); return; }
    if purpose == "scroll" { scroll::start(app, &grab, x, y, w, h); return; }
    let image = capture::crop(&grab.image, x, y, w, h);
    complete_image(app, image, purpose == "text");
}

fn capture_fullscreen(app: &AppHandle) {
    let Some(generation) = claim(app) else { return };
    give_up_if_stuck(app, generation);
    hide_floating(app, true);
    let icons = desktop::hide(app);
    std::thread::sleep(Duration::from_millis(120));
    let result = capture::grab_all();
    drop(icons);
    if !release(app, generation) { return; } // Given up on already.
    hide_floating(app, false);
    match result {
        Ok(grabs) => {
            let cursor = app.cursor_position().unwrap_or(PhysicalPosition::new(0.0, 0.0));
            let mut chosen = None;
            for g in grabs { let (w, h) = g.image.dimensions(); let hit = cursor.x >= g.x as f64 && cursor.x < (g.x + w as i32) as f64 && cursor.y >= g.y as f64 && cursor.y < (g.y + h as i32) as f64; if hit || chosen.is_none() { chosen = Some(g.image); if hit { break; } } }
            if let Some(image) = chosen { complete_image(app, image, false); }
        }
        Err(e) => notify(app, "Capture failed", &e),
    }
}

fn encode(app: &AppHandle, image: &RgbaImage) -> (Vec<u8>, &'static str) {
    if setting(app, "imageFormat").as_str() == Some("jpg") { (capture::jpeg(image, setting(app, "jpegQuality").as_u64().unwrap_or(90) as u8), "jpg") } else { (capture::png(image), "png") }
}

#[cfg(not(windows))]
fn copy_image(app: &AppHandle, image: &RgbaImage) -> Result<(), String> {
    let (w, h) = image.dimensions();
    app.clipboard().write_image(&tauri::image::Image::new_owned(image.as_raw().clone(), w, h)).map_err(|e| e.to_string())
}
/// Windows: both forms of the picture (a PNG for apps that keep transparency, a bitmap for the rest) are made first,
/// and the clipboard is only held open while they're handed over. Encoding with the clipboard open kept every other
/// app (and Windows' own clipboard history) waiting.
#[cfg(windows)]
fn copy_image(_app: &AppHandle, image: &RgbaImage) -> Result<(), String> {
    let png = capture::png(image);
    let dib = capture::dibv5(image);
    let _mine = clipboard::hold();
    let put = || -> Result<(), String> {
        let _open = clipboard_win::Clipboard::new_attempts(10).map_err(|e| format!("The clipboard is busy: {e}"))?;
        clipboard_win::raw::empty().map_err(|e| e.to_string())?;
        if let Some(format) = clipboard_win::register_format("PNG") { let _ = clipboard_win::raw::set_without_clear(format.get(), &png); }
        clipboard_win::raw::set_without_clear(17 /* CF_DIBV5 */, &dib).map_err(|e| e.to_string())
    };
    // Another app can take the clipboard partway through; the whole of it is done again.
    let mut result = put();
    for _ in 0..4 { if result.is_ok() { break; } std::thread::sleep(Duration::from_millis(60)); result = put(); }
    result
}
/// Puts text on the clipboard, never at the same moment as Still's own Clipboard History is reading it.
fn copy_text(app: &AppHandle, text: String) -> Result<(), String> {
    let _mine = clipboard::hold();
    let mut result = app.clipboard().write_text(text.clone());
    for _ in 0..4 { if result.is_ok() { break; } std::thread::sleep(Duration::from_millis(60)); result = app.clipboard().write_text(text.clone()); }
    result.map_err(|e| e.to_string())
}

fn complete_image(app: &AppHandle, image: RgbaImage, text: bool) {
    if text { recognize_file(app, &image); return; }
    let (w, h) = image.dimensions();
    // None of these depend on each other, so the Floating Preview waits only for the slowest.
    let ((bytes, ext), copied, thumb) = std::thread::scope(|scope| {
        let copied = scope.spawn(|| if setting(app, "afterCapture.copy").as_bool().unwrap_or(true) { copy_image(app, &image) } else { Ok(()) });
        let thumb = scope.spawn(|| if w.max(h) > capture::THUMB_MAX { Some(capture::thumbnail(&image)) } else { None });
        // History keeps the lossless PNG; Settings → Image format applies to files saved from it (export_item).
        ((capture::png(&image), "png"), copied.join().unwrap_or(Ok(())), thumb.join().unwrap_or(None))
    });
    if let Err(e) = copied { notify(app, "Couldn’t copy the screenshot", &e); }
    let item = {
        let mut lib = st(app).library.lock().unwrap();
        match lib.add(&bytes, "screenshot", ext, None, w, h) {
            Ok(item) => { if let Some((small, kind)) = thumb { lib.store_thumb(&item, &small, kind); } item }
            Err(e) => { drop(lib); notify(app, "Couldn’t save the screenshot", &e); return; }
        }
    };
    if setting(app, "afterCapture.save").as_bool().unwrap_or(false) { if let Err(e) = export_item(app, &item.id, None) { notify(app, "Couldn’t save to your folder", &e); } }
    if setting(app, "afterCapture.annotate").as_bool().unwrap_or(false) { open_editor(app, Some(&item.id), false); }
    else if setting(app, "afterCapture.quickAccess").as_bool().unwrap_or(true) { show_preview(app, &item, true); }
    broadcast(app, "library:changed", Value::Null);
}

/// OCR runs in a hidden page (the engine is WebAssembly); it reports back through `ocr_result`.
fn recognize_file(app: &AppHandle, image: &RgbaImage) {
    // The page and its picture share a name, so each run removes only its own picture (see ocr_file).
    let key = uuid::Uuid::new_v4().simple().to_string();
    let label = format!("ocr-{key}");
    let file = ocr_file(&label);
    if let Err(e) = std::fs::write(&file, capture::png(image)) { let _ = std::fs::remove_file(&file); notify(app, "Text recognition couldn’t start", &e.to_string()); return; }
    let (found, scan) = std::sync::mpsc::channel();
    let picture = image.clone();
    std::thread::spawn(move || { let _ = found.send(qr::read(&picture)); });
    st(app).session.lock().unwrap().qr.insert(label.clone(), scan);
    if let Err(e) = builder(app, &label, "ocr.html", json!({ "file": file })).title("Still OCR").inner_size(200.0, 100.0).skip_taskbar(true).build() {
        st(app).session.lock().unwrap().qr.remove(&label);
        let _ = std::fs::remove_file(&file);
        notify(app, "Text recognition couldn’t start", &e.to_string());
    }
}
/// The picture one Capture Text page reads, by that page's window label.
fn ocr_file(label: &str) -> PathBuf { private_temp().join(format!("still-{label}.png")) }

fn export_folder(app: &AppHandle) -> PathBuf {
    let custom = st(app).settings.lock().unwrap().str("exportFolder");
    // A folder chosen in Settings is used as it is and never made again: when it's gone, it's most likely on a drive
    // that isn't connected, and making it again would quietly put saves on this computer instead (export_item says so).
    if !custom.is_empty() { return PathBuf::from(custom); }
    // Unless a folder was chosen in Settings, saves go to Documents/Still.
    let folder = app.path().document_dir().or_else(|_| app.path().home_dir()).map(|d| d.join("Still")).unwrap_or_else(|_| std::env::temp_dir());
    let _ = std::fs::create_dir_all(&folder);
    folder
}
fn unique_path(folder: &Path, name: &str, ext: &str) -> PathBuf {
    let clean: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let mut file = folder.join(format!("{clean}.{ext}"));
    let mut n = 2;
    while file.exists() { file = folder.join(format!("{clean} ({n}).{ext}")); n += 1; }
    file
}
fn export_item(app: &AppHandle, id: &str, target: Option<PathBuf>) -> Result<PathBuf, String> {
    let lib = st(app).library.lock().unwrap();
    let item = lib.get(id).ok_or("That capture no longer exists.")?;
    let src = lib.file(&item);
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_string();
    drop(lib);
    // History keeps screenshots lossless; a JPEG is made only for the file saved from it (Settings → Image format,
    // or a name ending in .jpg).
    let is_jpg = |p: &Path| p.extension().map_or(false, |e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let jpeg = item.kind != "recording" && ext.eq_ignore_ascii_case("png")
        && target.as_deref().map_or_else(|| setting(app, "imageFormat").as_str() == Some("jpg"), is_jpg);
    let file = target.unwrap_or_else(|| unique_path(&export_folder(app), &item.title, if jpeg { "jpg" } else { &ext }));
    if !file.parent().map_or(false, |d| d.is_dir()) {
        return Err(format!("The folder {} isn’t available. If it’s on a drive, connect it, or choose another in Settings → General → Export location.", file.parent().unwrap_or(&file).display()));
    }
    if jpeg {
        let image = std::fs::read(&src).ok().and_then(|b| capture::decode(&b)).ok_or("Couldn’t read the capture.")?;
        std::fs::write(&file, capture::jpeg(&image, setting(app, "jpegQuality").as_u64().unwrap_or(90) as u8)).map_err(|e| format!("Couldn’t save to {}: {e}", file.display()))?;
    } else { std::fs::copy(src, &file).map_err(|e| format!("Couldn’t save to {}: {e}", file.display()))?; }
    Ok(file)
}

// ---- Recording ----------------------------------------------------------------------------------

/// The HUD records with the system web engine's screen capture, crops to the selection and sends the file back.
fn start_recording(app: &AppHandle, grab: &Grab, x: f64, y: f64, w: f64, h: f64, selected_window: bool) {
    let (iw, ih) = grab.image.dimensions();
    let rec = setting(app, "recording");
    let native = native_engine(&rec);
    let mut rec = rec;
    if cfg!(windows) { rec["engine"] = json!(if native.is_ok() { "auto" } else { "webview" }); }
    let mut params = json!({ "rect": { "x": x, "y": y, "w": w, "h": h }, "imageWidth": iw, "imageHeight": ih, "selectedWindow": selected_window, "options": rec,
        "stopShortcut": setting(app, "shortcuts")["record"], "native": native.is_ok(), "nativeWhy": native.err() });
    let scale = app.monitor_from_point(grab.x as f64 + 1.0, grab.y as f64 + 1.0).ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0);
    let mut hud_spot = (grab.x + (iw as f64 / 2.0 - 150.0 * scale) as i32, grab.y + ih as i32 - (90.0 * scale) as i32);
    // Only Windows can keep the controls out of the video. On Linux they go just outside the recorded area, and when
    // the area leaves no room (the whole screen) the recording blacks out their spot instead of showing them.
    if cfg!(target_os = "linux") {
        let display = marks::Area { x: grab.x as f64, y: grab.y as f64, w: iw as f64, h: ih as f64 };
        let screen = app.monitor_from_point(grab.x as f64 + 1.0, grab.y as f64 + 1.0).ok().flatten()
            .map(|m| { let a = m.work_area(); marks::Area { x: a.position.x as f64, y: a.position.y as f64, w: a.size.width as f64, h: a.size.height as f64 } })
            .unwrap_or(display);
        match marks::hud_outside(marks::Area { x: grab.x as f64 + x, y: grab.y as f64 + y, w, h }, screen, 300.0 * scale, 52.0 * scale, 8.0 * scale) {
            Some(spot) => hud_spot = spot,
            // Where Wayland places the window itself, its spot isn't known, so there's nothing to black out.
            None if !wayland_windows() => params["hudMask"] = json!({ "x": hud_spot.0 - grab.x, "y": hud_spot.1 - grab.y, "w": 300.0 * scale, "h": 52.0 * scale }),
            None => {}
        }
    }
    {
        let mut s = st(app).session.lock().unwrap();
        s.recording = Some(params.clone());
        s.recorded = Some(Recorded { area: marks::Area { x: grab.x as f64 + x, y: grab.y as f64 + y, w, h }, display: marks::Area { x: grab.x as f64, y: grab.y as f64, w: iw as f64, h: ih as f64 }, scale });
    }
    let _ = std::fs::remove_file(recording_part(app)); // Never let a previous recording's leftovers lead this one.
    let built = builder(app, "hud", "hud.html", params).title("Recording").inner_size(300.0, 52.0).decorations(false).transparent(true).shadow(false)
        .always_on_top(true).skip_taskbar(true).resizable(false).content_protected(true).on_permission_request(hud_access).build();
    // Without its controls the recording could neither run nor be stopped, and every capture would be refused as
    // busy: undo it and say why.
    if let Err(e) = &built { stop_recording_state(app); notify(app, "Recording couldn’t start", &format!("The recording controls couldn’t open: {e}")); return; }
    if let Ok(hud) = built {
        media_on(&hud);
        let icons = desktop::hide(app);
        st(app).session.lock().unwrap().icons = icons;
        let _ = hud.set_position(PhysicalPosition::new(hud_spot.0, hud_spot.1));
        let _ = hud.show(); let _ = hud.set_focus();
    }
    build_tray_menu(app);
}

/// Windows can close without going through their normal IPC (Alt+F4, a crashed page). Put the app back in
/// a working state when that happens instead of leaving capture or shortcuts stuck.
fn window_gone(app: &AppHandle, label: &str) {
    match label {
        // Closing Settings while recording a shortcut would otherwise leave every shortcut unregistered.
        "settings" => register_shortcuts(app),
        "hud" => {
            end_recording_extras(app);
            // The controls went away mid-recording (Alt+F4, a crashed page): keep what was recorded up to then.
            if st(app).session.lock().unwrap().recorder.is_some() { let a = app.clone(); std::thread::spawn(move || { let _ = finish_native(&a); }); }
            else if st(app).session.lock().unwrap().recording.is_some() { let a = app.clone(); std::thread::spawn(move || { salvage_recording(&a); }); }
        }
        // Never keep watching the keyboard with nothing on screen to show for it.
        "marks" => { let listener = { let mut s = st(app).session.lock().unwrap(); s.marks = None; s.listener.take() }; drop(listener); }
        _ if label.starts_with("video-") => { st(app).session.lock().unwrap().export_targets.remove(label); let _ = std::fs::remove_file(export_part_path(label)); }
        // A Capture Text page that closed without reporting back leaves nothing behind.
        _ if label.starts_with("ocr-") => { st(app).session.lock().unwrap().qr.remove(label); let _ = std::fs::remove_file(ocr_file(label)); }
        "scroll" => scroll::stop(app, false),
        // A page that was only waiting, or that never answered, isn't part of the selection on screen.
        _ if label.starts_with("overlay-warm-") && !st(app).session.lock().unwrap().overlays.iter().any(|l| l == label) => {}
        _ if label.starts_with("overlay-") => {
            // Only a window of the selection on screen ends it: one left over from a cancelled capture, closing while
            // the next is being built, must not cancel that one.
            let (mine, still_open) = {
                let s = st(app).session.lock().unwrap();
                let mine = s.overlays.iter().any(|l| l == label) || label.starts_with(&format!("overlay-{}-", s.generation));
                (mine, s.overlays.iter().any(|l| l != label && app.get_webview_window(l).is_some()))
            };
            if mine && !still_open && st(app).session.lock().unwrap().busy { end_selection(app); }
        }
        _ => {}
    }
}
/// Whether Still records by itself rather than through the web engine: on Windows, when the computer supports it,
/// the user hasn't chosen the web engine, and no audio is wanted (Still's recorder doesn't record sound yet).
/// Whether Still's own recorder makes this recording, and if not, why: the reason goes into any error the web
/// engine reports, so a failed recording says which recorder failed.
fn native_engine(rec: &Value) -> Result<(), String> {
    if !cfg!(windows) { return Err("Still’s own recorder is Windows-only.".into()) }
    // An old "Record with: System web engine" setting is ignored: that route shows Windows' own "Choose what to share"
    // picker and on many computers records nothing at all. It is only the fallback when Still's recorder can't run.
    let _ = rec;
    record::available()
}

/// For Settings → Screen Recording on Windows: whether Still's own recorder can run here, why not if it can't, and
/// whether the missing piece is Windows' media features (the Media Feature Pack that "N" editions leave out).
#[tauri::command]
async fn recorder_status() -> Value {
    let why = record::available().err();
    let media_missing = why.as_deref().is_some_and(|w| w.contains("Media Foundation") || w.contains("Media Feature Pack"));
    json!({ "own": why.is_none(), "why": why, "mediaMissing": media_missing })
}
/// Opens Windows' Optional features page, where the Media Feature Pack is added.
#[tauri::command]
async fn recorder_add_media() { open_url("ms-settings:optionalfeatures"); }

fn stop_recording_state(app: &AppHandle) {
    end_recording_extras(app);
    let (recorder, trail) = { let mut s = st(app).session.lock().unwrap(); s.recording = None; s.icons = None; s.cursor_separate = false; (s.recorder.take(), s.trail.take()) };
    drop(trail);
    if let Some(recorder) = recorder { recorder.cancel(); } // Only reached by a recording that ended without being saved.
    if let Some(h) = app.get_webview_window("hud") { let _ = h.close(); }
    build_tray_menu(app);
}

// ---- Camera bubble, clicks and keys -------------------------------------------------------------
//
// These are ordinary windows floating over the screen, so the screen capture records them where they overlap
// the selection. The HUD is the only window kept out of the video (content_protected on Windows; on Linux it sits
// outside the selection or is blacked out, see `start_recording`), so neither of these may be protected, and the
// keys only ever exist on screen and in that video.

/// WebKitGTK has no permission prompt of its own: it says no to everything Still doesn't answer, and it ships
/// with media capture switched off (see `media_on`). The user asked for the recording, so say yes here.
/// WebView2 keeps its own prompts for the HUD.
fn hud_access(_: tauri::Webview, kind: PermissionKind) -> PermissionResponse {
    if cfg!(target_os = "linux") && matches!(kind, PermissionKind::DisplayCapture | PermissionKind::Microphone) { PermissionResponse::Allow } else { PermissionResponse::Default }
}
/// Turning the bubble on in Settings is the consent. A prompt would have to appear inside a small round window
/// that can't take focus, mid-recording; the operating system's own camera privacy switch still applies.
fn camera_access(_: tauri::Webview, kind: PermissionKind) -> PermissionResponse {
    if matches!(kind, PermissionKind::Camera) { PermissionResponse::Allow } else { PermissionResponse::Deny }
}
fn media_on(window: &WebviewWindow) {
    #[cfg(target_os = "linux")] {
        let _ = window.with_webview(|view| {
            use webkit2gtk::{SettingsExt, WebViewExt};
            if let Some(settings) = WebViewExt::settings(&view.inner()) { settings.set_enable_media_stream(true); }
        });
    }
    #[cfg(not(target_os = "linux"))] let _ = window;
}

fn open_camera(app: &AppHandle, place: Recorded) {
    let size = marks::bubble_size(setting(app, "recording.cameraSize").as_f64());
    let shape = if setting(app, "recording.cameraShape").as_str() == Some("rounded") { "rounded" } else { "circle" };
    let built = builder(app, "camera", "camera.html", json!({ "shape": shape })).title("Camera").inner_size(size, size).decorations(false).transparent(true).shadow(false).resizable(false)
        .always_on_top(true).skip_taskbar(true).focusable(false).focused(false).visible_on_all_workspaces(true).on_permission_request(camera_access).build();
    let Ok(win) = built else { notify(app, "Camera bubble is off", "Still couldn’t open the camera window. The recording continues without it."); return };
    media_on(&win);
    let (x, y) = marks::bubble_origin(place.area, place.display, size * place.scale, 24.0 * place.scale);
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.show();
}

/// One click-through window over the recorded area, for both the ripples and the keys.
fn open_marks(app: &AppHandle, place: Recorded) {
    let options = marks::Options { area: place.area, clicks: setting(app, "recording.clicks").as_bool().unwrap_or(false), keys: setting(app, "recording.keys").as_bool().unwrap_or(false),
        shortcuts_only: setting(app, "recording.keysShortcutsOnly").as_bool().unwrap_or(true) };
    if !options.clicks && !options.keys { return; }
    if !marks::available() {
        // Once per run: the setting may have been turned on in an X11 session, and Settings can't switch it off here.
        static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
            notify(app, "Clicks and keys are off", if is_wayland() { "Wayland doesn’t let apps see clicks or keys in other windows. Sign in to an X11 session to show them." }
                else { "This desktop doesn’t let apps see clicks or keys in other windows. They work in an X11 session." });
        }
        return;
    }
    let (w, h) = (place.area.w, place.area.h);
    let built = builder(app, "marks", "marks.html", json!({})).title("Clicks and Keys").inner_size(w / place.scale, h / place.scale).decorations(false).transparent(true).shadow(false).resizable(false)
        .always_on_top(true).skip_taskbar(true).focusable(false).focused(false).visible_on_all_workspaces(true).build();
    let Ok(win) = built else { notify(app, "Clicks and keys are off", "Still couldn’t open the overlay window. The recording continues without it."); return };
    let _ = win.set_position(PhysicalPosition::new(place.area.x as i32, place.area.y as i32));
    let _ = win.set_size(PhysicalSize::new(w as u32, h as u32));
    let _ = win.show();
    let _ = win.set_ignore_cursor_events(true); // GTK needs the window on screen for this.
    st(app).session.lock().unwrap().marks = Some(options);
}

/// Only runs while the recording does: the page starts it after the countdown and stops it on pause and stop.
fn start_listening(app: &AppHandle) {
    let options = {
        let s = st(app).session.lock().unwrap();
        if s.recording.is_none() || s.listener.is_some() { return; }
        let Some(options) = s.marks else { return };
        options
    };
    let a = app.clone();
    let started = marks::listen(options, move |mark| {
        let _ = match mark {
            marks::Mark::Click { x, y } => a.emit_to("marks", "marks:click", json!({ "x": x, "y": y })),
            marks::Mark::Keys(text) => a.emit_to("marks", "marks:keys", text),
        };
    });
    match started {
        // If the recording ended while this started, dropping the listener here stops it.
        Ok(listener) => { let mut s = st(app).session.lock().unwrap(); if s.marks.is_some() { s.listener = Some(listener); } }
        Err(e) => {
            st(app).session.lock().unwrap().marks = None;
            if let Some(w) = app.get_webview_window("marks") { let _ = w.destroy(); }
            notify(app, "Clicks and keys are off", &format!("Still couldn’t watch for them ({e}). The recording continues without them."));
        }
    }
}

/// The one way out for all of it, whichever way the recording ended. Dropping the listener stops it.
fn end_recording_extras(app: &AppHandle) {
    let listener = { let mut s = st(app).session.lock().unwrap(); s.recorded = None; s.marks = None; s.listener.take() };
    drop(listener);
    for label in ["marks", "camera"] { if let Some(w) = app.get_webview_window(label) { let _ = w.destroy(); } }
}

// ---- Tray, shortcuts ----------------------------------------------------------------------------

const ACTIONS: [(&str, &str); 11] = [("allInOne", "Capture Bar"), ("area", "Capture Area"), ("window", "Capture Window"), ("fullscreen", "Capture Full Screen"),
    ("previous", "Capture Previous Area"), ("scrolling", "Scrolling Capture"),
    ("text", "Capture Text (OCR)"), ("record", "Record Screen"), ("history", "Open Capture History"), ("restore", "Restore Last Capture"),
    ("clipboard", "Clipboard History")];

fn run_action(app: &AppHandle, action: &str) { run_action_from(app, action, false); }
/// Runs an action on a thread of its own. From the thread that hears shortcuts (and a second Still starting) it must be
/// this one: opening a window there while another is still being built locks both, and with them the whole app.
fn run_action_apart(app: &AppHandle, action: &str, shortcut: bool) {
    let (app, action) = (app.clone(), action.to_string());
    std::thread::spawn(move || run_action_from(&app, &action, shortcut));
}
fn run_action_from(app: &AppHandle, action: &str, shortcut: bool) {
    let start_selection = |app: &AppHandle, purpose: &str, delay: u64, window_mode: bool| begin_selection(app, purpose, delay, window_mode, shortcut);
    match action {
        "area" | "allInOne" => start_selection(app, "screenshot", 0, false),
        "window" => start_selection(app, "screenshot", 0, true),
        "fullscreen" => { let a = app.clone(); std::thread::spawn(move || capture_fullscreen(&a)); }
        "previous" => { let a = app.clone(); std::thread::spawn(move || previous::capture_again(&a)); }
        "scrolling" => {
            if scroll::active(app) { scroll::stop(app, true); }
            else if scroll::supported() { start_selection(app, "scroll", 0, false); }
            else { notify(app, "Still", "Scrolling capture needs an X11 session."); }
        }
        "text" => start_selection(app, "text", 0, false),
        "record" => {
            if st(app).session.lock().unwrap().recording.is_some() { request_stop(app); }
            else { start_selection(app, "record", 0, false) }
        }
        "history" => open_history(app),
        "clipboard" => clipboard::open_picker(app),
        "restore" => { let item = st(app).library.lock().unwrap().items.iter().find(|i| i.kind != "recording").cloned(); if let Some(i) = item { show_preview(app, &i, false); } }
        _ => {}
    }
}

/// On the main thread, where shortcuts are heard: clearing them from another thread waits for this one, and a shortcut
/// pressed in that moment waited for the clearing, so neither ever finished.
fn register_shortcuts(app: &AppHandle) { let handle = app.clone(); let _ = app.run_on_main_thread(move || register_shortcuts_now(&handle)); }
fn register_shortcuts_now(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let shortcuts = setting(app, "shortcuts");
    let mut failed = Vec::new();
    for (action, _) in ACTIONS {
        let Some(accel) = shortcuts[action].as_str().filter(|s| !s.is_empty()) else { continue };
        let action = action.to_string();
        let ok = gs.on_shortcut(accel, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed { run_action_apart(app, &action, true); }
        });
        if ok.is_err() { failed.push(action_key(accel, &shortcuts)); }
    }
    // Clearing every shortcut above also took Escape from a capture that is open right now.
    if WATCHING_ESCAPE.load(std::sync::atomic::Ordering::SeqCst) { watch_escape(app); }
    st(app).session.lock().unwrap().failed_shortcuts = failed.clone();
    broadcast(app, "shortcuts:status", json!(failed));
}
fn action_key(accel: &str, shortcuts: &Value) -> String {
    ACTIONS.iter().find(|(a, _)| shortcuts[*a].as_str() == Some(accel)).map(|(a, _)| a.to_string()).unwrap_or_default()
}

fn build_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("still") else { return };
    if let Ok(menu) = tray_menu(app) { let _ = tray.set_menu(Some(menu)); }
    if st(app).session.lock().unwrap().recording.is_none() { let _ = tray.set_tooltip(Some("Still")); let _ = tray.set_title(None::<&str>); }
}

/// The running time, wherever the platform can show it: the tooltip on Windows, the title next to the icon on
/// Linux (where the panel supports it) and the Stop item on both.
fn show_recording_time(app: &AppHandle, seconds: u64, paused: bool) {
    let stop = { let s = st(app).session.lock().unwrap(); if s.recording.is_none() { return; } s.stop_item.clone() };
    let (menu, tooltip) = video::tray_status(seconds, paused);
    if let Some(tray) = app.tray_by_id("still") { let _ = tray.set_tooltip(Some(tooltip)); let _ = tray.set_title(Some(format!(" {}", video::clock(seconds)))); }
    if let Some(stop) = stop { let _ = stop.set_text(menu); }
}

/// The tray shows a plain ripple glyph, like other menu bar and tray icons: white on a dark taskbar or
/// panel, black on a light Windows taskbar. Linux panels can be light or dark and don't say which, so there the
/// white glyph has a dark rim that shows it on either.
fn tray_icon() -> tauri::image::Image<'static> {
    let light = cfg!(windows) && windows_light_taskbar();
    let bytes: &'static [u8] = if light { include_bytes!("../icons/tray-black.png") }
        else if cfg!(target_os = "linux") { include_bytes!("../icons/tray-linux.png") } else { include_bytes!("../icons/tray-white.png") };
    tauri::image::Image::from_bytes(bytes).expect("tray icon")
}
/// Windows stores the taskbar's theme in SystemUsesLightTheme (1 = light).
fn windows_light_taskbar() -> bool {
    // Read straight from the registry: starting a separate program for it held up Still's start.
    #[cfg(windows)] {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (key, value) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("SystemUsesLightTheme"));
        let (mut data, mut size) = (0u32, std::mem::size_of::<u32>() as u32);
        let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut data as *mut u32).cast(), &mut size) };
        return status == 0 && data == 1;
    }
    #[allow(unreachable_code)]
    false
}
/// Small grey icons for the tray menu, drawn from the same Lucide set the windows use.
fn menu_icon(name: &str) -> Option<tauri::image::Image<'static>> {
    let bytes: &'static [u8] = match name {
        "allInOne" => include_bytes!("../icons/menu/allInOne.png"), "area" => include_bytes!("../icons/menu/area.png"),
        "window" => include_bytes!("../icons/menu/window.png"), "fullscreen" => include_bytes!("../icons/menu/fullscreen.png"),
        "timer" => include_bytes!("../icons/menu/timer.png"), "text" => include_bytes!("../icons/menu/text.png"),
        "previous" => include_bytes!("../icons/menu/previous.png"), "scrolling" => include_bytes!("../icons/menu/scrolling.png"),
        "record" => include_bytes!("../icons/menu/record.png"), "open" => include_bytes!("../icons/menu/open.png"),
        "history" => include_bytes!("../icons/menu/history.png"), "restore" => include_bytes!("../icons/menu/restore.png"),
        "unlock" => include_bytes!("../icons/menu/unlock.png"), "close" => include_bytes!("../icons/menu/close.png"),
        "update" => include_bytes!("../icons/menu/update.png"), "settings" => include_bytes!("../icons/menu/settings.png"),
        "quit" => include_bytes!("../icons/menu/quit.png"), "stop" => include_bytes!("../icons/menu/stop.png"),
        "report" => include_bytes!("../icons/menu/report.png"), "clipboard" => include_bytes!("../icons/menu/clipboard.png"), _ => return None,
    };
    tauri::image::Image::from_bytes(bytes).ok()
}

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let s = setting(app, "shortcuts");
    let accel = |a: &str| s[a].as_str().filter(|x| !x.is_empty()).map(|x| x.to_string());
    let item = |id: &str, title: &str, icon: &str, shortcut: Option<String>, enabled: bool| {
        let mut b = IconMenuItemBuilder::with_id(id, title).enabled(enabled);
        if let Some(i) = menu_icon(icon) { b = b.icon(i); }
        if let Some(a) = shortcut { b = b.accelerator(a); }
        b.build(app)
    };
    let recording = st(app).session.lock().unwrap().recording.is_some();
    let scrolling = scroll::active(app);
    let update = st(app).session.lock().unwrap().update.clone();
    let mut timers = SubmenuBuilder::new(app, "Timed Capture");
    if let Some(icon) = menu_icon("timer") { timers = timers.submenu_icon(icon); }
    let timers = timers
        .item(&item("timer-3", "Capture Area in 3 Seconds", "timer", None, true)?)
        .item(&item("timer-5", "Capture Area in 5 Seconds", "timer", None, true)?)
        .item(&item("timer-10", "Capture Area in 10 Seconds", "timer", None, true)?).build()?;
    let update_item = match update["state"].as_str() {
        Some("available") => item("update-install", &format!("Update to {}…", update["version"].as_str().unwrap_or("")), "update", None, true)?,
        Some("downloading") => item("update-busy", "Downloading Update…", "update", None, false)?,
        _ => item("update-check", "Check for Updates…", "update", None, true)?,
    };
    let stop = if recording { Some(item("record", "Stop Recording", "stop", accel("record"), true)?) } else { None };
    st(app).session.lock().unwrap().stop_item = stop.clone();
    let mut menu = MenuBuilder::new(app);
    if let Some(stop) = &stop { menu = menu.item(stop).separator(); }
    menu = menu
        .item(&item("allInOne", "Capture Bar", "allInOne", accel("allInOne"), true)?).separator()
        .item(&item("area", "Capture Area", "area", accel("area"), true)?)
        .item(&item("window", "Capture Window", "window", accel("window"), true)?)
        .item(&item("fullscreen", "Capture Full Screen", "fullscreen", accel("fullscreen"), true)?)
        .item(&item("previous", "Capture Previous Area", "previous", accel("previous"), true)?)
        .item(&item("scrolling", if scrolling { "Finish Scrolling Capture" } else { "Scrolling Capture" }, "scrolling", accel("scrolling"), true)?)
        .item(&timers)
        .item(&item("text", "Capture Text", "text", accel("text"), true)?);
    if !recording { menu = menu.item(&item("record", "Record Screen", "record", accel("record"), true)?); }
    menu.separator()
        .item(&item("open-image", "Open Image…", "open", None, true)?)
        .item(&item("history", "Capture History", "history", accel("history"), true)?)
        .item(&item("restore", "Restore Last Capture", "restore", accel("restore"), true)?)
        .item(&item("clipboard", "Clipboard History", "clipboard", accel("clipboard"), true)?)
        .item(&item("unlock-pins", "Unlock Pinned Screenshots", "unlock", None, true)?)
        .item(&item("close-overlays", "Close All Overlays", "close", None, true)?)
        .separator().item(&update_item)
        .item(&item("report-problem", "Report a Problem…", "report", None, true)?)
        .item(&item("settings", "Settings…", "settings", None, true)?)
        .item(&item("quit", "Quit Still", "quit", None, true)?)
        .build()
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "settings" => open_settings(app, None),
        "quit" => { let app = app.clone(); std::thread::spawn(move || { save_recording_before_exit(&app); app.exit(0); }); }
        "open-image" => import_image(app),
        "unlock-pins" => for (l, w) in app.webview_windows() { if l.starts_with("pin-") { let _ = w.set_ignore_cursor_events(false); } },
        "close-overlays" => for (l, w) in app.webview_windows() { if l.starts_with("pin-") || l.starts_with("quick-") { let _ = w.close(); } },
        "update-check" => check_update(app, true),
        "update-install" => install_update(app),
        "report-problem" => diag::report_from_menu(app),
        t if t.starts_with("timer-") => start_selection(app, "screenshot", t[6..].parse().unwrap_or(5), false),
        action => run_action(app, action),
    }
}

fn import_image(app: &AppHandle) {
    let app = app.clone();
    app.clone().dialog().file().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file(move |file| {
        let Some(path) = file.and_then(|f| f.into_path().ok()) else { return };
        open_image_file(&app, &path, ImageUse::Edit);
    });
}

/// What to do with an image file from outside Still: the right-click menu on Windows, "Open With" on Linux,
/// `still --open=… / --text=… / --pin=…`, or Open Image… in the menu.
#[derive(Clone, Copy, PartialEq, Debug)]
enum ImageUse { Edit, Text, Pin }

/// The image file and what to do with it, if the arguments name one: `--open=`, `--text=` or `--pin=` with a path,
/// or a bare path to a PNG or JPEG, which is how "Open With" passes it. The first argument is the program itself.
fn image_argument(args: &[String]) -> Option<(PathBuf, ImageUse)> {
    for (flag, using) in [("--open=", ImageUse::Edit), ("--text=", ImageUse::Text), ("--pin=", ImageUse::Pin)] {
        if let Some(path) = args.iter().find_map(|a| a.strip_prefix(flag)) { return Some((PathBuf::from(path), using)); }
    }
    let image = |a: &&String| !a.starts_with('-') && ["png", "jpg", "jpeg"].iter().any(|ext| a.to_lowercase().ends_with(&format!(".{ext}")));
    args.iter().skip(1).find(image).map(|path| (PathBuf::from(path), ImageUse::Edit))
}

fn open_image_file(app: &AppHandle, path: &Path, using: ImageUse) {
    let Some(image) = std::fs::read(path).ok().and_then(|b| capture::decode(&b)) else { notify(app, "Still", &format!("{} could not be opened as an image.", path.display())); return };
    match using {
        ImageUse::Text => recognize_file(app, &image),
        ImageUse::Pin => pin_image(app, &image),
        ImageUse::Edit => {
            let (w, h) = image.dimensions();
            let title = path.file_stem().map(|s| s.to_string_lossy().to_string());
            let bytes = capture::png(&image); // Before the library is locked: encoding a big picture with it locked held up every window.
            let item = match st(app).library.lock().unwrap().add(&bytes, "screenshot", "png", title, w, h) {
                Ok(item) => item, Err(e) => { notify(app, "Couldn’t add the image", &e); return; }
            };
            open_editor(app, Some(&item.id), false);
            broadcast(app, "library:changed", Value::Null);
        }
    }
}

fn apply_login_item(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let enabled = setting(app, "launchAtLogin").as_bool().unwrap_or(false);
    let _ = if enabled { app.autolaunch().enable() } else { app.autolaunch().disable() };
}

// ---- Updates ------------------------------------------------------------------------------------

fn set_update(app: &AppHandle, status: Value) {
    st(app).session.lock().unwrap().update = status.clone();
    broadcast(app, "update:status", status);
    build_tray_menu(app);
}

fn check_update(app: &AppHandle, manual: bool) {
    use tauri_plugin_updater::UpdaterExt;
    // Never over a check that's running or an update on its way in: that put "Update to …" back in the tray and
    // could start the same download twice.
    {
        let mut s = st(app).session.lock().unwrap();
        if matches!(s.update["state"].as_str(), Some("checking" | "downloading" | "installing")) { return; }
        s.update = json!({ "state": "checking" });
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Shown only while still checking: an install started in the meantime keeps its "downloading".
        let status = st(&app).session.lock().unwrap().update.clone();
        if status["state"] == "checking" { set_update(&app, status); }
        let result = match app.updater() { Ok(u) => u.check().await.map_err(|e| e.to_string()), Err(e) => Err(e.to_string()) };
        // An update that started downloading meanwhile keeps its place in the tray and the card.
        if matches!(st(&app).session.lock().unwrap().update["state"].as_str(), Some("downloading" | "installing")) { return; }
        match result {
            Ok(Some(update)) => {
                let version = update.version.clone();
                st(&app).session.lock().unwrap().pending_update = Some(Arc::new(update));
                set_update(&app, json!({ "state": "available", "version": version }));
                show_update_prompt(&app, &version);
            }
            Ok(None) => { set_update(&app, json!({ "state": "current" })); if manual { notify(&app, "Still", &format!("You’re up to date (version {}).", app.package_info().version)); } }
            Err(e) => { if !manual { diag::log("error", &format!("Checking for updates failed: {e}")); } set_update(&app, json!({ "state": "error", "error": e })); if manual { notify(&app, "Couldn’t check for updates", &e); } }
        }
    });
}

/// A small card in the corner (Windows notifications can't report clicks back to the app).
fn show_update_prompt(app: &AppHandle, version: &str) {
    if app.get_webview_window("update").is_some() { return; }
    let (app, version) = (app.clone(), version.to_string());
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(monitor) = a.primary_monitor().ok().flatten() else { return };
        let (scale, area) = (monitor.scale_factor(), *monitor.work_area());
        let (w, h) = (348.0, 132.0);
        let built = builder(&a, "update", "update.html", json!({ "version": version, "current": a.package_info().version.to_string() }))
            .title("Still update").inner_size(w, h).decorations(false).transparent(true).shadow(false).resizable(false)
            .always_on_top(true).skip_taskbar(true).focusable(false).focused(false).build();
        if let Ok(win) = built {
            let x = area.position.x + area.size.width as i32 - ((w + 16.0) * scale) as i32;
            let y = area.position.y + area.size.height as i32 - ((h + 16.0) * scale) as i32;
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.show();
        }
    });
}

fn install_update(app: &AppHandle) {
    // One download at a time, however the request came.
    let update = {
        let mut s = st(app).session.lock().unwrap();
        if matches!(s.update["state"].as_str(), Some("downloading" | "installing")) { return; }
        let Some(update) = s.pending_update.clone() else { return };
        s.update = json!({ "state": "downloading", "version": update.version });
        update
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        set_update(&app, json!({ "state": "downloading", "version": update.version }));
        let (progress_app, version) = (app.clone(), update.version.clone());
        let received = std::sync::atomic::AtomicU64::new(0);
        let last = std::sync::atomic::AtomicU64::new(0);
        let on_chunk = move |chunk: usize, total: Option<u64>| {
            let done = received.fetch_add(chunk as u64, std::sync::atomic::Ordering::Relaxed) + chunk as u64;
            if let Some(total) = total.filter(|t| *t > 0) {
                let percent = done * 100 / total;
                if percent != last.swap(percent, std::sync::atomic::Ordering::Relaxed) {
                    let status = json!({ "state": "downloading", "version": version, "progress": percent });
                    progress_app.state::<State>().session.lock().unwrap().update = status.clone();
                    let _ = progress_app.emit("update:status", status);
                }
            }
        };
        // The installer runs silently (installMode "quiet" in tauri.conf.json): the card is the only UI, and
        // Still reopens by itself a few seconds after it closes.
        let (finish_app, finish_version) = (app.clone(), update.version.clone());
        let on_finish = move || set_update(&finish_app, json!({ "state": "installing", "version": finish_version }));
        // Installing ends Still, so a recording still running is stopped and saved before the installer starts.
        let installed = match update.download(on_chunk, on_finish).await {
            Ok(bytes) => {
                let saving = app.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || save_recording_before_exit(&saving)).await;
                update.install(bytes)
            }
            Err(e) => Err(e),
        };
        match installed {
            Ok(()) => app.restart(),
            Err(e) => { set_update(&app, json!({ "state": "error", "error": e.to_string() })); notify(&app, "Update failed", &e.to_string()); }
        }
    });
}

// ---- Commands -----------------------------------------------------------------------------------

#[tauri::command]
async fn settings_get(app: AppHandle) -> Value {
    let mut v = st(&app).settings.lock().unwrap().values.clone();
    let s = st(&app).session.lock().unwrap();
    v["platform"] = json!(platform());
    v["version"] = json!(app.package_info().version.to_string());
    v["failedShortcuts"] = json!(s.failed_shortcuts);
    v["wayland"] = json!(is_wayland());
    v["globalInput"] = json!(marks::available());
    v
}
#[tauri::command]
async fn settings_set(app: AppHandle, patch: Value) -> Value {
    let values = st(&app).settings.lock().unwrap().update(&patch);
    after_settings(&app, &patch);
    values
}
#[tauri::command]
async fn settings_reset(app: AppHandle, key: String) -> Value {
    let values = st(&app).settings.lock().unwrap().reset(&key);
    after_settings(&app, &json!({ key: true }));
    values
}
/// Hands Settings → File names to the library, which names new captures.
fn apply_name_pattern(app: &AppHandle) {
    let pattern = setting(app, "fileName").as_str().filter(|p| !p.trim().is_empty()).unwrap_or(library::DEFAULT_NAME).to_string();
    st(app).library.lock().unwrap().name_pattern = pattern;
}
/// Settings → General → Keep history: applied now, and again after every new capture.
fn apply_history_days(app: &AppHandle) {
    let days = setting(app, "historyDays").as_u64().unwrap_or(0).min(3650) as u32;
    let removed = { let mut lib = st(app).library.lock().unwrap(); lib.keep_days = days; lib.prune(library::now_ms()) };
    close_removed(app, &removed);
    if !removed.is_empty() { broadcast(app, "library:changed", Value::Null); }
}
fn after_settings(app: &AppHandle, patch: &Value) {
    if patch.get("fileName").is_some() { apply_name_pattern(app); }
    if patch.get("historyDays").is_some() { apply_history_days(app); }
    if patch.get("shortcuts").is_some() { register_shortcuts(app); }
    if patch.get("launchAtLogin").is_some() { apply_login_item(app); }
    if patch.get("quickAccess").is_some() { layout_previews(app); }
    if patch.get("claude").is_some() { apply_connector(app); }
    // Turned on: check now rather than at the next check, up to six hours away.
    if patch.get("autoUpdate") == Some(&Value::Bool(true)) { check_update(app, false); }
    build_tray_menu(app);
    let values = st(app).settings.lock().unwrap().values.clone();
    broadcast(app, "settings:changed", values);
}
#[tauri::command]
async fn settings_choose_folder(app: AppHandle) -> Option<String> {
    let dialog = app.clone();
    let folder = blocking(move || dialog.dialog().file().blocking_pick_folder()).await?.into_path().ok()?;
    let path = folder.to_string_lossy().to_string();
    settings_set(app, json!({ "exportFolder": path })).await;
    Some(path)
}
#[tauri::command]
async fn shortcuts_pause(app: AppHandle, paused: bool) {
    if !paused { register_shortcuts(&app); return; }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || { // As in register_shortcuts.
        let _ = handle.global_shortcut().unregister_all();
        // Recording a shortcut never takes Escape from a capture that is open.
        if WATCHING_ESCAPE.load(std::sync::atomic::Ordering::SeqCst) { watch_escape(&handle); }
    });
}

#[tauri::command]
async fn overlay_done(app: AppHandle, window: tauri::Window, payload: Value) { if is_overlay(&app, &window) { std::thread::spawn(move || finish_selection(&app, payload)); } }
/// `reason` is given when the page couldn't go on, rather than the user changing their mind.
#[tauri::command]
async fn overlay_cancel(app: AppHandle, window: tauri::Window, reason: Option<String>) {
    if !is_overlay(&app, &window) { return; }
    end_selection(&app);
    if let Some(reason) = reason { diag::log("error", &format!("The capture overlay gave up: {reason}")); notify(&app, "Capture failed", &reason); }
}
/// Whether this window belongs to the capture on screen. One left from a capture that has ended must not end the next.
fn is_overlay(app: &AppHandle, window: &tauri::Window) -> bool { st(app).session.lock().unwrap().overlays.iter().any(|l| l == window.label()) }
#[tauri::command]
async fn overlay_fullscreen(app: AppHandle, window: tauri::Window, display_id: u32) { if is_overlay(&app, &window) { blocking(move || overlay_fullscreen_now(app, display_id)).await } }
fn overlay_fullscreen_now(app: AppHandle, display_id: u32) {
    let (grab, text) = { let mut s = st(&app).session.lock().unwrap(); (std::mem::take(&mut s.grabs).into_iter().find(|g| g.id == display_id), s.purpose == "text") };
    end_selection(&app);
    if let Some(g) = grab {
        // The whole display is the area Capture Previous Area repeats, as with any other.
        let (w, h) = g.image.dimensions();
        previous::remember(&app, &json!({ "px": { "x": 0, "y": 0, "w": w, "h": h } }), &g);
        complete_image(&app, g.image, text);
    }
}
#[tauri::command]
async fn overlay_timer(app: AppHandle, delay: u64) {
    let purpose = st(&app).session.lock().unwrap().purpose.clone();
    // A screenshot or text: what to capture is chosen first and taken after the countdown (see finish_selection).
    if purpose == "screenshot" || purpose == "text" {
        st(&app).session.lock().unwrap().timer = delay.min(60);
        broadcast(&app, "overlay:timer", json!(delay.min(60)));
        return;
    }
    // A recording or scrolling capture starts again after the countdown, as before. Off still clears a timer set
    // before switching to one, so the bar stops showing it and it doesn't come back with Screenshot.
    if delay == 0 {
        st(&app).session.lock().unwrap().timer = 0;
        broadcast(&app, "overlay:timer", json!(0));
        return;
    }
    end_selection(&app);
    start_selection(&app, &purpose, delay, false);
}
#[tauri::command]
async fn overlay_purpose(app: AppHandle, purpose: String) {
    st(&app).session.lock().unwrap().purpose = purpose.clone();
    broadcast(&app, "overlay:purpose", json!(purpose));
}
#[tauri::command]
async fn overlay_window_mode(app: AppHandle, window: tauri::Window, on: bool) {
    // To the other displays only. Sent back to the page it came from, a quick tap of Space could arrive in the wrong
    // order and leave it stuck in window selection.
    let others: Vec<String> = st(&app).session.lock().unwrap().overlays.iter().filter(|l| *l != window.label()).cloned().collect();
    for label in others { let _ = app.emit_to(label.as_str(), "overlay:windowMode", on); }
}
/// A waiting page reports in twice: once when it has loaded, and again when it has been given a screen.
#[tauri::command]
async fn overlay_ready(app: AppHandle, window: tauri::Window) {
    let label = window.label().to_string();
    // An answer that came too late, after its page was given up and closed, doesn't put that page back in line.
    let alive = app.get_webview_window(&label).is_some();
    let mut s = st(&app).session.lock().unwrap();
    if s.handing.as_deref() == Some(label.as_str()) { s.handing = None; } else if alive && !s.warm.contains(&label) { s.warm.push(label); }
}
/// A colour picked in the capture overlay: copied as #RRGGBB and kept at the front of the recent colours that the
/// editor offers.
#[tauri::command]
async fn overlay_color(app: AppHandle, hex: String) -> Result<(), String> {
    let valid = hex.len() == 7 && hex.starts_with('#') && hex[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid { return Err("That isn’t a colour.".into()); }
    let hex = hex.to_uppercase();
    copy_text(&app, hex.clone())?;
    let recent: Vec<Value> = setting(&app, "recentColors").as_array().cloned().unwrap_or_default();
    let mut list = vec![json!(hex)];
    list.extend(recent.into_iter().filter(|c| c.as_str().map(|s| !s.eq_ignore_ascii_case(&hex)).unwrap_or(false)).take(9));
    st(&app).settings.lock().unwrap().update(&json!({ "recentColors": list }));
    Ok(())
}
#[tauri::command]
async fn overlay_pointer(app: AppHandle, window: tauri::Window) {
    for l in st(&app).session.lock().unwrap().overlays.iter() { if l != window.label() { let _ = app.emit_to(l.as_str(), "overlay:clear", ()); } }
}

fn item_json(lib: &Library, item: &Item) -> Value {
    let mut v = serde_json::to_value(item).unwrap_or(Value::Null);
    v["path"] = json!(lib.file(item));
    v["original"] = json!(lib.original(item));
    v["thumb"] = json!(lib.thumb(item));
    v
}

/// Makes one capture's thumbnail and hands it to History if it's open.
fn make_thumb(app: &AppHandle, item: &Item) {
    let file = st(app).library.lock().unwrap().file(item);
    let Some(image) = std::fs::read(file).ok().and_then(|b| capture::decode(&b)) else { return };
    let (bytes, ext) = capture::thumbnail(&image);
    let stored = st(app).library.lock().unwrap().store_thumb(item, &bytes, ext);
    if let Some(thumb) = stored { let _ = app.emit_to("history", "library:thumb", json!({ "id": item.id, "thumb": thumb })); }
}
/// Fills in thumbnails for captures from before they existed, one at a time and away from any window. History shows
/// the full picture for these until theirs arrives.
static BACKFILLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn backfill_thumbs(app: &AppHandle) {
    use std::sync::atomic::Ordering::Relaxed;
    if BACKFILLING.swap(true, Relaxed) { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        let items = st(&app).library.lock().unwrap().missing_thumbs();
        for item in &items { make_thumb(&app, item); }
        BACKFILLING.store(false, Relaxed);
    });
}
#[tauri::command]
async fn library_list(app: AppHandle, query: Value) -> Vec<Value> { blocking(move || library_list_now(app, query)).await }
fn library_list_now(app: AppHandle, query: Value) -> Vec<Value> {
    // Checking every capture's thumbnail on disk takes a while with a long history, and the library is also locked
    // from the thread every window shares, so the files are looked at after letting go of it.
    let (found, paths) = { let lib = st(&app).library.lock().unwrap(); (lib.search(query["query"].as_str().unwrap_or(""), query["kind"].as_str().unwrap_or("all")), lib.paths()) };
    let list = found.iter().map(|i| item_json(&paths, i)).collect();
    backfill_thumbs(&app);
    list
}
#[tauri::command]
async fn library_get(app: AppHandle, id: String) -> Value {
    let lib = st(&app).library.lock().unwrap();
    match lib.get(&id) { Some(item) => { let mut v = item_json(&lib, &item); v["project"] = lib.project(&id).unwrap_or(Value::Null); v } None => Value::Null }
}
#[tauri::command]
async fn library_rename(app: AppHandle, id: String, title: String) -> Result<(), String> {
    st(&app).library.lock().unwrap().update(&id, |i| i.title = title).map_err(|e| format!("Couldn’t save History: {e}"))?;
    broadcast(&app, "library:changed", Value::Null);
    Ok(())
}
/// Stars a capture in History, or takes the star off.
#[tauri::command]
async fn library_star(app: AppHandle, id: String, starred: bool) -> Result<(), String> {
    st(&app).library.lock().unwrap().update(&id, |i| i.starred = starred).map_err(|e| format!("Couldn’t save History: {e}"))?;
    broadcast(&app, "library:changed", Value::Null);
    Ok(())
}
#[tauri::command]
async fn library_delete(app: AppHandle, id: String) -> Result<(), String> {
    close_preview(&app, &id);
    // The capture goes to the Recycle Bin / Trash under its title, so it can be put back; the rest of its folder
    // (thumbnail, project) goes with it from History.
    let found = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| (lib.file(&i), i.title.clone())) };
    if let Some((file, title)) = found {
        if file.exists() {
            let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("png").to_string();
            let named = file.with_file_name(trash::file_name(&title, &ext));
            let target = if std::fs::rename(&file, &named).is_ok() { named } else { file.clone() };
            // If it can't go to the bin, nothing is lost: the file goes back and the capture stays in History.
            if let Err(e) = trash::move_to_trash(&target) { let _ = std::fs::rename(&target, &file); return Err(e); }
        }
    }
    st(&app).library.lock().unwrap().remove(&id);
    broadcast(&app, "library:changed", Value::Null);
    Ok(())
}
#[tauri::command]
async fn library_copy(app: AppHandle, id: String) -> Result<(), String> { blocking(move || library_copy_now(app, id)).await }
fn library_copy_now(app: AppHandle, id: String) -> Result<(), String> {
    let (file, kind) = { let lib = st(&app).library.lock().unwrap(); let item = lib.get(&id).ok_or("Missing capture")?; (lib.file(&item), item.kind) };
    if kind == "recording" { return copy_text(&app, file.to_string_lossy().to_string()); }
    let image = std::fs::read(&file).ok().and_then(|b| capture::decode(&b)).ok_or("Couldn’t read the capture")?;
    copy_image(&app, &image)
}
#[tauri::command]
async fn library_save(app: AppHandle, id: String) -> Result<String, String> { blocking(move || library_save_now(app, id)).await }
fn library_save_now(app: AppHandle, id: String) -> Result<String, String> { export_item(&app, &id, None).map(|p| p.to_string_lossy().to_string()) }
#[tauri::command]
async fn library_save_as(app: AppHandle, id: String) -> Result<Option<String>, String> { blocking(move || library_save_as_now(app, id)).await }
fn library_save_as_now(app: AppHandle, id: String) -> Result<Option<String>, String> {
    let item = st(&app).library.lock().unwrap().get(&id).ok_or("That capture no longer exists.")?;
    let ext = Path::new(&item.file_name).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
    // Suggests the format Settings asks for; export_item makes the JPEG from History's lossless copy.
    let ext = if ext == "png" && item.kind != "recording" && setting(&app, "imageFormat").as_str() == Some("jpg") { "jpg".to_string() } else { ext };
    let Some(target) = app.dialog().file().set_directory(export_folder(&app)).set_file_name(format!("{}.{ext}", item.title)).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    export_item(&app, &id, Some(target)).map(|p| Some(p.to_string_lossy().to_string()))
}
#[tauri::command]
async fn library_reveal(app: AppHandle, id: String) {
    let file = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| lib.file(&i)) };
    if let Some(f) = file { reveal(&f); }
}
/// Fingerprints already worked out, by capture id and when it last changed, so a second Find Similar is instant.
static FINGERPRINTS: std::sync::OnceLock<Mutex<HashMap<String, (i64, u64)>>> = std::sync::OnceLock::new();
/// Find Similar: the other screenshots in History that look like this one, closest first.
#[tauri::command]
async fn library_similar(app: AppHandle, id: String) -> Result<Vec<Value>, String> {
    let (items, files) = {
        let lib = st(&app).library.lock().unwrap();
        let items: Vec<Item> = lib.search("", "screenshot");
        let files: Vec<PathBuf> = items.iter().map(|i| lib.thumb(i).unwrap_or_else(|| lib.file(i))).collect();
        (items, files)
    };
    if !items.iter().any(|i| i.id == id) { return Err("Only screenshots can be compared.".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let cache = FINGERPRINTS.get_or_init(Default::default);
        let mut prints = Vec::new();
        for (item, file) in items.iter().zip(files) {
            let stamp = item.modified.unwrap_or(item.created);
            let known = cache.lock().unwrap().get(&item.id).filter(|(s, _)| *s == stamp).map(|(_, f)| *f);
            let print = match known {
                Some(f) => Some(f),
                None => std::fs::read(&file).ok().and_then(|b| capture::decode(&b)).map(|image| {
                    let f = similar::fingerprint(&image); cache.lock().unwrap().insert(item.id.clone(), (stamp, f)); f
                }),
            };
            if let Some(f) = print { prints.push((item.id.clone(), f)); }
        }
        let target = prints.iter().find(|(i, _)| *i == id).map(|(_, f)| *f).ok_or("Couldn’t read this screenshot.")?;
        let others: Vec<(String, u64)> = prints.into_iter().filter(|(i, _)| *i != id).collect();
        Ok(similar::rank(target, &others, 60).into_iter().map(|(id, distance)| json!({ "id": id, "distance": distance })).collect())
    }).await.map_err(|e| e.to_string())?
}
/// Search the Web for This Image: copies the picture and opens an image search page, where pasting it starts the
/// search. Nothing is uploaded until the person pastes it there.
/// Find Similar in a folder: the pictures in a folder the user picks (and the folders inside it) that look like this
/// capture, closest first. Only the files found are remembered, so History can open or show only those.
static FOLDER_MATCHES: std::sync::OnceLock<Mutex<Vec<PathBuf>>> = std::sync::OnceLock::new();
const FOLDER_SCAN_LIMIT: usize = 5000;
/// Files and folders looked at in all, so a huge folder with few pictures (a whole drive, say) still finishes.
const FOLDER_ENTRY_LIMIT: usize = 200_000;
#[tauri::command]
async fn library_similar_in_folder(app: AppHandle, id: String) -> Result<Value, String> {
    let file = { let lib = st(&app).library.lock().unwrap(); let i = lib.get(&id).ok_or("That capture no longer exists.")?; if i.kind == "recording" { return Err("Only screenshots can be compared.".into()); } lib.thumb(&i).unwrap_or_else(|| lib.file(&i)) };
    let dialog = app.clone();
    let Some(folder) = blocking(move || dialog.dialog().file().set_title("Find Similar Pictures In…").blocking_pick_folder()).await.and_then(|f| f.into_path().ok()) else { return Ok(Value::Null) };
    let scan = folder.clone();
    let (found, scanned, capped) = tauri::async_runtime::spawn_blocking(move || -> Result<(Vec<(PathBuf, u32)>, usize, bool), String> {
        let target = std::fs::read(&file).ok().and_then(|b| capture::decode(&b)).map(|i| similar::fingerprint(&i)).ok_or("Couldn’t read this screenshot.")?;
        let mut files = Vec::new();
        let mut stack = vec![scan];
        let mut seen = 0;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                seen += 1;
                if seen >= FOLDER_ENTRY_LIMIT { break; }
                let path = entry.path();
                let hidden = path.file_name().and_then(|n| n.to_str()).map_or(false, |n| n.starts_with('.'));
                if hidden { continue; }
                // Links to folders aren't followed: one pointing back up the tree would be walked over and over.
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() { stack.push(path); continue; }
                if kind.is_symlink() && !path.is_file() { continue; }
                let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
                if matches!(ext.as_str(), "png" | "jpg" | "jpeg") { files.push(path); }
                if files.len() >= FOLDER_SCAN_LIMIT { break; }
            }
            if files.len() >= FOLDER_SCAN_LIMIT || seen >= FOLDER_ENTRY_LIMIT { break; }
        }
        let capped = files.len() >= FOLDER_SCAN_LIMIT || seen >= FOLDER_ENTRY_LIMIT;
        let prints: Vec<(String, u64)> = files.iter().filter_map(|f| {
            // Big photos are slow to decode in full; anything over 40 MB is passed over.
            if std::fs::metadata(f).map(|m| m.len() > 40_000_000).unwrap_or(true) { return None; }
            std::fs::read(f).ok().and_then(|b| capture::decode(&b)).map(|i| (f.to_string_lossy().to_string(), similar::fingerprint(&i)))
        }).collect();
        let ranked = similar::rank(target, &prints, 60).into_iter().map(|(p, d)| (PathBuf::from(p), d)).collect();
        Ok((ranked, files.len(), capped))
    }).await.map_err(|e| e.to_string())??;
    // History shows the matches as pictures, so it may read them (and only the folder picked).
    let _ = app.asset_protocol_scope().allow_directory(&folder, true);
    *FOLDER_MATCHES.get_or_init(Default::default).lock().unwrap() = found.iter().map(|(p, _)| p.clone()).collect();
    Ok(json!({ "folder": folder.to_string_lossy(), "scanned": scanned, "capped": capped,
        "found": found.iter().enumerate().map(|(i, (p, d))| json!({ "index": i, "path": p.to_string_lossy(), "name": p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), "distance": d })).collect::<Vec<_>>() }))
}
/// Opens, or shows in its folder, one of the files the last folder search found.
#[tauri::command]
async fn library_folder_match(index: usize, reveal_it: bool) -> Result<(), String> {
    let file = FOLDER_MATCHES.get_or_init(Default::default).lock().unwrap().get(index).cloned().ok_or("That picture is no longer in the list.")?;
    if reveal_it { reveal(&file) } else { open_path(&file) }
    Ok(())
}
/// Describe Image (Settings → AI): the user's own Gemini key lives in a private file only your account can read.
/// Claude's key (an Anthropic API key) and ChatGPT's (an OpenAI API key) each sit in their own file beside it.
fn ai_key_file(app: &AppHandle, provider: &str) -> Option<PathBuf> {
    let name = match provider { "claude" => "anthropic-key", "openai" => "openai-key", _ => "gemini-key" };
    app.path().app_config_dir().ok().map(|d| d.join(name))
}
fn ai_key(app: &AppHandle, provider: &str) -> String { ai_key_file(app, provider).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().trim().to_string() }
fn ai_provider(app: &AppHandle) -> String { match setting(app, "ai.provider").as_str() { Some(p @ ("claude" | "openai")) => p.into(), _ => "gemini".into() } }
#[tauri::command]
async fn ai_get(app: AppHandle) -> Value { json!({ "hasKey": !ai_key(&app, "gemini").is_empty(), "hasClaudeKey": !ai_key(&app, "claude").is_empty(), "hasOpenAIKey": !ai_key(&app, "openai").is_empty(), "provider": ai_provider(&app) }) }
/// Saves a key once its service accepts it; an empty key forgets the saved one.
#[tauri::command]
async fn ai_set_key(app: AppHandle, provider: Option<String>, key: String) -> Result<(), String> {
    let provider = provider.unwrap_or_else(|| "gemini".into());
    let file = ai_key_file(&app, &provider).ok_or("No settings folder")?;
    if key.trim().is_empty() { let _ = std::fs::remove_file(file); return Ok(()); }
    match provider.as_str() { "claude" => describe::check_claude(&key).await?, "openai" => describe::check_openai(&key).await?, _ => describe::check(&key).await? }
    write_private(&file, key.trim())
}
/// Describes a picture with whichever service Settings picked.
async fn describe_bytes(app: &AppHandle, mime: &str, bytes: &[u8]) -> Result<String, String> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    match ai_provider(app).as_str() {
        "claude" => describe::describe_with_claude(&ai_key(app, "claude"), mime, &data).await,
        "openai" => describe::describe_with_openai(&ai_key(app, "openai"), mime, &data).await,
        _ => describe::describe(&ai_key(app, "gemini"), mime, &data).await,
    }
}
/// Sends the screenshot to the chosen AI service and keeps the description with it. Only this picture is sent, and only now.
#[tauri::command]
async fn library_describe(app: AppHandle, id: String) -> Result<String, String> {
    let file = { let lib = st(&app).library.lock().unwrap(); let i = lib.get(&id).ok_or("That capture no longer exists.")?; if i.kind == "recording" { return Err("Only screenshots can be described.".into()); } lib.thumb(&i).unwrap_or_else(|| lib.file(&i)) };
    let bytes = std::fs::read(&file).map_err(|e| format!("Couldn’t read the screenshot: {e}"))?;
    let mime = if file.extension().and_then(|e| e.to_str()).map_or(false, |e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")) { "image/jpeg" } else { "image/png" };
    let text = describe_bytes(&app, mime, &bytes).await?;
    st(&app).library.lock().unwrap().update(&id, |i| i.description = text.clone()).map_err(|e| format!("Couldn’t save History: {e}"))?;
    broadcast(&app, "library:changed", Value::Null);
    Ok(text)
}
/// Send to Claude: copies the screenshot and opens Claude (the desktop app when it's installed, otherwise claude.ai),
/// ready to paste into a new chat. Nothing is sent until it's pasted there.
#[tauri::command]
async fn library_send_to_claude(app: AppHandle, id: String) -> Result<bool, String> {
    library_copy(app, id).await?;
    #[cfg(windows)] {
        if let Some(exe) = claude_exe() { if std::process::Command::new(&exe).spawn().is_ok() { return Ok(true); } }
        if claude_link_registered() { open_url("claude://"); return Ok(true); }
    }
    open_url("https://claude.ai/new");
    Ok(false)
}
/// Where Claude Desktop's program is, for the installs that put one in a known folder.
#[cfg(windows)]
fn claude_exe() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let programs = std::env::var_os("ProgramFiles").map(PathBuf::from);
    [
        local.as_ref().map(|l| l.join("AnthropicClaude").join("claude.exe")),
        local.as_ref().map(|l| l.join("Programs").join("Claude").join("Claude.exe")),
        local.as_ref().map(|l| l.join("Programs").join("claude").join("Claude.exe")),
        programs.as_ref().map(|p| p.join("Claude").join("Claude.exe")),
    ].into_iter().flatten().find(|p| p.exists())
}
/// Newer Claude Desktop installs live in a protected app folder, but every install registers claude:// links (and
/// opens .mcpb extensions), so those registrations show it's there.
#[cfg(windows)]
fn claude_link_registered() -> bool {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ};
    let exists = |name: &str| {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut key: HKEY = std::ptr::null_mut();
        let found = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, wide.as_ptr(), 0, KEY_READ, &mut key) } == 0;
        if found { unsafe { RegCloseKey(key); } }
        found
    };
    exists("claude") || exists(".mcpb")
}
#[cfg(windows)]
fn claude_desktop_installed() -> bool { claude_exe().is_some() || claude_link_registered() }
// ---- Still for Claude (MCP) ------------------------------------------------------------------------

/// `Still --mcp`, started by Claude: speaks MCP on stdin/stdout and passes tool calls to the running app.
pub fn mcp_bridge() { mcp::run_bridge() }

/// The running app's end: listening while Settings → Claude → "Let Claude use Still" is on.
static CONNECTOR: Mutex<Option<(u16, Arc<std::sync::atomic::AtomicBool>)>> = Mutex::new(None);
fn connector_file(app: &AppHandle) -> Option<PathBuf> { app.path().app_config_dir().ok().map(|d| d.join(mcp::FILE)) }
fn apply_connector(app: &AppHandle) {
    let wanted = setting(app, "claude.connector").as_bool().unwrap_or(false);
    let mut running = CONNECTOR.lock().unwrap();
    if !wanted {
        if let Some((port, stop)) = running.take() { stop.store(true, std::sync::atomic::Ordering::SeqCst); let _ = std::net::TcpStream::connect(("127.0.0.1", port)); }
        if let Some(f) = connector_file(app) { let _ = std::fs::remove_file(f); }
        return;
    }
    if running.is_some() { return; }
    let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 0)) else { return };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return };
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    if let Some(f) = connector_file(app) { let _ = write_private(&f, &json!({ "port": port, "token": token, "pid": std::process::id() }).to_string()); }
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    *running = Some((port, stop.clone()));
    let app = app.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop.load(std::sync::atomic::Ordering::SeqCst) { break; }
            let Ok(mut stream) = stream else { continue };
            let (app, token) = (app.clone(), token.clone());
            std::thread::spawn(move || {
                let Some(request) = mcp::read_request(&mut stream) else { return };
                let reply = if !mcp::same_secret(request["token"].as_str().unwrap_or(""), &token) { mcp::text_result("Still refused this connection.", true) }
                    else { tauri::async_runtime::block_on(connector_call(&app, request["name"].as_str().unwrap_or(""), &request["arguments"])) };
                use std::io::Write;
                let _ = writeln!(stream, "{reply}");
            });
        }
    });
}
/// A picture for Claude: at most 1568 pixels on its longest side, as JPEG.
fn image_for_claude(image: &image::RgbaImage) -> Value {
    let (w, h) = image.dimensions(); let k = 1568.0 / w.max(h) as f64;
    let small = if k < 1.0 { image::imageops::resize(image, ((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1), image::imageops::FilterType::Triangle) } else { image.clone() };
    let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
    let mut out = Vec::new();
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb);
    use base64::Engine;
    json!({ "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(out), "mimeType": "image/jpeg" })
}
fn capture_summary(lib: &Library, i: &Item, full: bool) -> Value {
    let cut = |t: &str, n: usize| if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t.to_string() };
    json!({ "id": i.id, "title": i.title, "kind": i.kind, "created": chrono::DateTime::from_timestamp_millis(i.created).map(|d| d.with_timezone(&chrono::Local).to_rfc3339()),
        "width": i.width, "height": i.height, "seconds": if i.kind == "recording" { json!(i.duration) } else { Value::Null }, "starred": i.starred,
        "description": if i.description.is_empty() { Value::Null } else { json!(i.description) },
        "text": if i.text.is_empty() { Value::Null } else { json!(cut(&i.text, if full { 6000 } else { 200 })) },
        "file": if full { json!(lib.file(i)) } else { Value::Null } })
}
async fn connector_call(app: &AppHandle, name: &str, args: &Value) -> Value {
    let arg_id = args["id"].as_str().unwrap_or("").to_string();
    let found = || { let lib = st(app).library.lock().unwrap(); lib.get(&arg_id) };
    match name {
        "still_capture_screen" => {
            let grabs = match capture::grab_all() { Ok(g) => g, Err(e) => return mcp::text_result(&e, true) };
            let n = args["display"].as_u64().unwrap_or(1).max(1) as usize;
            let Some(grab) = grabs.get(n - 1).or(grabs.first()) else { return mcp::text_result("No display to capture.", true) };
            let (w, h) = grab.image.dimensions();
            let bytes = capture::png(&grab.image);
            let item = match st(app).library.lock().unwrap().add(&bytes, "screenshot", "png", None, w, h) { Ok(i) => i, Err(e) => return mcp::text_result(&e, true) };
            make_thumb(app, &item); broadcast(app, "library:changed", Value::Null);
            json!({ "content": [{ "type": "text", "text": format!("Screenshot saved in Still as “{}” (id {}), {w} × {h}, display {} of {}.", item.title, item.id, n.min(grabs.len()), grabs.len()) }, image_for_claude(&grab.image)], "isError": false })
        }
        "still_list_captures" => {
            let lib = st(app).library.lock().unwrap();
            let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
            let items: Vec<Value> = lib.search(args["query"].as_str().unwrap_or(""), args["kind"].as_str().unwrap_or("all")).iter().take(limit).map(|i| capture_summary(&lib, i, false)).collect();
            mcp::text_result(&serde_json::to_string_pretty(&items).unwrap_or_default(), false)
        }
        "still_get_capture" => {
            let Some(item) = found() else { return mcp::text_result("No capture with that id. Use still_list_captures to find one.", true) };
            let (summary, file) = { let lib = st(app).library.lock().unwrap(); (capture_summary(&lib, &item, true), lib.file(&item)) };
            let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&summary).unwrap_or_default() })];
            if item.kind != "recording" { if let Some(image) = std::fs::read(&file).ok().and_then(|b| capture::decode(&b)) { content.push(image_for_claude(&image)); } }
            json!({ "content": content, "isError": false })
        }
        "still_describe_capture" => match library_describe(app.clone(), arg_id).await { Ok(t) => mcp::text_result(&t, false), Err(e) => mcp::text_result(&e, true) },
        "still_open_capture" => {
            let Some(item) = found() else { return mcp::text_result("No capture with that id.", true) };
            let a = app.clone(); let id = item.id.clone(); let video = item.kind == "recording";
            let _ = app.run_on_main_thread(move || if video { open_video(&a, &id) } else { open_editor(&a, Some(&id), false) });
            mcp::text_result(&format!("Opened “{}” in Still.", item.title), false)
        }
        _ => mcp::text_result(&format!("Still has no tool called {name}."), true),
    }
}
/// Where Still can be started from later. A Linux AppImage runs from a temporary folder that's gone once it quits, so
/// Claude is given the AppImage itself instead.
fn stable_exe() -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")] {
        if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) { return Ok(image); }
    }
    std::env::current_exe()
}
/// For Settings: the line to paste into Claude's settings, with this computer's path to Still.
#[tauri::command]
async fn connector_info() -> Value {
    let exe = stable_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    json!({ "command": exe, "args": ["--mcp"],
        "desktop": serde_json::to_string_pretty(&json!({ "mcpServers": { "still": { "command": exe, "args": ["--mcp"] } } })).unwrap_or_default(),
        "code": format!("claude mcp add --scope user still -- \"{exe}\" --mcp") })
}
/// "Add to Claude": turns the connector on, writes Still as a Claude Desktop extension and opens it, so Claude Desktop
/// shows its install prompt. Ok(false) when Claude Desktop isn't installed (nothing to open the file with).
#[tauri::command]
async fn connector_add_to_claude(app: AppHandle) -> Result<bool, String> {
    let patch = json!({ "claude": { "connector": true } });
    st(&app).settings.lock().unwrap().update(&patch);
    after_settings(&app, &patch);
    let exe = stable_exe().map_err(|e| e.to_string())?.to_string_lossy().to_string();
    let bytes = mcpb::bundle(&app.package_info().version.to_string(), &exe, platform(), include_bytes!("../../web/icon.png"))?;
    let file = app.path().app_data_dir().map_err(|e| e.to_string())?.join("Still.mcpb");
    if let Some(dir) = file.parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    #[cfg(windows)] {
        if !claude_desktop_installed() { return Ok(false); }
    }
    open_path(&file);
    Ok(true)
}
#[tauri::command]
async fn library_search_web(app: AppHandle, id: String) -> Result<(), String> {
    library_copy(app, id).await?;
    open_url("https://images.google.com/");
    Ok(())
}
fn open_url(url: &str) {
    #[cfg(windows)] { let _ = std::process::Command::new("explorer").arg(url).spawn(); }
    #[cfg(target_os = "linux")] { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg(url).spawn(); }
}
fn reveal(file: &Path) {
    #[cfg(windows)] { let _ = std::process::Command::new("explorer").arg(format!("/select,{}", file.display())).spawn(); }
    #[cfg(target_os = "linux")] { if let Some(dir) = file.parent() { let _ = std::process::Command::new("xdg-open").arg(dir).spawn(); } }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg("-R").arg(file).spawn(); }
}
fn open_path(file: &Path) {
    // explorer opens the file with its default app without a shell, so "&" and other characters are safe.
    #[cfg(windows)] { let _ = std::process::Command::new("explorer").arg(file).spawn(); }
    #[cfg(target_os = "linux")] { let _ = std::process::Command::new("xdg-open").arg(file).spawn(); }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg(file).spawn(); }
}
#[tauri::command]
async fn library_open(app: AppHandle, id: String) {
    let found = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| (i.kind.clone(), lib.file(&i))) };
    match found { Some((kind, _)) if kind == "recording" => open_video(&app, &id), Some(_) => open_editor(&app, Some(&id), false), None => {} }
}
/// History's Combine: the chosen screenshots joined into one new capture, in the order they were picked, which opens
/// in the editor.
#[tauri::command]
async fn library_combine(app: AppHandle, ids: Vec<String>, vertical: bool) -> Result<(), String> { blocking(move || library_combine_now(app, ids, vertical)).await }
fn library_combine_now(app: AppHandle, ids: Vec<String>, vertical: bool) -> Result<(), String> {
    if ids.len() < 2 { return Err("Choose two or more screenshots to combine.".into()); }
    let files: Vec<PathBuf> = {
        let lib = st(&app).library.lock().unwrap();
        ids.iter().map(|id| lib.get(id).filter(|i| i.kind != "recording").map(|i| lib.file(&i)).ok_or("Only screenshots can be combined.")).collect::<Result<_, _>>()?
    };
    let images: Vec<image::RgbaImage> = files.iter().map(|f| std::fs::read(f).ok().and_then(|b| capture::decode(&b)).ok_or("Couldn’t read one of the screenshots")).collect::<Result<_, _>>()?;
    let joined = combine::combine(&images, vertical);
    let (w, h) = joined.dimensions();
    let title = format!("Combined {} screenshots", images.len());
    let bytes = capture::png(&joined);
    let item = st(&app).library.lock().unwrap().add(&bytes, "screenshot", "png", Some(title), w, h)?;
    broadcast(&app, "library:changed", Value::Null);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || open_editor(&a, Some(&item.id), false));
    Ok(())
}
#[tauri::command]
async fn library_play(app: AppHandle, id: String) {
    let file = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| lib.file(&i)) };
    if let Some(f) = file { open_path(&f); }
}
#[tauri::command]
async fn library_pin(app: AppHandle, id: String) {
    let file = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| lib.file(&i)) };
    if let Some(bytes) = file.and_then(|f| std::fs::read(f).ok()) { if let Some(img) = capture::decode(&bytes) { pin_image(&app, &img); } }
}
#[tauri::command]
async fn library_drag(app: AppHandle, window: tauri::Window, id: String) {
    let file = { let lib = st(&app).library.lock().unwrap(); lib.get(&id).map(|i| lib.file(&i)) };
    if let Some(f) = file { start_drag(&app, window, f); }
}

fn start_drag(app: &AppHandle, window: tauri::Window, file: PathBuf) {
    let icon = std::fs::read(&file).ok().and_then(|b| capture::decode(&b))
        .map(|i| capture::png(&image::imageops::thumbnail(&i, 160, (160 * i.height() / i.width().max(1)).max(1))))
        .unwrap_or_default();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "linux")]
        let handle = window.gtk_window();
        #[cfg(not(target_os = "linux"))]
        let handle: tauri::Result<tauri::Window> = Ok(window.clone());
        if let Ok(h) = handle {
            let _ = drag::start_drag(&h, drag::DragItem::Files(vec![file]), drag::Image::Raw(icon), |_, _| {}, drag::Options::default());
        }
    });
}

#[tauri::command]
async fn editor_save(app: AppHandle, id: String, data_url: String, project: Value) -> Result<String, String> { blocking(move || editor_save_now(app, id, data_url, project)).await }
fn editor_save_now(app: AppHandle, id: String, data_url: String, project: Value) -> Result<String, String> {
    let bytes = capture::data_url_bytes(&data_url).ok_or("Bad image")?;
    editor_save_bytes(app, id, bytes, project)
}
/// The editor's autosave, sent as bytes: the project's JSON (its length in `x-project-length`) followed by the PNG.
/// As text, the picture was a third bigger and had to be read and unpicked on the thread every window shares.
#[tauri::command]
async fn editor_save_raw(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("Expected the picture".into()) };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let id = header("x-id").unwrap_or_default();
    let split = header("x-project-length").and_then(|v| v.parse::<usize>().ok()).filter(|n| *n <= body.len()).ok_or("Bad save")?;
    let project: Value = serde_json::from_slice(&body[..split]).map_err(|e| e.to_string())?;
    let bytes = body[split..].to_vec();
    blocking(move || editor_save_bytes(app, id, bytes, project)).await
}
fn editor_save_bytes(app: AppHandle, id: String, bytes: Vec<u8>, project: Value) -> Result<String, String> {
    // The page's PNG is already lossless and goes straight to disk: History keeps edits lossless too, and
    // Settings → Image format applies to the files saved from it.
    let (encoded, ext, (w, h)) = match capture::png_size(&bytes) {
        Some(size) => (bytes, "png", size),
        None => { let image = capture::decode(&bytes).ok_or("Bad image")?; (capture::png(&image), "png", image.dimensions()) }
    };
    let mut lib = st(&app).library.lock().unwrap();
    // An editor whose capture was deleted mustn't quietly re-create it on autosave.
    if !id.is_empty() && lib.get(&id).is_none() { return Err("That capture no longer exists.".into()); }
    let id = if !id.is_empty() { lib.replace_file(&id, &encoded, ext)?; lib.update(&id, |i| { i.width = w; i.height = h; })?; id }
        else { lib.add(&encoded, "screenshot", ext, None, w, h)?.id };
    lib.save_project(&id, &project)?;
    let item = lib.get(&id).filter(library::wants_thumb);
    drop(lib);
    broadcast(&app, "library:changed", Value::Null);
    if let Some(item) = item { let a = app.clone(); std::thread::spawn(move || make_thumb(&a, &item)); }
    Ok(id)
}
#[tauri::command]
async fn editor_copy(app: AppHandle, data_url: String) -> Result<(), String> { blocking(move || editor_copy_now(app, data_url)).await }
fn editor_copy_now(app: AppHandle, data_url: String) -> Result<(), String> { editor_copy_bytes(app, capture::data_url_bytes(&data_url).ok_or("Bad image")?) }
fn editor_copy_bytes(app: AppHandle, bytes: Vec<u8>) -> Result<(), String> {
    let image = capture::decode(&bytes).ok_or("Bad image")?;
    copy_image(&app, &image)
}
#[tauri::command]
async fn editor_export(app: AppHandle, data_url: String, name: String, save_as: bool) -> Result<Option<String>, String> { blocking(move || editor_export_now(app, data_url, name, save_as)).await }
fn editor_export_now(app: AppHandle, data_url: String, name: String, save_as: bool) -> Result<Option<String>, String> { editor_export_bytes(app, capture::data_url_bytes(&data_url).ok_or("Bad image")?, name, save_as) }
fn editor_export_bytes(app: AppHandle, bytes: Vec<u8>, name: String, save_as: bool) -> Result<Option<String>, String> {
    let image = capture::decode(&bytes).ok_or("Bad image")?;
    let (bytes, ext) = encode(&app, &image);
    let name = if name.is_empty() { library::capture_name("Still") } else { name };
    let mut file = unique_path(&export_folder(&app), &name, ext);
    let failed = |e: std::io::Error, f: &Path| format!("Couldn’t save to {}: {e}", f.display());
    if save_as {
        let suggested = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(chosen) = app.dialog().file().set_directory(export_folder(&app)).set_file_name(suggested)
            .add_filter("PNG", &["png"]).add_filter("JPEG", &["jpg"]).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
        file = chosen;
        let jpg = file.extension().map(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")).unwrap_or(false);
        std::fs::write(&file, if jpg { capture::jpeg(&image, 92) } else { capture::png(&image) }).map_err(|e| failed(e, &file))?;
    } else { std::fs::write(&file, bytes).map_err(|e| failed(e, &file))?; }
    Ok(Some(file.to_string_lossy().to_string()))
}
#[tauri::command]
async fn editor_drag(app: AppHandle, window: tauri::Window, data_url: String) {
    let Some(bytes) = capture::data_url_bytes(&data_url) else { return };
    editor_drag_bytes(app, window, bytes);
}
fn editor_drag_bytes(app: AppHandle, window: tauri::Window, bytes: Vec<u8>) {
    let file = private_temp().join(format!("{}.png", library::capture_name("Still")));
    if std::fs::write(&file, bytes).is_ok() { start_drag(&app, window, file); }
}
#[tauri::command]
async fn editor_pin(app: AppHandle, data_url: String) {
    if let Some(img) = capture::data_url_bytes(&data_url).and_then(|b| capture::decode(&b)) { pin_image(&app, &img); }
}
/// The editor's and video editor's pictures, sent as bytes (`x-action` says what to do with it, `x-args` holds the
/// rest as JSON). As text inside JSON, a big picture was a third larger and had to be read and unpicked on the
/// thread every window shares, which paused the app.
#[tauri::command]
async fn picture_raw(app: AppHandle, window: tauri::Window, request: tauri::ipc::Request<'_>) -> Result<Value, String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else { return Err("Expected the picture".into()) };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string).unwrap_or_default();
    let action = header("x-action");
    let args: Value = serde_json::from_str(&urlencoding_decode(&header("x-args"))).unwrap_or(Value::Null);
    let bytes = body.clone();
    blocking(move || {
    let text = |k: &str| args[k].as_str().unwrap_or("").to_string();
    match action.as_str() {
        "copy" => editor_copy_bytes(app, bytes).map(|_| Value::Null),
        "export" => editor_export_bytes(app, bytes, text("name"), args["saveAs"].as_bool().unwrap_or(false)).map(|p| json!(p)),
        "saveFile" => editor_save_file_bytes(app, bytes, text("name"), text("ext")).map(|p| json!(p)),
        "pin" => { if let Some(img) = capture::decode(&bytes) { pin_image(&app, &img); } Ok(Value::Null) }
        "drag" => { editor_drag_bytes(app, window, bytes); Ok(Value::Null) }
        "videoImage" => video_image_save_bytes(app, bytes, text("title"), args["open"].as_bool().unwrap_or(false)).map(|id| json!(id)),
        other => Err(format!("Unknown picture action {other}")),
    }
    }).await
}
/// Header values are ASCII, so `x-args` arrives percent-encoded.
fn urlencoding_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(bytes[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Settings → Screenshots → Watermark → Choose Image: a copy of the chosen picture (a logo, say) kept with Still's
/// data, where the editor can load it, and the watermark switched to it. Very large pictures are scaled down first.
#[tauri::command]
async fn watermark_choose_image(app: AppHandle) -> Result<Option<String>, String> { blocking(move || watermark_choose_image_now(app)).await }
fn watermark_choose_image_now(app: AppHandle) -> Result<Option<String>, String> {
    let Some(source) = app.dialog().file().add_filter("Images", &["png", "jpg", "jpeg"]).blocking_pick_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let image = capture::decode(&std::fs::read(&source).map_err(|e| e.to_string())?).ok_or("That file isn’t a picture Still can read.")?;
    let image = if image.width().max(image.height()) > 1200 {
        let k = 1200.0 / image.width().max(image.height()) as f64;
        image::imageops::resize(&image, ((image.width() as f64 * k).round() as u32).max(1), ((image.height() as f64 * k).round() as u32).max(1), image::imageops::FilterType::Lanczos3)
    } else { image };
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("watermark.png");
    std::fs::write(&file, capture::png(&image)).map_err(|e| e.to_string())?;
    let path = file.to_string_lossy().to_string();
    st(&app).settings.lock().unwrap().update(&json!({ "watermark": { "kind": "image", "image": path } }));
    Ok(Some(path))
}
#[tauri::command]
async fn editor_open_image(app: AppHandle) -> Option<String> { blocking(move || editor_open_image_now(app)).await }
fn editor_open_image_now(app: AppHandle) -> Option<String> {
    use base64::Engine;
    let path = app.dialog().file().add_filter("Images", &["png", "jpg", "jpeg"]).blocking_pick_file()?.into_path().ok()?;
    let image = capture::decode(&std::fs::read(path).ok()?)?;
    // A background is drawn to cover the frame, so it never needs to be bigger than a 4K picture, and a photo is far
    // smaller as JPEG. Kept small, it doesn't weigh down saving and undo in the editor.
    let image = if image.width().max(image.height()) > 3840 {
        let k = 3840.0 / image.width().max(image.height()) as f64;
        image::imageops::resize(&image, ((image.width() as f64 * k).round() as u32).max(1), ((image.height() as f64 * k).round() as u32).max(1), image::imageops::FilterType::Triangle)
    } else { image };
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(capture::jpeg(&image, 90))))
}

fn pin_image(app: &AppHandle, image: &RgbaImage) {
    let file = private_temp().join(format!("still-pin-{}.png", uuid::Uuid::new_v4().simple()));
    if std::fs::write(&file, capture::png(image)).is_err() { return; }
    let (w, h) = image.dimensions();
    let cursor = app.cursor_position().unwrap_or(PhysicalPosition::new(0.0, 0.0));
    let monitor = app.monitor_from_point(cursor.x, cursor.y).ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
    let (scale, area) = monitor.map(|m| (m.scale_factor(), *m.work_area())).unwrap_or((1.0, tauri::PhysicalRect { position: PhysicalPosition::new(0, 0), size: PhysicalSize::new(1920, 1080) }));
    let fit = (area.size.width as f64 * 0.6 / w as f64).min(area.size.height as f64 * 0.6 / h as f64).min(1.0);
    let (pw, ph) = ((w as f64 * fit) as u32, (h as f64 * fit) as u32);
    let label = format!("pin-{}", uuid::Uuid::new_v4().simple());
    if let Ok(win) = builder(app, &label, "pin.html", json!({ "file": file })).title("Pinned Screenshot").decorations(false).always_on_top(true).skip_taskbar(true)
        .inner_size(pw as f64 / scale, ph as f64 / scale).min_inner_size(60.0, 40.0).build() {
        let _ = win.set_position(PhysicalPosition::new(area.position.x + (area.size.width as i32 - pw as i32) / 2, area.position.y + (area.size.height as i32 - ph as i32) / 2));
        let _ = win.show();
        win.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e { let _ = std::fs::remove_file(&file); });
    }
}

#[tauri::command]
async fn preview_edit(app: AppHandle, window: tauri::Window, id: String, sheet: Option<String>) { let _ = window.close(); open_editor_with(&app, Some(&id), false, sheet.as_deref().unwrap_or("")); }
/// History's "Save for Size…": the editor opens with the sheet up.
#[tauri::command]
async fn library_save_for_size(app: AppHandle, id: String) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || open_editor_with(&a, Some(&id), false, "size"));
}
/// Save for Size's finished file: the bytes the editor made, saved where the person chooses.
#[tauri::command]
async fn editor_save_file(app: AppHandle, data_url: String, name: String, ext: String) -> Result<Option<String>, String> { blocking(move || editor_save_file_now(app, data_url, name, ext)).await }
fn editor_save_file_now(app: AppHandle, data_url: String, name: String, ext: String) -> Result<Option<String>, String> { editor_save_file_bytes(app, capture::data_url_bytes(&data_url).ok_or("Bad image")?, name, ext) }
fn editor_save_file_bytes(app: AppHandle, bytes: Vec<u8>, name: String, ext: String) -> Result<Option<String>, String> {
    let ext = if ext == "jpg" { "jpg" } else { "png" };
    let name = if name.is_empty() { library::capture_name("Still") } else { name.replace(['/', '\\', ':'], "-") };
    let Some(file) = app.dialog().file().set_directory(export_folder(&app)).set_file_name(format!("{name}.{ext}"))
        .add_filter(if ext == "jpg" { "JPEG" } else { "PNG" }, &[ext]).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    std::fs::write(&file, bytes).map_err(|e| format!("Couldn’t save to {}: {e}", file.display()))?;
    Ok(Some(file.to_string_lossy().to_string()))
}
#[tauri::command]
async fn open_settings_cmd(app: AppHandle, page: Option<String>) { open_settings(&app, page.as_deref()); }
#[tauri::command]
async fn open_history_cmd(app: AppHandle) { open_history(&app); }
#[tauri::command]
async fn open_demo(app: AppHandle) { open_editor(&app, None, false); }
#[tauri::command]
async fn capture_action(app: AppHandle, action: String) { run_action(&app, &action); }

#[tauri::command]
async fn ocr_result(app: AppHandle, window: tauri::Window, text: String, error: Option<String>) { blocking(move || ocr_result_now(app, window, text, error)).await }
fn ocr_result_now(app: AppHandle, window: tauri::Window, text: String, error: Option<String>) {
    // The QR scan is taken before the window goes: closing it clears whatever is left of this run.
    let scan = st(&app).session.lock().unwrap().qr.remove(window.label());
    let _ = window.close();
    // Only this run's picture: another Capture Text can still be reading its own.
    let _ = std::fs::remove_file(ocr_file(window.label()));
    // A large, noisy picture can keep the QR scan busy for many seconds. The text shouldn't wait for that.
    let codes = scan.and_then(|s| s.recv_timeout(Duration::from_secs(2)).ok()).unwrap_or_default();
    if let Some(dir) = st(&app).session.lock().unwrap().selftest.clone() { let _ = std::fs::write(dir.join("ocr.txt"), &text); return; }
    // A failed OCR run still has the QR codes to give.
    if let Some(e) = error.filter(|_| codes.is_empty()) { notify(&app, "Text recognition failed", &e); return; }
    let text = qr::with_text(&text, &codes);
    if text.is_empty() { notify(&app, "No text found", "Try selecting a larger area with clearer text."); return; }
    if let Err(e) = copy_text(&app, text.clone()) { notify(&app, "Couldn’t copy the text", &e); return; }
    notify(&app, "Text copied", &text.chars().take(120).collect::<String>());
}

/// The screen has been chosen. The bubble goes up now so it's in place before the countdown ends; the camera
/// light stays off until the user has committed to recording.
#[tauri::command]
async fn recording_prepared(app: AppHandle) {
    let Some(place) = st(&app).session.lock().unwrap().recorded else { return };
    open_marks(&app, place);
    if setting(&app, "recording.camera").as_bool().unwrap_or(false) { open_camera(&app, place); }
    if st(&app).session.lock().unwrap().recording.is_none() { end_recording_extras(&app); }
}
#[tauri::command]
async fn recording_started(app: AppHandle) {
    {
        let mut s = st(&app).session.lock().unwrap();
        s.recording_began = Some(std::time::Instant::now());
        // Where the pointer goes is only watched while recording, and only where it can be (not on Wayland).
        if let Some(place) = s.recorded { s.trail = marks::trail(place.area).ok(); }
    }
    build_tray_menu(&app); start_listening(&app);
}
#[tauri::command]
async fn recording_listen(app: AppHandle, on: bool) {
    // The controls say "listen" when recording runs and "don't" when it pauses or stops: the trail's clock follows.
    if let Some(trail) = &st(&app).session.lock().unwrap().trail { trail.pause(!on); }
    if on { start_listening(&app); } else { let listener = st(&app).session.lock().unwrap().listener.take(); drop(listener); }
}
#[tauri::command]
async fn recording_finished(app: AppHandle) { end_recording_extras(&app); }
#[tauri::command]
async fn camera_failed(app: AppHandle, message: String) {
    if let Some(w) = app.get_webview_window("camera") { let _ = w.destroy(); }
    let _ = app.emit_to("hud", "hud:note", format!("Camera off: {message}"));
    notify(&app, "Camera bubble is off", &message);
}
#[tauri::command]
async fn recording_cancel(app: AppHandle) { let _ = std::fs::remove_file(recording_part(&app)); stop_recording_state(&app); }

/// Where Still's own recorder writes the video while it records.
fn native_part() -> PathBuf { private_temp().join(format!("still-native-{}.mp4", std::process::id())) }

/// Starts Still's own recorder on the area chosen for this recording.
#[tauri::command]
async fn recording_begin(app: AppHandle) -> Result<(), String> { blocking(move || recording_begin_now(app)).await }
/// Still's own recorder is starting, which can take several seconds (sound devices, the encoder). A stop that arrives
/// meanwhile waits for it rather than deciding the controls have stopped answering.
static NATIVE_STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn recording_begin_now(app: AppHandle) -> Result<(), String> {
    NATIVE_STARTING.store(true, std::sync::atomic::Ordering::SeqCst);
    let started = start_native(app);
    NATIVE_STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
    started
}
fn start_native(app: AppHandle) -> Result<(), String> {
    let (params, place) = { let s = st(&app).session.lock().unwrap(); (s.recording.clone(), s.recorded) };
    let (Some(params), Some(place)) = (params, place) else { return Err("There is no recording to start.".into()) };
    let rect = &params["rect"];
    let crop = record::even_crop(rect["x"].as_f64().unwrap_or(0.0), rect["y"].as_f64().unwrap_or(0.0), rect["w"].as_f64().unwrap_or(0.0), rect["h"].as_f64().unwrap_or(0.0),
        params["imageWidth"].as_u64().unwrap_or(0) as u32, params["imageHeight"].as_u64().unwrap_or(0) as u32);
    let options = record::Options {
        monitor: (place.display.x as i32 + 1, place.display.y as i32 + 1), crop,
        fps: params["options"]["fps"].as_u64().unwrap_or(30) as u32,
        quality: params["options"]["quality"].as_str().unwrap_or("high").to_string(),
        // Cursor effects: the pointer stays out of the picture and the video editor draws it from the trail.
        cursor: params["options"]["cursor"].as_bool().unwrap_or(true) && !params["options"]["cursorEffects"].as_bool().unwrap_or(false),
        system_audio: params["options"]["systemAudio"].as_bool().unwrap_or(false),
        microphone: params["options"]["microphone"].as_bool().unwrap_or(false),
        path: native_part(),
        hevc: params["options"]["codec"].as_str() == Some("h265"),
    };
    let separate = !options.cursor && params["options"]["cursorEffects"].as_bool().unwrap_or(false);
    let handle = record::start(options)?;
    let (codec, sound): (Vec<String>, Vec<String>) = handle.warnings.iter().cloned().partition(|w| w.contains("H.265"));
    let warnings = sound.join(" ");
    {
        let mut s = st(&app).session.lock().unwrap();
        // Stopped or cancelled while the recorder was starting: it must not go on recording with no controls.
        if s.recording.is_none() { drop(s); handle.cancel(); return Err("The recording was stopped before it started.".into()); }
        s.cursor_separate = separate;
        s.recorder = Some(Arc::new(handle));
    }
    if !warnings.is_empty() { notify(&app, "Recording without some sound", &warnings); }
    if !codec.is_empty() { notify(&app, "Recording in H.264", &codec.join(" ")); }
    Ok(())
}
#[tauri::command]
async fn recording_stop(app: AppHandle) -> Result<(), String> { blocking(move || recording_stop_now(app)).await }
fn recording_stop_now(app: AppHandle) -> Result<(), String> { finish_native(&app) }
#[tauri::command]
async fn recording_pause(app: AppHandle, on: bool) {
    let recorder = st(&app).session.lock().unwrap().recorder.clone();
    if let Some(recorder) = recorder { recorder.pause(on); }
}
#[tauri::command]
async fn recording_restart(app: AppHandle) {
    let recorder = st(&app).session.lock().unwrap().recorder.clone();
    if let Some(recorder) = recorder { recorder.restart(); }
    if let Some(trail) = &st(&app).session.lock().unwrap().trail { trail.restart(); }
}

/// Ends a recording made by Still's own recorder and puts it in the library.
fn finish_native(app: &AppHandle) -> Result<(), String> {
    let _saving = Saving::begin();
    let Some(recorder) = st(app).session.lock().unwrap().recorder.take() else { return Ok(()) }; // Already finished.
    let finished = recorder.stop();
    // Nothing worth keeping came of it: make sure the recorder lets go of the file, which it then deletes.
    if finished.is_err() { recorder.cancel(); }
    let saved = finished.and_then(|f| {
        if std::fs::metadata(&f.path).map(|m| m.len()).unwrap_or(0) == 0 { let _ = std::fs::remove_file(&f.path); return Err("The recording’s file couldn’t be read.".into()); }
        eprintln!("[recording] {} frames, {} dropped, hardware encoder: {}", f.frames, f.dropped, f.hardware);
        diag::log("info", &format!("Recording finished: {:.1} s, {} frames, {} dropped, hardware encoder: {}", f.duration, f.frames, f.dropped, f.hardware));
        store_recording(app, &f.path, "mp4", f.duration)?;
        // The recorder ran into a problem partway (a full disk, say): what it recorded until then is saved, and the
        // user hears why the recording ends early.
        if let Some(problem) = &f.problem { notify(app, "Recording stopped early", &format!("Recording ran into a problem ({problem}), so Still saved the video it had recorded until then.")); }
        Ok(())
    });
    if let Err(e) = &saved { stop_recording_state(app); notify(app, "Recording couldn’t be saved", e); }
    saved
}
#[tauri::command]
async fn recording_error(app: AppHandle, message: String, stage: Option<String>) {
    diag::log("error", &format!("Recording problem ({}): {message}", stage.as_deref().unwrap_or("start")));
    if stage.as_deref() == Some("save") {
        // Whatever reached the disk before the problem is still a recording worth keeping.
        if salvage_recording(&app) { notify(&app, "Recording saved", &format!("Saving ran into a problem ({message}), so Still kept the video it had already written.")); }
        else { notify(&app, "Recording couldn’t be saved", &message); }
        return;
    }
    stop_recording_state(&app);
    notify(&app, "Recording couldn’t start", &message);
}
/// The recording as written so far. The HUD sends each second of video as the recorder hands it over, so the file
/// grows during the recording and the save at the end is only a rename into the library.
fn recording_part(_app: &AppHandle) -> PathBuf { private_temp().join(format!("still-recording-{}.part", std::process::id())) }
#[tauri::command]
async fn recording_chunk(app: AppHandle, data: String, ext: String) -> Result<(), String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
    append_recording(&app, &bytes, &ext)
}
/// The same, sent as bytes with the container in `x-ext`: as text, each second of video was a third bigger and was
/// unpicked on the thread every window shares.
#[tauri::command]
async fn recording_chunk_raw(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("Expected the recorded video".into()) };
    let ext = request.headers().get("x-ext").and_then(|v| v.to_str().ok()).unwrap_or("webm").to_string();
    append_recording(&app, bytes, &ext)
}
fn append_recording(app: &AppHandle, bytes: &[u8], ext: &str) -> Result<(), String> {
    let app = app.clone();
    {
        let mut s = st(&app).session.lock().unwrap();
        // A chunk arriving after Still has already ended the recording belongs to nothing.
        if s.recording.is_none() { return Ok(()); }
        s.recording_ext = if ext == "mp4" { "mp4".into() } else { "webm".into() };
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(recording_part(&app)).map_err(|e| e.to_string())?;
    let before = file.metadata().map(|m| m.len()).ok();
    std::io::Write::write_all(&mut file, bytes).map_err(|e| {
        // A second only partly written (a full disk, say) is cut off again, so what was saved before it still plays.
        if let Some(len) = before { let _ = file.set_len(len); }
        e.to_string()
    })
}
/// Restart throws the recording away and begins again.
#[tauri::command]
async fn recording_reset(app: AppHandle) {
    let _ = std::fs::remove_file(recording_part(&app));
    if let Some(trail) = &st(&app).session.lock().unwrap().trail { trail.restart(); }
}
#[tauri::command]
async fn recording_save(app: AppHandle, ext: String, duration: f64) -> Result<(), String> { blocking(move || recording_save_now(app, ext, duration)).await }
fn recording_save_now(app: AppHandle, ext: String, duration: f64) -> Result<(), String> {
    let part = recording_part(&app);
    // Still may already have ended and saved this recording itself (see request_stop); then there is nothing left to do.
    if st(&app).session.lock().unwrap().recording.is_none() { let _ = std::fs::remove_file(&part); return Ok(()); }
    let size = std::fs::metadata(&part).map(|m| m.len()).map_err(|e| format!("The recording’s file couldn’t be read: {e}"))?;
    if size == 0 { let _ = std::fs::remove_file(&part); stop_recording_state(&app); return Err("No video was captured.".into()); }
    store_recording(&app, &part, if ext == "mp4" { "mp4" } else { "webm" }, duration)
}
/// Ends a recording whose controls can't finish it themselves, keeping whatever was already written.
/// Returns true when a video was saved.
fn salvage_recording(app: &AppHandle) -> bool {
    let (ext, began) = { let s = st(app).session.lock().unwrap(); (s.recording_ext.clone(), s.recording_began) };
    let part = recording_part(app);
    if std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) == 0 { let _ = std::fs::remove_file(&part); stop_recording_state(app); return false; }
    let duration = began.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
    match store_recording(app, &part, if ext == "mp4" { "mp4" } else { "webm" }, duration) {
        Ok(()) => true,
        Err(e) => { notify(app, "Recording couldn’t be saved", &e); false }
    }
}
/// Puts a finished recording in the library and does what the After Recording settings ask.
/// The file is moved into the library (see Library::add_file); if that fails it's moved to the Desktop instead.
fn store_recording(app: &AppHandle, file: &std::path::Path, ext: &str, duration: f64) -> Result<(), String> {
    let _saving = Saving::begin();
    let (trail, separate) = { let mut s = st(app).session.lock().unwrap(); (s.trail.take().map(marks::Trail::finish), std::mem::take(&mut s.cursor_separate)) };
    stop_recording_state(app);
    let added = st(app).library.lock().unwrap().add_file(file, "recording", ext, None, 0, 0);
    let item = match added {
        Ok(item) => item,
        Err(e) => {
            // Never lose a recording: if the library can't take it, put it where the user can find it.
            let rescue = unique_path(&app.path().desktop_dir().unwrap_or_else(|_| export_folder(app)), &library::capture_name("Still Recording"), ext);
            return match std::fs::rename(file, &rescue).or_else(|_| std::fs::copy(file, &rescue).map(|_| { let _ = std::fs::remove_file(file); })) {
                Ok(_) => { notify(app, "Recording saved to your Desktop", &format!("Still’s library couldn’t store it ({e}), so it was saved as {}.", rescue.display())); Ok(()) }
                Err(e2) => { notify(app, "Your recording couldn’t be saved", &format!("{e}; {e2}")); Err(e2.to_string()) }
            };
        }
    };
    let _ = st(app).library.lock().unwrap().update(&item.id, |i| i.duration = duration);
    // The video editor reads the path and clicks from here, and keeps its own settings beside them.
    let mut project = trail.filter(|t| t["pointer"].as_array().is_some_and(|p| !p.is_empty())).unwrap_or(Value::Null);
    if separate { if project.is_null() { project = json!({}); } project["cursor"] = json!("separate"); }
    if !project.is_null() { let _ = st(app).library.lock().unwrap().save_project(&item.id, &project); }
    if setting(app, "afterRecording.save").as_bool().unwrap_or(true) { if let Err(e) = export_item(app, &item.id, None) { notify(app, "Couldn’t save to your folder", &e); } }
    if setting(app, "afterRecording.quickAccess").as_bool().unwrap_or(true) { show_preview(app, &item, false); }
    broadcast(app, "library:changed", Value::Null);
    Ok(())
}
/// Asks the HUD to stop. If it hasn't ended the recording a few seconds later, its page has stopped answering, so
/// the recording ends here and whatever it had already written is saved. Stopping is never a dead end.
fn request_stop(app: &AppHandle) {
    // Still's own recorder stops here, without the controls' page.
    if st(app).session.lock().unwrap().recorder.is_some() {
        let app = app.clone();
        std::thread::spawn(move || { let _ = finish_native(&app); });
        return;
    }
    let _ = app.emit_to("hud", "hud:stop", ());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        if st(&app).session.lock().unwrap().recording.is_none() { return; }
        stop_unanswered(&app);
    });
}
/// Ends a recording the controls didn't end when asked. Still's own recorder may only have been starting, or the
/// video already on its way into the library: either is let finish first, so neither is mistaken for silence.
fn stop_unanswered(app: &AppHandle) {
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while (NATIVE_STARTING.load(std::sync::atomic::Ordering::SeqCst) || SAVING.load(std::sync::atomic::Ordering::SeqCst) > 0) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    if st(app).session.lock().unwrap().recorder.is_some() { let _ = finish_native(app); return; }
    if st(app).session.lock().unwrap().recording.is_none() { return; }
    if !salvage_recording(app) { notify(app, "Recording stopped", "The recording controls stopped responding before any video was captured."); }
}

/// Recordings being finished or moved into the library right now. Until then the video is in Still's temporary
/// folder, which is emptied when Still quits, so quitting waits for them.
static SAVING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Saving;
impl Saving { fn begin() -> Self { SAVING.fetch_add(1, std::sync::atomic::Ordering::SeqCst); Saving } }
impl Drop for Saving { fn drop(&mut self) { SAVING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); } }

/// Quitting or installing an update mid-recording stops and saves the recording first, rather than emptying the
/// temporary folder with the video still in it. Returns once it is saved, or once saving has had its chance.
fn save_recording_before_exit(app: &AppHandle) {
    let (recording, native) = { let s = st(app).session.lock().unwrap(); (s.recording.is_some(), s.recorder.is_some()) };
    if native { let _ = finish_native(app); }
    else if recording {
        let _ = app.emit_to("hud", "hud:stop", ());
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while st(app).session.lock().unwrap().recording.is_some() && std::time::Instant::now() < deadline { std::thread::sleep(Duration::from_millis(100)); }
        stop_unanswered(app);
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while SAVING.load(std::sync::atomic::Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline { std::thread::sleep(Duration::from_millis(100)); }
}

#[tauri::command]
async fn recording_tick(app: AppHandle, seconds: u64, paused: bool) {
    show_recording_time(&app, seconds, paused);
    // Still's own recorder stopped by itself (a full disk, say): end the recording now and keep what it recorded,
    // rather than letting the clock run on with nothing being recorded.
    let failed = st(&app).session.lock().unwrap().recorder.as_ref().is_some_and(|r| r.failed());
    if failed { std::thread::spawn(move || { let _ = finish_native(&app); }); }
}

// ---- Video editor -------------------------------------------------------------------------------

// The page never names a path to write to: it asks for a save dialog, and this window's chosen file waits
// here until the finished export arrives.
fn video_source(app: &AppHandle, window: &tauri::Window) -> Result<(Item, PathBuf), String> {
    let id = window.label().strip_prefix("video-").ok_or("This window has no recording.")?;
    let lib = st(app).library.lock().unwrap();
    let item = lib.get(id).ok_or("That recording no longer exists.")?;
    let file = lib.file(&item);
    Ok((item, file))
}
fn take_export_target(app: &AppHandle, window: &tauri::Window) -> Result<PathBuf, String> {
    st(app).session.lock().unwrap().export_targets.remove(window.label()).ok_or_else(|| "Choose where to save the export first.".to_string())
}
#[tauri::command]
async fn video_export_target(app: AppHandle, window: tauri::Window, ext: String) -> Result<Option<String>, String> { blocking(move || video_export_target_now(app, window, ext)).await }
fn video_export_target_now(app: AppHandle, window: tauri::Window, ext: String) -> Result<Option<String>, String> {
    if !video::EXPORT_TYPES.contains(&ext.as_str()) { return Err(format!("Still can’t export .{ext} files.")); }
    let (item, source) = video_source(&app, &window)?;
    let folder = export_folder(&app);
    let suggested = unique_path(&folder, &video::export_name(&item.title, &ext), &ext).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let Some(chosen) = app.dialog().file().set_directory(folder).set_file_name(suggested).add_filter(ext.to_uppercase(), &[ext.as_str()]).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let target = video::export_path(chosen, &ext);
    if video::is_same_file(&target, &source) { return Err("That’s the original recording. Choose another name so it’s kept.".into()); }
    st(&app).session.lock().unwrap().export_targets.insert(window.label().to_string(), target.clone());
    Ok(Some(target.to_string_lossy().to_string()))
}
#[tauri::command]
async fn video_export_save(app: AppHandle, window: tauri::Window, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("Expected the exported file".into()) };
    let target = take_export_target(&app, &window)?;
    let part = export_part_file(&window);
    // Sent in pieces (video_export_part) then finished with an empty call: Windows reads each message on the thread
    // every window shares, so one message the size of the whole video froze the app for seconds.
    if bytes.is_empty() && part.exists() {
        return blocking(move || { let done = video::place(&part, &target); let _ = std::fs::remove_file(&part); done.map(|_| target.to_string_lossy().to_string()) }).await;
    }
    video::save_bytes(&private_temp(), bytes, &target)?;
    Ok(target.to_string_lossy().to_string())
}
fn export_part_file(window: &tauri::Window) -> PathBuf { export_part_path(window.label()) }
fn export_part_path(label: &str) -> PathBuf { private_temp().join(format!("still-export-{}-{label}.part", std::process::id())) }
/// One piece of an export on its way to disk; the first piece starts the file again.
#[tauri::command]
async fn video_export_part(window: tauri::Window, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    use std::io::Write;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("Expected part of the exported file".into()) };
    let first = request.headers().get("x-first").map(|v| v.as_bytes() == b"1").unwrap_or(false);
    let file = export_part_file(&window);
    // A piece that can't be written ends the export, so what came before it goes too: it would only take up room on
    // a disk that's most likely full.
    let written = std::fs::OpenOptions::new().create(true).write(true).append(!first).truncate(first).open(&file).and_then(|mut out| out.write_all(bytes));
    written.map_err(|e| { let _ = std::fs::remove_file(&file); format!("Couldn’t write the export: {e}") })
}
/// Transcribe Recording: one piece of the recording's sound (a mono WAV, `x-length` seconds long) written down by the
/// AI service chosen in Settings → AI, with timings in seconds from the start of the piece.
#[tauri::command]
async fn video_transcribe(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<Vec<transcribe::Segment>, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("Expected the recording’s sound".into()) };
    let length = request.headers().get("x-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    transcribe::transcribe(&ai_provider(&app), &ai_key(&app, "openai"), &ai_key(&app, "gemini"), bytes.clone(), length).await
}
/// A picture made in the video editor (a frame, or a storyboard of frames): added to History, copied, and opened in
/// the image editor when asked.
#[tauri::command]
async fn video_image_save(app: AppHandle, data_url: String, title: String, open: bool) -> Result<String, String> { blocking(move || video_image_save_now(app, data_url, title, open)).await }
fn video_image_save_now(app: AppHandle, data_url: String, title: String, open: bool) -> Result<String, String> { video_image_save_bytes(app, capture::data_url_bytes(&data_url).ok_or("Bad image")?, title, open) }
fn video_image_save_bytes(app: AppHandle, bytes: Vec<u8>, title: String, open: bool) -> Result<String, String> {
    let image = capture::decode(&bytes).ok_or("Bad image")?;
    let (w, h) = image.dimensions();
    let title = title.trim().chars().take(120).collect::<String>();
    let bytes = capture::png(&image);
    let item = st(&app).library.lock().unwrap().add(&bytes, "screenshot", "png", if title.is_empty() { None } else { Some(title) }, w, h)?;
    let _ = copy_image(&app, &image);
    broadcast(&app, "library:changed", Value::Null);
    if open { let (a, id) = (app.clone(), item.id.clone()); let _ = app.run_on_main_thread(move || open_editor(&a, Some(&id), false)); }
    Ok(item.id)
}
/// Background music for a recording: the chosen file is copied in beside it (as music.<ext>), so the editor and
/// later exports keep finding it even if the original moves.
#[tauri::command]
async fn video_music_choose(app: AppHandle, window: tauri::Window) -> Result<Option<Value>, String> { blocking(move || video_music_choose_now(app, window)).await }
fn video_music_choose_now(app: AppHandle, window: tauri::Window) -> Result<Option<Value>, String> {
    let (_, source) = video_source(&app, &window)?;
    let Some(picked) = app.dialog().file().add_filter("Music", &["mp3", "m4a", "aac", "wav", "ogg", "oga", "opus", "flac", "webm"]).blocking_pick_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let ext = picked.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or_else(|| "mp3".into());
    let folder = source.parent().ok_or("This recording has no folder.")?;
    let target = folder.join(format!("music.{ext}"));
    // The copy already beside the recording stays as it is (copying a file onto itself empties it). Anything else
    // is copied under a temporary name and renamed into place, so a failed copy never empties the music there.
    if !(target.exists() && video::is_same_file(&picked, &target)) {
        let temp = folder.join(format!("music-{}.part", std::process::id()));
        std::fs::copy(&picked, &temp).and_then(|_| std::fs::rename(&temp, &target)).map_err(|e| { let _ = std::fs::remove_file(&temp); format!("Couldn’t copy the music: {e}") })?;
    }
    let name = picked.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Music".into());
    Ok(Some(json!({ "name": name, "path": target.to_string_lossy() })))
}
/// The video editor's settings for a recording (trim points, background), kept beside it so they come back.
#[tauri::command]
async fn video_project_save(app: AppHandle, window: tauri::Window, project: Value) -> Result<(), String> {
    let (item, _) = video_source(&app, &window)?;
    st(&app).library.lock().unwrap().save_project(&item.id, &project)
}
#[tauri::command]
async fn video_export_copy(app: AppHandle, window: tauri::Window) -> Result<String, String> {
    let (_, source) = video_source(&app, &window)?;
    let target = take_export_target(&app, &window)?;
    video::save_copy(&private_temp(), &source, &target)?;
    Ok(target.to_string_lossy().to_string())
}

/// A small file only your account can read, from the moment it exists (API keys, the Claude connector's details).
fn write_private(file: &Path, token: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() { let _ = std::fs::create_dir_all(dir); }
    let mut options = std::fs::OpenOptions::new(); options.write(true).create(true).truncate(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
    use std::io::Write;
    options.open(file).and_then(|mut f| f.write_all(token.as_bytes())).map_err(|e| e.to_string())?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)); }
    Ok(())
}

#[tauri::command]
async fn update_status(app: AppHandle) -> Value { st(&app).session.lock().unwrap().update.clone() }
#[tauri::command]
async fn update_check(app: AppHandle) { check_update(&app, true); }
#[tauri::command]
async fn update_install(app: AppHandle) { install_update(&app); }

// ---- Self-test (run by CI on real Windows / Linux machines) -------------------------------------

fn self_test(app: AppHandle, dir: PathBuf) {
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let mut results = serde_json::Map::new();
        let mut log = |k: &str, v: Value| { println!("[self-test] {k}: {v}"); results.insert(k.into(), v); };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let snap = |name: &str| { if let Ok(g) = capture::grab_all() { let _ = std::fs::write(dir.join(format!("{name}.png")), capture::png(&g[0].image)); } };
        let count = || st(&app).library.lock().unwrap().items.len();
        let has_image = || app.clipboard().read_image().map(|i| i.width() > 0).unwrap_or(false);
        let before = count();
        capture_fullscreen(&app);
        wait(2500);
        log("fullscreenAdded", json!(count() == before + 1));
        let preview = st(&app).session.lock().unwrap().previews.first().cloned();
        let preview_win = preview.as_ref().and_then(|(l, _)| app.get_webview_window(l));
        log("previewCreated", json!(preview.is_some()));
        log("previewVisible", json!(preview_win.as_ref().map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false)));
        log("afterCaptureCopy", json!(has_image()));
        snap("1-after-capture");
        let _ = app.clipboard().clear();
        if let Some(w) = &preview_win { let _ = w.eval("document.querySelector('#copy').click()"); }
        wait(1500);
        log("quickAccessCopy", json!(has_image()));
        // Open windows from a page, the way buttons do (this path used to crash on Windows).
        let a = app.clone();
        let _ = app.run_on_main_thread(move || open_settings(&a, Some("About")));
        wait(2500);
        if let Some(w) = app.get_webview_window("settings") { let _ = w.eval("still.send('open:history')"); }
        wait(3000);
        log("historyFromSettings", json!(app.get_webview_window("history").map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false)));
        snap("1b-history");
        let shot = st(&app).library.lock().unwrap().items.first().cloned();
        if let (Some(item), Some(w)) = (shot.as_ref(), app.get_webview_window("history")) {
            let _ = w.eval(&format!("still.invoke('library:open', '{}')", item.id));
            wait(3500);
            log("editorFromHistory", json!(app.get_webview_window(&format!("editor-{}", item.id)).is_some()));
            if let Some(e) = app.get_webview_window(&format!("editor-{}", item.id)) { let _ = e.close(); }
        }
        let asked = std::time::Instant::now();
        start_selection(&app, "screenshot", 0, false);
        while asked.elapsed().as_secs() < 10 && !st(&app).session.lock().unwrap().shown { wait(5); }
        log("overlayMs", json!(asked.elapsed().as_millis() as u64));
        wait(3000);
        log("overlaySaidReady", json!(SHOWN_ANYWAY.load(std::sync::atomic::Ordering::SeqCst) == 0));
        let overlays = st(&app).session.lock().unwrap().overlays.clone();
        log("overlayWindows", json!(overlays.len()));
        log("overlayPreWarmed", json!(overlays.iter().any(|l| l.starts_with("overlay-warm-"))));
        log("windowList", json!(capture::list_windows(1.0).len()));
        snap("2-overlay");
        let display = st(&app).session.lock().unwrap().grabs.first().map(|g| g.id).unwrap_or(0);
        finish_selection(&app, json!({ "displayId": display, "purpose": "screenshot", "px": { "x": 50, "y": 50, "w": 300, "h": 200 }, "rect": Value::Null }));
        wait(2500);
        let first = st(&app).library.lock().unwrap().items.first().cloned();
        log("areaSize", json!(first.as_ref().map(|i| format!("{}x{}", i.width, i.height))));
        snap("3-after-area");
        let before = count();
        previous::capture_again(&app);
        wait(2000);
        log("previousAreaAdded", json!(count() == before + 1));
        log("previousAreaSize", json!(st(&app).library.lock().unwrap().items.first().map(|i| format!("{}x{}", i.width, i.height))));
        let before = count();
        start_selection(&app, "scroll", 0, false);
        wait(3000);
        let display = st(&app).session.lock().unwrap().grabs.first().map(|g| g.id).unwrap_or(0);
        finish_selection(&app, json!({ "displayId": display, "purpose": "scroll", "px": { "x": 50, "y": 50, "w": 300, "h": 200 }, "rect": Value::Null }));
        wait(2500);
        log("scrollControls", json!(app.get_webview_window("scroll").is_some()));
        snap("3b-scrolling");
        scroll::stop(&app, true);
        wait(2500);
        log("scrollAdded", json!(count() == before + 1));
        st(&app).settings.lock().unwrap().update(&json!({ "hideDesktopIcons": true }));
        let hidden = desktop::hide(&app);
        log("desktopIconsHidden", json!(hidden.is_some()));
        snap("3c-icons-hidden");
        drop(hidden);
        st(&app).settings.lock().unwrap().update(&json!({ "hideDesktopIcons": false }));
        if let Some(item) = first {
            let label = format!("editor-{}", item.id);
            let a = app.clone(); let id = item.id.clone();
            let _ = app.run_on_main_thread(move || open_editor(&a, Some(&id), false));
            wait(4000);
            let _ = app.clipboard().clear();
            if let Some(w) = app.get_webview_window(&label) { let _ = w.eval("document.querySelector('#copy').click()"); }
            wait(2000);
            log("editorCopy", json!(has_image()));
            snap("4-editor");
        }
        // Recording extras: they open and listen, a missing camera closes only the bubble, and nothing outlives the recording.
        st(&app).settings.lock().unwrap().update(&json!({ "recording": { "clicks": true, "keys": true } }));
        let (area, screen) = (marks::Area { x: 100.0, y: 100.0, w: 400.0, h: 300.0 }, marks::Area { x: 0.0, y: 0.0, w: 1280.0, h: 720.0 });
        { let mut s = st(&app).session.lock().unwrap(); s.recording = Some(Value::Null); s.recorded = Some(Recorded { area, display: screen, scale: 1.0 }); }
        log("globalInput", json!(marks::available()));
        open_marks(&app, Recorded { area, display: screen, scale: 1.0 });
        open_camera(&app, Recorded { area, display: screen, scale: 1.0 });
        start_listening(&app);
        wait(1000);
        log("marksWindow", json!(app.get_webview_window("marks").map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false)));
        log("marksListening", json!(st(&app).session.lock().unwrap().listener.is_some()));
        wait(4000);
        log("cameraBubbleOpen", json!(app.get_webview_window("camera").is_some()));
        snap("5-recording-extras");
        end_recording_extras(&app);
        st(&app).session.lock().unwrap().recording = None;
        st(&app).settings.lock().unwrap().update(&json!({ "recording": { "clicks": false, "keys": false } }));
        wait(500);
        log("extrasClosed", json!(app.get_webview_window("marks").is_none() && app.get_webview_window("camera").is_none() && st(&app).session.lock().unwrap().listener.is_none()));
        // Still's own recorder: three seconds of a 400×300 area, finished into a real MP4 (Windows only).
        match record::available() {
            Err(reason) => log("nativeRecorder", json!(reason)),
            Ok(()) => {
                let origin = capture::grab_all().ok().and_then(|g| g.first().map(|g| (g.x + 1, g.y + 1))).unwrap_or((1, 1));
                let path = dir.join("native-recording.mp4");
                let options = record::Options { monitor: origin, crop: (100, 100, 400, 300), fps: 30, quality: "high".into(), cursor: true, system_audio: true, microphone: false, path: path.clone(), hevc: false };
                match record::start(options) {
                    Err(e) => log("nativeRecorder", json!(format!("didn’t start: {e}"))),
                    Ok(recorder) => {
                        log("nativeSoundWarnings", json!(recorder.warnings));
                        wait(3000);
                        match recorder.stop() {
                            Ok(f) => {
                                log("nativeRecorder", json!("recorded"));
                                log("nativeDuration", json!((f.duration * 10.0).round() / 10.0));
                                log("nativeFrames", json!(f.frames));
                                log("nativeHardwareEncoder", json!(f.hardware));
                                log("nativeLitShare", json!((f.lit * 100.0).round() / 100.0));
                                log("nativeAudioTrack", json!(f.audio));
                                log("nativeBytes", json!(std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)));
                            }
                            Err(e) => log("nativeRecorder", json!(format!("didn’t finish: {e}"))),
                        }
                    }
                }
            }
        }
        let _ = app.run_on_main_thread({ let a = app.clone(); move || { let _ = builder(&a, "ocr-probe", "ocr.html", json!({ "probe": "1" })).build(); } });
        for _ in 0..60 { if dir.join("ocr.txt").exists() { break; } wait(1000); }
        log("ocr", json!(std::fs::read_to_string(dir.join("ocr.txt")).unwrap_or_default().trim()));
        let _ = std::fs::write(dir.join("results.json"), serde_json::to_string_pretty(&Value::Object(results)).unwrap_or_default());
        app.exit(0);
    });
}

// ---- Startup ------------------------------------------------------------------------------------

fn run_args(app: &AppHandle, args: &[String]) -> bool {
    if let Some((path, using)) = image_argument(args) {
        // On a thread of its own: reading a large photo on the main one froze every window, the tray and the shortcuts.
        let app = app.clone();
        std::thread::spawn(move || open_image_file(&app, &path, using));
        return true;
    }
    let action = args.iter().find_map(|a| a.strip_prefix("--capture=").map(|s| s.to_string()))
        .or_else(|| if args.iter().any(|a| a == "--capture") { args.iter().find(|a| ACTIONS.iter().any(|(k, _)| k == a)).cloned() } else { None });
    match action { Some(a) if ACTIONS.iter().any(|(k, _)| *k == a) => { run_action_apart(app, &a, false); true } _ => false }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if desktop::watch() { return; }
    // Wayland doesn't let an app place its own windows or keep them above others, and the capture overlays (one over
    // each display) and the recording controls need both. When the desktop runs X11 apps too, Still's windows go that
    // way instead. A backend chosen with GDK_BACKEND is left alone.
    #[cfg(target_os = "linux")] {
        let set = |name: &str| std::env::var(name).map(|v| !v.is_empty()).unwrap_or(false);
        if std::env::var_os("GDK_BACKEND").is_none() && set("WAYLAND_DISPLAY") && set("DISPLAY") { gdk::set_allowed_backends("x11"); }
    }
    tauri::Builder::default()
        .on_window_event(|window, event| if let tauri::WindowEvent::Destroyed = event { window_gone(window.app_handle(), window.label()); })
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| { if !run_args(app, &args) { let app = app.clone(); std::thread::spawn(move || open_settings(&app, None)); } }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            if let Ok(cache) = app.path().app_cache_dir() { init_private_temp(cache); }
            desktop::recover();
            clear_private_temp();
            let handle = app.handle().clone();
            let config = app.path().app_config_dir()?;
            let data = app.path().app_data_dir()?;
            diag::init(data.join("logs"));
            diag::install_panic_hook();
            app.manage(State {
                settings: Mutex::new(Settings::load(config)),
                library: Mutex::new(Library::open(data.join("Library"))),
                session: Mutex::new(Session { update: json!({ "state": "idle" }), ..Default::default() }),
            });
            diag::log_start(&handle);
            apply_name_pattern(&handle);
            apply_history_days(&handle);
            apply_connector(&handle);
            let menu = tray_menu(&handle)?;
            TrayIconBuilder::with_id("still").icon(tray_icon()).tooltip("Still").menu(&menu)
                .show_menu_on_left_click(!cfg!(windows))
                .on_menu_event(|app, e| on_menu(app, e.id().as_ref()))
                .on_tray_icon_event(|tray, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    // While recording, a click stops it, like the Mac's menu bar button.
                    let app = tray.app_handle();
                    let recording = st(app).session.lock().unwrap().recording.is_some();
                    run_action(app, if recording { "record" } else { "area" });
                })
                .build(app)?;
            register_shortcuts(&handle);
            clipboard::start(&handle);
            apply_login_item(&handle);
            std::thread::spawn({ let h = handle.clone(); move || {
                // Captures whose files were moved or deleted while Still was closed leave History now, off the start.
                let (items, paths) = { let lib = st(&h).library.lock().unwrap(); (lib.items.clone(), lib.paths()) };
                let gone = Library::missing(&paths, &items);
                if !gone.is_empty() && st(&h).library.lock().unwrap().forget(&gone) { broadcast(&h, "library:changed", Value::Null); }
                std::thread::sleep(Duration::from_secs(3)); warm_overlays(&h); backfill_thumbs(&h);
            } });
            let args: Vec<String> = std::env::args().collect();
            if let Some(dir) = args.iter().find_map(|a| a.strip_prefix("--self-test=")) {
                let dir = PathBuf::from(dir);
                st(&handle).session.lock().unwrap().selftest = Some(dir.clone());
                std::thread::spawn({ let h = handle.clone(); move || { std::thread::sleep(Duration::from_secs(2)); self_test(h, dir) } });
                return Ok(());
            }
            // "Check for updates automatically" is read each time, so turning it off or on works without a restart.
            {
                let h = handle.clone();
                std::thread::spawn(move || loop { std::thread::sleep(Duration::from_secs(10)); if setting(&h, "autoUpdate").as_bool().unwrap_or(true) { check_update(&h, false); } std::thread::sleep(Duration::from_secs(6 * 3600)); });
            }
            if run_args(&handle, &args) {}
            else if args.iter().any(|a| a == "--editor-demo") { open_editor(&handle, None, false); }
            else if !args.iter().any(|a| a == "--hidden") && !setting(&handle, "welcomed").as_bool().unwrap_or(false) {
                st(&handle).settings.lock().unwrap().update(&json!({ "welcomed": true }));
                open_settings(&handle, None);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings_get, settings_set, settings_reset, settings_choose_folder, shortcuts_pause,
            overlay_done, overlay_cancel, overlay_fullscreen, overlay_timer, countdown_cancel, overlay_purpose, overlay_window_mode, overlay_pointer, overlay_color, overlay_ready, overlay_drawn,
            library_list, library_get, library_rename, library_delete, library_copy, library_save, library_save_as, library_reveal, library_open, library_play, library_combine, library_star, library_similar, library_similar_in_folder, library_folder_match, library_describe, library_send_to_claude, ai_get, recorder_status, recorder_add_media, ai_set_key, connector_info, connector_add_to_claude, library_search_web, library_pin, library_drag,
            editor_save, editor_copy, editor_export, watermark_choose_image, editor_save_file, library_save_for_size, editor_drag, editor_pin, editor_open_image,
            preview_edit, open_settings_cmd, open_history_cmd, open_demo, capture_action, ocr_result,
            recording_prepared, recording_started, recording_listen, recording_finished, camera_failed,
            recording_cancel, recording_error, recording_chunk, recording_reset, recording_save, recording_begin, recording_stop, recording_pause, recording_restart, recording_tick, video_export_target, video_export_save, video_export_part, video_transcribe, editor_save_raw, picture_raw, recording_chunk_raw, video_export_copy, video_project_save, video_music_choose, video_image_save,
            update_status, update_check, update_install,
            scroll::scroll_stop, scroll::scroll_auto,
            diag::report_problem,
            clipboard::clipboard_list, clipboard::clipboard_choose, clipboard::clipboard_remove, clipboard::clipboard_clear
        ])
        .build(tauri::generate_context!())
        .expect("error while building Still")
        .run(|_app, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => if code.is_none() { api.prevent_exit(); },
            tauri::RunEvent::Exit => { clear_private_temp(); clipboard::finish_writing(); }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> { std::iter::once("still").chain(list.iter().copied()).map(String::from).collect() }

    #[test]
    fn image_files_from_the_right_click_menu_and_open_with() {
        assert_eq!(image_argument(&args(&["--open=C:\\Users\\Sam\\My shot.png"])), Some((PathBuf::from("C:\\Users\\Sam\\My shot.png"), ImageUse::Edit)));
        assert_eq!(image_argument(&args(&["--text=/home/sam/scan.jpg"])), Some((PathBuf::from("/home/sam/scan.jpg"), ImageUse::Text)));
        assert_eq!(image_argument(&args(&["--pin=/tmp/a.jpeg"])), Some((PathBuf::from("/tmp/a.jpeg"), ImageUse::Pin)));
        assert_eq!(image_argument(&args(&["/home/sam/Photo.JPG"])), Some((PathBuf::from("/home/sam/Photo.JPG"), ImageUse::Edit)));
        // Capture actions, flags and other files aren't images to open; nor is the program's own path.
        assert_eq!(image_argument(&args(&["--capture=area"])), None);
        assert_eq!(image_argument(&args(&["--hidden", "notes.txt"])), None);
        assert_eq!(image_argument(&["C:\\Still\\shot.png".to_string()]), None);
    }
}

#[cfg(test)]
mod picture_args_tests {
    #[test]
    fn percent_encoded_arguments_come_back_whole() {
        assert_eq!(super::urlencoding_decode("%7B%22name%22%3A%22Caf%C3%A9%20%231%22%7D"), "{\"name\":\"Café #1\"}");
        assert_eq!(super::urlencoding_decode("plain%2"), "plain%2");
    }
}
