//! Resident Evil: The Mercenaries 3D's own extras: the F2 panel, enemies on the minimap, the single screen layout,
//! choosing the starting point before a match, and tools for watching the enemies' AI at 30 and 60 updates a second

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use egui::{Color32, Pos2, Rect, RichText, Vec2};
use serde::{Deserialize, Serialize};
use zakuro_core::mercs3d::{self as game, controls, hud, Dot, Enemy, Screen, StartPoint};
use zakuro_core::services::hid::{InputState, PadState};
use zakuro_core::System;

pub use game::TITLE_ID;

/// where a part of the bottom screen shows over the top one in the single screen layout
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    pub show: bool,
    /// left and top edges, as fractions of the top screen's width and height
    pub x: f32,
    pub y: f32,
    /// height, as a fraction of the top screen's height
    pub size: f32,
    /// 0 invisible, 1 solid
    pub alpha: f32,
}

impl Default for Region {
    fn default() -> Region {
        Region { show: true, x: 0.0, y: 0.0, size: 0.3, alpha: 1.0 }
    }
}

/// the parts of the bottom screen, in its pixels: x, y, width, height
const MINIMAP_SOURCE: [f32; 4] = [166.0, 44.0, 150.0, 152.0];
const ITEMS_SOURCE: [f32; 4] = [2.0, 10.0, 138.0, 219.0];
/// the bottom screen's weapon grid: 64 point cells, slots 0 1 2 down the left column, 3 4 5 down the right
const CELL: f32 = 64.0;
const CELLS: [[f32; 2]; 6] = [[5.0, 12.0], [5.0, 87.0], [5.0, 162.0], [75.0, 12.0], [75.0, 87.0], [75.0, 162.0]];
/// how long a pressed D-pad arm stays lit
const FLASH: f32 = 0.25;

/// where the game's own score, timer or combo counter goes: its anchor in the top screen's 400x240 pixels, its size
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudPlace {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

impl Default for HudPlace {
    fn default() -> HudPlace {
        HudPlace { x: 0.0, y: 0.0, scale: 1.0 }
    }
}

impl HudPlace {
    fn game(part: hud::Part) -> HudPlace {
        let [x, y] = part.anchor();
        HudPlace { x, y, scale: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudLayout {
    /// off leaves all three where the game puts them
    pub custom: bool,
    pub score: HudPlace,
    pub timer: HudPlace,
    pub combo: HudPlace,
}

impl Default for HudLayout {
    fn default() -> HudLayout {
        HudLayout { custom: true, score: HudPlace::game(hud::Part::Score), timer: HudPlace::game(hud::Part::Timer), combo: HudPlace::game(hud::Part::Combo) }
    }
}

impl HudLayout {
    fn place(&mut self, part: hud::Part) -> &mut HudPlace {
        match part {
            hud::Part::Score => &mut self.score,
            hud::Part::Timer => &mut self.timer,
            hud::Part::Combo => &mut self.combo,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MercsSettings {
    /// during a match the top screen fills the window, the minimap and the items drawn over it
    pub single_screen: bool,
    /// the top screen at 16:9 in the single screen layout
    pub wide: bool,
    pub minimap: Region,
    /// the weapons: the D-pad, or the game's own grid; its place and size either way
    pub items: Region,
    /// the weapons as a D-pad: up and down the guns they switch to, left and right the grenades, the spray between
    pub weapon_dpad: bool,
    /// the game's score, timer and combo counter, moved and resized
    pub hud: HudLayout,
    /// enemies show as red squares on the minimap
    pub enemy_dots: bool,
    pub dot_size: f32,
    /// asks for the starting point before each match
    pub spawn_menu: bool,
    /// a starting point kept for a mission, by its id in hex: the point's index, -1 for random
    pub spawn: BTreeMap<String, i32>,
    /// 60 updates a second, the baked fixes on; off is the game's own 30
    pub sixty: bool,
    /// the clocks, real time against the game's
    pub clocks: bool,
    /// every enemy's state and place
    pub ai: bool,
    /// enemies walking in place get reported: a state saved and a line in stuck.log
    pub stuck_watch: bool,
    /// seconds of game time walking without getting anywhere before an enemy counts as stuck
    pub stuck_seconds: f32,
    pub controls: ControlSettings,
    pub camera: CameraSettings,
    /// enemies animate fully at any distance, not every 2nd to 4th update far away
    pub full_animation: bool,
    /// the boot goes straight to the main menu: warning, logos, "press start" and the title's menu passed by itself
    pub skip_intro: bool,
    /// mouse and keyboard play in a match
    pub mouse_keyboard: crate::mercs3d_mouse::MouseKeyboardSettings,
    /// the look of the game's button pictures, the prompts' letters and the button font
    pub button_icons: crate::mercs3d_icons::IconSet,
    /// the HUD's textures from the high-res pack, when it's there
    pub hires_hud: bool,
    /// the game's half pixel blur over each frame left out, it only softens and ghosts a picture drawn scaled
    /// (its dither for the 16 bit screen always is, see zakuro_gpu::raster::ImageCleanup)
    pub remove_blur: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSettings {
    /// RE5's type B: the left trigger aims, the right trigger fires, the right stick aims
    pub type_b: bool,
    /// no melee prompts (kicks, suplexes) while the gun's up; needs the melee gate in code.ips
    pub ignore_melee_aiming: bool,
    /// the button prompts (the grab escapes) on the D-pad, as the game's control type C has them
    pub dpad_prompts: bool,
    /// the right stick looks around when not aiming, the view going back when it's let go
    pub right_stick_look: bool,
    pub invert_look_x: bool,
    pub invert_look_y: bool,
    /// radial deadzone on the aiming stick, 0 to 1 of its travel, the rest stretched over the whole range
    pub aim_deadzone: f32,
    /// 0 off, toward 1 the aim follows the stick more slowly
    pub aim_smoothing: f32,
    /// RE5's controller aiming (on by default): 10% deadzone, half speed for fine aim, speeding up while the stick is held all the way
    pub re5_aim: bool,
    /// RE5 aiming's top speed, degrees a second (the game's own is about 108)
    pub aim_speed: f32,
    /// RE5 look around: how much of the way to the stick's angle the view goes each 30th of a second ("camera speed")
    pub look_smoothing: f32,
    /// RE5 look around: the stick's push is multiplied by this before it's an angle ("camera sensitivity")
    pub look_sensitivity: f32,
}

impl Default for ControlSettings {
    fn default() -> ControlSettings {
        ControlSettings {
            type_b: false,
            ignore_melee_aiming: true,
            dpad_prompts: true,
            right_stick_look: true,
            invert_look_x: false,
            invert_look_y: false,
            aim_deadzone: 0.15,
            aim_smoothing: 0.0,
            re5_aim: true,
            aim_speed: controls::AIM_DEGREES,
            look_smoothing: 0.35,
            look_sensitivity: 1.0,
        }
    }
}

/// FOVs in degrees, distances in the game's units (centimeters), behind the player
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraSettings {
    /// off leaves the game's camera (and the [higher fov] patch) alone
    pub custom: bool,
    pub fov_standing: f32,
    pub fov_moving: f32,
    pub fov_running: f32,
    pub fov_aiming: f32,
    pub fov_first_person: f32,
    pub distance_standing: f32,
    pub distance_moving: f32,
    pub distance_running: f32,
    pub distance_aiming: f32,
    /// how far the right stick turns the view, degrees
    pub look_sideways: f32,
    pub look_vertical: f32,
}

impl Default for CameraSettings {
    /// what the game shows w/ the [higher fov] patch, the FOVs 1.4 times the game's own
    fn default() -> CameraSettings {
        CameraSettings {
            custom: true,
            fov_standing: 49.0,
            fov_moving: 49.0,
            fov_running: 49.0,
            fov_aiming: 42.0,
            fov_first_person: 30.0,
            distance_standing: 120.0,
            distance_moving: 120.0,
            distance_running: 120.0,
            distance_aiming: 70.0,
            look_sideways: 60.0,
            look_vertical: 36.0,
        }
    }
}

impl Default for MercsSettings {
    fn default() -> MercsSettings {
        MercsSettings {
            single_screen: true,
            wide: true,
            minimap: Region { show: true, x: 0.779, y: 0.012, size: 0.344, alpha: 1.0 },
            items: Region { show: true, x: 0.0, y: 0.677, size: 0.323, alpha: 1.0 },
            weapon_dpad: true,
            hud: HudLayout::default(),
            enemy_dots: true,
            dot_size: 3.0,
            spawn_menu: true,
            spawn: BTreeMap::new(),
            sixty: true,
            clocks: false,
            ai: false,
            stuck_watch: false,
            stuck_seconds: 4.0,
            controls: ControlSettings::default(),
            camera: CameraSettings::default(),
            full_animation: true,
            remove_blur: true,
            skip_intro: true,
            button_icons: crate::mercs3d_icons::IconSet::default(),
            mouse_keyboard: crate::mercs3d_mouse::MouseKeyboardSettings::default(),
            hires_hud: true,
        }
    }
}

impl MercsSettings {
    fn load(path: &Path) -> MercsSettings {
        std::fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    fn save(&self, path: &Path) {
        let written = toml::to_string_pretty(self).map_err(|error| error.to_string()).and_then(|text| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
            }
            std::fs::write(path, text).map_err(|error| error.to_string())
        });
        if let Err(error) = written {
            log::warn!("could not save {}, {error}", path.display());
        }
    }
}

/// an enemy as the AI watch follows it
struct Tracked {
    enemy: Enemy,
    /// game seconds when its state last changed
    state_since: f64,
    /// where it last moved from, and when, in game seconds
    anchor: [f32; 3],
    anchor_at: f64,
    stuck: bool,
    /// reported already, once per enemy per match
    reported: bool,
}

/// the starting point question, while the game waits for the answer
pub struct SpawnAsk {
    mission: u32,
    points: Vec<StartPoint>,
    /// the highlighted choice: a point, or points.len() for random
    selected: usize,
    remember: bool,
    /// the buttons held last frame, so a press counts once
    held: PadState,
}

/// what the panel asks the program to do
pub enum Request {
    Pause(bool),
    Step,
    Toast(String),
    /// start the game again (after the save file changed under it)
    Reset,
    /// the game was set to another state (a replay began or ended): the sound and the pacing start over
    StateChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelTab {
    Settings,
    Replays,
}

pub struct Mercs {
    pub settings: MercsSettings,
    path: Option<PathBuf>,
    /// where stuck states and the log go
    reports: Option<PathBuf>,
    /// where the button icons' pack is made, and the player's own texture pack
    icons_dir: Option<PathBuf>,
    own_textures: Option<PathBuf>,
    /// the high-res HUD pack (data folder's mercs3d/hud-hires), the game's HUD textures upscaled
    hires_dir: Option<PathBuf>,
    /// the bindings the frontend has now, and the icons last made for
    pad_keys: Option<(crate::settings::PadButtons, crate::settings::Keys)>,
    icons_made: Option<crate::mercs3d_icons::Wanted>,
    /// frames run since the game started
    ran: u64,
    /// mouse and keyboard play
    pub mk: crate::mercs3d_mouse::MouseKeyboard,
    /// a match's pause menu is up
    match_paused: bool,
    /// match replays: recording the match, the list, the one being watched
    pub replays: crate::mercs3d_replay::Replays,
    tab: PanelTab,
    /// the replay whose name and note are being edited, and the one asked about deleting
    editing_replay: Option<usize>,
    deleting_replay: Option<usize>,
    /// where the seek bar's being dragged to
    seek_drag: Option<u64>,
    /// frames mouse and keyboard play has gone w/o finding the player, to tell the log once a match
    mk_lost: u32,
    /// the game's button prompts, taken out of the picture last frame, and the player's icons drawn in their place
    prompts: Vec<zakuro_gpu::raster::PromptSprite>,
    prompt_textures: HashMap<String, Option<egui::TextureHandle>>,
    pub panel_open: bool,
    screen: Screen,
    dots: Vec<Dot>,
    tracked: HashMap<u32, Tracked>,
    order: Vec<u32>,
    player: Option<[f32; 3]>,
    // the clocks, since the match started
    real: f64,
    game_time: f64,
    frames: u64,
    timer: Option<f32>,
    timer_start: Option<f32>,
    last_update: Option<Instant>,
    /// the rStartPosition already asked about
    handled_start: u32,
    pub spawn: Option<SpawnAsk>,
    /// the bottom screen's picture for the single screen layout
    bottom: Option<egui::TextureHandle>,
    bottom_pixels: Option<zakuro_core::Screen>,
    /// the item pack as of the last frame
    weapons: Option<game::weapons::Weapons>,
    /// when each D-pad arm was last pressed: up, down, left, right
    flashes: [Option<Instant>; 4],
    held_dpad: PadState,
    /// the frame rate setting the game was last given
    applied_sixty: Option<bool>,
    /// the player, as of the last frame
    player_now: Option<controls::PlayerNow>,
    /// how much the player walks and runs, smoothed: 0 standing to 1 moving, 0 walking to 1 running
    moving: f32,
    running: f32,
    /// type B and the aiming stick
    remap: controls::Remap,
    /// the save unlock asks once more
    unlock_confirm: bool,
    /// RE5 style look around
    look: controls::Re5Look,
    /// the aim speed the game was last given
    applied_aim_speed: Option<f32>,
    /// what the game was last given, to put the game's own back once when a setting goes off
    applied_camera: bool,
    applied_look: bool,
    applied_animation: Option<bool>,
    /// melee gate and D-pad prompts as last written
    applied_melee: Option<(bool, bool)>,
    /// the game's cockpit, to move its parts
    hud: hud::Hud,
    /// dragging the HUD's pieces about over the top screen
    pub editing: bool,
    /// the boot driven to the main menu
    intro: Option<game::intro::IntroSkip>,
    /// a drag changed the layout, saved once it's let go
    layout_dirty: bool,
}

impl Mercs {
    pub fn new(config_dir: Option<PathBuf>, data_dir: Option<PathBuf>) -> Mercs {
        let path = config_dir.map(|dir| dir.join("mercs3d.toml"));
        let settings = path.as_deref().map(MercsSettings::load).unwrap_or_default();
        let intro = settings.skip_intro.then(game::intro::IntroSkip::default);
        Mercs {
            intro,
            settings,
            path,
            reports: data_dir.as_ref().map(|dir| dir.join("mercs3d")),
            icons_dir: data_dir.as_ref().map(|dir| dir.join("mercs3d").join("button-icons")),
            own_textures: data_dir.as_ref().map(|dir| zakuro_core::mods::textures(dir, TITLE_ID)),
            hires_dir: data_dir.as_ref().map(|dir| dir.join("mercs3d").join("hud-hires")),
            pad_keys: None,
            icons_made: None,
            ran: 0,
            mk: crate::mercs3d_mouse::MouseKeyboard::default(),
            match_paused: false,
            replays: crate::mercs3d_replay::Replays::new(data_dir.as_deref()),
            tab: PanelTab::Settings,
            editing_replay: None,
            deleting_replay: None,
            seek_drag: None,
            mk_lost: 0,
            prompts: Vec::new(),
            prompt_textures: HashMap::new(),
            // ZAKURO_MERCS_PANEL=1 opens the panel from the start, for looking at it w/o a keyboard
            panel_open: std::env::var_os("ZAKURO_MERCS_PANEL").is_some(),
            screen: Screen::Other,
            dots: Vec::new(),
            tracked: HashMap::new(),
            order: Vec::new(),
            player: None,
            real: 0.0,
            game_time: 0.0,
            frames: 0,
            timer: None,
            timer_start: None,
            last_update: None,
            handled_start: 0,
            spawn: None,
            bottom: None,
            bottom_pixels: None,
            weapons: None,
            flashes: [None; 4],
            held_dpad: PadState::empty(),
            applied_sixty: None,
            player_now: None,
            moving: 0.0,
            running: 0.0,
            remap: controls::Remap::default(),
            unlock_confirm: false,
            look: controls::Re5Look::default(),
            applied_aim_speed: None,
            applied_camera: false,
            applied_look: false,
            applied_animation: None,
            applied_melee: None,
            hud: hud::Hud::default(),
            // ZAKURO_MERCS_EDIT=1 starts in the layout editor, for looking at it w/o a keyboard
            editing: std::env::var_os("ZAKURO_MERCS_EDIT").is_some(),
            layout_dirty: false,
        }
    }

    fn save(&self) {
        // a replay's settings stand in for the player's while it plays
        if self.replays.playing() {
            return;
        }
        if let Some(path) = &self.path {
            self.settings.save(path);
        }
    }

    /// the game waits on the starting point question
    /// the boot being fast forwarded to the main menu
    pub fn skipping_intro(&self) -> bool {
        self.intro.as_ref().is_some_and(game::intro::IntroSkip::driving)
    }

    pub fn holding(&self) -> bool {
        self.spawn.is_some()
    }

    /// the top screen alone fills the window right now
    pub fn single_screen_now(&self) -> bool {
        self.settings.single_screen && matches!(self.screen, Screen::Match | Screen::Results)
    }

    /// the top screen's width at a height of 240 in the single screen layout
    pub fn single_screen_width(&self) -> Option<f32> {
        self.settings.wide.then_some(240.0 * 16.0 / 9.0)
    }

    pub fn reset_clocks(&mut self) {
        self.real = 0.0;
        self.game_time = 0.0;
        self.frames = 0;
        self.timer_start = None;
    }

    /// before each frame: the controller remapped for the game (type B, the aiming stick, R3 for Wesker's dash),
    /// and the camera, looking around and the other settings written into it. The right stick's click comes in as
    /// the Debug button, which the patched dash reads
    /// mouse and keyboard play now: on, and in a match
    pub fn plays_mouse_keyboard(&self) -> bool {
        self.settings.mouse_keyboard.enabled && self.screen == Screen::Match
    }

    /// the cursor locked and hidden: playing w/ the mouse, nothing of ours over the game
    pub fn wants_cursor_locked(&self) -> bool {
        !self.replays.playing() && self.plays_mouse_keyboard() && !self.panel_open && !self.editing && !self.mk.window_open
    }

    /// a key for mouse and keyboard play, or for a binding waiting for one; true when it's taken
    pub fn mk_key(&mut self, code: winit::keyboard::KeyCode, pressed: bool) -> bool {
        if let Some(action) = self.mk.rebinding {
            if pressed {
                self.mk.rebinding = None;
                if code != winit::keyboard::KeyCode::Escape {
                    self.settings.mouse_keyboard.binds.insert(action, crate::mercs3d_mouse::Bind::Key(code));
                    self.save();
                }
            }
            return true;
        }
        let bound = self.settings.mouse_keyboard.binds.values().any(|bind| *bind == crate::mercs3d_mouse::Bind::Key(code));
        // a replay plays its own keys
        if self.replays.playing() {
            return false;
        }
        if !self.plays_mouse_keyboard() {
            // the pause key over the game's pause it brought up resumes
            if pressed && self.mk.paused_here && self.match_paused && self.settings.mouse_keyboard.bind(crate::mercs3d_mouse::Action::Pause) == crate::mercs3d_mouse::Bind::Key(code) {
                self.mk.start_taps = 12;
                return true;
            }
            // a key let go after the match ended still lets go
            if !pressed {
                self.mk.key(code, false);
            }
            return false;
        }
        self.mk.key(code, pressed);
        bound
    }

    /// a mouse button the same way
    pub fn mk_button(&mut self, button: winit::event::MouseButton, pressed: bool) -> bool {
        let bind = crate::mercs3d_mouse::Bind::Mouse(button);
        if let Some(action) = self.mk.rebinding {
            if pressed {
                self.mk.rebinding = None;
                self.settings.mouse_keyboard.binds.insert(action, bind);
                self.save();
            }
            return true;
        }
        if self.replays.playing() {
            return false;
        }
        if !self.plays_mouse_keyboard() {
            if !pressed {
                self.mk.button(bind, false);
            }
            return false;
        }
        self.mk.button(bind, pressed);
        true
    }

    /// the frontend's bindings, for the button icons
    pub fn bindings(&mut self, pad: &crate::settings::PadButtons, keys: &crate::settings::Keys) {
        if self.pad_keys.as_ref().is_none_or(|(p, k)| p != pad || k != keys) {
            self.pad_keys = Some((pad.clone(), keys.clone()));
        }
    }

    /// the keys mouse and keyboard play has for the console buttons the prompts show, when it's on
    fn mouse_keyboard_icons(&self) -> Vec<(u32, String)> {
        use crate::mercs3d_mouse::{Action, Bind};
        let mk = &self.settings.mouse_keyboard;
        if !mk.enabled {
            return Vec::new();
        }
        let name = |action: Action| match mk.bind(action) {
            Bind::Key(code) => format!("{code:?}"),
            Bind::Mouse(winit::event::MouseButton::Left) => "MouseLeft".into(),
            Bind::Mouse(winit::event::MouseButton::Right) => "MouseRight".into(),
            Bind::Mouse(_) => "MouseMiddle".into(),
        };
        let mut list = vec![
            (PadState::Y, Action::Action),
            (PadState::B, Action::Run),
            (PadState::A, Action::FirstAid),
            (PadState::L, Action::Strafe),
            (PadState::R, Action::Aim),
            // grab escapes on the D-pad and the circle pad: the movement keys
            (PadState::UP, Action::Forward),
            (PadState::DOWN, Action::Back),
            (PadState::LEFT, Action::Left),
            (PadState::RIGHT, Action::Right),
            (PadState::CIRCLE_UP, Action::Forward),
            (PadState::CIRCLE_DOWN, Action::Back),
            (PadState::CIRCLE_LEFT, Action::Left),
            (PadState::CIRCLE_RIGHT, Action::Right),
        ];
        // grab escapes on the face buttons: X has no key of its own, the forward key answers it
        if !self.settings.controls.dpad_prompts {
            list.push((PadState::X, Action::Forward));
        }
        list.into_iter().map(|(button, action)| (button.bits(), name(action))).collect()
    }

    /// the button icons made again when the set or the bindings change, once the game's running
    fn update_icons(&mut self, system: &mut System) {
        let Some((pad, keys)) = self.pad_keys.clone() else { return };
        let hires = self.hires_dir.clone().filter(|dir| self.settings.hires_hud && dir.is_dir());
        let wanted = crate::mercs3d_icons::Wanted { set: self.settings.button_icons, pad, keys, mouse_keyboard: self.mouse_keyboard_icons(), hires: hires.clone() };
        if self.icons_made.as_ref() == Some(&wanted) || self.ran < 30 {
            return;
        }
        let made = self.icons_dir.as_deref().and_then(|dir| crate::mercs3d_icons::build(system, dir, &wanted));
        let own = self.own_textures.clone();
        let drawn = crate::mercs3d_icons::apply(system, made.as_deref(), own.as_deref(), hires.as_deref());
        if wanted.set != crate::mercs3d_icons::IconSet::Original && !drawn {
            log::info!("mercs3d: the button icons need the 3D drawn on the GPU");
        }
        self.icons_made = Some(wanted);
        self.prompt_textures.clear();
    }

    pub fn before_frame(&mut self, system: &mut System, input: &mut InputState) {
        self.ran += 1;
        self.update_icons(system);
        if let Some(intro) = &mut self.intro {
            // any button of the player's own hands the boot back to them
            if !input.buttons.is_empty() && intro.driving() {
                intro.stop();
            }
            if let Some(buttons) = intro.step(system) {
                *input = InputState { buttons, ..Default::default() };
            }
            if !intro.running() {
                self.intro = None;
            }
        }
        // the pause key again, over the game's pause: START, to resume
        if self.mk.start_taps > 0 {
            self.mk.start_taps -= 1;
            input.buttons |= PadState::START;
        }
        // the frame's input recorded, or a replay's in its place
        loop {
            let frame = crate::mercs3d_replay::Frame { input: *input, mk: self.mk.snapshot(&self.settings.mouse_keyboard) };
            match self.replays.before_frame(system, &frame, &self.settings) {
                crate::mercs3d_replay::Step::Live => break,
                crate::mercs3d_replay::Step::Play(frame, settings) => {
                    if let Some(settings) = *settings {
                        self.settings = settings;
                    }
                    *input = frame.input;
                    self.mk.restore(frame.mk, &self.settings.mouse_keyboard);
                    break;
                }
                crate::mercs3d_replay::Step::Reloaded => {
                    self.read_screen(system);
                    self.replay_reset();
                }
            }
        }
        let in_match = self.screen == Screen::Match;
        let player = if in_match { self.player_now } else { None };
        let settings = self.settings.controls.clone();
        let dpad = input.buttons & (PadState::UP | PadState::DOWN | PadState::LEFT | PadState::RIGHT);
        for (index, arm) in [PadState::UP, PadState::DOWN, PadState::LEFT, PadState::RIGHT].into_iter().enumerate() {
            if dpad.contains(arm) && !self.held_dpad.contains(arm) {
                self.flashes[index] = Some(Instant::now());
            }
        }
        self.held_dpad = dpad;
        let (right_x, right_y) = (input.c_stick_x, input.c_stick_y);
        let remap = controls::RemapSettings {
            type_b: settings.type_b,
            re5_aim: settings.re5_aim,
            aim_deadzone: settings.aim_deadzone,
            aim_smoothing: settings.aim_smoothing,
        };
        let aim_held = self.remap.apply(input, in_match, &remap);
        let aim_speed = if settings.re5_aim { settings.aim_speed / controls::AIM_DEGREES } else { 1.0 };
        if self.applied_aim_speed != Some(aim_speed) || self.frames % 60 == 0 {
            controls::set_aim_speed(system, aim_speed);
            self.applied_aim_speed = Some(aim_speed);
        }

        // mouse and keyboard: the look is the mouse's while the right stick rests
        let look_free = right_x.hypot(right_y) < 0.3;
        if self.plays_mouse_keyboard() {
            // a diagnostic: mouse and keyboard play can't turn or aim a player it doesn't find
            if self.player_now.is_none() {
                self.mk_lost += 1;
                if self.mk_lost == 120 {
                    log::warn!("mouse and keyboard: no player to turn or aim for 2 seconds; players: {}", game::probe_players(system));
                }
            } else {
                if self.mk_lost >= 120 {
                    log::info!("mouse and keyboard: the player is found again");
                }
                self.mk_lost = 0;
            }
            let mk = self.settings.mouse_keyboard.clone();
            let vertical = self.settings.camera.look_vertical;
            self.mk.step(system, input, &mk, player, settings.dpad_prompts, look_free, vertical);
        } else if self.mk.active {
            self.mk.stop(system);
        }
        let mouse_looks = self.mk.active && look_free;
        let walk_stick = input.circle_x.hypot(input.circle_y);

        // RE5's look around and aim start (controls::Re5Look): the stick's place is the view's angle, eased there
        // and back; when the gun comes up the player turns to where the camera looked
        if settings.right_stick_look && in_match && !mouse_looks {
            let camera = &self.settings.camera;
            let look = controls::LookSettings {
                sideways_degrees: camera.look_sideways,
                vertical_degrees: camera.look_vertical,
                snappiness: settings.look_smoothing,
                sensitivity: settings.look_sensitivity,
                invert_x: settings.invert_look_x,
                invert_y: settings.invert_look_y,
            };
            // only the game's aim state proper (2), not the fire state that lingers after the button's let go
            let game_aiming = player.is_some_and(|player| player.upper == 2);
            self.look.step(system, (right_x, right_y), aim_held, game_aiming, &look);
            self.applied_look = true;
        } else if self.applied_look {
            self.look.stop(system);
            self.applied_look = false;
        }

        // the camera: standing, moving and running blend into each other
        let moving = player.is_some_and(|player| player.moving() && walk_stick > 0.3);
        let running = ((walk_stick - 0.6) / 0.3).clamp(0.0, 1.0);
        self.moving += (if moving { 1.0 } else { 0.0 } - self.moving) * 0.12;
        self.running += (if moving { running } else { 0.0 } - self.running) * 0.12;
        let camera = &self.settings.camera;
        if camera.custom {
            let mix = |stand: f32, walk: f32, run: f32| stand + (walk + (run - walk) * self.running - stand) * self.moving;
            let values = controls::CameraValues {
                fov: mix(camera.fov_standing, camera.fov_moving, camera.fov_running),
                distance: mix(camera.distance_standing, camera.distance_moving, camera.distance_running),
                aim_fov: camera.fov_aiming,
                aim_distance: camera.distance_aiming,
                first_person_fov: camera.fov_first_person,
                look_sideways: camera.look_sideways,
                look_vertical: camera.look_vertical,
            };
            if in_match || !self.applied_camera {
                self.applied_camera = controls::set_camera(system, &values, true) || self.applied_camera;
            }
        } else if self.applied_camera {
            controls::reset_camera(system);
            self.applied_camera = false;
        }

        system.gpu.set_image_cleanup(zakuro_gpu::raster::ImageCleanup { no_dither: true, no_blur: self.settings.remove_blur });
        // the game's prompts give way to the player's icons, drawn over at the window's resolution
        system.gpu.set_take_prompts(self.settings.button_icons != crate::mercs3d_icons::IconSet::Original);
        if self.applied_animation != Some(self.settings.full_animation) || self.frames % 60 == 0 {
            controls::set_animation_lod(system, self.settings.full_animation);
            self.applied_animation = Some(self.settings.full_animation);
        }
        if in_match {
            let layout = self.settings.hud;
            let placements = hud::Part::ALL.map(|part| {
                let place = match part {
                    hud::Part::Score => layout.score,
                    hud::Part::Timer => layout.timer,
                    hud::Part::Combo => layout.combo,
                };
                (part, layout.custom.then_some(hud::Placement { x: place.x, y: place.y, scale: place.scale }))
            });
            self.hud.apply(system, &placements);
        } else {
            self.hud.forget();
        }
        let gates = (settings.ignore_melee_aiming, settings.dpad_prompts);
        if self.applied_melee != Some(gates) || self.frames % 60 == 0 {
            controls::set_melee_gate(system, settings.ignore_melee_aiming);
            controls::set_dpad_prompts(system, settings.dpad_prompts);
            self.applied_melee = Some(gates);
        }
    }

    /// which screen the game's on, and the player, read from the game
    fn read_screen(&mut self, system: &mut System) {
        self.screen = game::screen(system);
        self.match_paused = self.screen == Screen::Other && zakuro_core::mercs3d::match_paused(system);
        self.player_now = (self.screen == Screen::Match).then(|| controls::player_now(system)).flatten();
        // while the starting points wait for the players, the match is still loading, the old cockpit left up
        if self.screen == Screen::Match && game::start_points(system).is_some_and(|(_, _, points)| points.iter().all(|point| !point.used)) {
            self.screen = Screen::Other;
        }
    }

    /// what the controls carry from frame to frame, set the same way a recording starts and its playback does
    fn replay_reset(&mut self) {
        self.remap = controls::Remap::default();
        self.look = controls::Re5Look::default();
        self.mk.reset_play();
        self.mk.active = false;
        self.moving = 0.0;
        self.running = 0.0;
        self.frames = 0;
        self.applied_aim_speed = None;
        self.applied_camera = false;
        self.applied_look = false;
        self.applied_animation = None;
        self.applied_melee = None;
        self.applied_sixty = None;
    }

    /// a save state was loaded: no recording goes on, a replay being watched stops where it is
    pub fn state_loaded(&mut self) {
        self.replays.interrupted();
        if let Some(playback) = self.replays.playback.take() {
            self.settings = playback.own_settings;
        }
        self.replay_reset();
    }

    /// how fast the frontend should run while a replay plays
    pub fn replay_pace(&self) -> Option<crate::mercs3d_replay::Pace> {
        self.replays.pace()
    }

    fn watch_replay(&mut self, system: &mut System, index: usize, requests: &mut Vec<Request>) {
        let Some(entry) = self.replays.list.get(index).cloned() else { return };
        match self.replays.watch(system, &entry, &self.settings) {
            Ok(()) => {
                self.read_screen(system);
                self.replay_reset();
                self.panel_open = false;
                requests.push(Request::StateChanged);
                log::info!("replay: watching {}", entry.dir.display());
            }
            Err(error) => requests.push(Request::Toast(format!("The replay can't be played: {error}"))),
        }
    }

    fn stop_replay(&mut self, system: &mut System, requests: &mut Vec<Request>) {
        if let Some(settings) = self.replays.stop_watching(system) {
            self.settings = settings;
            self.read_screen(system);
            self.replay_reset();
            self.seek_drag = None;
            requests.push(Request::StateChanged);
        }
    }

    /// the Replays tab: the saved replays, newest first
    fn replays_tab(&mut self, ui: &mut egui::Ui, system: &mut System, requests: &mut Vec<Request>) {
        ui.label("A replay is saved when a match ends on the results screen: time up with a rank, or every enemy down. Dying, quitting, restarting or loading a state drops it.");
        ui.horizontal(|ui| {
            if self.replays.recording.is_some() {
                ui.label(RichText::new("● Recording this match").color(Color32::from_rgb(230, 70, 60)));
            }
            if let Some(root) = self.replays.root().map(Path::to_owned) {
                if ui.button("Open the replays folder").clicked() {
                    match std::fs::create_dir_all(&root) {
                        Ok(()) => crate::show_folder(&root),
                        Err(error) => requests.push(Request::Toast(format!("The replays folder can't be made: {error}"))),
                    }
                }
            }
            if ui.button("Refresh").clicked() {
                self.replays.refresh();
            }
        });
        ui.separator();
        if self.replays.list.is_empty() {
            ui.label(RichText::new("No replays yet.").weak());
            return;
        }
        let mut watch = None;
        let mut delete = None;
        let mut save_meta = None;
        let playing = self.replays.playing();
        egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.7).show(ui, |ui| {
            for (index, entry) in self.replays.list.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let meta = &mut entry.meta;
                    ui.label(RichText::new(meta.title()).strong());
                    // the default title already says who and where
                    if !meta.name.is_empty() {
                        ui.label(meta_default_title(meta));
                    }
                    let seconds = meta.seconds.max(0.0) as u32;
                    let when = chrono::DateTime::from_timestamp(meta.recorded, 0)
                        .map(|time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default();
                    ui.label(RichText::new(format!("Score {} · {}:{:02} · {when} · {:.0} MB", meta.score, seconds / 60, seconds % 60, entry.size as f64 / 1e6)).weak());
                    if !meta.note.is_empty() && self.editing_replay != Some(index) {
                        ui.label(RichText::new(&meta.note).italics());
                    }
                    if self.editing_replay == Some(index) {
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            let hint = meta_default_title(meta);
                            ui.add(egui::TextEdit::singleline(&mut meta.name).hint_text(hint));
                        });
                        ui.label("Note");
                        ui.add(egui::TextEdit::multiline(&mut meta.note).desired_rows(2));
                        if ui.button("Done").clicked() {
                            save_meta = Some(index);
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!playing, egui::Button::new("▶ Watch")).clicked() {
                            watch = Some(index);
                        }
                        if self.editing_replay != Some(index) && ui.button("Rename / note").clicked() {
                            self.editing_replay = Some(index);
                        }
                        if self.deleting_replay == Some(index) {
                            ui.label("Delete it?");
                            if ui.button("Delete").clicked() {
                                delete = Some(index);
                            }
                            if ui.button("Keep").clicked() {
                                self.deleting_replay = None;
                            }
                        } else if ui.add_enabled(!playing, egui::Button::new("Delete")).clicked() {
                            self.deleting_replay = Some(index);
                        }
                    });
                });
            }
        });
        if let Some(index) = save_meta {
            self.editing_replay = None;
            if let Some(entry) = self.replays.list.get(index) {
                if let Err(error) = entry.save_meta() {
                    requests.push(Request::Toast(format!("The replay's name couldn't be saved: {error}")));
                }
            }
        }
        if let Some(index) = delete {
            self.deleting_replay = None;
            self.editing_replay = None;
            if let Err(error) = self.replays.delete(index) {
                requests.push(Request::Toast(format!("The replay couldn't be deleted: {error}")));
            }
        }
        if let Some(index) = watch {
            self.watch_replay(system, index, requests);
        }
    }

    /// the controls of the replay being watched: where it is, the seek bar, the speed
    fn replay_window(&mut self, ctx: &egui::Context, system: &mut System, requests: &mut Vec<Request>) {
        let Some(playback) = &mut self.replays.playback else { return };
        let fps = if self.settings.sixty { 60.0 } else { 30.0 };
        let clock = |frame: u64| {
            let seconds = (frame as f32 / fps) as u32;
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        let mut stop = false;
        let mut restart = false;
        egui::Window::new("Replay")
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -12.0))
            .title_bar(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(playback.entry.meta.title()).strong());
                    if playback.seeking() {
                        ui.spinner();
                        ui.label("Seeking…");
                    } else if playback.ended() {
                        ui.label("The end");
                    }
                });
                let total = playback.frames();
                let mut at = self.seek_drag.unwrap_or(playback.at.min(total));
                ui.horizontal(|ui| {
                    ui.label(format!("{} / {}", clock(at), clock(total)));
                    ui.spacing_mut().slider_width = 440.0;
                    let response = ui.add(egui::Slider::new(&mut at, 0..=total).show_value(false));
                    if response.dragged() || response.changed() {
                        self.seek_drag = Some(at);
                    }
                    if response.drag_stopped() || response.clicked() || (response.changed() && !response.dragged()) {
                        playback.seek(at);
                        self.seek_drag = None;
                    }
                });
                ui.horizontal(|ui| {
                    let label = if playback.paused || playback.ended() { "▶ Play" } else { "⏸ Pause" };
                    if ui.button(label).clicked() {
                        if playback.ended() {
                            restart = true;
                        } else {
                            playback.paused = !playback.paused;
                        }
                    }
                    ui.separator();
                    for speed in [0.5, 1.0, 2.0, 4.0] {
                        ui.selectable_value(&mut playback.speed, speed, format!("{speed}x"));
                    }
                    ui.separator();
                    if ui.button("⟲ Start over").clicked() {
                        restart = true;
                    }
                    if ui.button("✖ Exit replay").clicked() {
                        stop = true;
                    }
                });
            });
        if restart {
            self.replays.restart();
        }
        if stop {
            self.stop_replay(system, requests);
        }
    }

    /// after each frame the game ran
    pub fn update(&mut self, system: &mut System) -> Vec<Request> {
        let mut requests = Vec::new();
        if self.applied_sixty != Some(self.settings.sixty) || self.frames % 30 == 0 {
            game::set_sixty(system, self.settings.sixty);
            self.applied_sixty = Some(self.settings.sixty);
        }
        let now = Instant::now();
        let wall = self.last_update.map_or(0.0, |last| now.duration_since(last).as_secs_f64().min(0.1));
        self.last_update = Some(now);
        self.check_start(system);
        self.read_screen(system);
        self.prompts = system.gpu.take_prompts();
        // a match starting is recorded from here on, from the same start a playback has
        if self.replays.after_frame(system, self.screen, self.match_paused) {
            self.replay_reset();
        }
        if let Some(notice) = self.replays.notice.take() {
            requests.push(Request::Toast(notice));
        }

        let in_match = self.screen == Screen::Match;
        if in_match {
            self.real += wall;
            self.frames += 1;
            self.timer = game::match_timer(system);
            if self.timer_start.is_none() {
                self.timer_start = self.timer;
            }
            // the game's own time is what its match timer counted, it stops w/ the game; real time stands in w/o it
            // (the step in sMain can't be added up, the frame limiter leaves it half measured between updates at 30)
            self.game_time = match (self.timer_start, self.timer) {
                (Some(start), Some(now)) if start >= now => f64::from(start - now),
                _ => self.real,
            };
        }

        let wants_enemies = self.settings.ai || self.settings.stuck_watch || self.settings.enemy_dots;
        self.dots = if self.settings.enemy_dots && in_match { game::minimap_dots(system) } else { Vec::new() };
        if wants_enemies && in_match {
            self.player = game::player_position(system);
            let list = game::enemies(system);
            self.track(list, system, &mut requests);
        }

        self.weapons = (in_match && self.settings.weapon_dpad).then(|| game::weapons::weapons(system)).flatten();
        // the bottom screen's picture, only while it's drawn over the top screen
        self.bottom_pixels = (self.single_screen_now() && self.screen == Screen::Match && (self.settings.minimap.show || self.settings.items.show))
            .then(|| system.read_screen_scaled(zakuro_common::Screen::Bottom));
        requests
    }

    /// the player's icons where the game's prompts were: each prompt's filled shape, w/ the letter or arrow on it
    fn paint_prompts(&mut self, ctx: &egui::Context, top: Rect) {
        use zakuro_gpu::raster::{PromptCell, PromptShape};
        if self.prompts.is_empty() {
            return;
        }
        let Some(wanted) = self.icons_made.clone() else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("mercs3d prompts")));
        let to_window = |[left, top_, right, bottom]: [f32; 4]| {
            Rect::from_min_max(
                Pos2::new(top.left() + left / 400.0 * top.width(), top.top() + top_ / 240.0 * top.height()),
                Pos2::new(top.left() + right / 400.0 * top.width(), top.top() + bottom / 240.0 * top.height()),
            )
        };
        let centre = |rect: [f32; 4]| ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
        let inside = |rect: [f32; 4], (x, y): (f32, f32)| x >= rect[0] && x <= rect[2] && y >= rect[1] && y <= rect[3];
        let prompts = std::mem::take(&mut self.prompts);
        for fill in &prompts {
            let PromptCell::Fill(shape) = fill.cell else { continue };
            let on = prompts.iter().filter(|sprite| !matches!(sprite.cell, PromptCell::Fill(_) | PromptCell::Outline(_)) && inside(fill.rect, centre(sprite.rect)));
            let (mut button, mut way) = (None, None);
            for sprite in on {
                match sprite.cell {
                    PromptCell::Letter(index) => {
                        button = [PadState::A, PadState::B, PadState::X, PadState::Y, PadState::L, PadState::R].get(index as usize).copied();
                    }
                    PromptCell::Arrow => {
                        let ((x, y), (cx, cy)) = (centre(sprite.rect), centre(fill.rect));
                        way = Some(if (x - cx).abs() > (y - cy).abs() {
                            if x < cx { PadState::LEFT } else { PadState::RIGHT }
                        } else if y < cy {
                            PadState::UP
                        } else {
                            PadState::DOWN
                        });
                    }
                    _ => {}
                }
            }
            // a D-pad prompt w/o a letter, a face or shoulder button's w/ one
            if shape != PromptShape::Cross && button.is_none() {
                continue;
            }
            let key = format!("{:?}|{:?}", button.map(|b| b.bits()), way.map(|w| w.bits()));
            let texture = self
                .prompt_textures
                .entry(key.clone())
                .or_insert_with(|| {
                    let picture = crate::mercs3d_icons::prompt_picture(&wanted, button, way)?;
                    let image = egui::ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture.as_raw());
                    Some(ctx.load_texture(format!("mercs3d prompt {key}"), image, egui::TextureOptions::LINEAR))
                })
                .clone();
            let Some(texture) = texture else { continue };
            // the icon square in the shape's box, a little larger than the game's shape, as the art has its own margin
            let rect = to_window(fill.rect);
            let side = rect.width().max(rect.height()) * 1.15;
            let [w, h] = texture.size().map(|n| n as f32);
            let fit = side / w.max(h);
            let size = Vec2::new(w * fit, h * fit);
            let alpha = fill.alpha.clamp(0.0, 1.0);
            painter.image(
                texture.id(),
                Rect::from_center_size(rect.center(), size),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::from_white_alpha((alpha * 255.0) as u8),
            );
        }
        self.prompts = prompts;
    }

    /// the weapon D-pad, its tiles the game's own grid cells: up and down the guns they'd switch to, left and right
    /// the grenades (slots 5 and 4), the spray in the middle
    fn paint_dpad(&self, painter: &egui::Painter, texture: &egui::TextureHandle, top: Rect, region: Region, weapons: game::weapons::Weapons) {
        let side = region.size * top.height();
        let origin = Pos2::new(top.left() + region.x * top.width(), top.top() + region.y * top.height());
        // laid out in 300 units: tiles of 96, the middle 88 across
        let unit = side / 300.0;
        let alpha = region.alpha;
        let tile = |left: f32, top_: f32, size: f32| Rect::from_min_size(origin + Vec2::new(left, top_) * unit, Vec2::splat(size * unit));
        let cell_uv = |slot: u32| {
            let [x, y] = CELLS[slot as usize];
            Rect::from_min_size(Pos2::new(x / 320.0, y / 240.0), Vec2::new(CELL / 320.0, CELL / 240.0))
        };
        let lit = |index: usize| self.flashes[index].is_some_and(|at| at.elapsed().as_secs_f32() < FLASH);
        let orange = Color32::from_rgb(255, 138, 61);
        let arm = |rect: Rect, slot: Option<u32>, dim: bool, index: usize| {
            match slot {
                Some(slot) => {
                    let shade = if dim { 0.45 } else { 1.0 } * alpha;
                    painter.image(texture.id(), rect, cell_uv(slot), Color32::from_white_alpha((shade * 255.0) as u8));
                }
                None => {
                    painter.rect_filled(rect, 10.0 * unit, Color32::from_rgba_unmultiplied(30, 30, 32, (alpha * 0.6 * 255.0) as u8));
                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, "—", egui::FontId::monospace(28.0 * unit), Color32::from_gray(150).gamma_multiply(alpha));
                }
            }
            if lit(index) {
                painter.rect_stroke(rect, 10.0 * unit, egui::Stroke::new(4.0 * unit, orange.gamma_multiply(alpha)), egui::StrokeKind::Outside);
            }
        };
        arm(tile(102.0, 0.0, 96.0), weapons.cycle(false), false, 0);
        arm(tile(102.0, 204.0, 96.0), weapons.cycle(true), false, 1);
        arm(tile(0.0, 102.0, 96.0), Some(5), !weapons.filled[5], 2);
        arm(tile(204.0, 102.0, 96.0), Some(4), !weapons.filled[4], 3);
        // the spray, ringed in green
        let middle = tile(106.0, 106.0, 88.0);
        let shade = if weapons.filled[3] { 1.0 } else { 0.45 } * alpha;
        painter.image(texture.id(), middle, cell_uv(3), Color32::from_white_alpha((shade * 255.0) as u8));
        let green = if weapons.filled[3] { Color32::from_rgb(143, 209, 79) } else { Color32::from_gray(90) };
        painter.rect_stroke(middle, 16.0 * unit, egui::Stroke::new(3.0 * unit, green.gamma_multiply(alpha)), egui::StrokeKind::Inside);
    }

    fn track(&mut self, list: Vec<Enemy>, system: &mut System, requests: &mut Vec<Request>) {
        let now = self.game_time;
        let seen: Vec<u32> = list.iter().map(|enemy| enemy.object).collect();
        self.tracked.retain(|object, _| seen.contains(object));
        self.order = seen;
        let mut newly_stuck = Vec::new();
        for enemy in list {
            if enemy.chicken {
                continue;
            }
            let entry = self.tracked.entry(enemy.object).or_insert_with(|| Tracked {
                enemy: enemy.clone(),
                state_since: now,
                anchor: enemy.position,
                anchor_at: now,
                stuck: false,
                reported: false,
            });
            if entry.enemy.state != enemy.state || entry.enemy.class != enemy.class {
                entry.state_since = now;
                entry.anchor = enemy.position;
                entry.anchor_at = now;
                entry.stuck = false;
            }
            let moved = ((enemy.position[0] - entry.anchor[0]).powi(2) + (enemy.position[2] - entry.anchor[2]).powi(2)).sqrt();
            if moved > 30.0 {
                entry.anchor = enemy.position;
                entry.anchor_at = now;
                entry.stuck = false;
            }
            let walking = enemy.state_name.contains("Walk") || enemy.state_name.contains("Run");
            let stuck = walking && now - entry.anchor_at >= f64::from(self.settings.stuck_seconds);
            if stuck && !entry.stuck && !entry.reported && self.settings.stuck_watch {
                entry.reported = true;
                newly_stuck.push(enemy.clone());
            }
            entry.stuck = stuck;
            entry.enemy = enemy;
        }
        for enemy in newly_stuck {
            let text = self.report_stuck(&enemy, system);
            requests.push(Request::Toast(text));
        }
    }

    /// writes a line to stuck.log and saves a state beside it
    fn report_stuck(&self, enemy: &Enemy, system: &mut System) -> String {
        let Some(dir) = &self.reports else { return "an enemy got stuck, but there's no folder to report to".into() };
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let mission = game::start_points(system).map(|(id, _, _)| game::mission_name(id)).unwrap_or_else(|| "mission ?".into());
        let state_file = dir.join("stuck").join(format!("{stamp}-{}.state", enemy.class));
        let saved = system.save_state().and_then(|bytes| {
            std::fs::create_dir_all(state_file.parent().expect("in a folder")).map_err(|error| error.to_string())?;
            std::fs::write(&state_file, bytes).map_err(|error| error.to_string())
        });
        let line = format!(
            "{stamp} {mission} {} {:08X} state {} {} (before {}) at {:.0} {:.0} {:.0}, player {}, {} fps, game time {:.1}s, real {:.1}s, timer {}, state {}\n",
            enemy.class,
            enemy.object,
            enemy.state.map_or("?".into(), |state| state.to_string()),
            enemy.state_name,
            enemy.previous.map_or("?".into(), |state| state.to_string()),
            enemy.position[0],
            enemy.position[1],
            enemy.position[2],
            self.player.map_or("?".into(), |p| format!("{:.0} {:.0} {:.0}", p[0], p[1], p[2])),
            if self.settings.sixty { 60 } else { 30 },
            self.game_time,
            self.real,
            self.timer.map_or("?".into(), clock),
            match &saved {
                Ok(()) => state_file.display().to_string(),
                Err(error) => format!("not saved, {error}"),
            }
        );
        let _ = std::fs::create_dir_all(dir);
        use std::io::Write;
        if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("stuck.log")) {
            let _ = log.write_all(line.as_bytes());
        }
        log::warn!("stuck enemy: {}", line.trim_end());
        format!("{} looks stuck, state saved to the mercs3d folder", enemy.class)
    }

    /// a fresh set of starting points: a kept choice goes in, otherwise the question comes up
    fn check_start(&mut self, system: &mut System) {
        if self.spawn.is_some() {
            return;
        }
        let Some((mission, start, points)) = game::start_points(system) else {
            self.handled_start = 0;
            return;
        };
        // someone spawned: the next time every point is free, it's another match
        if points.iter().any(|point| point.used) {
            self.handled_start = 0;
            return;
        }
        if start == self.handled_start {
            return;
        }
        self.handled_start = start;
        self.reset_clocks();
        self.tracked.clear();
        if game::in_coop(system) {
            return;
        }
        match self.settings.spawn.get(&format!("{mission:04x}")) {
            Some(&kept) => {
                if let Ok(index) = usize::try_from(kept) {
                    if index < points.len() {
                        game::choose_start_point(system, &points, index);
                        log::info!("{} starting point {}", game::mission_name(mission), index + 1);
                    }
                }
            }
            None if self.settings.spawn_menu => {
                self.spawn = Some(SpawnAsk { mission, points, selected: 0, remember: false, held: PadState::all() });
            }
            None => {}
        }
    }

    /// the answer to the starting point question: a point, or none for random
    fn answer(&mut self, system: &mut System, chosen: Option<usize>) {
        let Some(ask) = self.spawn.take() else { return };
        if let Some(index) = chosen {
            game::choose_start_point(system, &ask.points, index);
        }
        if ask.remember {
            self.settings.spawn.insert(format!("{:04x}", ask.mission), chosen.map_or(-1, |index| index as i32));
            self.save();
        }
        log::info!("{} starting point {}", game::mission_name(ask.mission), chosen.map_or("random".into(), |index| (index + 1).to_string()));
    }

    /// the controller answers the starting point question: left and right choose, Y keeps the choice, A goes
    pub fn spawn_input(&mut self, system: &mut System, buttons: PadState) {
        let Some(ask) = &mut self.spawn else { return };
        let pressed = buttons & !ask.held;
        ask.held = buttons;
        let choices = ask.points.len() + 1;
        if pressed.intersects(PadState::LEFT) {
            ask.selected = (ask.selected + choices - 1) % choices;
        }
        if pressed.intersects(PadState::RIGHT) {
            ask.selected = (ask.selected + 1) % choices;
        }
        if pressed.intersects(PadState::Y) {
            ask.remember = !ask.remember;
        }
        if pressed.intersects(PadState::A) {
            let chosen = (ask.selected < ask.points.len()).then_some(ask.selected);
            self.answer(system, chosen);
        }
    }

    /// the panel, the overlays and the question, `top` and `bottom` where the screens are, in points
    pub fn ui(&mut self, ctx: &egui::Context, system: Option<&mut System>, top: Option<Rect>, bottom: Option<Rect>, fps: f32, paused: bool) -> Vec<Request> {
        let mut requests = Vec::new();
        let Some(system) = system else { return requests };
        if self.mk.window_open {
            self.bindings_window(ctx);
        }

        if let Some(top) = top {
            self.paint_prompts(ctx, top);
        }

        // the single screen layout's pieces of the bottom screen
        if let (Some(top), Some((pixels, width, height))) = (top, self.bottom_pixels.take()) {
            let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &pixels);
            let texture = match &mut self.bottom {
                Some(texture) => {
                    texture.set(image, egui::TextureOptions::LINEAR);
                    texture.clone()
                }
                None => self.bottom.insert(ctx.load_texture("mercs3d bottom", image, egui::TextureOptions::LINEAR)).clone(),
            };
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("mercs3d single screen")));
            for (region, source, minimap) in [(self.settings.items, ITEMS_SOURCE, false), (self.settings.minimap, MINIMAP_SOURCE, true)] {
                if !region.show || region.alpha <= 0.0 {
                    continue;
                }
                if !minimap && self.settings.weapon_dpad {
                    if let Some(weapons) = self.weapons {
                        self.paint_dpad(&painter, &texture, top, region, weapons);
                        continue;
                    }
                }
                let height = region.size * top.height();
                let width = height * source[2] / source[3];
                let rect = Rect::from_min_size(Pos2::new(top.left() + region.x * top.width(), top.top() + region.y * top.height()), Vec2::new(width, height));
                let uv = Rect::from_min_size(Pos2::new(source[0] / 320.0, source[1] / 240.0), Vec2::new(source[2] / 320.0, source[3] / 240.0));
                painter.image(texture.id(), rect, uv, Color32::from_white_alpha((region.alpha * 255.0) as u8));
                if minimap {
                    // the dots go where they'd be on the bottom screen, moved with the minimap
                    let scale = width / source[2];
                    let place = |x: f32, y: f32| Pos2::new(rect.left() + (x - source[0]) * scale, rect.top() + (y - source[1]) * scale);
                    self.paint_dots(&painter, place, scale, region.alpha);
                }
            }
        } else if let Some(bottom) = bottom.filter(|_| self.screen == Screen::Match) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("mercs3d dots")));
            let scale = bottom.width() / 320.0;
            let place = |x: f32, y: f32| Pos2::new(bottom.left() + x * scale, bottom.top() + y * scale);
            self.paint_dots(&painter, place, scale, 1.0);
        }

        if self.editing {
            match top {
                Some(top) => self.edit_layout(ctx, top),
                None => self.editing = false,
            }
        }
        if self.settings.clocks || self.settings.ai {
            self.debug_overlay(ctx);
        }
        self.spawn_window(ctx, system);
        if self.replays.playing() {
            self.replay_window(ctx, system, &mut requests);
        }
        if self.panel_open {
            self.panel(ctx, system, fps, paused, &mut requests);
        }
        requests
    }

    /// the mouse and keyboard bindings: each action's key or button, clicked to take the next one pressed
    fn bindings_window(&mut self, ctx: &egui::Context) {
        use crate::mercs3d_mouse::Action;
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Mouse and keyboard bindings").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label("Click a binding, then press the key or mouse button for it. Escape leaves it as it was.");
            ui.add_space(4.0);
            egui::Grid::new("mercs3d bindings").num_columns(2).spacing([24.0, 4.0]).striped(true).show(ui, |ui| {
                for action in Action::ALL {
                    ui.label(action.label());
                    let waiting = self.mk.rebinding == Some(action);
                    let text = if waiting { "press a key…".to_owned() } else { self.settings.mouse_keyboard.bind(action).name() };
                    let used_twice = !waiting
                        && Action::ALL.iter().filter(|other| self.settings.mouse_keyboard.bind(**other) == self.settings.mouse_keyboard.bind(action)).count() > 1;
                    let button = egui::Button::new(if used_twice { RichText::new(text).color(Color32::from_rgb(255, 170, 60)) } else { RichText::new(text) })
                        .min_size(Vec2::new(140.0, 0.0))
                        .selected(waiting);
                    let response = ui.add(button);
                    let response = if used_twice { response.on_hover_text("Bound to another action too") } else { response };
                    if response.clicked() {
                        self.mk.rebinding = Some(action);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Grabbed, the movement keys answer the prompts: up/left/down/right as the D-pad's (or the face buttons), left and right also as L and R.").weak().size(11.0));
            ui.horizontal(|ui| {
                if ui.button("Default bindings").clicked() {
                    self.settings.mouse_keyboard.binds = crate::mercs3d_mouse::MouseKeyboardSettings::default().binds;
                    self.mk.rebinding = None;
                    changed = true;
                }
                if ui.button("Done").clicked() {
                    self.mk.window_open = false;
                    self.mk.rebinding = None;
                }
            });
        });
        if !open {
            self.mk.window_open = false;
            self.mk.rebinding = None;
        }
        if changed {
            self.save();
        }
    }

    /// the layout editor over the top screen: every piece a box, dragged to move, its corner dragged to resize
    fn edit_layout(&mut self, ctx: &egui::Context, top: Rect) {
        let before = self.settings.clone();
        let (sx, sy) = (top.width() / 400.0, top.height() / 240.0);
        let to_screen = |x: f32, y: f32| Pos2::new(top.left() + x * sx, top.top() + y * sy);
        let orange = Color32::from_rgb(255, 150, 40);
        egui::Area::new(egui::Id::new("mercs3d layout")).order(egui::Order::Foreground).fixed_pos(top.min).show(ctx, |ui| {
            ui.set_min_size(top.size());
            let painter = ui.painter().clone();
            painter.rect_filled(top, 0.0, Color32::from_black_alpha(60));
            let handle = 12.0;
            // one box: its rect, its name; returns the body's drag and the corner's drag, in points
            let boxed = |ui: &mut egui::Ui, rect: Rect, name: &str| -> (Vec2, Vec2) {
                let body = ui.interact(rect, egui::Id::new(("mercs3d box", name)), egui::Sense::drag());
                let corner_rect = Rect::from_center_size(rect.right_bottom(), Vec2::splat(handle));
                let corner = ui.interact(corner_rect, egui::Id::new(("mercs3d corner", name)), egui::Sense::drag());
                let hot = body.hovered() || body.dragged() || corner.hovered() || corner.dragged();
                let color = if hot { orange } else { Color32::WHITE };
                painter.rect_filled(rect, 4.0, color.gamma_multiply(0.12));
                painter.rect_stroke(rect, 4.0, egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
                painter.rect_filled(corner_rect, 2.0, color);
                painter.text(rect.left_top() + Vec2::new(4.0, -2.0), egui::Align2::LEFT_BOTTOM, name, egui::FontId::proportional(13.0), color);
                if body.hovered() || body.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if corner.hovered() || corner.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
                (if body.dragged() { body.drag_delta() } else { Vec2::ZERO }, if corner.dragged() { corner.drag_delta() } else { Vec2::ZERO })
            };

            // the game's own score, timer and combo counter
            if self.settings.hud.custom {
                for (part, name) in [(hud::Part::Score, "Score"), (hud::Part::Timer, "Timer"), (hud::Part::Combo, "Combo")] {
                    let place = self.settings.hud.place(part);
                    let [l, t, r, b] = part.extent();
                    let rect = Rect::from_min_max(to_screen(place.x + l * place.scale, place.y + t * place.scale), to_screen(place.x + r * place.scale, place.y + b * place.scale));
                    let (moved, corner) = boxed(ui, rect, name);
                    place.x += moved.x / sx;
                    place.y += moved.y / sy;
                    if corner != Vec2::ZERO {
                        // the corner grows the box from its top left, the anchor shifting with it
                        let height = (b - t) * place.scale * sy;
                        let scale = (place.scale * (height + corner.y) / height).clamp(0.3, 4.0);
                        let (left, top_edge) = (place.x + l * place.scale, place.y + t * place.scale);
                        place.scale = scale;
                        place.x = left - l * scale;
                        place.y = top_edge - t * scale;
                    }
                }
            }

            // the pieces of the bottom screen drawn over the top one
            if self.single_screen_now() || self.settings.single_screen {
                let dpad = self.settings.weapon_dpad;
                for (minimap, name) in [(true, "Minimap"), (false, if dpad { "Weapons" } else { "Items" })] {
                    let region = if minimap { &mut self.settings.minimap } else { &mut self.settings.items };
                    if !region.show {
                        continue;
                    }
                    let source = if minimap { MINIMAP_SOURCE } else { ITEMS_SOURCE };
                    let height = region.size * top.height();
                    let width = if !minimap && dpad { height } else { height * source[2] / source[3] };
                    let rect = Rect::from_min_size(Pos2::new(top.left() + region.x * top.width(), top.top() + region.y * top.height()), Vec2::new(width, height));
                    let (moved, corner) = boxed(ui, rect, name);
                    region.x += moved.x / top.width();
                    region.y += moved.y / top.height();
                    if corner != Vec2::ZERO {
                        region.size = ((height + corner.y) / top.height()).clamp(0.05, 1.0);
                    }
                }
            }
        });

        egui::Window::new("HUD layout")
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(top.center_bottom() - Vec2::new(0.0, 12.0))
            .show(ctx, |ui| {
                ui.label("Drag a box to move it, drag its corner to resize it.");
                if !self.single_screen_now() || self.screen != Screen::Match {
                    ui.label(RichText::new("Start a match to see the game's own pieces move with the boxes.").weak().size(11.0));
                }
                ui.horizontal(|ui| {
                    if ui.button("Reset").clicked() {
                        let defaults = MercsSettings::default();
                        self.settings.hud = HudLayout { custom: self.settings.hud.custom, ..defaults.hud };
                        self.settings.minimap = defaults.minimap;
                        self.settings.items = defaults.items;
                    }
                    if ui.button("Done").clicked() {
                        self.editing = false;
                    }
                });
            });
        // saved once a drag is let go, not every frame of it
        if self.settings != before {
            self.layout_dirty = true;
        }
        if self.layout_dirty && !ctx.input(|input| input.pointer.any_down()) {
            self.layout_dirty = false;
            self.save();
        }
    }

    fn paint_dots(&self, painter: &egui::Painter, place: impl Fn(f32, f32) -> Pos2, scale: f32, alpha: f32) {
        let size = self.settings.dot_size * scale;
        for dot in &self.dots {
            let stuck = self.tracked.get(&dot.object).is_some_and(|tracked| tracked.stuck);
            let color = match (stuck, dot.other_floor) {
                (true, _) => Color32::from_rgb(255, 220, 0),
                (false, false) => Color32::from_rgb(230, 20, 20),
                (false, true) => Color32::from_rgb(110, 10, 10),
            };
            let center = place(dot.x, dot.y);
            let rect = Rect::from_center_size(center, Vec2::splat(size + 2.0 * scale.max(1.0)));
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha((alpha * 255.0) as u8));
            painter.rect_filled(Rect::from_center_size(center, Vec2::splat(size)), 0.0, color.gamma_multiply(alpha));
        }
    }

    fn debug_overlay(&self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("mercs3d debug"))
            .anchor(egui::Align2::LEFT_TOP, Vec2::new(8.0, 8.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                egui::Frame::popup(ui.style()).multiply_with_opacity(0.85).show(ui, |ui| {
                    if self.settings.clocks {
                        for line in self.clock_lines() {
                            ui.label(RichText::new(line).monospace().size(12.0));
                        }
                    }
                    if self.settings.ai {
                        if self.settings.clocks {
                            ui.separator();
                        }
                        for line in self.ai_lines() {
                            let stuck = line.1;
                            let text = RichText::new(line.0).monospace().size(11.0);
                            ui.label(if stuck { text.color(Color32::from_rgb(255, 220, 0)) } else { text });
                        }
                    }
                });
            });
    }

    fn clock_lines(&self) -> Vec<String> {
        let timer = self.timer.map_or("?".into(), clock);
        let ratio = if self.real > 0.0 { self.game_time / self.real } else { 0.0 };
        vec![
            format!("real time    {:>8.2}s", self.real),
            format!("game time    {:>8.2}s  ({:.3}x real, by the match timer)", self.game_time, ratio),
            format!("match timer  {timer}"),
            format!("frames {}  {} updates/s", self.frames, if self.settings.sixty { 60 } else { 30 }),
        ]
    }

    /// one line per enemy, and whether it's stuck
    fn ai_lines(&self) -> Vec<(String, bool)> {
        let now = self.game_time;
        let mut list: Vec<&Tracked> = self.order.iter().filter_map(|object| self.tracked.get(object)).collect();
        // the nearest first
        let away = |enemy: &Enemy| self.player.map_or(0.0, |p| (enemy.position[0] - p[0]).powi(2) + (enemy.position[2] - p[2]).powi(2));
        list.sort_by(|a, b| away(&a.enemy).total_cmp(&away(&b.enemy)));
        list.into_iter()
            .map(|tracked| {
                let enemy = &tracked.enemy;
                let distance = self.player.map(|p| ((enemy.position[0] - p[0]).powi(2) + (enemy.position[2] - p[2]).powi(2)).sqrt() / 100.0);
                let name = enemy.state_name.strip_prefix("cMajiniState").or_else(|| enemy.state_name.strip_prefix("c")).unwrap_or(&enemy.state_name);
                (
                    format!(
                        "{:<16} {:>3} {:<22} {:>5.1}s  ({:>6.0} {:>5.0} {:>6.0}) {}{}",
                        enemy.class.trim_start_matches('u'),
                        enemy.state.map_or("?".into(), |state| state.to_string()),
                        name,
                        now - tracked.state_since,
                        enemy.position[0],
                        enemy.position[1],
                        enemy.position[2],
                        distance.map_or(String::new(), |d| format!("{d:.0}m")),
                        if tracked.stuck { "  STUCK" } else { "" },
                    ),
                    tracked.stuck,
                )
            })
            .collect()
    }

    fn spawn_window(&mut self, ctx: &egui::Context, system: &mut System) {
        let Some(ask) = &mut self.spawn else { return };
        let mut chosen: Option<Option<usize>> = None;
        egui::Window::new("Starting point")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new(game::mission_name(ask.mission)).strong());
                ui.label(RichText::new("Left and right choose, A starts, Y keeps the choice for this mission").weak());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for index in 0..=ask.points.len() {
                        let label = if index < ask.points.len() { format!("Point {}", index + 1) } else { "Random".to_owned() };
                        let button = egui::Button::new(RichText::new(label).size(16.0)).selected(ask.selected == index).min_size(Vec2::new(90.0, 34.0));
                        let response = ui.add(button);
                        if response.hovered() {
                            ask.selected = index;
                        }
                        if response.clicked() {
                            chosen = Some((index < ask.points.len()).then_some(index));
                        }
                    }
                });
                ui.add_space(4.0);
                ui.checkbox(&mut ask.remember, "Keep this choice for this mission (F2 forgets it)");
            });
        if let Some(chosen) = chosen {
            self.answer(system, chosen);
        }
    }

    fn panel(&mut self, ctx: &egui::Context, system: &mut System, fps: f32, paused: bool, requests: &mut Vec<Request>) {
        let before = self.settings.clone();
        let mut open = true;
        let melee_gate = controls::has_melee_gate(system);
        let look_hook = controls::has_look_hook(system);
        egui::Window::new("Mercenaries 3D").open(&mut open).default_width(380.0).show(ctx, |ui| {
          ui.horizontal(|ui| {
              ui.selectable_value(&mut self.tab, PanelTab::Settings, "Settings");
              ui.selectable_value(&mut self.tab, PanelTab::Replays, format!("Replays ({})", self.replays.list.len()));
          });
          ui.separator();
          if self.tab == PanelTab::Replays {
              self.replays_tab(ui, system, requests);
              return;
          }
          if self.replays.playing() {
              ui.label(RichText::new("A replay is playing: these are the settings it was recorded with.").weak());
          }
          let playing = self.replays.playing();
          ui.add_enabled_ui(!playing, |ui| {
          egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.8).show(ui, |ui| {
            egui::CollapsingHeader::new("Controls").default_open(true).show(ui, |ui| {
                let controls = &mut self.settings.controls;
                ui.checkbox(&mut controls.type_b, "Controller type B (RE5): LT aims, RT fires, right stick aims")
                    .on_hover_text("While aiming the right stick moves the aim and the left stick does nothing. LB stays strafe, RB still aims too.");
                ui.add_enabled_ui(melee_gate, |ui| {
                    ui.checkbox(&mut controls.ignore_melee_aiming, "No melee prompts while aiming");
                    ui.checkbox(&mut controls.dpad_prompts, "Grab escapes on the D-pad")
                        .on_hover_text("Button prompts, like breaking free of a grab, ask for D-pad directions instead of A, B, X and Y, as the game's control type C does. Needs the patched code (code.ips).");
                });
                if !melee_gate {
                    ui.label(RichText::new("needs the new code.ips and a recompile from the library").weak().size(11.0));
                }
                ui.add_enabled_ui(look_hook, |ui| {
                    ui.checkbox(&mut controls.right_stick_look, "Right stick looks around, RE5 style (swings back when let go)");
                });
                if !look_hook {
                    ui.label(RichText::new("needs the new code.ips and a recompile from the library").weak().size(11.0));
                }
                ui.add_enabled_ui(controls.right_stick_look && look_hook, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut controls.invert_look_x, "invert sideways");
                        ui.checkbox(&mut controls.invert_look_y, "invert up/down");
                    });
                });
                ui.checkbox(&mut controls.re5_aim, "RE5 aiming")
                    .on_hover_text("RE5's controller aim: small deadzone, half speed for a partial push, speeding up while the stick is held all the way out. The whole stick travel is used.");
                if controls.re5_aim {
                    ui.add(egui::Slider::new(&mut controls.aim_speed, 30.0..=300.0).text("aim speed (degrees a second)"))
                        .on_hover_text("At a full push after the speed-up. The game's own top speed is about 108.");
                } else {
                    ui.add(egui::Slider::new(&mut controls.aim_deadzone, 0.0..=0.6).text("aim deadzone"))
                        .on_hover_text("Of the aiming stick's travel. The controller's own 0.15 deadzone comes first, so below 0.15 the smallest push still jumps a little.");
                    ui.add(egui::Slider::new(&mut controls.aim_smoothing, 0.0..=0.9).text("aim smoothing"))
                        .on_hover_text("0 is the stick as it is; higher, the aim catches up to the stick more slowly.");
                }
                ui.label(RichText::new("R3: Wesker's dash (needs the new code.ips)").weak().size(11.0));
            });
            egui::CollapsingHeader::new("Mouse and keyboard").default_open(true).show(ui, |ui| {
                let mk = &mut self.settings.mouse_keyboard;
                ui.checkbox(&mut mk.enabled, "Play with mouse and keyboard during matches")
                    .on_hover_text("WASD moves, the mouse turns and looks, right click aims, left click shoots. The cursor is locked during a match (F2 frees it). Menus keep the usual keyboard keys.");
                ui.add_enabled_ui(mk.enabled, |ui| {
                    ui.add(egui::Slider::new(&mut mk.turn_sensitivity, 0.1..=10.0).clamping(egui::SliderClamping::Never).max_decimals(2).text("turning sensitivity"))
                        .on_hover_text("Turning and looking up and down when not aiming. Click the number to type a value.");
                    ui.add(egui::Slider::new(&mut mk.aim_sensitivity, 0.1..=10.0).clamping(egui::SliderClamping::Never).max_decimals(2).text("aiming sensitivity"))
                        .on_hover_text("Moving the aim. Click the number to type a value.");
                    mk.turn_sensitivity = mk.turn_sensitivity.max(0.01);
                    mk.aim_sensitivity = mk.aim_sensitivity.max(0.01);
                    ui.checkbox(&mut mk.invert_y, "Invert up and down");
                    if ui.button("Bindings…").clicked() {
                        self.mk.window_open = true;
                    }
                });
            });
            egui::CollapsingHeader::new("Camera").default_open(true).show(ui, |ui| {
                let camera = &mut self.settings.camera;
                ui.checkbox(&mut camera.custom, "Custom camera").on_hover_text("Off: the game's own camera, with the [higher fov] patch's 1.4 times FOV.");
                ui.add_enabled_ui(camera.custom, |ui| {
                    ui.label("Field of view (degrees)");
                    ui.add(egui::Slider::new(&mut camera.fov_standing, 20.0..=100.0).text("standing"));
                    ui.add(egui::Slider::new(&mut camera.fov_moving, 20.0..=100.0).text("walking"));
                    ui.add(egui::Slider::new(&mut camera.fov_running, 20.0..=100.0).text("running"));
                    ui.add(egui::Slider::new(&mut camera.fov_aiming, 15.0..=100.0).text("aiming"));
                    ui.add(egui::Slider::new(&mut camera.fov_first_person, 15.0..=100.0).text("aiming in first person"));
                    ui.label("Distance behind the player");
                    ui.add(egui::Slider::new(&mut camera.distance_standing, 20.0..=400.0).text("standing"));
                    ui.add(egui::Slider::new(&mut camera.distance_moving, 20.0..=400.0).text("walking"));
                    ui.add(egui::Slider::new(&mut camera.distance_running, 20.0..=400.0).text("running"));
                    ui.add(egui::Slider::new(&mut camera.distance_aiming, 10.0..=300.0).text("aiming"));
                    ui.label("Looking around with the right stick");
                    ui.add(egui::Slider::new(&mut self.settings.controls.look_smoothing, 0.05..=1.0).text("camera speed"))
                        .on_hover_text("How much of the way to the stick's angle the view goes each 30th of a second; 1 is instant.");
                    ui.add(egui::Slider::new(&mut self.settings.controls.look_sensitivity, 0.5..=3.0).text("camera sensitivity"))
                        .on_hover_text("How much a push turns the view: at 2 a half push already turns it all the way.");
                    ui.label("How far it turns (degrees, RE5: 60 and 36)");
                    ui.add(egui::Slider::new(&mut camera.look_sideways, 10.0..=120.0).text("sideways"));
                    ui.add(egui::Slider::new(&mut camera.look_vertical, 10.0..=80.0).text("up and down"));
                    if ui.button("Defaults").clicked() {
                        *camera = CameraSettings::default();
                    }
                });
            });
            egui::CollapsingHeader::new("Save file").default_open(false).show(ui, |ui| {
                let path = game::save::save_path(system);
                if !path.exists() {
                    ui.label("No save yet: play until the game saves once.");
                } else if !self.unlock_confirm {
                    if ui.button("Unlock everything, clear records…").on_hover_text("Stages, characters, costumes, weapons and skills unlocked; ranks, high scores, medals and counters cleared. The old save is kept next to it.").clicked() {
                        self.unlock_confirm = true;
                    }
                } else {
                    ui.label(RichText::new("This clears every high score and medal, and starts the game again.").color(egui::Color32::from_rgb(230, 170, 80)));
                    ui.horizontal(|ui| {
                        if ui.button("Unlock and restart").clicked() {
                            self.unlock_confirm = false;
                            match unlock_save(&path) {
                                Ok(backup) => {
                                    requests.push(Request::Toast(format!("Everything unlocked; the old save is {}", backup.display())));
                                    requests.push(Request::Reset);
                                }
                                Err(error) => requests.push(Request::Toast(format!("Couldn't change the save: {error}"))),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.unlock_confirm = false;
                        }
                    });
                }
            });
            egui::CollapsingHeader::new("Enemies").default_open(true).show(ui, |ui| {
                ui.checkbox(&mut self.settings.full_animation, "Full animation at any distance")
                    .on_hover_text("The game updates far enemies' animation only every 2nd to 4th update to save the 3DS's time.");
            });
            egui::CollapsingHeader::new("Screens").default_open(true).show(ui, |ui| {
                egui::ComboBox::from_label("Button icons")
                    .selected_text(self.settings.button_icons.label())
                    .show_ui(ui, |ui| {
                        for set in crate::mercs3d_icons::IconSet::ALL {
                            ui.selectable_value(&mut self.settings.button_icons, set, set.label());
                        }
                    })
                    .response
                    .on_hover_text("The buttons the game shows drawn as this controller's, following your bindings. Prompts like Break Free are your icons drawn over the game at the window's resolution; buttons in the game's text are in its textures (those need the 3D drawn on the GPU).");
                let hires_there = self.hires_dir.as_ref().is_some_and(|dir| dir.is_dir());
                ui.add_enabled_ui(hires_there, |ui| {
                    ui.checkbox(&mut self.settings.hires_hud, "High-res HUD")
                        .on_hover_text("The match HUD's textures (score, timer, weapons, items, gauges, the minimap, the game's fonts) upscaled 4x, from the hud-hires folder in Zakuro's mercs3d folder. Your own texture pack still goes over it.");
                });
                if !hires_there {
                    ui.label(RichText::new("No high-res HUD pack in the mercs3d folder.").weak());
                }
                ui.checkbox(&mut self.settings.skip_intro, "Skip the intro")
                    .on_hover_text("Starts on the main menu: the warning, the logos, \"press start\" and the title's menu go by on their own, fast forwarded. Any button stops it. Takes effect the next time the game starts.");
                ui.checkbox(&mut self.settings.remove_blur, "Remove the game's blur")
                    .on_hover_text("The game lays a copy of each frame over itself half a pixel off to hide jagged edges on the 3DS. Drawn at a higher resolution it only makes the picture soft, with ghosted edges. The game's dither (the grain) is always left out.");
                ui.checkbox(&mut self.settings.single_screen, "Single screen during a match");
                ui.add_enabled_ui(self.settings.single_screen, |ui| {
                    ui.checkbox(&mut self.settings.wide, "Top screen at 16:9");
                    region(ui, "Minimap", &mut self.settings.minimap);
                    ui.checkbox(&mut self.settings.weapon_dpad, "Weapons as a D-pad").on_hover_text("Up and down show the guns they switch to, left and right the grenades, the spray in the middle. Off: the game's own grid.");
                    region(ui, if self.settings.weapon_dpad { "Weapons" } else { "Items" }, &mut self.settings.items);
                    if ui.button("Default places").clicked() {
                        let defaults = MercsSettings::default();
                        self.settings.minimap = defaults.minimap;
                        self.settings.items = defaults.items;
                    }
                });
            });
            egui::CollapsingHeader::new("HUD").default_open(true).show(ui, |ui| {
                ui.checkbox(&mut self.settings.hud.custom, "Move and resize the score, timer and combo counter");
                if ui.button("Edit the layout…").on_hover_text("Boxes over the top screen for the score, timer, combo counter, minimap and weapons: drag to move, drag a corner to resize.").clicked() {
                    self.editing = true;
                    self.panel_open = false;
                }
                ui.add_enabled_ui(self.settings.hud.custom, |ui| {
                    for (part, name) in [(hud::Part::Score, "Score"), (hud::Part::Timer, "Timer"), (hud::Part::Combo, "Combo")] {
                        let place = self.settings.hud.place(part);
                        ui.label(name);
                        ui.indent(name, |ui| {
                            ui.add(egui::Slider::new(&mut place.x, -50.0..=450.0).text("across"));
                            ui.add(egui::Slider::new(&mut place.y, -20.0..=260.0).text("down"));
                            ui.add(egui::Slider::new(&mut place.scale, 0.3..=4.0).text("size"));
                        });
                    }
                });
            });
            egui::CollapsingHeader::new("Minimap").default_open(true).show(ui, |ui| {
                ui.checkbox(&mut self.settings.enemy_dots, "Enemies on the minimap");
                ui.add(egui::Slider::new(&mut self.settings.dot_size, 1.0..=8.0).text("dot size"));
            });
            egui::CollapsingHeader::new("Starting point").default_open(true).show(ui, |ui| {
                ui.checkbox(&mut self.settings.spawn_menu, "Ask before each match");
                let mut forget = None;
                for (mission, point) in &self.settings.spawn {
                    ui.horizontal(|ui| {
                        let id = u32::from_str_radix(mission, 16).unwrap_or(0);
                        let point = if *point < 0 { "random".to_owned() } else { format!("point {}", point + 1) };
                        ui.label(format!("{}: {point}", game::mission_name(id)));
                        if ui.small_button("forget").clicked() {
                            forget = Some(mission.clone());
                        }
                    });
                }
                if let Some(mission) = forget {
                    self.settings.spawn.remove(&mission);
                }
            });
            egui::CollapsingHeader::new("Debug").default_open(true).show(ui, |ui| {
                ui.checkbox(&mut self.settings.sixty, "60 fps (and its fixes); off is the game's own 30")
                    .on_hover_text("Switches right away, even mid match. The baked 60 fps fixes look at the game's step, so at 30 they do nothing.");
                ui.label(RichText::new(format!("running {fps:.1} frames a second")).weak());
                ui.checkbox(&mut self.settings.clocks, "Clocks: real time, game time, match timer");
                ui.checkbox(&mut self.settings.ai, "Enemy AI: state, time in state, place");
                ui.checkbox(&mut self.settings.stuck_watch, "Report stuck enemies (saves a state + stuck.log)");
                ui.add_enabled(self.settings.stuck_watch, egui::Slider::new(&mut self.settings.stuck_seconds, 1.0..=15.0).text("seconds walking in place"));
                if let Some(dir) = &self.reports {
                    ui.label(RichText::new(format!("reports go to {}", dir.display())).weak().size(11.0));
                }
                ui.horizontal(|ui| {
                    if ui.button(if paused { "Resume (F1)" } else { "Freeze (F1)" }).clicked() {
                        requests.push(Request::Pause(!paused));
                    }
                    if ui.add_enabled(paused, egui::Button::new("Step one frame (F3)")).clicked() {
                        requests.push(Request::Step);
                    }
                    if ui.button("Reset clocks").clicked() {
                        self.reset_clocks();
                    }
                });
            });
          });
          });
        });
        if !open {
            self.panel_open = false;
        }
        if self.settings != before {
            if self.settings.sixty != before.sixty {
                game::set_sixty(system, self.settings.sixty);
                self.applied_sixty = Some(self.settings.sixty);
                requests.push(Request::Toast(if self.settings.sixty { "60 fps".into() } else { "30 fps".into() }));
            }
            self.save();
        }
    }
}

/// a replay's title w/o the player's own name
fn meta_default_title(meta: &crate::mercs3d_replay::ReplayMeta) -> String {
    crate::mercs3d_replay::ReplayMeta { name: String::new(), ..meta.clone() }.title()
}

/// the save edited in place, the old one kept as MER_SAVE.dat.before-unlock-<seconds>; returns the backup
fn unlock_save(path: &std::path::Path) -> Result<PathBuf, String> {
    let mut data = std::fs::read(path).map_err(|error| error.to_string())?;
    game::save::unlock_everything(&mut data)?;
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let backup = path.with_file_name(format!("{}.before-unlock-{seconds}", game::save::SAVE_NAME));
    std::fs::copy(path, &backup).map_err(|error| error.to_string())?;
    std::fs::write(path, &data).map_err(|error| error.to_string())?;
    log::info!("mercs3d: unlocked everything in {}, the old save is {}", path.display(), backup.display());
    Ok(backup)
}

fn region(ui: &mut egui::Ui, name: &str, region: &mut Region) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut region.show, name);
    });
    ui.add_enabled_ui(region.show, |ui| {
        ui.indent(name, |ui| {
            ui.add(egui::Slider::new(&mut region.x, -0.5..=1.5).text("left"));
            ui.add(egui::Slider::new(&mut region.y, -0.5..=1.5).text("top"));
            ui.add(egui::Slider::new(&mut region.size, 0.05..=1.0).text("size"));
            ui.add(egui::Slider::new(&mut region.alpha, 0.0..=1.0).text("opacity"));
        });
    });
}

/// 02'57"40 like the game shows its timer
fn clock(seconds: f32) -> String {
    let total = (seconds.max(0.0) * 100.0) as u32;
    format!("{:02}'{:02}\"{:02}", total / 6000, total / 100 % 60, total % 100)
}
