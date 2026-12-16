//! the intro skipped: from boot straight to the main menu.
//!
//! The boot runs in aMerceTitle (vtable 0x0087EE60), a state machine at +0x1C whose current state index is at
//! +0x3C (0 Init, 1 Main, 2 Final, 3 SystemCheck, 4 GoreWarning, 5 CapcomLogo, 6 PressStart, 7 Demo, 8 MainMenu,
//! 9 Special, 10 OptionMain) and a controller phase at +0x4C (FUN_004DC098).

use super::mem::Mem;
use crate::System;

pub const TITLE_VTABLE: u32 = 0x0087_EE60;
const STATE: u32 = 0x3C;
const PHASE: u32 = 0x4C;

/// the title area on the heap, by its vtable
pub fn find_title(system: &mut System) -> Option<u32> {
    let mut mem = Mem(system);
    super::hud::scan_heap(&mut mem, TITLE_VTABLE, |_, _| true)
}

/// the title's state index and controller phase
pub fn title_state(system: &mut System, title: u32) -> Option<(u32, u32)> {
    let mut mem = Mem(system);
    if mem.u32(title)? != TITLE_VTABLE {
        return None;
    }
    Some((mem.u32(title + STATE)?, mem.u32(title + PHASE)?))
}

const STATES: u32 = 0x1C + 0x18;
const CAPCOM_LOGO: u32 = 5;
const PRESS_START: u32 = 6;
const FINAL: u32 = 2;
/// the logo state's timer, a float its timed phases count up to a limit (FUN_004E0700)
const LOGO_TIMER: u32 = 0x20;
/// past this, the title's own menu has its choice and loads the main menu: no more presses
const TITLE_CHOSEN: u32 = 12;

/// drives the boot to the main menu: the logo's timers run out at once, the warning, "press start" and the title's
/// menu ("The Mercenaries") get their buttons pressed. Only while the title area is there: it gives up when there's
/// no title within 15 seconds (a state loaded, say), and is done once the title gives way to the main menu, or
/// after two minutes. `stop` ends it, for the player's own buttons
#[derive(Default)]
pub struct IntroSkip {
    title: Option<u32>,
    seen_title: bool,
    done: bool,
    frames: u32,
}

impl IntroSkip {
    /// still going: pressing buttons now or looking for the title
    pub fn running(&self) -> bool {
        !self.done
    }

    /// pressing the buttons now, the title found
    pub fn driving(&self) -> bool {
        !self.done && self.title.is_some()
    }

    pub fn stop(&mut self) {
        self.done = true;
    }

    /// one frame: the buttons to give the game in place of the player's, None when it isn't driving
    pub fn step(&mut self, system: &mut System) -> Option<crate::services::hid::PadState> {
        use crate::services::hid::PadState;
        if self.done {
            return None;
        }
        self.frames += 1;
        if self.frames > 60 * 120 || (!self.seen_title && self.frames > 60 * 15) {
            self.done = true;
            return None;
        }
        if self.title.is_none() && self.frames % 15 == 0 {
            self.title = find_title(system);
        }
        let title = self.title?;
        let Some((state, phase)) = title_state(system, title) else {
            // the title gone: the main menu is loading
            self.title = None;
            self.done = self.seen_title;
            return None;
        };
        self.seen_title = true;
        if state == FINAL || (state == PRESS_START && phase >= TITLE_CHOSEN) {
            // chosen: hands off while the main menu loads, done when the title goes
            return Some(PadState::empty());
        }
        if state == CAPCOM_LOGO {
            let mut mem = Mem(system);
            let states = mem.ptr(title + STATES);
            if let Some(logo) = states.and_then(|states| mem.ptr(states + CAPCOM_LOGO * 4)) {
                if system.memory.is_writable(logo + LOGO_TIMER, 4) {
                    system.memory.write32_privileged(logo + LOGO_TIMER, 1.0e6f32.to_bits());
                }
            }
        }
        // a tap every 8 frames, Start and A by turns: Start for "press start", A for the warning and the menu
        Some(match self.frames % 16 {
            0 | 1 => PadState::START,
            8 | 9 => PadState::A,
            _ => PadState::empty(),
        })
    }
}

/// the current title state object's own phase (+0x1C), for tracing
pub fn state_phase(system: &mut System, title: u32) -> Option<u32> {
    let mut mem = Mem(system);
    let index = mem.u32(title + STATE)?;
    let states = mem.ptr(title + STATES)?;
    let state = mem.ptr(states + index * 4)?;
    mem.u32(state + 0x1C)
}
