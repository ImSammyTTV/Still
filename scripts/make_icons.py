"""Draws Still's logo and puts it everywhere the app shows it, so every platform has the same icon.

    python scripts/make_icons.py

Needs Pillow and Chrome, Chromium or Edge (set CHROME to its path if it isn't found). The drawing is defined here; the
vector files it writes to assets/brand are for anyone who needs the logo in another tool:

    icon.svg         the app icon: a blue screen whose corner lifts to show the colours underneath
    icon-small.svg   the same icon drawn bolder, for 48 px and below
    mark.svg         one colour, for the Mac menu bar and inside the app

Everything else is a picture made from those three.
"""
import io, os, shutil, subprocess, tempfile
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
BRAND, TAURI, WEB = ROOT/'assets/brand', ROOT/'Desktop/src-tauri/icons', ROOT/'Desktop/web'


def tile(at, size):
    """A rounded square whose corners ease into the sides, as system icons' do."""
    r, a, b = size*.225, at, at+size
    # How far along each side the corner's curve points sit, in corner radii.
    P = [(1.52866, 0), (1.08849, 0), (.86841, 0), (.63149, .07491), (.37282, .16906), (.16906, .37282), (.07491, .63149), (0, .86841), (0, 1.08849), (0, 1.52866)]
    corners = [lambda u, v: (b-u*r, a+v*r), lambda u, v: (b-v*r, b-u*r), lambda u, v: (a+u*r, b-v*r), lambda u, v: (a+v*r, a+u*r)]
    path = ''
    for i, corner in enumerate(corners):
        p = ['%.1f %.1f' % corner(u, v) for u, v in P]
        path += f'{"L" if i else "M"}{p[0]}C{p[1]} {p[2]} {p[3]}C{p[4]} {p[5]} {p[6]}C{p[7]} {p[8]} {p[9]}'
    return path+'Z'


def stops(*colours): return ''.join(f'<stop offset="{at}" stop-color="{c}"/>' for at, c in colours)


def corners(first, last, arm, r):
    """Capture corners at the top left, top right and bottom left; the lifted corner takes the fourth place."""
    a, b = first, last
    return (f'M{a} {a+arm}V{a+r}A{r} {r} 0 0 1 {a+r} {a}H{a+arm}M{b-arm} {a}H{b-r}A{r} {r} 0 0 1 {b} {a+r}V{a+arm}'
            f'M{a} {b-arm}V{b-r}A{r} {r} 0 0 0 {a+r} {b}H{a+arm}')


def icon(margin, lift, inset, arm, stroke, radius, square=False):
    """`lift` is how much of each side the peeled corner takes. The flap is the tile's own corner, mirrored in the fold.
    `square` leaves the tile's corners to the system: macOS rounds icons itself, and puts one that arrives rounded, or with
    space around it, on a grey tile of its own."""
    end = 1024-margin; mirror = 2*end-lift; fold = end-lift-margin; mid = end-lift/2; corner = tile(margin, 1024-2*margin); shape = 'M0 0H1024V1024H0Z' if square else corner
    flip = f'matrix(0 -1 -1 0 {mirror} {mirror})'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <!-- Made by scripts/make_icons.py. Change the drawing there, not here. -->
  <defs>
    <linearGradient id="screen" x1=".05" y1="0" x2=".95" y2="1">{stops((0,'#2bd0ff'),(.42,'#2478ff'),(1,'#5a2cf2'))}</linearGradient>
    <linearGradient id="under" gradientUnits="userSpaceOnUse" x1="{mid}" y1="{mid}" x2="{end-70}" y2="{end-70}">{stops((0,'#ff3d77'),(.45,'#ff7a45'),(1,'#ffc53d'))}</linearGradient>
    <linearGradient id="flap" gradientUnits="userSpaceOnUse" x1="{end-60}" y1="{end-60}" x2="{mid}" y2="{mid}">{stops((0,'#ffffff'),(.45,'#f4f8ff'),(.8,'#c9dafc'),(1,'#9db7f3'))}</linearGradient>
    <radialGradient id="light" cx=".22" cy="0" r=".85"><stop offset="0" stop-color="#fff" stop-opacity=".38"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
    <clipPath id="tile"><path d="{shape}"/></clipPath>
    <clipPath id="front"><path d="M0 0H1024V{fold}L{fold} 1024H0Z"/></clipPath>
    <clipPath id="behind"><path d="M1024 {fold-6}V1024H{fold-6}Z"/></clipPath>
    <filter id="soft" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="24"/></filter>
  </defs>
  <g clip-path="url(#behind)">
    <path d="{shape}" fill="url(#under)"/>
    <g clip-path="url(#tile)"><path d="M1064 {fold-40}L{fold-40} 1064" stroke="#7a1030" stroke-opacity=".55" stroke-width="70" filter="url(#soft)"/></g>
  </g>
  <g clip-path="url(#front)">
    <path d="{shape}" fill="url(#screen)"/>
    <path d="{shape}" fill="url(#light)"/>
    <path d="{corners(inset, 1024-inset, arm, radius)}" fill="none" stroke="#fff" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/>
    <g clip-path="url(#tile)"><path d="{corner}" transform="translate(-16 -10) {flip}" fill="#0a1a66" fill-opacity=".5" filter="url(#soft)"/></g>
    <path d="{corner}" transform="{flip}" fill="url(#flap)"/>
  </g>
</svg>
'''


ICON = icon(margin=32, lift=440, inset=248, arm=176, stroke=88, radius=96)
SMALL = icon(margin=16, lift=470, inset=232, arm=168, stroke=106, radius=100)
MAC = icon(margin=0, lift=470, inset=232, arm=186, stroke=92, radius=102, square=True)
MAC_SMALL = icon(margin=0, lift=486, inset=228, arm=172, stroke=110, radius=104, square=True)
MARK = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" color="#000">
  <!-- Made by scripts/make_icons.py. Still's mark in one colour: capture corners and a lifted corner. -->
  <path d="{corners(4, 28, 8.2, 4.6)}" fill="none" stroke="currentColor" stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M29.8 16.6H21.6A5 5 0 0 0 16.6 21.6V29.8Z" fill="currentColor"/>
</svg>
'''


def browser():
    places = [os.environ.get('CHROME'), *map(shutil.which, ('google-chrome', 'chromium', 'chromium-browser', 'chrome', 'msedge')),
              'C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
              '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
    found = next((p for p in places if p and Path(p).exists()), None)
    if not found: raise SystemExit('Chrome, Chromium or Edge is needed to draw the icons. Set CHROME to its path.')
    return found


def draw(svg, width, height=None):
    """The picture at exactly this size. It is drawn four times larger and reduced, which keeps small sizes crisp."""
    height = height or width; k = 4 if width <= 256 else 1; w, h = width*k, height*k
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        page, shot = Path(folder)/'icon.html', Path(folder)/'icon.png'
        # A window can't be tiny, so the picture is drawn in the corner of a larger one and cut out.
        page.write_text(f'<style>body{{margin:0;background:transparent}}svg{{display:block;width:{w}px;height:{h}px}}</style>{svg}', encoding='utf-8')
        subprocess.run([browser(), '--headless=new', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1', f'--user-data-dir={folder}/profile', '--default-background-color=00000000',
                        f'--window-size={max(w, 600)},{max(h, 600)+200}', f'--screenshot={shot}', page.as_uri()], check=True, capture_output=True)
        image = Image.open(io.BytesIO(shot.read_bytes())).convert('RGBA').crop((0, 0, w, h))
    return image if k == 1 else image.resize((width, height), Image.LANCZOS)


def main():
    for name, svg in (('icon', ICON), ('icon-small', SMALL), ('mark', MARK)): (BRAND/f'{name}.svg').write_text(svg, encoding='utf-8', newline='\n')
    def save(image, *paths):
        for path in paths: image.save(path, optimize=True); print('Wrote', path.relative_to(ROOT).as_posix())
    at = {size: draw(SMALL if size <= 48 else ICON, size) for size in (16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024)}
    save(at[1024], BRAND/'icon.png', ROOT/'Desktop/build/icon.png')
    # Windows and Linux: the app, its taskbar button and its launcher.
    for size, name in ((32, '32x32'), (64, '64x64'), (128, '128x128'), (256, '128x128@2x'), (512, 'icon')): save(at[size], TAURI/f'{name}.png')
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    at[256].save(TAURI/'icon.ico', sizes=[(s, s) for s in sizes], append_images=[at[s] for s in sizes[:-1]])
    # The tray on Windows, in colour, so it reads on light and dark taskbars alike (Linux uses the 64 px one above).
    save(at[32], TAURI/'tray.png')
    # Inside the app.
    save(at[256], WEB/'icon.png'); save(draw(MARK, 64), WEB/'mark.png')
    # Mac: the Dock and Finder, and the menu bar, where macOS colours the one-colour mark itself.
    large, small = draw(MAC, 1024).convert('RGB').convert('RGBA'), draw(MAC_SMALL, 256).convert('RGB').convert('RGBA')
    save(large, ROOT/'Resources/AppIcon.png'); save(small, ROOT/'Resources/AppIconSmall.png')
    at[1024].save(TAURI/'icon.icns')
    menu = MARK.replace('viewBox="0 0 32 32"', 'viewBox="-1.8 0 35.6 32"')
    save(draw(menu, 20, 18), ROOT/'Resources/MenuBarIcon.png'); save(draw(menu, 40, 36), ROOT/'Resources/MenuBarIcon@2x.png')


if __name__ == '__main__': main()
