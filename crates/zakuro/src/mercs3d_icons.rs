//! the game's button pictures in another controller's look, made from the game's own two textures as a texture
//! pack, the one the player's texture pack (if any) sits under:
//! - id_merce/00_font/BTN_00_ID_HQ.tex, 128x128 RGBA8, the button font text uses: A B X Y L R on the
//!   first row (18x18 cells), the D-pad (all, up, down, left, right, left+right, up+down) on the second, the circle pad (all, up,
//!   down, left, right, left+right) on the third; drawn anew at 4x w/ the controller's own icons
//! - id_merce/10_cockpit/tex/cockpit_00_ID_HQ.tex, 512x256 RGBA8, the match HUD's sheet: the prompts (a grab's
//!   "Break Free", the melee prompts) are an orange circle the game tints, w/ a white letter from 12x14 cells
//!   (A B X Y at y 103, L R at y 123); drawn anew at 4x w/ the letter, symbol or key the controller has there
//!
//! Which picture goes where follows the player's bindings: the console's A is the right face button by default,
//! so it shows as B on an Xbox pad, ○ on a PlayStation one, A on a Switch one, and as the key it's on.
//! The icons come from a free sheet the user gave (mods/mercs3d/make_icons.py builds the atlas from it).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gilrs::Button;
use image::{imageops, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;
use zakuro_core::services::hid::PadState;
use zakuro_core::System;

use crate::mercs3d_icons_table::ICONS;
use crate::settings::{Keys, PadButtons};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IconSet {
    /// the game's own, the 3DS's
    Original,
    #[default]
    Xbox,
    PlayStation,
    Switch,
    Keyboard,
}

impl IconSet {
    pub const ALL: [IconSet; 5] = [IconSet::Original, IconSet::Xbox, IconSet::PlayStation, IconSet::Switch, IconSet::Keyboard];

    pub fn label(self) -> &'static str {
        match self {
            IconSet::Original => "3DS (the game's own)",
            IconSet::Xbox => "Xbox",
            IconSet::PlayStation => "PlayStation",
            IconSet::Switch => "Switch",
            IconSet::Keyboard => "Keyboard",
        }
    }
}

const FONT: &str = "id_merce/00_font/BTN_00_ID_HQ.tex";
const SHEET: &str = "id_merce/10_cockpit/tex/cockpit_00_ID_HQ.tex";
/// the replacements' size over the originals'
const SCALE: u32 = 4;
/// the prompts' letter cells on the sheet, x, y of 12x14: A B X Y, then L R
const LETTERS: [(PadState, u32, u32); 6] = [
    (PadState::A, 450, 103),
    (PadState::B, 466, 103),
    (PadState::X, 482, 103),
    (PadState::Y, 498, 103),
    (PadState::L, 450, 123),
    (PadState::R, 466, 123),
];

/// what the pictures depend on, to make them again when it changes
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    pub set: IconSet,
    pub pad: PadButtons,
    pub keys: Keys,
    /// mouse and keyboard play's keys for console buttons (bits), which the keyboard set shows over the keyboard's
    /// pad keys: winit's key name ("KeyF") or "MouseLeft", "MouseRight", "MouseMiddle"
    pub mouse_keyboard: Vec<(u32, String)>,
    /// the high-res HUD pack, whose HUD sheet the icons are drawn into
    pub hires: Option<PathBuf>,
}

fn atlas() -> Option<&'static RgbaImage> {
    static ATLAS: std::sync::OnceLock<Option<RgbaImage>> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| image::load_from_memory(include_bytes!("../assets/mercs3d_icons.png")).ok().map(|image| image.to_rgba8())).as_ref()
}

/// a picture of the atlas by name, or a mouse drawn here ("mouse_left", "glyph_mouse_right"...)
fn icon(name: &str) -> Option<RgbaImage> {
    if let Some(button) = name.strip_prefix("glyph_mouse_") {
        return Some(mouse(button, true));
    }
    if let Some(button) = name.strip_prefix("mouse_") {
        return Some(mouse(button, false));
    }
    atlas_icon(name)
}

/// a mouse, its pressed button lit: in the keycaps' grey and yellow, or as a white glyph for the game to tint
fn mouse(button: &str, glyph: bool) -> RgbaImage {
    let size = 128u32;
    let mut out = RgbaImage::new(size, size);
    // the body: an upright rounded oblong, 76 wide, 112 high, split into two buttons at the top
    let (cx, cy, rx, ry) = (64.0f32, 64.0f32, 38.0f32, 56.0f32);
    let lit_left = button == "left";
    let lit_right = button == "right";
    let lit_middle = button == "middle";
    let (body, edge, lit, line) = if glyph {
        ([255, 255, 255, 90], [255, 255, 255, 255], [255, 255, 255, 255], [0, 0, 0, 0])
    } else {
        ([126, 134, 142, 255], [40, 44, 50, 255], [236, 204, 40, 255], [40, 44, 50, 255])
    };
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // a superellipse, rounder than a box, squarer than an ellipse
            let d = ((fx - cx).abs() / rx).powf(2.6) + ((fy - cy).abs() / ry).powf(2.6);
            if d > 1.0 {
                continue;
            }
            let colour = if d > 0.86 {
                edge
            } else if fy < cy - 6.0 {
                let left = fx < cx;
                let divider = (fx - cx).abs() < 2.5 || (fy - (cy - 6.0)).abs() < 2.5;
                let wheel = (fx - cx).abs() < 7.0 && fy > cy - 40.0 && fy < cy - 16.0;
                if divider && !wheel {
                    line
                } else if wheel {
                    if lit_middle { lit } else { edge }
                } else if (left && lit_left) || (!left && lit_right) {
                    lit
                } else {
                    body
                }
            } else {
                body
            };
            out.put_pixel(x, y, Rgba(colour));
        }
    }
    out
}

/// a picture of the atlas by name
fn atlas_icon(name: &str) -> Option<RgbaImage> {
    let &(_, x, y, width, height) = ICONS.iter().find(|(entry, ..)| *entry == name)?;
    Some(imageops::crop_imm(atlas()?, x, y, width, height).to_image())
}

/// the name a pad button has in the atlas for this controller, w/o the set's prefix
fn pad_name(set: IconSet, button: Button) -> Option<&'static str> {
    use Button::*;
    Some(match (set, button) {
        (IconSet::Xbox, South) => "a",
        (IconSet::Xbox, East) => "b",
        (IconSet::Xbox, West) => "x",
        (IconSet::Xbox, North) => "y",
        (IconSet::Xbox, LeftTrigger) => "lb",
        (IconSet::Xbox, RightTrigger) => "rb",
        (IconSet::Xbox, LeftTrigger2) => "lt",
        (IconSet::Xbox, RightTrigger2) => "rt",
        (IconSet::Xbox, Start) => "menu",
        (IconSet::Xbox, Select) => "view",
        (IconSet::PlayStation, South) => "cross",
        (IconSet::PlayStation, East) => "circle",
        (IconSet::PlayStation, West) => "square",
        (IconSet::PlayStation, North) => "triangle",
        (IconSet::PlayStation, LeftTrigger) => "l1",
        (IconSet::PlayStation, RightTrigger) => "r1",
        (IconSet::PlayStation, LeftTrigger2) => "l2",
        (IconSet::PlayStation, RightTrigger2) => "r2",
        (IconSet::PlayStation, Start) => "options",
        (IconSet::PlayStation, Select) => "share",
        // Nintendo's letters by place: A on the right, B at the bottom
        (IconSet::Switch, South) => "b",
        (IconSet::Switch, East) => "a",
        (IconSet::Switch, West) => "y",
        (IconSet::Switch, North) => "x",
        (IconSet::Switch, LeftTrigger) => "l",
        (IconSet::Switch, RightTrigger) => "r",
        (IconSet::Switch, LeftTrigger2) => "zl",
        (IconSet::Switch, RightTrigger2) => "zr",
        (IconSet::Switch, Start) => "plus",
        (IconSet::Switch, Select) => "minus",
        (_, LeftThumb) => "l3",
        (_, RightThumb) => "r3",
        (_, DPadUp) => "dpad_up",
        (_, DPadDown) => "dpad_down",
        (_, DPadLeft) => "dpad_left",
        (_, DPadRight) => "dpad_right",
        _ => return None,
    })
}

fn prefix(set: IconSet) -> &'static str {
    match set {
        IconSet::PlayStation => "ps",
        IconSet::Switch => "switch",
        IconSet::Keyboard => "key",
        _ => "xbox",
    }
}

/// the atlas name for a console button: what it's bound to on this controller ("mouse_..." for a mouse button,
/// which the atlas hasn't, see picture)
fn bound(wanted: &Wanted, button: PadState) -> Option<String> {
    if wanted.set == IconSet::Keyboard {
        if let Some((_, bind)) = wanted.mouse_keyboard.iter().find(|(bits, _)| *bits == button.bits()) {
            return Some(match bind.strip_prefix("Mouse") {
                Some(mouse) => format!("mouse_{}", mouse.to_ascii_lowercase()),
                None => format!("key_{bind}"),
            });
        }
        let keys = &wanted.keys;
        let key = [
            (PadState::A, keys.a),
            (PadState::B, keys.b),
            (PadState::X, keys.x),
            (PadState::Y, keys.y),
            (PadState::L, keys.l),
            (PadState::R, keys.r),
            (PadState::UP, keys.up),
            (PadState::DOWN, keys.down),
            (PadState::LEFT, keys.left),
            (PadState::RIGHT, keys.right),
            (PadState::CIRCLE_UP, keys.circle_up),
            (PadState::CIRCLE_DOWN, keys.circle_down),
            (PadState::CIRCLE_LEFT, keys.circle_left),
            (PadState::CIRCLE_RIGHT, keys.circle_right),
        ]
        .into_iter()
        .find(|(console, _)| *console == button)?
        .1;
        return Some(format!("key_{}", key_code_name(key)));
    }
    let pad = wanted.pad.map().into_iter().find(|(console, _)| *console == button)?.1;
    Some(format!("{}_{}", prefix(wanted.set), pad_name(wanted.set, pad)?))
}

fn key_code_name(key: KeyCode) -> String {
    format!("{key:?}")
}

/// the game's RGBA8 texture, its 16 byte header off, Morton ordered 8x8 tiles of ABGR, as a picture top row first
fn decode(file: &[u8], width: u32, height: u32) -> Option<RgbaImage> {
    let data = file.get(16..16 + (width * height * 4) as usize)?;
    let mut picture = RgbaImage::new(width, height);
    let tiles = width / 8;
    for tile_y in 0..height / 8 {
        for tile_x in 0..tiles {
            let base = ((tile_y * tiles + tile_x) * 256) as usize;
            for i in 0..64u32 {
                let (mut x, mut y) = (0, 0);
                for bit in 0..3 {
                    x |= ((i >> (2 * bit)) & 1) << bit;
                    y |= ((i >> (2 * bit + 1)) & 1) << bit;
                }
                let at = base + i as usize * 4;
                picture.put_pixel(tile_x * 8 + x, tile_y * 8 + y, Rgba([data[at + 3], data[at + 2], data[at + 1], data[at]]));
            }
        }
    }
    Some(picture)
}

/// the name a pack gives the picture replacing this texture, by the hash Citra took of it
fn pack_name(file: &[u8], width: u32, height: u32) -> Option<String> {
    let data = file.get(16..16 + (width * height * 4) as usize)?;
    let format = zakuro_gpu::texture::TextureFormat::from_raw(0);
    let hash = zakuro_gpu::pack::hash(zakuro_gpu::pack::Hashing::Rows, data, format, width, height, &mut Vec::new())?;
    Some(format!("tex1_{width}x{height}_{hash:016X}_0_mip0.png"))
}

fn clear(picture: &mut RgbaImage, x: u32, y: u32, width: u32, height: u32) {
    for py in y..(y + height).min(picture.height()) {
        for px in x..(x + width).min(picture.width()) {
            picture.put_pixel(px, py, Rgba([0, 0, 0, 0]));
        }
    }
}

/// a picture fitted into a box, centred, w/ a margin
fn put(picture: &mut RgbaImage, art: &RgbaImage, x: u32, y: u32, width: u32, height: u32, margin: u32) {
    let (room_w, room_h) = (width - 2 * margin, height - 2 * margin);
    let scale = (room_w as f32 / art.width() as f32).min(room_h as f32 / art.height() as f32);
    let (w, h) = (((art.width() as f32 * scale).round() as u32).max(1), ((art.height() as f32 * scale).round() as u32).max(1));
    let fitted = imageops::resize(art, w, h, imageops::FilterType::Lanczos3);
    imageops::overlay(picture, &fitted, (x + (width - w) / 2) as i64, (y + (height - h) / 2) as i64);
}

/// four pictures as one, 2 by 2, for "any direction"
fn quad(parts: [Option<RgbaImage>; 4]) -> Option<RgbaImage> {
    let mut out = RgbaImage::new(128, 128);
    for (index, part) in parts.into_iter().enumerate() {
        let part = part?;
        let small = imageops::resize(&part, 60, 60, imageops::FilterType::Lanczos3);
        imageops::overlay(&mut out, &small, (2 + (index as u32 % 2) * 64) as i64, (2 + (index as u32 / 2) * 64) as i64);
    }
    Some(out)
}

/// the icon for a console direction set ("dpad" or "ls" for the circle pad), all or one way
fn direction(wanted: &Wanted, stick: bool, way: Option<PadState>) -> Option<RgbaImage> {
    let set = wanted.set;
    let ways = if stick {
        [PadState::CIRCLE_UP, PadState::CIRCLE_DOWN, PadState::CIRCLE_LEFT, PadState::CIRCLE_RIGHT]
    } else {
        [PadState::UP, PadState::DOWN, PadState::LEFT, PadState::RIGHT]
    };
    if set == IconSet::Keyboard {
        return match way {
            Some(way) => icon(&bound(wanted, way)?),
            None => quad(ways.map(|way| bound(wanted, way).and_then(|name| icon(&name)))),
        };
    }
    let name = if stick { "ls" } else { "dpad" };
    let suffix = match way {
        Some(way) if way == ways[0] => "_up",
        Some(way) if way == ways[1] => "_down",
        Some(way) if way == ways[2] => "_left",
        Some(way) if way == ways[3] => "_right",
        _ => "",
    };
    icon(&format!("{}_{name}{suffix}", prefix(set)))
}

/// the button font drawn anew at 4x: the controller's icons in its first three rows, the rest of it as it was
fn font(original: &RgbaImage, wanted: &Wanted) -> RgbaImage {
    let mut out = imageops::resize(original, original.width() * SCALE, original.height() * SCALE, imageops::FilterType::Nearest);
    // 18x18 cells, rows and columns side by side
    let cell = 18 * SCALE;
    let mut place = |col: u32, row: u32, art: Option<RgbaImage>| {
        if let Some(art) = art {
            clear(&mut out, col * cell, row * cell, cell, cell);
            put(&mut out, &art, col * cell, row * cell, cell, cell, 2);
        }
    };
    for (col, button) in [PadState::A, PadState::B, PadState::X, PadState::Y, PadState::L, PadState::R].into_iter().enumerate() {
        place(col as u32, 0, bound(wanted, button).and_then(|name| icon(&name)));
    }
    for (row, stick) in [(1, false), (2, true)] {
        let ways = if stick {
            [None, Some(PadState::CIRCLE_UP), Some(PadState::CIRCLE_DOWN), Some(PadState::CIRCLE_LEFT), Some(PadState::CIRCLE_RIGHT), None, None]
        } else {
            [None, Some(PadState::UP), Some(PadState::DOWN), Some(PadState::LEFT), Some(PadState::RIGHT), None, None]
        };
        let count = if stick { 6 } else { 7 };
        for (col, way) in ways.into_iter().take(count).enumerate() {
            place(col as u32, row, direction(wanted, stick, way));
        }
    }
    out
}

/// the HUD sheet drawn anew at 4x, the prompts' letters what this controller calls those buttons
fn sheet(original: &RgbaImage, wanted: &Wanted) -> RgbaImage {
    // the rest of the sheet as it was: the high-res pack's, or the game's pixel for pixel
    let (width, height) = (original.width() * SCALE, original.height() * SCALE);
    let hires = wanted
        .hires
        .as_ref()
        .and_then(|dir| image::open(dir.join(SHEET_PICTURE)).ok())
        .map(|picture| picture.to_rgba8())
        .filter(|picture| picture.dimensions() == (width, height));
    let mut out = hires.unwrap_or_else(|| imageops::resize(original, width, height, imageops::FilterType::Nearest));
    for (button, x, y) in LETTERS {
        let Some(glyph) = bound(wanted, button).and_then(|name| icon(&format!("glyph_{name}"))) else { continue };
        // the cell and the gap around it, up to the next one's
        clear(&mut out, (x - 2) * SCALE, (y - 1) * SCALE, 16 * SCALE, 16 * SCALE);
        put(&mut out, &glyph, x * SCALE, y * SCALE, 12 * SCALE, 14 * SCALE, 0);
    }
    out
}

/// makes the pack for these icons in `dir` (emptied first), None for the game's own or when the game's textures
/// can't be read
pub fn build(system: &System, dir: &Path, wanted: &Wanted) -> Option<PathBuf> {
    if wanted.set == IconSet::Original {
        return None;
    }
    let font_file = zakuro_core::mercs3d::rom_file(system, FONT)?;
    let sheet_file = zakuro_core::mercs3d::rom_file(system, SHEET)?;
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).ok()?;
    for (file, width, height, draw) in [
        (&font_file, 128, 128, font as fn(&RgbaImage, &Wanted) -> RgbaImage),
        (&sheet_file, 512, 256, sheet),
    ] {
        let original = decode(file, width, height)?;
        let name = pack_name(file, width, height)?;
        if let Err(error) = draw(&original, wanted).save(dir.join(&name)) {
            log::warn!("mercs3d: could not save the button icons, {error}");
            return None;
        }
    }
    Some(dir.to_path_buf())
}

/// the HUD sheet's picture in a pack, by the hash Citra takes of it
const SHEET_PICTURE: &str = "tex1_512x256_5830C1785D907BA5_0_mip0.png";

/// the icons' pack over the player's own (the game's mods folder's textures) over the high-res HUD pack, those
/// there are
pub fn apply(system: &mut System, icons: Option<&Path>, own: Option<&Path>, hires: Option<&Path>) -> bool {
    let layers = [icons, own, hires].map(|dir| dir.and_then(zakuro_gpu::pack::Pack::open));
    let pack = layers.into_iter().flatten().rev().reduce(|under, over| over.over(under));
    system.gpu.set_texture_pack(pack.map(Arc::new))
}

/// the picture a prompt shows for a console button in this set, the player's own icon as it is: a face or shoulder
/// button, or the D-pad (any way, or one)
pub fn prompt_picture(wanted: &Wanted, button: Option<PadState>, dpad_way: Option<PadState>) -> Option<RgbaImage> {
    if wanted.set == IconSet::Original {
        return None;
    }
    match button {
        Some(button) => icon(&bound(wanted, button)?),
        None => direction(wanted, false, dpad_way),
    }
}
