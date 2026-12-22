// Tauri refuses any command a window isn't allowed, and the page only hears of it in its own console. A command left out
// once kept the capture overlay from ever saying it was ready, so every capture waited 800 ms and then showed an old
// picture of the screen. So: every command the app handles is declared, and every one a page uses is allowed there.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..'), web = path.join(root, 'web'), read = (...p) => fs.readFileSync(path.join(root, ...p), 'utf8');
const lib = read('src-tauri', 'src', 'lib.rs');
const handler = lib.slice(lib.indexOf('generate_handler![') + 'generate_handler!['.length);
const handled = handler.slice(0, handler.indexOf(']')).split(',').map((s) => s.replace(/\/\/.*$/gm, '').trim().split('::').pop()).filter(Boolean);
const declared = [...read('src-tauri', 'build.rs').matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
const channels = Object.fromEntries([...read('web', 'bridge.js').matchAll(/'([a-zA-Z:]+)': \['([a-z_]+)'/g)].map((m) => [m[1], m[2]]));

test('every command the app handles is declared in build.rs', () => {
  assert.ok(handled.length > 80, 'found the list of commands');
  assert.deepEqual(handled.filter((name) => !declared.includes(name)), []);
});

test('every window is allowed the commands its page uses', () => {
  const capabilities = fs.readdirSync(path.join(root, 'src-tauri', 'capabilities')).map((f) => JSON.parse(read('src-tauri', 'capabilities', f)));
  // Which page each window label shows, from where the app opens it.
  const pages = [...lib.matchAll(/(?:builder|overlay_window)\([^;]*?"([a-z]+)\.html"/g)].map((m) => m[1]);
  assert.ok(pages.includes('overlay') && pages.includes('editor'), 'found the pages');
  const missing = [];
  for (const page of new Set(pages)) {
    const label = { quick: 'quick-', overlay: 'overlay-', editor: 'editor-', video: 'video-', pin: 'pin-', ocr: 'ocr-' }[page] || page;
    const mine = capabilities.filter((c) => c.windows.some((w) => w === '*' || w === label || (w.endsWith('*') && label.startsWith(w.slice(0, -1)))));
    const allowed = new Set(mine.flatMap((c) => c.permissions));
    const html = read('web', `${page}.html`);
    const scripts = [...html.matchAll(/<script src="([^"]+)"/g)].map((m) => m[1]).filter((s) => !s.startsWith('vendor/') && s !== 'bridge.js');
    const code = scripts.map((s) => fs.readFileSync(path.join(web, s), 'utf8')).join('\n');
    const used = new Set([...code.matchAll(/still\.(?:invoke|send)\('([a-zA-Z:]+)'/g)].map((m) => channels[m[1]]).filter(Boolean));
    for (const m of code.matchAll(/still\.raw\('([a-z_]+)'/g)) used.add(m[1]);
    for (const command of used) if (!allowed.has(`allow-${command.replaceAll('_', '-')}`)) missing.push(`${page}: ${command}`);
  }
  assert.deepEqual(missing, []);
});
