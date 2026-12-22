const G = StillGeometry;
// The functional selection colour for window outlines comes from the stylesheet, like --mono does for labels.
const SELECTION = getComputedStyle(document.documentElement).getPropertyValue('--selection').trim() || '#0a84ff';
const selectionAlpha = (alpha) => { const hex = SELECTION.replace('#', ''); const n = parseInt(hex.length === 3 ? hex.replace(/./g, '$&$&') : hex, 16); return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${alpha})`; };
const canvas = $('#canvas'), ctx = canvas.getContext('2d');
// The frozen screen, joined from the strips Still sends (they encode side by side, so the overlay opens sooner). It is
// on the page behind the drawing canvas and painted once; each frame only draws the shade, crosshair and magnifier
// over it, instead of copying the whole screen again on every move of the pointer.
const image = document.createElement('canvas');
image.id = 'frozen'; image.setAttribute('aria-hidden', 'true');
canvas.before(image);
// Its pixels, read back once, for the colour under the crosshair and for finding a window's parts. Reading a pixel
// from the picture itself on every move made the browser copy the whole screen back from the graphics card each
// time, which on a large display could stall the graphics card, and with it the pointer and the whole screen.
// They're read in a worker (pixel-worker.js); until they arrive there's simply no colour yet. If the worker can't
// do it, they're read here once, when first needed.
let pixels = null, pixelsFailed = false;
function pixelData() {
  if (!pixels && pixelsFailed && image.width > 0) { try { pixels = image.getContext('2d').getImageData(0, 0, image.width, image.height); } catch { pixels = null; } }
  return pixels;
}
function readPixels(parts, width, height) {
  let worker;
  try { worker = new Worker('pixel-worker.js'); } catch { pixelsFailed = true; return; }
  worker.onmessage = ({ data }) => {
    worker.terminate();
    if (data.ok) { pixels = { width: data.width, height: data.height, data: new Uint8ClampedArray(data.buffer) }; refreshPixels(); }
    else pixelsFailed = true;
  };
  worker.onerror = () => { worker.terminate(); pixelsFailed = true; };
  worker.postMessage({ width, height, parts: parts.map((part) => ({ url: still.fileUrl(part.path), y: part.y || 0 })) });
}
// Windows whose parts were looked for before the pixels came are looked at again, and the colour shown.
function refreshPixels() { for (const win of config?.windows || []) if (win.picturedParts && !(win.parts && win.parts.length)) { win.picturedParts = false; win.parts = null; } if (config) draw(); }
function loadPicture(data) {
  const parts = pictureParts(data);
  if (!parts.length) return Promise.reject(new Error('The picture of the screen is missing.'));
  image.width = data.imageWidth; image.height = data.imageHeight;
  const paint = image.getContext('2d');
  return Promise.all(parts.map(async (part) => {
    const open = () => { const img = new Image(); img.crossOrigin = 'anonymous'; img.src = still.fileUrl(part.path); return img; }; // crossOrigin, so the colour under the crosshair can be read from it.
    let img = open();
    // Decoded off the page's main thread, all strips at once. One that fails is asked for once more before giving up.
    try { await img.decode(); } catch { img = open(); await img.decode(); }
    paint.drawImage(img, 0, part.y);
  }));
}
const pictureParts = (data) => data.imageParts || [{ path: data.imagePath, y: 0 }];
// If the graphics driver restarts, a canvas comes back empty: the frozen screen is painted again rather than left black.
for (const surface of [image, canvas]) surface.addEventListener('contextrestored', () => { if (config) loadPicture(config).then(() => { resize(); draw(); }, () => {}); });
// The colour under the crosshair, from the pixels read once.
function colourAt(p) {
  const data = pixelData();
  if (!data) return null; // A picture the page may not read: no colour, nothing else lost.
  const x = Math.floor(p.x * pixelScale), y = Math.floor(p.y * pixelScale);
  if (x < 0 || y < 0 || x >= data.width || y >= data.height) return null;
  const i = (y * data.width + x) * 4;
  return G.hexColor(data.data[i], data.data[i + 1], data.data[i + 2]);
}
let config = null, region = null, anchor = null, pointer = { x: -100, y: -100 }, hovered = null;
// partDepth: how far the wheel has gone into the hovered window's parts (0 = the whole window).
// When the system lists no parts for a window (Linux, and Windows apps without child windows), they're found from
// the frozen picture: the full-width lines below a title bar or toolbar. Worked out once per window, when first needed.
function partsOf(win) {
  if (!win || (win.parts && win.parts.length) || win.picturedParts) return win;
  win.picturedParts = true;
  try {
    const r = G.intersect(win, bounds());
    const px = { x: Math.round(r.x * pixelScale), y: Math.round(r.y * pixelScale), w: Math.round(r.w * pixelScale), h: Math.round(r.h * pixelScale) };
    if (px.w < 120 || px.h < 120) return win;
    const all = pixelData();
    if (!all) { win.parts = []; return win; } // Looked at again once the pixels arrive (refreshPixels).
    const data = all.data, stride = all.width;
    const lum = (x, y) => { const i = ((y + px.y) * stride + x + px.x) * 4; return data[i] * 0.299 + data[i + 1] * 0.587 + data[i + 2] * 0.114; };
    win.parts = G.bandParts(lum, px.w, px.h).map((p) => ({ x: r.x + p.x / pixelScale, y: r.y + p.y / pixelScale, w: p.w / pixelScale, h: p.h / pixelScale }));
  } catch { win.parts = []; }
  return win;
}
let partDepth = 0, lastPartStep = -1000;
let windowMode = false, spaceHeld = false, purpose = 'screenshot', aspect = 0, fixed = null;
// Timer: choose what to capture first; it's taken after the countdown (see overlay:timer).
let timerDelay = 0;
// The magnifier's zoom steps; the scroll wheel moves between them and the choice is remembered.
const ZOOMS = G.MAGNIFIER_ZOOMS;
let magnifierZoom = (() => { try { const z = Number(localStorage.getItem('stillMagnifierZoom')); return ZOOMS.includes(z) ? z : 8; } catch { return 8; } })();
function stepMagnifier(direction) {
  const next = ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, ZOOMS.indexOf(magnifierZoom) + direction))];
  if (next === magnifierZoom) return;
  magnifierZoom = next;
  try { localStorage.setItem('stillMagnifierZoom', String(next)); } catch { /* the zoom still applies for this capture */ }
}
const bounds = () => ({ x: 0, y: 0, w: config.width, h: config.height });

// The frozen screen and window frames arrive in physical pixels; the page works in CSS pixels.
let pixelScale = 1;
function init(data) {
  if (data.warm) still.send('overlay:ready');
  config = { ...data, rawWindows: data.windows || [], width: innerWidth, height: innerHeight };
  scaleWindows();
  purpose = data.purpose; timerDelay = 0; // A page waiting for its turn may have heard of an earlier capture's timer.
  if (data.primary) document.body.classList.add('primary');
  if (data.last) region = data.last;
  $('.mode[data-mode="scroll"]').hidden = !data.canScroll;
  // The window stays hidden until the frozen screen is on it, so it never flashes black or shows a half-drawn page.
  // Two frames when it's getting any; otherwise a timer makes sure it is shown anyway.
  let told = false;
  // The pixels are read back once, just after the window is up, so neither opening it nor the first move of the pointer waits for it.
  const tell = () => { if (!told) { told = true; still.send('overlay:drawn'); readPixels(pictureParts(data), data.imageWidth, data.imageHeight); } };
  // A page that is hidden gets no frames and its timers are held back, so there's nothing to wait for: it says so at once.
  const shown = () => { if (document.hidden) return tell(); requestAnimationFrame(() => requestAnimationFrame(tell)); setTimeout(tell, 120); };
  loadPicture(data).then(() => { resize(); setWindowMode(data.windowMode); updateBar(); draw(); shown(); },
    // Without the frozen screen this would be a black window over everything with nothing to select, so the capture ends, saying why.
    () => cancel('Still couldn’t load the picture of your screen. Try again.'));
  refreshIcons();
  window.focus();
}
// Window frames stay in physical pixels in config.rawWindows and are re-scaled whenever the page's size
// or the display scaling changes, so hover outlines keep lining up with the real windows.
function scaleWindows() {
  pixelScale = config.imageWidth / innerWidth;
  const css = (r) => ({ x: r.x / pixelScale, y: r.y / pixelScale, w: r.w / pixelScale, h: r.h / pixelScale });
  config.windows = (config.rawWindows || []).map((w) => ({ ...w, ...css(w), parts: (w.parts || []).map(css) }));
  // Where the pointer was when the screen was taken, until the mouse says otherwise: a window that has just appeared
  // hears nothing from a mouse that hasn't moved, and window selection needs to know where to draw its pointer.
  if (config.pointer) pointer = { x: config.pointer.x / pixelScale, y: config.pointer.y / pixelScale };
}
addEventListener('resize', () => { if (config) { config.width = innerWidth; config.height = innerHeight; scaleWindows(); } });
// A pre-warmed page waits hidden until a capture hands it its screen; the app falls back to a fresh page if it doesn't answer.
if (window.__STILL_PARAMS__.init) init(window.__STILL_PARAMS__.init);
else { refreshIcons(); still.on('overlay:init', init, () => still.send('overlay:ready')); }
still.on('overlay:purpose', (next) => { purpose = next; if (!StillCaptureInput.allowsWindowSelection(next)) setWindowMode(false, true); updateBar(); });
still.on('overlay:windowMode', (on) => { if (on !== windowMode) setWindowMode(on, true); });
// The timer can be set from any display's bar, so every overlay shows it, and an area already waiting on this display
// goes straight to the countdown.
still.on('overlay:timer', (delay) => {
  timerDelay = delay || 0; updateBar();
  if (timerDelay && adjusting && region && region.w > 2 && region.h > 2) finish(region);
  else if (timerDelay && here) toast(`Choose what to capture. It’s taken ${timerDelay} seconds later.`);
});
still.on('overlay:clear', () => { here = false; if (config) config.pointer = null; if (!anchor) { pointer = { x: -100, y: -100 }; hovered = null; draw(); } });

function resize() {
  const dpr = devicePixelRatio || 1;
  canvas.width = Math.round(innerWidth * dpr); canvas.height = Math.round(innerHeight * dpr);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}
addEventListener('resize', () => { if (config) { resize(); draw(); } });

function setWindowMode(on, fromOthers = false) {
  if (!config) return;
  if (on && (!config.canSelectWindows || !StillCaptureInput.allowsWindowSelection(purpose))) {
    if (on && !fromOthers) toastWindowUnavailable();
    on = false;
  }
  windowMode = on; anchor = null; partDepth = 0; if (on) stopAdjusting();
  document.body.classList.toggle('window-mode', on);
  hovered = on ? partsOf(G.windowAt(config.windows, pointer)) : null;
  if (!fromOthers) still.send('overlay:windowMode', on);
  updateBar(); draw();
}
function toastWindowUnavailable() {
  if (!StillCaptureInput.allowsWindowSelection(purpose)) toast('Choose Screenshot or Record to select a window');
  else toast(config.wayland ? 'Window selection needs an X11 session. Drag an area instead.' : 'No windows to select');
}

function setPurpose(next) { purpose = next; still.send('overlay:purpose', next); }

function updateBar() {
  $$('.mode[data-mode]').forEach((b) => {
    const m = b.dataset.mode;
    b.classList.toggle('active', (m === 'area' && purpose === 'screenshot' && !windowMode) || (m === 'window' && windowMode) || (m === 'text' && purpose === 'text') || (m === 'scroll' && purpose === 'scroll') || (m === 'record' && purpose === 'record') || (m === 'timer' && timerDelay > 0));
  });
  const timer = $('.mode[data-mode="timer"]');
  if (timer) { const words = [...timer.childNodes].find((n) => n.nodeType === 3 && n.textContent.trim()); if (words) words.textContent = timerDelay ? `Timer ${timerDelay} s` : 'Timer'; }
  if (region && region.w > 0) { $('#width').value = Math.round(region.w); $('#height').value = Math.round(region.h); }
}

// ---- Drawing -------------------------------------------------------------------------------

// Read once: looking up a style on every frame makes the browser work out the page's styles again.
const MONO = getComputedStyle(document.documentElement).getPropertyValue('--mono');
function label(text, x, y, avoid) {
  ctx.font = `500 12px ${MONO}`;
  const w = ctx.measureText(text).width;
  let px = Math.min(innerWidth - w - 16, Math.max(10, x + 18)), py = Math.min(innerHeight - 30, Math.max(10, y + 18));
  // Kept clear of the magnifier (and the colour chip under it): next to the pointer on the other side, if it would cover it.
  if (avoid && px - 7 < avoid.x + avoid.w && px + w + 7 > avoid.x && py - 5 < avoid.y + avoid.h && py + 19 > avoid.y) {
    py = avoid.y > y ? Math.max(10, y - 42) : Math.min(innerHeight - 30, y + 30);
    px = Math.min(innerWidth - w - 16, Math.max(10, x - w / 2));
  }
  ctx.fillStyle = 'rgba(0,0,0,.72)'; roundRect(px - 7, py - 5, w + 14, 24, 6); ctx.fill();
  ctx.fillStyle = '#fff'; ctx.textBaseline = 'top'; ctx.fillText(text, px, py + 1);
}
function roundRect(x, y, w, h, r) { ctx.beginPath(); ctx.roundRect(x, y, w, h, r); }

function draw() {
  if (!config) return;
  ctx.clearRect(0, 0, innerWidth, innerHeight);
  if (windowMode) return drawWindowMode();
  ctx.fillStyle = 'rgba(0,0,0,.28)';
  ctx.beginPath(); ctx.rect(0, 0, innerWidth, innerHeight);
  if (region && region.w > 0) ctx.rect(region.x + region.w, region.y, -region.w, region.h);
  ctx.fill('evenodd');
  if (region && region.w > 0) {
    ctx.strokeStyle = 'rgba(255,255,255,.92)'; ctx.lineWidth = 1; ctx.strokeRect(region.x + 0.5, region.y + 0.5, region.w - 1, region.h - 1);
  }
  if (config.crosshair !== 'disabled' && pointer.x >= 0 && !adjusting) {
    ctx.strokeStyle = 'rgba(255,255,255,.85)'; ctx.lineWidth = 0.6; ctx.beginPath();
    if (config.crosshair === 'full') { ctx.moveTo(pointer.x, 0); ctx.lineTo(pointer.x, innerHeight); ctx.moveTo(0, pointer.y); ctx.lineTo(innerWidth, pointer.y); }
    else { ctx.moveTo(pointer.x - 20, pointer.y); ctx.lineTo(pointer.x + 20, pointer.y); ctx.moveTo(pointer.x, pointer.y - 20); ctx.lineTo(pointer.x, pointer.y + 20); }
    ctx.stroke();
  }
  if (pointer.x < 0) return;
  const hint = purpose === 'record' ? 'Drag to record · hold Space for a window' : purpose === 'scroll' ? 'Drag over the area you will scroll' : purpose === 'text' ? 'Drag over the text to copy' : 'Drag to select · hold Space for a window';
  const lens = config.magnifier && !anchor && !adjusting ? drawMagnifier() : null;
  const size = region && region.w > 0 ? `${Math.round(region.w)} × ${Math.round(region.h)}` : '';
  placeCaptureButton();
  const button = adjusting && !$('#selCapture').hidden ? $('#selCapture').getBoundingClientRect() : null;
  label(adjusting ? `${size}  ·  drag to move or resize  ·  Enter to capture` : size ? `${size}${anchor && !moving ? '  ·  hold Space to move' : ''}` : hint, pointer.x, pointer.y, lens || (button && { x: button.left - 8, y: button.top - 8, w: button.width + 16, h: button.height + 16 }));
}

// Draws the magnifier and returns the area it covers, colour chip included.
function drawMagnifier() {
  // The box grows as the wheel zooms in, and moves to whichever side of the pointer has room.
  const scale = pixelScale, zoom = magnifierZoom, size = G.magnifierSize(zoom);
  const sx = pointer.x * scale - size / zoom / 2, sy = pointer.y * scale - size / zoom / 2;
  const { x, y } = G.magnifierPlace(pointer, size, { w: innerWidth, h: innerHeight });
  ctx.save(); roundRect(x, y, size, size, 10); ctx.clip(); ctx.imageSmoothingEnabled = false;
  ctx.drawImage(image, sx, sy, size / zoom, size / zoom, x, y, size, size);
  ctx.strokeStyle = 'rgba(255,255,255,.55)'; ctx.lineWidth = 1;
  ctx.strokeRect(x + size / 2 - zoom / 2, y + size / 2 - zoom / 2, zoom, zoom);
  // The current zoom, so a scroll of the wheel has visible feedback.
  ctx.font = `500 10px ${MONO}`; ctx.textBaseline = 'bottom'; ctx.textAlign = 'right';
  const tag = `${zoom}×`, tw = ctx.measureText(tag).width;
  ctx.fillStyle = 'rgba(0,0,0,.6)'; roundRect(x + size - tw - 12, y + size - 18, tw + 8, 14, 4); ctx.fill();
  ctx.fillStyle = '#fff'; ctx.fillText(tag, x + size - 8, y + size - 5); ctx.textAlign = 'left';
  ctx.restore();
  ctx.strokeStyle = '#fff'; ctx.lineWidth = 1.5; roundRect(x, y, size, size, 10); ctx.stroke();
  // The colour under the crosshair, ready to copy with C.
  const hex = colourAt(pointer);
  if (!hex) return { x, y, w: size, h: size };
  ctx.font = `500 10px ${MONO}`; ctx.textBaseline = 'middle';
  const text = `${hex}  C`, width = ctx.measureText(text).width + 26, top = y + size + 6;
  ctx.fillStyle = 'rgba(0,0,0,.72)'; roundRect(x, top, width, 18, 5); ctx.fill();
  ctx.fillStyle = hex; ctx.fillRect(x + 5, top + 4, 10, 10); ctx.strokeStyle = 'rgba(255,255,255,.7)'; ctx.lineWidth = 1; ctx.strokeRect(x + 5.5, top + 4.5, 9, 9);
  ctx.fillStyle = '#fff'; ctx.fillText(text, x + 20, top + 9.5);
  return { x, y, w: Math.max(size, width), h: size + 24 };
}

function drawWindowMode() {
  ctx.fillStyle = 'rgba(0,0,0,.12)'; ctx.fillRect(0, 0, innerWidth, innerHeight);
  const part = G.windowPartAt(hovered, pointer, partDepth);
  if (part.rect) {
    const r = G.intersect(part.rect, bounds());
    ctx.fillStyle = selectionAlpha(0.32); ctx.fillRect(r.x, r.y, r.w, r.h);
    ctx.strokeStyle = selectionAlpha(0.85); ctx.lineWidth = 1; ctx.strokeRect(r.x + 0.5, r.y + 0.5, r.w - 1, r.h - 1);
  }
  const text = !hovered ? 'Hold Space and move over a window'
    : part.depth > 0 ? `Click to capture this part · scroll ${part.depth < part.deepest ? 'for a smaller part, or ' : ''}up for the whole window`
    : part.deepest > 0 ? 'Click to capture window · scroll down for the page inside' : 'Click to capture window';
  if (pointer.x >= 0) label(text, pointer.x + 6, pointer.y + 6);
}

// ---- Interaction ---------------------------------------------------------------------------

const point = (e) => ({ x: e.clientX, y: e.clientY });
// The Still mark on the bar is its handle: drag it to move the bar out of the way. It stays on screen, and every new
// capture opens a fresh overlay with the bar back in its usual place.
$('#barHandle').addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  e.preventDefault(); e.stopPropagation();
  const bar = $('#bar'), box = bar.getBoundingClientRect(), dx = e.clientX - box.left, dy = e.clientY - box.top;
  const handle = e.currentTarget; handle.setPointerCapture(e.pointerId); document.body.classList.add('moving-bar');
  const move = (m) => {
    const x = Math.max(0, Math.min(innerWidth - box.width, m.clientX - dx)), y = Math.max(0, Math.min(innerHeight - box.height, m.clientY - dy));
    Object.assign(bar.style, { left: `${x}px`, top: `${y}px`, bottom: 'auto', transform: 'none' });
  };
  const end = () => { handle.removeEventListener('pointermove', move); handle.removeEventListener('pointerup', end); handle.removeEventListener('pointercancel', end); document.body.classList.remove('moving-bar'); };
  handle.addEventListener('pointermove', move); handle.addEventListener('pointerup', end); handle.addEventListener('pointercancel', end);
});
const onBar = (e) => $('#bar').contains(e.target) || e.target.closest('.menu') || e.target.closest('#selCapture');

// Adjusting the area before it's captured, as the Mac's own tool does: once the drag is let go, the box stays. Inside
// it the pointer is a hand that moves it, its edges and corners resize it, and Capture (or Enter, or a double-click
// inside) takes it. Settings can turn this off, for a capture the moment the mouse is let go.
let adjusting = false, grab = null;
const adjusts = () => !config || config.adjust !== false;
const CURSORS = { inside: 'grab', n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize', nw: 'nwse-resize', se: 'nwse-resize', ne: 'nesw-resize', sw: 'nesw-resize' };
function setCursor(handle, held) { document.body.style.cursor = handle ? (held && handle === 'inside' ? 'grabbing' : CURSORS[handle]) : ''; }
function stopAdjusting() { adjusting = false; grab = null; setCursor(null); $('#selCapture').hidden = true; }
// The Capture button sits under the box, or above it, or inside its bottom edge when there's no room.
function placeCaptureButton() {
  const b = $('#selCapture');
  if (!adjusting || grab || !region || region.w <= 0) { b.hidden = true; return; }
  b.hidden = false;
  const w = b.offsetWidth || 120, h = b.offsetHeight || 32;
  let top = region.y + region.h + 10;
  if (top + h > innerHeight - 8) top = region.y - h - 10;
  if (top < 8) top = region.y + region.h - h - 10;
  b.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, region.x + region.w / 2 - w / 2))}px`; b.style.top = `${top}px`;
}
$('#selCapture').addEventListener('click', (e) => { e.stopPropagation(); if (region && region.w > 2) finish(region); });

// A mouse can report a thousand moves a second. The page keeps only the latest and draws once per screen refresh,
// and tells the other screens just once when the pointer arrives here, so the pointer never waits on the overlay.
let here = false, frame = 0, backup = 0, square = false;
// What's selected follows the pointer at once, on every move; only the drawing waits for the next frame. Windows'
// web view can hand a full-screen window few or no frames, so a timer draws if no frame comes within 50 ms.
// Space held mid-drag moves the selection with the pointer, keeping its size; resizing carries on from its new place
// once Space is let go (as in the Mac's own screenshot tool).
let moving = false, moveFrom = null;
function follow() {
  if (!config) return;
  if (grab) {
    const dx = pointer.x - grab.from.x, dy = pointer.y - grab.from.y;
    if (grab.handle === 'inside') { const d = G.moveWithin(grab.start, dx, dy, bounds()); region = { ...grab.start, x: grab.start.x + d.dx, y: grab.start.y + d.dy }; }
    else region = G.resizeRect(grab.start, grab.handle, dx, dy, { bounds: bounds(), aspect: aspect || (square ? 1 : 0) });
    return;
  }
  if (adjusting) { setCursor(G.handleAt(region, pointer)); return; }
  if (anchor && moving && region && region.w > 0) {
    const { dx, dy } = G.moveWithin(region, pointer.x - moveFrom.x, pointer.y - moveFrom.y, bounds());
    region = { ...region, x: region.x + dx, y: region.y + dy }; anchor = { x: anchor.x + dx, y: anchor.y + dy };
    moveFrom = { ...pointer };
    return;
  }
  if (windowMode) { const next = partsOf(G.windowAt(config.windows, pointer)); if (next !== hovered) partDepth = 0; hovered = next; }
  else if (anchor) {
    if (fixed) region = G.intersect({ x: pointer.x, y: pointer.y, w: fixed.w, h: fixed.h }, bounds());
    else region = G.dragRect(anchor, pointer, { aspect, square, bounds: bounds() });
  }
}
function paint() {
  cancelAnimationFrame(frame); clearTimeout(backup); frame = backup = 0;
  if (!config) return;
  if (anchor) updateBar();
  draw();
}
// Over the Capture Bar (or one of its menus) the crosshair and magnifier step aside, as on the Mac where the bar is
// its own window, instead of staying frozen where the pointer left the screen.
function leave() {
  if (anchor || pointer.x < 0) return;
  pointer = { x: -100, y: -100 }; hovered = null; draw();
}
addEventListener('mousemove', (e) => {
  if (config) config.pointer = null; // The mouse now says where the pointer is.
  // The button came up where this page couldn't hear it (another window took the mouse mid-drag): the drag ends here,
  // instead of the area following a pointer that isn't holding it.
  if ((anchor || grab) && !(e.buttons & 1)) return release(e);
  // A drag carries on over the bar: the area keeps following the pointer rather than freezing there.
  if (!anchor && !grab && onBar(e)) return leave();
  pointer = point(e); square = e.shiftKey;
  if (!here) { here = true; still.send('overlay:pointer'); }
  follow();
  if (!frame) { frame = requestAnimationFrame(paint); backup = setTimeout(paint, 50); }
});

addEventListener('mousedown', (e) => {
  if (e.button !== 0 || onBar(e) || !config) return;
  pointer = point(e); config.pointer = null;
  if (windowMode) {
    const next = partsOf(G.windowAt(config.windows, pointer));
    if (next !== hovered) partDepth = 0;
    hovered = next;
    const part = G.windowPartAt(hovered, pointer, partDepth);
    // A part of a window is taken from the frozen screen like an area; the whole window as a window.
    if (part.depth > 0) finish(G.intersect(part.rect, bounds()));
    else if (hovered) finish(G.intersect(hovered, bounds()), hovered.id);
    return;
  }
  if (adjusting && region) {
    if (e.detail >= 2 && G.contains(region, pointer)) return finish(region);
    const handle = G.handleAt(region, pointer);
    if (handle) { grab = { handle, from: { ...pointer }, start: { ...region } }; setCursor(handle, true); draw(); return; }
    stopAdjusting(); // A press outside starts a new area.
  }
  anchor = pointer; region = fixed ? G.intersect({ ...pointer, ...fixed }, bounds()) : null; draw();
});

addEventListener('mouseup', release);
function release(e) {
  if (grab) { pointer = point(e); square = e.shiftKey; follow(); grab = null; setCursor(G.handleAt(region, pointer)); updateBar(); draw(); return; }
  if (!anchor || windowMode) return;
  // Where the button came up is the selection, whether or not a frame was drawn since the last move.
  pointer = point(e); square = e.shiftKey; follow();
  anchor = null; stopMoving();
  if (region && region.w > 2 && region.h > 2) {
    if (!adjusts()) return finish(region);
    adjusting = true; setCursor(G.handleAt(region, pointer)); updateBar(); draw();
  } else draw();
}

document.documentElement.addEventListener('mouseleave', leave);

function stopMoving() { if (moving) { moving = false; moveFrom = null; document.body.classList.remove('moving-selection'); } }
addEventListener('keyup', (e) => { refreshSquare(e); if (e.code === 'Space') { stopMoving(); if (anchor) draw(); } if (e.code === 'Space' && spaceHeld) { spaceHeld = false; setWindowMode(false); } });
// When the overlay loses the keyboard while Space is held (another app or the system takes it), the release never
// arrives here, so it's taken as let go: holding Space to pick a window doesn't get stuck on.
function dropSpace() { stopMoving(); if (spaceHeld) { spaceHeld = false; setWindowMode(false); } }
addEventListener('blur', dropSpace);
document.addEventListener('visibilitychange', () => { if (document.hidden) dropSpace(); });
// Shift squares the area while it's dragged or resized: pressing or letting go of it shows at once, not only on the
// next move of the mouse.
function refreshSquare(e) {
  if (e.key !== 'Shift' || square === e.shiftKey) return;
  square = e.shiftKey;
  if (grab || (anchor && !moving && !fixed)) { follow(); if (anchor) updateBar(); draw(); }
}

addEventListener('contextmenu', (e) => { e.preventDefault(); cancel(); });

// Scrolling up zooms the magnifier in, scrolling down zooms it out.
addEventListener('wheel', (e) => {
  // In window selection, scrolling down goes into the part of the window under the pointer, up back out.
  if (config && windowMode && hovered && e.deltaY && !onBar(e)) {
    e.preventDefault();
    // One step per notch: a trackpad sends dozens of small scroll events, which would race straight to the end.
    if (e.timeStamp - lastPartStep < 160) return;
    lastPartStep = e.timeStamp;
    const part = G.windowPartAt(hovered, pointer, partDepth);
    partDepth = Math.max(0, Math.min(part.deepest, part.depth + (e.deltaY > 0 ? 1 : -1)));
    draw(); return;
  }
  if (!config || !config.magnifier || onBar(e) || anchor || windowMode || !e.deltaY) return;
  e.preventDefault();
  stepMagnifier(e.deltaY < 0 ? 1 : -1);
  draw();
}, { passive: false });

addEventListener('keydown', (e) => {
  const action = StillCaptureInput.keyAction({ key: e.key, code: e.code, editingText: ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName), commandModifier: e.metaKey || e.ctrlKey || e.altKey, purpose });
  if (action === 'cancel') { e.preventDefault(); e.stopImmediatePropagation(); cancel(); return; }
  if (e.target.tagName === 'INPUT') { if (e.key === 'Enter') applyDimensions(); return; }
  refreshSquare(e);
  if (e.code === 'Space' && anchor) { e.preventDefault(); if (!moving) { moving = true; moveFrom = { ...pointer }; document.body.classList.add('moving-selection'); draw(); } return; }
  // Hold Space to pick a window; releasing it returns to area selection.
  if (action === 'window') { e.preventDefault(); if (!e.repeat && !anchor && !windowMode) { spaceHeld = true; setWindowMode(true); } return; }
  if (e.key === 'Enter' && region && region.w > 2) return finish(region);
  const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  if (arrows[e.key] && !windowMode) {
    e.preventDefault();
    if (!region || region.w === 0) { const w = Math.min(640, innerWidth * 0.6), h = Math.min(360, innerHeight * 0.6); region = { x: (innerWidth - w) / 2, y: (innerHeight - h) / 2, w, h }; }
    const step = e.shiftKey ? 10 : 1, [dx, dy] = arrows[e.key];
    region = G.nudge(region, dx * step, dy * step, { resize: e.altKey, bounds: bounds() });
    updateBar(); draw(); return;
  }
  // The letters below are the overlay's own keys only when pressed alone: Ctrl+C, Ctrl+W or Ctrl+F must not copy a
  // colour, switch to window selection or capture the whole screen.
  if (e.ctrlKey || e.metaKey || e.altKey) { updateBar(); return; }
  const key = e.key.toLowerCase();
  if (key === 'a') { setPurpose('screenshot'); setWindowMode(false); }
  else if (key === 'w') { if (!StillCaptureInput.allowsWindowSelection(purpose)) setPurpose('screenshot'); setWindowMode(true); }
  else if (key === 'f') fullscreen();
  else if (key === 'o') { setWindowMode(false); setPurpose('text'); }
  else if (key === 'v') { setWindowMode(false); setPurpose('record'); }
  else if (key === 's' && config.canScroll) { setWindowMode(false); setPurpose('scroll'); }
  else if (key === 't') still.send('overlay:timer', timerDelay ? 0 : 5);
  else if (key === 'c' && pointer.x >= 0) {
    // Copy the colour under the crosshair and keep selecting: grab a few, then capture or press Esc.
    const hex = colourAt(pointer);
    if (hex) still.invoke('overlay:color', hex).then(() => toast(`Copied ${hex}`), (error) => toast(`Couldn’t copy the colour: ${explain(error)}`));
  }
  updateBar();
}, true);

function finish(rect, windowId) {
  if (!StillCaptureInput.allowsWindowSelection(purpose) || !windowId) windowId = undefined;
  const r = G.normalize(rect);
  still.send('overlay:done', { displayId: config.displayId, rect: r, px: { x: r.x * pixelScale, y: r.y * pixelScale, w: r.w * pixelScale, h: r.h * pixelScale }, purpose, windowId: windowId ?? null });
}
function cancel(reason) { still.send('overlay:cancel', reason); }
// The whole display. A plain screenshot is taken straight from the frozen screen; with the timer set, or for text,
// a recording or a scrolling capture, it goes the usual way, so the countdown runs, the text is read or the
// recording starts.
function fullscreen() {
  if (timerDelay > 0 || purpose !== 'screenshot') return finish({ x: 0, y: 0, w: config.width, h: config.height });
  still.send('overlay:fullscreen', config.displayId);
}

function applyDimensions() {
  const w = Number($('#width').value), h = Number($('#height').value);
  if (!(w > 1 && h > 1)) { fixed = null; return; }
  fixed = { w: Math.min(w, innerWidth), h: Math.min(h, innerHeight) };
  region = { x: (innerWidth - fixed.w) / 2, y: (innerHeight - fixed.h) / 2, ...fixed };
  $('#width').blur(); $('#height').blur(); draw();
  toast('Click to place, or press Enter to capture');
}

$('#bar').addEventListener('click', (e) => {
  const button = e.target.closest('[data-mode]'); if (!button) return;
  const mode = button.dataset.mode;
  if (mode === 'area') { setPurpose('screenshot'); setWindowMode(false); }
  else if (mode === 'window') { if (!StillCaptureInput.allowsWindowSelection(purpose)) setPurpose('screenshot'); setWindowMode(!windowMode); }
  else if (mode === 'fullscreen') return fullscreen();
  else if (mode === 'timer') popupMenu(button, [...[3, 5, 10].map((s) => ({ label: `${s} seconds`, icon: 'timer', action: () => still.send('overlay:timer', s) })), ...(timerDelay ? [{ label: 'Off', icon: 'x', action: () => still.send('overlay:timer', 0) }] : [])]);
  else if (mode === 'text') { setWindowMode(false); setPurpose(purpose === 'text' ? 'screenshot' : 'text'); }
  else if (mode === 'record') { setWindowMode(false); setPurpose(purpose === 'record' ? 'screenshot' : 'record'); }
  else if (mode === 'scroll') { setWindowMode(false); setPurpose(purpose === 'scroll' ? 'screenshot' : 'scroll'); }
  updateBar();
});
$('#aspect').addEventListener('click', (e) => popupMenu(e.currentTarget, [['Freeform', 0], ['1:1', 1], ['4:3', 4 / 3], ['16:9', 16 / 9], ['9:16', 9 / 16]].map(([label, value]) => ({ label, action: () => { aspect = value; fixed = null; } }))));
