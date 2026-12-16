"""Builds crates/zakuro/assets/mercs3d_icons.png and crates/zakuro/src/mercs3d_icons_table.rs from the controller
icon sheet the user gave (1280x1280, 10x10 cells of 128, free to use) and DejaVu Sans Bold.

The atlas holds 128x128 icons (full colour, for the game's button font BTN_00) and 48x56 white glyphs (for the
letters on the game's prompts, the orange circles of cockpit_00). usage: make_icons.py sheet.png"""
import sys, os
from PIL import Image, ImageDraw, ImageFont, ImageFilter

sheet = Image.open(sys.argv[1]).convert('RGBA')
cell = lambda col, row: sheet.crop((col * 128, row * 128, col * 128 + 128, row * 128 + 128))
BOLD = '/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf'
COND = '/usr/share/fonts/truetype/dejavu/DejaVuSansCondensed-Bold.ttf'

icons = {}
sticks = ['ls', 'ls_up', 'ls_down', 'ls_left', 'ls_right', 'rs', 'rs_up', 'rs_down', 'rs_left', 'rs_right']
dpad = ['dpad', 'dpad_up', 'dpad_down', 'dpad_left', 'dpad_right']
for prefix, face_row, stick_row, dpad_row, faces, extras in (
    ('xbox', 0, 1, 2, ['a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'l3', 'r3'], ['menu', 'view']),
    ('ps', 3, 4, 5, ['cross', 'circle', 'square', 'triangle', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3'], ['options', 'touchpad', 'share']),
    ('switch', 6, 7, 8, ['b', 'a', 'y', 'x', 'l', 'r', 'zl', 'zr', 'l3', 'r3'], ['plus', 'minus']),
):
    for col, name in enumerate(faces):
        icons[f'{prefix}_{name}'] = cell(col, face_row)
    for col, name in enumerate(sticks):
        icons[f'{prefix}_{name}'] = cell(col, stick_row)
    for col, name in enumerate(dpad + extras):
        icons[f'{prefix}_{name}'] = cell(col, dpad_row)

# keyboard: the sheet's own keys, the rest drawn on its blank keycap (row 5, last cell) like them
for col, code in enumerate(['KeyZ', 'Enter', 'Escape', 'KeyR', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Tab']):
    icons[f'key_{code}'] = cell(col, 9)
blank = cell(8, 5)
def keycap(label):
    im = blank.copy()
    d = ImageDraw.Draw(im)
    size = 64 if len(label) == 1 else 44 if len(label) == 2 else 34 if len(label) == 3 else 26
    font = ImageFont.truetype(BOLD if len(label) < 4 else COND, size)
    box = d.textbbox((0, 0), label, font=font)
    x = (128 - (box[2] - box[0])) / 2 - box[0]
    y = (112 - (box[3] - box[1])) / 2 - box[1]
    d.text((x, y), label, font=font, fill=(32, 34, 38, 255))
    return im
labels = {f'Key{c}': c for c in 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'}
labels.update({f'Digit{n}': str(n) for n in range(10)})
labels.update({'Space': 'Space', 'Backspace': 'Back', 'ShiftLeft': 'Shift', 'ShiftRight': 'Shift', 'ControlLeft': 'Ctrl',
               'ControlRight': 'Ctrl', 'AltLeft': 'Alt', 'AltRight': 'Alt', 'Minus': '-', 'Equal': '=', 'Comma': ',',
               'Period': '.', 'Slash': '/', 'Semicolon': ';', 'Quote': "'", 'BracketLeft': '[', 'BracketRight': ']',
               'Backslash': '\\', 'CapsLock': 'Caps', 'Home': 'Home', 'End': 'End', 'PageUp': 'PgUp', 'PageDown': 'PgDn',
               'Insert': 'Ins', 'Delete': 'Del'})
labels.update({f'F{n}': f'F{n}' for n in range(1, 13)})
labels.update({f'Numpad{n}': str(n) for n in range(10)})
for code, label in labels.items():
    icons.setdefault(f'key_{code}', keycap(label))
icons['key_blank'] = blank

# white glyphs for the prompts' letters: what each button is called on that controller
glyphs = {}
def glyph(text=None, shape=None):
    im = Image.new('RGBA', (48 * 4, 56 * 4), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    white = (255, 255, 255, 255)
    if shape:
        w = 30
        if shape == 'cross':
            d.line([(40, 56), (152, 168)], fill=white, width=w); d.line([(152, 56), (40, 168)], fill=white, width=w)
        elif shape == 'circle':
            d.ellipse([(28, 44), (164, 180)], outline=white, width=w)
        elif shape == 'square':
            d.rectangle([(34, 50), (158, 174)], outline=white, width=w)
        elif shape == 'triangle':
            d.polygon([(96, 34), (176, 176), (16, 176)], outline=white, width=w)
        elif shape in ('up', 'down', 'left', 'right'):
            pts = {'up': [(96, 40), (168, 170), (24, 170)], 'down': [(24, 50), (168, 50), (96, 180)],
                   'left': [(30, 112), (160, 40), (160, 184)], 'right': [(32, 40), (162, 112), (32, 184)]}[shape]
            d.polygon(pts, fill=white)
    else:
        size = 176 if len(text) == 1 else 112 if len(text) == 2 else 80 if len(text) == 3 else 64
        font = ImageFont.truetype(BOLD if len(text) < 4 else COND, size)
        box = d.textbbox((0, 0), text, font=font)
        x = (192 - (box[2] - box[0])) / 2 - box[0]
        y = (224 - (box[3] - box[1])) / 2 - box[1]
        d.text((x, y), text, font=font, fill=white)
    return im.resize((48, 56), Image.LANCZOS)
for name, text in (('xbox_a', 'A'), ('xbox_b', 'B'), ('xbox_x', 'X'), ('xbox_y', 'Y'), ('xbox_lb', 'LB'), ('xbox_rb', 'RB'),
                   ('xbox_lt', 'LT'), ('xbox_rt', 'RT'), ('xbox_l3', 'L3'), ('xbox_r3', 'R3'), ('xbox_menu', '≡'), ('xbox_view', '❐'),
                   ('ps_l1', 'L1'), ('ps_r1', 'R1'), ('ps_l2', 'L2'), ('ps_r2', 'R2'), ('ps_l3', 'L3'), ('ps_r3', 'R3'),
                   ('ps_options', 'OPT'), ('ps_share', 'SH'), ('ps_touchpad', 'TP'),
                   ('switch_a', 'A'), ('switch_b', 'B'), ('switch_x', 'X'), ('switch_y', 'Y'), ('switch_l', 'L'), ('switch_r', 'R'),
                   ('switch_zl', 'ZL'), ('switch_zr', 'ZR'), ('switch_l3', 'L3'), ('switch_r3', 'R3'), ('switch_plus', '+'), ('switch_minus', '−')):
    glyphs[name] = glyph(text)
for shape in ('cross', 'circle', 'square', 'triangle'):
    glyphs[f'ps_{shape}'] = glyph(shape=shape)
for d in ('up', 'down', 'left', 'right'):
    for prefix in ('xbox', 'ps', 'switch'):
        glyphs[f'{prefix}_dpad_{d}'] = glyph(shape=d)
    glyphs[f'key_Arrow{d.capitalize()}'] = glyph(shape=d)
short = {'Enter': '↵', 'Escape': 'Esc', 'Tab': 'Tab', 'Space': 'Spc', 'Backspace': '⌫', 'ShiftLeft': '⇧', 'ShiftRight': '⇧',
         'ControlLeft': 'Ctl', 'ControlRight': 'Ctl', 'AltLeft': 'Alt', 'AltRight': 'Alt'}
for code, label in labels.items():
    glyphs.setdefault(f'key_{code}', glyph(short.get(code, label if len(label) <= 3 else label[:3])))
for code, label in short.items():
    glyphs.setdefault(f'key_{code}', glyph(label))

# the atlas: icons in a grid of 128, then glyphs in a grid of 48x56 below
cols = 16
icon_rows = (len(icons) + cols - 1) // cols
gcols = 2048 // 48
glyph_rows = (len(glyphs) + gcols - 1) // gcols
atlas = Image.new('RGBA', (2048, icon_rows * 128 + glyph_rows * 56), (0, 0, 0, 0))
table = []
for k, (name, im) in enumerate(sorted(icons.items())):
    x, y = (k % cols) * 128, (k // cols) * 128
    atlas.paste(im, (x, y)); table.append((name, x, y, 128, 128))
top = icon_rows * 128
for k, (name, im) in enumerate(sorted(glyphs.items())):
    x, y = (k % gcols) * 48, top + (k // gcols) * 56
    atlas.paste(im, (x, y)); table.append(('glyph_' + name, x, y, 48, 56))
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'crates', 'zakuro')
atlas.save(os.path.join(root, 'assets', 'mercs3d_icons.png'), optimize=True)
with open(os.path.join(root, 'src', 'mercs3d_icons_table.rs'), 'w') as f:
    f.write('// made by mods/mercs3d/make_icons.py from the controller icon sheet, do not edit\n')
    f.write('/// the atlas\'s pictures: name, x, y, width, height\n')
    f.write('pub const ICONS: &[(&str, u32, u32, u32, u32)] = &[\n')
    for row in table:
        f.write(f'    ("{row[0]}", {row[1]}, {row[2]}, {row[3]}, {row[4]}),\n')
    f.write('];\n')
print(atlas.size, len(icons), len(glyphs))
