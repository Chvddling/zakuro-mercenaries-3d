//! mouse and keyboard play, in a match only (menus keep the frontend's own keyboard map):
//! - the movement keys are the circle pad; the game's strafe button (L) on its own key
//! - not aiming, the mouse turns the player (its facing written, controls::turn_player) and looks up and down (the
//!   look hook's pitch); aiming, it turns the player and moves the aim's pitch (+0xE48), the keys standing still
//! - right click aims (R), left click fires (Y while aiming); 1 2 3 take a gun (D-pad up/down taps, as the game
//!   cycles), Q and E the grenades (D-pad left/right, the grenade cave)
//! - grabbed (the player in a whole-body state: upper 0 w/o a lower state), the movement keys answer the prompts:
//!   up/left/down/right as the D-pad's (or X/Y/B/A w/ the face button prompts), left and right also as L and R,
//!   which no prompt counts as a wrong press (FUN_0049CA80 only checks the face and D-pad groups)
//!
//! Mouse movement is raw (winit's DeviceEvent::MouseMotion), in counts.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;
use zakuro_core::mercs3d::controls;
use zakuro_core::mercs3d::weapons::Weapons;
use zakuro_core::services::hid::{InputState, PadState};
use zakuro_core::System;

/// a key or a mouse button, saved as winit's key name ("KeyW") or "MouseLeft", "MouseRight", "MouseMiddle",
/// "MouseBack", "MouseForward"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bind {
    Key(KeyCode),
    Mouse(MouseButton),
}

impl Bind {
    pub fn name(self) -> String {
        match self {
            Bind::Key(code) => {
                let name = format!("{code:?}");
                name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit")).map(str::to_owned).unwrap_or(name)
            }
            Bind::Mouse(MouseButton::Left) => "Left click".into(),
            Bind::Mouse(MouseButton::Right) => "Right click".into(),
            Bind::Mouse(MouseButton::Middle) => "Middle click".into(),
            Bind::Mouse(MouseButton::Back) => "Mouse back".into(),
            Bind::Mouse(MouseButton::Forward) => "Mouse forward".into(),
            Bind::Mouse(MouseButton::Other(n)) => format!("Mouse {n}"),
        }
    }

    fn saved(self) -> String {
        match self {
            Bind::Key(code) => format!("{code:?}"),
            Bind::Mouse(MouseButton::Left) => "MouseLeft".into(),
            Bind::Mouse(MouseButton::Right) => "MouseRight".into(),
            Bind::Mouse(MouseButton::Middle) => "MouseMiddle".into(),
            Bind::Mouse(MouseButton::Back) => "MouseBack".into(),
            Bind::Mouse(MouseButton::Forward) => "MouseForward".into(),
            Bind::Mouse(MouseButton::Other(n)) => format!("Mouse{n}"),
        }
    }

    fn parse(text: &str) -> Option<Bind> {
        Some(match text {
            "MouseLeft" => Bind::Mouse(MouseButton::Left),
            "MouseRight" => Bind::Mouse(MouseButton::Right),
            "MouseMiddle" => Bind::Mouse(MouseButton::Middle),
            "MouseBack" => Bind::Mouse(MouseButton::Back),
            "MouseForward" => Bind::Mouse(MouseButton::Forward),
            other if other.starts_with("Mouse") => Bind::Mouse(MouseButton::Other(other[5..].parse().ok()?)),
            // winit's key names, as its serde has them
            other => Bind::Key(serde_json_key(other)?),
        })
    }
}

/// a KeyCode from its name, thru winit's serde (the "serde" feature names them as their variants)
fn serde_json_key(name: &str) -> Option<KeyCode> {
    KeyCode::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name)).ok()
}

impl Serialize for Bind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.saved())
    }
}

impl<'de> Deserialize<'de> for Bind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Bind, D::Error> {
        let text = String::deserialize(deserializer)?;
        Bind::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("no key or mouse button {text}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Aim,
    Shoot,
    Strafe,
    /// the B button
    Run,
    Weapon1,
    Weapon2,
    Weapon3,
    GrenadeLeft,
    GrenadeRight,
    /// melee and action prompts, Y when not aiming
    Action,
    Reload,
    FirstAid,
    Wesker,
    Pause,
}

impl Action {
    pub const ALL: [Action; 18] = [
        Action::Forward,
        Action::Back,
        Action::Left,
        Action::Right,
        Action::Aim,
        Action::Shoot,
        Action::Strafe,
        Action::Run,
        Action::Weapon1,
        Action::Weapon2,
        Action::Weapon3,
        Action::GrenadeLeft,
        Action::GrenadeRight,
        Action::Action,
        Action::Reload,
        Action::FirstAid,
        Action::Wesker,
        Action::Pause,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Forward => "Move forward",
            Action::Back => "Move back",
            Action::Left => "Move left",
            Action::Right => "Move right",
            Action::Aim => "Aim",
            Action::Shoot => "Shoot",
            Action::Strafe => "Strafe",
            Action::Run => "B button",
            Action::Weapon1 => "Weapon 1",
            Action::Weapon2 => "Weapon 2",
            Action::Weapon3 => "Weapon 3",
            Action::GrenadeLeft => "Grenade (D-pad left)",
            Action::GrenadeRight => "Grenade (D-pad right)",
            Action::Action => "Action / melee",
            Action::Reload => "Reload",
            Action::FirstAid => "First aid spray",
            Action::Wesker => "Wesker's ability",
            Action::Pause => "Pause",
        }
    }

    fn default_bind(self) -> Bind {
        use KeyCode::*;
        match self {
            Action::Forward => Bind::Key(KeyW),
            Action::Back => Bind::Key(KeyS),
            Action::Left => Bind::Key(KeyA),
            Action::Right => Bind::Key(KeyD),
            Action::Aim => Bind::Mouse(MouseButton::Right),
            Action::Shoot => Bind::Mouse(MouseButton::Left),
            Action::Strafe => Bind::Key(Space),
            Action::Run => Bind::Key(ShiftLeft),
            Action::Weapon1 => Bind::Key(Digit1),
            Action::Weapon2 => Bind::Key(Digit2),
            Action::Weapon3 => Bind::Key(Digit3),
            Action::GrenadeLeft => Bind::Key(KeyQ),
            Action::GrenadeRight => Bind::Key(KeyE),
            Action::Action => Bind::Key(KeyF),
            Action::Reload => Bind::Key(KeyR),
            Action::FirstAid => Bind::Key(KeyC),
            Action::Wesker => Bind::Key(KeyX),
            Action::Pause => Bind::Key(Escape),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseKeyboardSettings {
    pub enabled: bool,
    /// turning the player w/ the mouse, and looking up and down, in tenths of a degree a count
    pub turn_sensitivity: f32,
    /// moving the aim, the same
    pub aim_sensitivity: f32,
    pub invert_y: bool,
    pub binds: BTreeMap<Action, Bind>,
}

impl Default for MouseKeyboardSettings {
    fn default() -> MouseKeyboardSettings {
        MouseKeyboardSettings {
            enabled: true,
            turn_sensitivity: 1.2,
            aim_sensitivity: 0.8,
            invert_y: false,
            binds: Action::ALL.into_iter().map(|action| (action, action.default_bind())).collect(),
        }
    }
}

impl MouseKeyboardSettings {
    pub fn bind(&self, action: Action) -> Bind {
        self.binds.get(&action).copied().unwrap_or(action.default_bind())
    }
}

/// a degree a count at sensitivity 10
const DEGREES_PER_COUNT: f32 = 0.1;
/// how far the aim goes up and down w/o the camera's own limits, in degrees
const AIM_PITCH_LIMIT: f32 = 60.0;
/// how much of the way back to level the view goes each frame after aiming (at 60 frames a second)
const LEVEL_EASE: f32 = 0.12;

/// a frame of mouse and keyboard play, for replays: the actions held and pressed (bits in Action::ALL's order), the
/// mouse's movement
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MkFrame {
    pub held: u32,
    pub tapped: u32,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Default)]
pub struct MouseKeyboard {
    held: HashSet<Bind>,
    /// pressed since the last frame, so a tap shorter than a frame still counts
    tapped: HashSet<Bind>,
    /// raw mouse movement since the last frame
    motion: (f64, f64),
    /// the look's pitch, radians, positive looking down
    look_pitch: f32,
    /// easing back to level after aiming
    leveling: bool,
    /// a diagnostic: the facing the last turn left, and how many turns in a row didn't hold
    turned_to: Option<f32>,
    turns_lost: u32,
    was_aiming: bool,
    /// a gun asked for by its number: the slot, frames left trying
    weapon_wanted: Option<(u32, u32)>,
    /// the press of a D-pad tap toward it, frames
    tap: u32,
    /// it ran last frame: the look is its, the frontend's keyboard is off
    pub active: bool,
    /// the bindings window
    pub window_open: bool,
    pub rebinding: Option<Action>,
    /// the game paused by the pause key: the same key resumes it (the cursor's free over the pause menu)
    pub paused_here: bool,
    /// match frames since the pause key, till the game's pause shows
    since_pause: u32,
    /// frames left holding START, resuming
    pub start_taps: u32,
}

impl MouseKeyboard {
    pub fn key(&mut self, code: KeyCode, pressed: bool) {
        self.button(Bind::Key(code), pressed);
    }

    pub fn button(&mut self, bind: Bind, pressed: bool) {
        if pressed {
            if self.held.insert(bind) {
                self.tapped.insert(bind);
            }
        } else {
            self.held.remove(&bind);
        }
    }

    pub fn motion(&mut self, dx: f64, dy: f64) {
        self.motion.0 += dx;
        self.motion.1 += dy;
    }

    /// everything let go, the window's lost the keyboard
    pub fn release(&mut self) {
        self.held.clear();
        self.tapped.clear();
        self.motion = (0.0, 0.0);
    }

    fn down(&self, settings: &MouseKeyboardSettings, action: Action) -> bool {
        let bind = settings.bind(action);
        self.held.contains(&bind) || self.tapped.contains(&bind)
    }

    /// stops it, the look given back
    /// what this frame's play is, b4 it's used
    pub fn snapshot(&self, settings: &MouseKeyboardSettings) -> MkFrame {
        let mut frame = MkFrame { dx: self.motion.0, dy: self.motion.1, ..Default::default() };
        for (i, action) in Action::ALL.into_iter().enumerate() {
            let bind = settings.bind(action);
            if self.held.contains(&bind) {
                frame.held |= 1 << i;
            }
            if self.tapped.contains(&bind) {
                frame.tapped |= 1 << i;
            }
        }
        frame
    }

    /// a replay's frame of play in place of the player's own
    pub fn restore(&mut self, frame: MkFrame, settings: &MouseKeyboardSettings) {
        self.held.clear();
        self.tapped.clear();
        for (i, action) in Action::ALL.into_iter().enumerate() {
            if frame.held & (1 << i) != 0 {
                self.held.insert(settings.bind(action));
            }
            if frame.tapped & (1 << i) != 0 {
                self.tapped.insert(settings.bind(action));
            }
        }
        self.motion = (frame.dx, frame.dy);
    }

    /// what carries from frame to frame forgotten, so a recording and its playback start alike
    pub fn reset_play(&mut self) {
        self.look_pitch = 0.0;
        self.leveling = false;
        self.turned_to = None;
        self.turns_lost = 0;
        self.was_aiming = false;
        self.weapon_wanted = None;
        self.tap = 0;
        self.paused_here = false;
        self.since_pause = 0;
        self.start_taps = 0;
    }

    pub fn stop(&mut self, system: &mut System) {
        if self.active {
            controls::set_look_angles(system, false, 0.0, 0.0);
            self.active = false;
        }
        self.release();
        self.weapon_wanted = None;
    }

    /// a frame in a match: the keys and the mouse into the input, the turning and the aim written. `look_free` is
    /// false while the right stick looks around (the gamepad's look then). `dpad_prompts`: the prompts ask for the D-pad
    pub fn step(
        &mut self,
        system: &mut System,
        input: &mut InputState,
        settings: &MouseKeyboardSettings,
        player: Option<controls::PlayerNow>,
        dpad_prompts: bool,
        look_free: bool,
        vertical_degrees: f32,
    ) {
        self.active = true;
        if self.tapped.contains(&settings.bind(Action::Pause)) {
            self.paused_here = true;
            self.since_pause = 0;
        } else if self.paused_here {
            self.since_pause += 1;
            if self.since_pause > 30 {
                self.paused_here = false;
            }
        }
        let (dx, dy) = std::mem::take(&mut self.motion);
        let (dx, dy) = (dx as f32, if settings.invert_y { -dy } else { dy } as f32);
        let down = |action| self.down(settings, action);
        let (up, back, left, right) = (down(Action::Forward), down(Action::Back), down(Action::Left), down(Action::Right));

        if down(Action::Pause) {
            input.buttons |= PadState::START;
        }

        // grabbed: the movement keys answer the prompts
        let grabbed = player.is_some_and(|player| player.upper == 0 && player.lower == u32::MAX);
        if grabbed {
            let ways = if dpad_prompts {
                [PadState::UP, PadState::LEFT, PadState::DOWN, PadState::RIGHT]
            } else {
                [PadState::X, PadState::Y, PadState::B, PadState::A]
            };
            for (held, button) in [up, left, back, right].into_iter().zip(ways) {
                if held {
                    input.buttons |= button;
                }
            }
            if left {
                input.buttons |= PadState::L;
            }
            if right {
                input.buttons |= PadState::R;
            }
            // the keys the prompts show for the face buttons answer them too
            for (action, button) in [(Action::Action, PadState::Y), (Action::Run, PadState::B), (Action::FirstAid, PadState::A)] {
                if self.down(settings, action) {
                    input.buttons |= button;
                }
            }
            self.tapped.clear();
            return;
        }

        let aim_held = down(Action::Aim);
        if aim_held {
            input.buttons |= PadState::R;
            if down(Action::Shoot) {
                input.buttons |= PadState::Y;
            }
        }
        let aiming = player.is_some_and(|player| player.upper == 2 || player.upper == 3) && aim_held;

        // moving: the keys as the circle pad, still while aiming
        if !aim_held {
            let x = right as i32 as f32 - left as i32 as f32;
            let y = up as i32 as f32 - back as i32 as f32;
            let length = x.hypot(y);
            if length > 0.0 {
                input.circle_x = x / length;
                input.circle_y = y / length;
            }
        }
        for (action, button) in [
            (Action::Strafe, PadState::L),
            (Action::Run, PadState::B),
            (Action::GrenadeLeft, PadState::LEFT),
            (Action::GrenadeRight, PadState::RIGHT),
            (Action::FirstAid, PadState::A),
            (Action::Wesker, PadState::DEBUG),
        ] {
            if down(action) && !(action == Action::Strafe && aim_held) {
                input.buttons |= button;
            }
        }
        if down(Action::Action) && !aim_held {
            input.buttons |= PadState::Y;
        }
        if down(Action::Reload) {
            input.buttons |= PadState::R | PadState::B;
        }

        // the mouse
        let turn = settings.turn_sensitivity * DEGREES_PER_COUNT;
        let aim = settings.aim_sensitivity * DEGREES_PER_COUNT;
        // a diagnostic: turns that don't hold (something else sets the facing) are told to the log once
        if let (Some(expected), Some(now)) = (self.turned_to.take(), controls::player_yaw(system)) {
            let off = (now - expected).sin().abs();
            if off > 0.05 {
                self.turns_lost += 1;
                if self.turns_lost == 30 {
                    log::warn!(
                        "mouse and keyboard: the player's facing doesn't take the mouse's turns (off by {:.1} degrees); players: {}",
                        off.asin().to_degrees(),
                        zakuro_core::mercs3d::probe_players(system)
                    );
                }
            } else {
                self.turns_lost = 0;
            }
        }
        if aiming {
            controls::turn_player(system, -(dx * aim).to_radians());
            if let Some(pitch) = controls::aim_pitch(system).filter(|_| dy != 0.0) {
                // the gun and the aiming camera together, as far as the game lets the stick take them
                let fallback = AIM_PITCH_LIMIT.to_radians();
                let (low, high) = controls::aim_pitch_limits(system).unwrap_or((-fallback, fallback));
                controls::set_aim_pitch(system, (pitch + (dy * aim).to_radians()).clamp(low, high));
            }
        } else if player.is_some() {
            controls::turn_player(system, -(dx * turn).to_radians());
        }
        if dx.abs() > 2.0 && player.is_some() {
            self.turned_to = controls::player_yaw(system);
        }
        if look_free {
            let limit = vertical_degrees.to_radians();
            if aiming || aim_held {
                // the game takes the look's pitch as the aim's when the gun comes up: the look then rests
                if !self.was_aiming && player.is_some_and(|player| player.upper == 2) {
                    self.look_pitch = 0.0;
                }
            } else if self.was_aiming {
                // the gun down, the view starts from where it aimed and eases back to level
                self.look_pitch = controls::aim_pitch(system).unwrap_or(0.0).clamp(-limit, limit);
                self.leveling = true;
            } else if dy != 0.0 {
                // the mouse takes the view over again
                self.leveling = false;
                self.look_pitch = (self.look_pitch + (dy * turn).to_radians()).clamp(-limit, limit);
            } else if self.leveling {
                self.look_pitch *= 1.0 - LEVEL_EASE;
                if self.look_pitch.abs() < 0.002 {
                    self.look_pitch = 0.0;
                    self.leveling = false;
                }
            }
            controls::set_look_angles(system, true, self.look_pitch, 0.0);
        }
        self.was_aiming = aiming || (aim_held && self.was_aiming);

        // a gun by its number: taps of the D-pad the way the game cycles, until it's in hand
        for (action, slot) in [(Action::Weapon1, 0), (Action::Weapon2, 1), (Action::Weapon3, 2)] {
            if self.tapped.contains(&settings.bind(action)) {
                self.weapon_wanted = Some((slot, 90));
                self.tap = 0;
            }
        }
        if let Some((slot, left)) = self.weapon_wanted {
            match zakuro_core::mercs3d::weapons::weapons(system) {
                Some(weapons) if weapons.in_hand != slot && left > 0 && weapons.filled.get(slot as usize).copied().unwrap_or(false) => {
                    self.weapon_wanted = Some((slot, left - 1));
                    // a press, then let go long enough for the game to switch
                    if self.tap == 0 {
                        let button = toward(&weapons, slot);
                        input.buttons |= button;
                    }
                    self.tap = (self.tap + 1) % 12;
                }
                _ => self.weapon_wanted = None,
            }
        }
        self.tapped.clear();
    }
}

/// the D-pad button that gets to this gun sooner: Down takes the next, Up the one before
fn toward(weapons: &Weapons, slot: u32) -> PadState {
    let mut down_steps = 0;
    let mut now = *weapons;
    while let Some(next) = now.cycle(true) {
        down_steps += 1;
        if next == slot || down_steps > 3 {
            break;
        }
        now.in_hand = next;
    }
    let mut up_steps = 0;
    let mut now = *weapons;
    while let Some(next) = now.cycle(false) {
        up_steps += 1;
        if next == slot || up_steps > 3 {
            break;
        }
        now.in_hand = next;
    }
    if up_steps < down_steps {
        PadState::UP
    } else {
        PadState::DOWN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_shorter_way_to_a_gun() {
        let all = Weapons { in_hand: 0, last_gun: 0, filled: [true; 6] };
        assert_eq!(toward(&all, 1), PadState::DOWN);
        assert_eq!(toward(&all, 2), PadState::UP);
        let grenade = Weapons { in_hand: 4, last_gun: 2, filled: [true; 6] };
        assert_eq!(toward(&grenade, 0), PadState::DOWN);
    }

    #[test]
    fn binds_round_trip() {
        let settings = MouseKeyboardSettings::default();
        let text = toml::to_string(&settings).unwrap();
        let back: MouseKeyboardSettings = toml::from_str(&text).unwrap();
        assert_eq!(back, settings);
        assert_eq!(Bind::parse("KeyW"), Some(Bind::Key(KeyCode::KeyW)));
        assert_eq!(Bind::parse("MouseRight"), Some(Bind::Mouse(MouseButton::Right)));
    }
}
