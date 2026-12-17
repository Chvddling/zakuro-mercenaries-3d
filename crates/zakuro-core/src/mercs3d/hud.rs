//! the match HUD's score, timer and combo counter, moved and resized live.
//!
//! The HUD is the rGUI resource id_merce\10_cockpit\cockpit_main.gui, run by a unit whose vtable is 0x0087BF58.
//! The unit keeps its 37 instances (cGUIInstance and kin, one per placed animation) in an array at +0xF8. Each
//! instance has the base cGUIObj fields: flags at +0x58, PosX/PosY at +0x90/+0x94, SclX/SclY at +0xA0/+0xA4, and
//! its animation's id at +0xD4. The property setters (FUN_001ED47C for PosX) write the field and set flag 0x10000,
//! which has the next update rebuild the instance's matrix (+0x08) and hand it to its children (FUN_002686CC);
//! writing a field without the flag changes nothing on screen. The game never writes these again in a match.
//!
//! Places are in the top screen's 400x240 pixels, as the .gui file has them.

use super::mem::Mem;
use crate::System;

const UNIT_VTABLE: u32 = 0x0087_BF58;
const INSTANCES: u32 = 0xF8;
const INSTANCE_COUNT: u32 = 37;
const OWNER: u32 = 0x48;
const FLAGS: u32 = 0x58;
const DIRTY: u32 = 0x1_0000;
const POS: u32 = 0x90;
const SCALE: u32 = 0xA0;
const ANIMATION: u32 = 0xD4;

/// the parts that can be moved, each one or more of the file's instances
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Score,
    Timer,
    Combo,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Score, Part::Timer, Part::Combo];

    /// where the part sits as the game has it, the point it moves and scales around
    pub fn anchor(self) -> [f32; 2] {
        match self {
            Part::Score => [50.0, 18.0],
            Part::Timer => [200.0, 12.0],
            Part::Combo => [400.0, 38.0],
        }
    }

    /// the box it takes up at scale 1, from its anchor: left, top, right, bottom
    pub fn extent(self) -> [f32; 4] {
        match self {
            Part::Score => [-44.0, -10.0, 42.0, 9.0],
            Part::Timer => [-60.0, -8.0, 60.0, 30.0],
            Part::Combo => [-102.0, -10.0, -18.0, 30.0],
        }
    }

    /// its instances: the animation id and its place in the file
    fn instances(self) -> &'static [(u32, [f32; 2])] {
        match self {
            // a_score
            Part::Score => &[(0x2F, [50.0, 18.0])],
            // a_time, a_time_add (the "+5 Sec." under it)
            Part::Timer => &[(0x28, [200.0, 12.0]), (0x29, [200.0, 46.0])],
            // aA_combo, a_combo_count, aA_combo_score, aA_bonus_time
            Part::Combo => &[(0x25, [400.0, 38.0]), (0x4A, [400.0, 60.0]), (0x45, [400.0, 60.0]), (0x44, [328.0, 17.0])],
        }
    }
}

/// where a part goes: its anchor's new place in top screen pixels and its size
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

impl Placement {
    pub fn default_for(part: Part) -> Placement {
        let [x, y] = part.anchor();
        Placement { x, y, scale: 1.0 }
    }
}

/// finds the cockpit and keeps it between frames
#[derive(Default)]
pub struct Hud {
    unit: Option<u32>,
    /// frames until the next search when there's none
    wait: u32,
}

impl Hud {
    /// puts the parts where they're asked to be, `None` for the game's own place. Searches for the cockpit once a
    /// second until a match has one. Returns whether it was found
    pub fn apply(&mut self, system: &mut System, placements: &[(Part, Option<Placement>)]) -> bool {
        let mut mem = Mem(system);
        if let Some(unit) = self.unit {
            if mem.u32(unit) != Some(UNIT_VTABLE) {
                self.unit = None;
            }
        }
        if self.unit.is_none() {
            if self.wait > 0 {
                self.wait -= 1;
                return false;
            }
            self.unit = find_unit(&mut mem);
            if self.unit.is_none() {
                self.wait = 60;
                return false;
            }
        }
        let Some(unit) = self.unit else { return false };
        let Some(array) = mem.ptr(unit + INSTANCES) else {
            self.unit = None;
            return false;
        };
        for index in 0..INSTANCE_COUNT {
            let Some(instance) = mem.ptr(array + index * 4) else { continue };
            if mem.u32(instance + OWNER) != Some(unit) {
                continue;
            }
            let Some(animation) = mem.u32(instance + ANIMATION) else { continue };
            for &(part, placement) in placements {
                let Some(&(_, home)) = part.instances().iter().find(|(id, _)| *id == animation) else { continue };
                let placement = placement.unwrap_or(Placement::default_for(part));
                let anchor = part.anchor();
                let pos = [placement.x + (home[0] - anchor[0]) * placement.scale, placement.y + (home[1] - anchor[1]) * placement.scale];
                set_fields(system, instance, pos, placement.scale);
                mem = Mem(system);
            }
        }
        true
    }

    /// forgets the cockpit, for a new match or a loaded state
    pub fn forget(&mut self) {
        self.unit = None;
        self.wait = 0;
    }
}

/// the fields written like the game's setters do: only when they change, the instance then marked to rebuild
fn set_fields(system: &mut System, instance: u32, pos: [f32; 2], scale: f32) {
    let mut mem = Mem(system);
    let now = [mem.u32(instance + POS), mem.u32(instance + POS + 4), mem.u32(instance + SCALE), mem.u32(instance + SCALE + 4)];
    let want = [pos[0].to_bits(), pos[1].to_bits(), scale.to_bits(), scale.to_bits()];
    if now.iter().zip(want).all(|(now, want)| *now == Some(want)) {
        return;
    }
    let Some(flags) = mem.u32(instance + FLAGS) else { return };
    if !system.memory.is_writable(instance, 0x100) {
        return;
    }
    for (offset, value) in [(POS, want[0]), (POS + 4, want[1]), (SCALE, want[2]), (SCALE + 4, want[3])] {
        system.memory.write32_privileged(instance + offset, value);
    }
    system.memory.write32_privileged(instance + FLAGS, flags | DIRTY);
}

/// the cockpit unit, by its vtable, on the application heap
fn find_unit(mem: &mut Mem) -> Option<u32> {
    scan_heap(mem, UNIT_VTABLE, is_cockpit)
}

/// the first object on the application heap w/ this vtable that passes the check: read a page at a time
pub(crate) fn scan_heap(mem: &mut Mem, vtable: u32, check: impl Fn(&mut Mem, u32) -> bool) -> Option<u32> {
    const START: u32 = 0x0800_0000;
    const END: u32 = 0x0C00_0000;
    const PAGE: u32 = 0x1000;
    let mut bytes = vec![0u8; PAGE as usize];
    let mut page = START;
    while page < END {
        if mem.0.memory.is_readable(page, PAGE) {
            mem.0.memory.read_bytes(page, &mut bytes);
            for (index, word) in bytes.chunks_exact(4).enumerate() {
                if u32::from_le_bytes([word[0], word[1], word[2], word[3]]) == vtable {
                    let object = page + index as u32 * 4;
                    if check(mem, object) {
                        return Some(object);
                    }
                }
            }
        }
        page += PAGE;
    }
    None
}

/// a live cockpit: its instance array's first entries are owned by it
fn is_cockpit(mem: &mut Mem, unit: u32) -> bool {
    let Some(array) = mem.ptr(unit + INSTANCES) else { return false };
    (0..4).any(|index| mem.ptr(array + index * 4).is_some_and(|instance| mem.u32(instance + OWNER) == Some(unit)))
}

/// a research helper: every GUI instance in the heap (the two instance classes), w/ its owner, flags, place, scale
/// and animation
pub fn probe_instances(system: &mut crate::System) -> String {
    let mut mem = Mem(system);
    let found = std::cell::RefCell::new(Vec::new());
    for vtable in [0x0085_C3EC, 0x0085_CBC8] {
        scan_heap(&mut mem, vtable, |_, object| {
            found.borrow_mut().push(object);
            false
        });
    }
    let mut text = String::new();
    for object in found.into_inner() {
        let owner = mem.u32(object + OWNER).unwrap_or(0);
        let owner_vt = mem.u32(owner).unwrap_or(0);
        let owner_class = mem.class_name(owner).unwrap_or_default();
        let flags = mem.u32(object + FLAGS).unwrap_or(0);
        let (x, y) = (mem.f32(object + POS).unwrap_or(0.0), mem.f32(object + POS + 4).unwrap_or(0.0));
        let (sx, sy) = (mem.f32(object + SCALE).unwrap_or(0.0), mem.f32(object + SCALE + 4).unwrap_or(0.0));
        let animation = mem.u32(object + ANIMATION).unwrap_or(0);
        let words: Vec<String> = (0..0x40).map(|i| format!("{:08X}", mem.u32(object + 0xD0 + i * 4).unwrap_or(0))).collect();
        text += &format!("{object:08X} owner {owner:08X} ({owner_vt:08X} {owner_class}) flags {flags:08X} pos {x:.1},{y:.1} scale {sx:.2},{sy:.2} anim {animation:X} | {}\n", words.join(" "));
    }
    text
}
