"""Makes the README's pictures in assets/readme: the hero, the short animation, the download buttons and the feature tiles.

    python scripts/readme_artwork.py            everything
    python scripts/readme_artwork.py tiles      only what's named: ui, hero, buttons, tiles, motion

The app in the pictures is the real one: its own pages (Desktop/web) are opened with made-up captures and photographed,
so the pictures change when the app does. Everything else is drawn in scripts/readme_artwork.css and the pages below.
Needs Pillow and Chrome, Chromium or Edge, like make_icons.py. Built on Windows, for its Segoe UI Variable font.
"""
import io, json, re, shutil, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image
from make_icons import browser

ROOT = Path(__file__).resolve().parents[1]
OUT, WEB = ROOT/'assets/readme', ROOT/'Desktop/web'
CSS = (ROOT/'scripts/readme_artwork.css').read_text(encoding='utf-8')
WORK = Path(tempfile.mkdtemp(prefix='still-art-'))


def photograph(page, width, height, scale=1.0, wait=1500):
    """The page at width x height, with whatever it leaves see-through left see-through."""
    shot = WORK/'shot.png'
    # Chrome's window can't be narrower than about 500, so small pages are photographed in a bigger one and cut out.
    subprocess.run([browser(), '--headless=new', '--disable-gpu', '--hide-scrollbars', '--allow-file-access-from-files', '--disable-web-security', f'--user-data-dir={WORK/"profile"}',
                    '--default-background-color=00000000', f'--force-device-scale-factor={scale}', f'--window-size={max(width, 520)},{max(height, 400)}', f'--virtual-time-budget={wait}',
                    f'--screenshot={shot}', page.as_uri()], check=True, capture_output=True)
    return Image.open(io.BytesIO(shot.read_bytes())).convert('RGBA').crop((0, 0, round(width*scale), round(height*scale)))


def draw(body, width, height, scale=1.0, wait=700):
    page = WORK/'page.html'
    page.write_text(f'<!doctype html><meta charset="utf-8"><style>{CSS}</style><body style="width:{width}px;height:{height}px">{body}', encoding='utf-8')
    return photograph(page, width, height, scale, wait)


def save(image, name):
    image.save(OUT/name, optimize=True); print('Wrote', f'assets/readme/{name}', image.size, f'{(OUT/name).stat().st_size//1024} KB')


# ---- Made-up captures, and the app's own pages showing them ------------------------------------------------------

BARS = ''.join(f'<i style="height:{h}%"></i>' for h in (28, 42, 36, 58, 50, 70, 84, 78, 96))
SCENES = {
    'plan': '<div class="scene plan"><h1>Launch plan</h1><p>Three things to finish before Friday</p><section><div>Homepage</div><div>Launch film</div><div>Newsletter</div></section></div>',
    'numbers': f'<div class="scene numbers"><p>Sign-ups this week</p><h1>12,480</h1><section>{BARS}</section></div>',
    'beach': '<div class="scene beach"><i></i><b></b></div>',
    'hills': '<div class="scene hills"><svg viewBox="0 0 1600 620" preserveAspectRatio="none"><path d="M0 620V330L300 90 560 340 800 160 1130 430 1320 270 1600 480V620Z" fill="#3b1c8c"/><path d="M0 620V470L420 260 760 520 1060 350 1600 600V620Z" fill="#210c5c"/></svg></div>',
    'welcome': '<div class="scene welcome"><div><h1>Welcome in</h1><p>Set up your workspace in under a minute.</p><b>Get started</b></div></div>',
}
# Marks as the editor saves them, in the capture's own pixels.
MARKS = [
    {'type': 'arrow', 'x1': 1085, 'y1': 200, 'x2': 870, 'y2': 375, 'cx': 1075, 'cy': 360, 'color': '#FF375F', 'stroke': 12, 'style': 'curved'},
    {'type': 'text', 'x': 1010, 'y': 110, 'text': 'Ship this first', 'color': '#FF375F', 'size': 60, 'stroke': 6, 'style': 'bold'},
    *({'type': 'step', 'x': x, 'y': 680, 'n': n, 'color': '#131A2C', 'stroke': 14} for x, n in ((650, 1), (174, 2), (1126, 3))),
]


def app_page(name, width, height, theme='light', params=None, script='', crop=None, scale=2, wait=4000):
    """One of the app's pages, given what the app would have given it."""
    folder = WORK/'web'
    if not folder.exists():
        shutil.copytree(WEB, folder)
        for scene in SCENES: shutil.copy(WORK/f'{scene}.png', folder)
    source = (ROOT/'Desktop/src-tauri/src/settings.rs').read_text(encoding='utf-8')
    prefs = json.loads(re.sub(r'//[^\n]*', '', source[source.index('json!({')+6:source.index('    })\n}')+5]))
    prefs.update(theme=theme, platform='win32', version='', failedShortcuts=[], wayland=False, globalInput=True)
    captures = [('plan', 'Launch plan'), ('hills', 'Mountain pass'), ('numbers', 'Weekly numbers'), ('beach', 'Beach house'), ('welcome', 'Onboarding'), ('plan', 'Plan, second draft'), ('numbers', 'Monthly numbers'), ('hills', 'Wallpaper idea')]
    items = [dict(id=f'i{n}', kind='screenshot', title=title, path=f'{file}.png', original=f'{file}.png', thumb=f'{file}.png', created=1798000000000-n*26000000, modified=0, width=1600, height=1000, starred=n == 1, duration=0, text='', description='')
             for n, (file, title) in enumerate(captures)]
    items[0]['project'] = {'version': 2, 'marks': MARKS, 'bg': {'style': 'none'}, 'assets': {}}
    stand_in = '''<script>window.__STILL_PARAMS__=%s;window.__STILL_PLATFORM__='win32';(()=>{const prefs=%s,items=%s,nothing=async()=>()=>{};
const answers={settings_get:()=>prefs,settings_set:()=>prefs,library_list:()=>items,library_get:(a)=>items.find((i)=>i.id===a.id)||items[0],update_status:()=>({state:'idle'}),clipboard_list:()=>({items:[],enabled:true})};
const win={label:'art',scaleFactor:async()=>1,listen:nothing,onCloseRequested:nothing,onDragDropEvent:nothing,emit:nothing,close(){},setTitle(){},outerPosition:async()=>({x:0,y:0}),innerSize:async()=>({width:1,height:1})};
window.__TAURI__={webviewWindow:{getCurrentWebviewWindow:()=>win},core:{invoke:async(c,a)=>answers[c]?answers[c](a||{}):null,convertFileSrc:(p)=>p},dpi:{},event:{listen:nothing}};})();</script>''' % (json.dumps(params or {}), json.dumps(prefs), json.dumps(items))
    page = folder/f'art-{name}.html'
    text = (folder/f'{name}.html').read_text(encoding='utf-8')
    page.write_text(text.replace('<head>', '<head>'+stand_in, 1).replace('</body>', f'<style>*{{transition:none!important}}</style><script>setTimeout(()=>{{document.querySelectorAll("img").forEach((i)=>{{i.loading="eager";i.decoding="sync";i.src=i.src}});{script}}},700)</script></body>'), encoding='utf-8')
    image = photograph(page, width, height, scale, wait)
    return image.crop(tuple(round(v*scale) for v in crop)) if crop else image


def ui():
    for name, scene in SCENES.items(): draw(scene, 1600, 1000).save(WORK/f'{name}.png')
    shutil.copy(ROOT/'assets/brand/icon.png', WORK/'icon.png')
    clear = "document.documentElement.style.background=document.body.style.background='transparent';"
    app_page('editor', 1240, 800, params={'id': 'i0'}, scale=1.5).save(WORK/'ui-editor.png')
    app_page('history', 1000, 620, wait=9000).save(WORK/'ui-history.png')
    # The pictures give floating windows a softer shadow of their own; the app's would be cut off at the edge.
    box = "document.body.style.cssText='position:relative;width:%dpx;height:%dpx;overflow:visible';for(const e of document.querySelectorAll('.card,.hud'))e.style.boxShadow='0 0 0 1px rgba(255,255,255,.14)';"
    app_page('quick', 520, 400, params={'id': 'i1'}, script=box % (300, 226), crop=(0, 0, 300, 226)).save(WORK/'ui-preview.png')
    app_page('overlay', 820, 400, script=clear+"document.body.classList.add('primary');document.querySelectorAll('canvas').forEach((c)=>c.remove());$('#bar').style.bottom='300px';$('#bar').style.boxShadow='none'", crop=(10, 40, 810, 116)).save(WORK/'ui-bar.png')
    app_page('hud', 520, 400, script=box % (250, 52)+"$('#time').textContent='0:42'", crop=(0, 0, 250, 52)).save(WORK/'ui-hud.png')


# ---- Pictures ----------------------------------------------------------------------------------------------------

def hero():
    for theme in ('light', 'dark'):
        save(draw(f'''<main class="card hero {theme}"><img class="logo" src="icon.png">
<h1>A screenshot is only<br>the beginning.</h1><p>Capture it. Make your point. Keep moving.</p>
<div class="stage"><div class="window"><img src="ui-editor.png"></div><img class="preview" src="ui-preview.png"><img class="hud" src="ui-hud.png"></div></main>''', 1600, 1130, 1.25), f'hero-{theme}.png')


ICONS = {
    'down': '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>', 'pointer': '<path d="M4 3l7 17 2.5-7.5L21 10z" fill="#fff" stroke="#131a2c"/>',
    'shield': '<path d="M12 3l7.5 3v5.5c0 4.6-3.2 7.9-7.5 9.5-4.3-1.6-7.5-4.9-7.5-9.5V6z"/><path d="M8.8 12l2.3 2.3 4.2-4.6"/>',
}
def icon(name, size, width=2): return f'<svg class="i" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">{ICONS[name]}</svg>'


def buttons():
    for name, label in (('mac', 'Mac'), ('windows', 'Windows'), ('linux', 'Linux')):
        save(draw(f'<div class="download {name}">{icon("down", 24, 2.4)}Download for {label}</div>', 330, 76, 2), f'download-{name}.png')


def tile(name, tone, title, text, art): save(draw(f'<main class="card tile {tone}"><h2>{title}</h2><p>{text}</p><div class="art {name}">{art}</div></main>', 1000, 760), f'tile-{name}.png')


SWATCHES = ''.join(f'<i style="background:linear-gradient(135deg,{a},{b})"></i>' for a, b in (('#2bd0ff', '#5a2cf2'), ('#ff3d77', '#ffc53d'), ('#83D9D3', '#1F7C91'), ('#D8D2FA', '#8C87DD'), ('#FFB09A', '#EF565C'), ('#202255', '#C75F84')))
WAVE = ''.join(f'<i style="height:{h}%"></i>' for h in (20, 34, 58, 44, 76, 92, 60, 38, 66, 88, 54, 30, 48, 80, 96, 70, 42, 26, 52, 74, 46, 62, 84, 36, 22, 50, 68, 40, 28, 18))
def tiles():
    corners = '<u></u><u></u><u></u><u></u>'
    tile('capture', 'sky', 'Grab exactly what you need', 'An area, a window, the whole screen, or a page that scrolls.',
         f'<div class="screen"><img src="hills.png"><div class="shade"></div><div class="pick">{corners}<em>1120 × 640</em></div>{icon("pointer", 46, 1.4)}</div><img class="bar" src="ui-bar.png">')
    tile('markup', 'peach', 'Make your point', 'Arrows, text, steps, highlights and a magnifier.', '<div class="window"><img src="ui-editor.png"></div>')
    tile('private', 'navy', 'Hide the private bits', 'Redact or blur by hand, or let Still find them for you.',
         '<div class="paper"><b>Order 2048</b><span>Name<s>Alex Morgan</s></span><span>Email<s class="gone" style="width:300px"></s></span><span>Card<s class="blur">4242 4242 4242 4242</s></span><span>Phone<s class="gone" style="width:220px"></s></span></div>')
    tile('record', 'violet', 'Record, then polish', 'Sound, camera, zooms and captions. Video or GIF.',
         f'<div class="film"><img src="beach.png"><div class="zoom"></div><div class="face"><i></i><b></b></div><img class="hud" src="ui-hud.png"></div><div class="track"><div>{WAVE}</div></div>')
    tile('backdrop', 'rainbow', 'Give it a backdrop', 'Backgrounds, padding, corners and shadows.', f'<div class="shot"><img src="numbers.png"></div><div class="swatches">{SWATCHES}</div>')
    tile('preview', 'mint', 'It’s already on your clipboard', 'A small preview waits in the corner. Paste, drag, save or pin.', '<div class="screen"><img src="beach.png"></div><img class="preview" src="ui-preview.png"><div class="copied">Copied. Ready to paste.</div>')
    tile('text', 'pink', 'Copy text from any picture', 'Read on your own computer. Nothing is sent.',
         f'<div class="sign"><small>PLATFORM 4</small><strong>The 9:41 to<br><mark>Brighton</mark></strong>{corners}</div><div class="found">“The 9:41 to Brighton”<b>Text copied</b></div>')
    tile('history', 'amber', 'Find it again later', 'Everything you capture, searchable, for as long as you like.', '<div class="window"><img src="ui-history.png"></div>')


def motion():
    """Choose an area, draw an arrow, and it's copied. Plays once and rests on the finished picture."""
    ease = lambda v: 1-(1-max(0, min(1, v)))**3
    bend = lambda v: tuple((1-v)**2*a+2*(1-v)*v*b+v*v*c for a, b, c in ((790, 785, 652), (150, 292, 300)))  # Along the arrow.
    frames, count = [], 66
    for n in range(count):
        t = n/20  # Seconds.
        pick, arrow, card = ease((t-.35)/.8), ease((t-1.45)/.5), ease((t-2.25)/.55)
        x, y, w, h = 250, 96, 700*pick, 408*pick
        px, py = (x+w, y+h) if t < 1.35 else (x+w+(790-x-w)*ease((t-1.2)/.3), y+h+(150-y-h)*ease((t-1.2)/.3)) if t < 1.5 else bend(arrow)
        flash = max(0, 1-abs(t-2.12)/.12)*.75
        frames.append(draw(f'''<main class="card motion"><div class="desk"><img src="plan.png"></div><div class="veil" style="opacity:{1-ease((t-2.1)/.2):.3f}"></div>
<div class="hole" style="left:{x}px;top:{y}px;width:{w:.1f}px;height:{h:.1f}px;opacity:{(1 if pick else 0)*(1-ease((t-2.15)/.2)):.3f}"><em style="opacity:{1 if t < 1.5 else 0}">{round(w*1.6)} × {round(h*1.6)}</em></div>
<svg class="ink" viewBox="0 0 1200 600" opacity="{1 if arrow > 0 else 0}"><path d="M790 150Q785 292 652 300" pathLength="1" stroke-dasharray="{arrow:.3f} 1"/>{'<path d="M682 278L652 300L684 319"/>' if arrow > .9 else ''}</svg>
<div class="flash" style="left:{x}px;top:{y}px;width:700px;height:408px;opacity:{flash:.3f}"></div>
<img class="preview" src="ui-preview-plan.png" style="transform:translateX({-420*(1-card):.1f}px)"><div class="copied" style="opacity:{ease((t-2.75)/.3):.3f};transform:translateY({14*(1-ease((t-2.75)/.3)):.1f}px)">Copied. Ready to paste.</div>
<div class="hand" style="left:{px:.1f}px;top:{py:.1f}px;opacity:{1-ease((t-2.3)/.2):.3f}">{icon("pointer", 34, 1.4)}</div></main>''', 1200, 600, 1.25, 120))
    frames[0].save(OUT/'motion.webp', save_all=True, append_images=frames[1:], duration=[50]*(count-1)+[4000], loop=1, quality=82, method=6)
    print('Wrote assets/readme/motion.webp', f'{(OUT/"motion.webp").stat().st_size//1024} KB')
    save(frames[-1], 'motion.png')


if __name__ == '__main__':
    OUT.mkdir(exist_ok=True)
    wanted = sys.argv[1:] or ['hero', 'buttons', 'tiles', 'motion']
    try:
        ui()
        if 'motion' in wanted: app_page('quick', 520, 400, params={'id': 'i0'}, script="document.body.style.cssText='position:relative;width:300px;height:226px;overflow:visible';$('.card').style.boxShadow='0 0 0 1px rgba(255,255,255,.14)'", crop=(0, 0, 300, 226)).save(WORK/'ui-preview-plan.png')
        for name in wanted:
            if name != 'ui': globals()[name]()
        if 'ui' in wanted: [shutil.copy(f, OUT) for f in WORK.glob('ui-*.png')]
    finally: shutil.rmtree(WORK, ignore_errors=True)
