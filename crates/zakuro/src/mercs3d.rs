//! Resident Evil: The Mercenaries 3D's own extras: the F2 panel, enemies on the minimap, the single screen layout,
//! choosing the starting point before a match, and tools for watching the enemies' AI at 30 and 60 updates a second

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use egui::{Color32, Pos2, Rect, RichText, Vec2};
use serde::{Deserialize, Serialize};
use zakuro_core::mercs3d::{self as game, controls, Dot, Enemy, Screen, StartPoint};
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MercsSettings {
    /// during a match the top screen fills the window, the minimap and the items drawn over it
    pub single_screen: bool,
    /// the top screen at 16:9 in the single screen layout
    pub wide: bool,
    pub minimap: Region,
    pub items: Region,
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSettings {
    /// RE5's type B: the left trigger aims, the right trigger fires, the right stick aims
    pub type_b: bool,
    /// no melee prompts (kicks, suplexes) while the gun's up; needs the melee gate in code.ips
    pub ignore_melee_aiming: bool,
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
}

pub struct Mercs {
    pub settings: MercsSettings,
    path: Option<PathBuf>,
    /// where stuck states and the log go
    reports: Option<PathBuf>,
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
    applied_melee: Option<bool>,
}

impl Mercs {
    pub fn new(config_dir: Option<PathBuf>, data_dir: Option<PathBuf>) -> Mercs {
        let path = config_dir.map(|dir| dir.join("mercs3d.toml"));
        let settings = path.as_deref().map(MercsSettings::load).unwrap_or_default();
        Mercs {
            settings,
            path,
            reports: data_dir.map(|dir| dir.join("mercs3d")),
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
        }
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            self.settings.save(path);
        }
    }

    /// the game waits on the starting point question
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
    pub fn before_frame(&mut self, system: &mut System, input: &mut InputState) {
        let in_match = self.screen == Screen::Match;
        let player = if in_match { self.player_now } else { None };
        let settings = self.settings.controls.clone();
        let (right_x, right_y) = (input.c_stick_x, input.c_stick_y);
        let walk_stick = input.circle_x.hypot(input.circle_y);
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

        // RE5's look around and aim start (controls::Re5Look): the stick's place is the view's angle, eased there
        // and back; when the gun comes up the player turns to where the camera looked
        if settings.right_stick_look && in_match {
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

        if self.applied_animation != Some(self.settings.full_animation) || self.frames % 60 == 0 {
            controls::set_animation_lod(system, self.settings.full_animation);
            self.applied_animation = Some(self.settings.full_animation);
        }
        if self.applied_melee != Some(settings.ignore_melee_aiming) || self.frames % 60 == 0 {
            controls::set_melee_gate(system, settings.ignore_melee_aiming);
            self.applied_melee = Some(settings.ignore_melee_aiming);
        }
    }

    /// after each frame the game ran
    pub fn update(&mut self, system: &mut System) -> Vec<Request> {
        let mut requests = Vec::new();
        if self.applied_sixty != Some(self.settings.sixty) || self.frames % 30 == 0 {
            game::set_sixty(system, self.settings.sixty);
            self.applied_sixty = Some(self.settings.sixty);
        }
        self.screen = game::screen(system);
        self.player_now = (self.screen == Screen::Match).then(|| controls::player_now(system)).flatten();
        let now = Instant::now();
        let wall = self.last_update.map_or(0.0, |last| now.duration_since(last).as_secs_f64().min(0.1));
        self.last_update = Some(now);

        self.check_start(system);
        // while the starting points wait for the players, the match is still loading, the old cockpit left up
        if self.screen == Screen::Match && game::start_points(system).is_some_and(|(_, _, points)| points.iter().all(|point| !point.used)) {
            self.screen = Screen::Other;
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

        // the bottom screen's picture, only while it's drawn over the top screen
        self.bottom_pixels = (self.single_screen_now() && self.screen == Screen::Match && (self.settings.minimap.show || self.settings.items.show))
            .then(|| system.read_screen_scaled(zakuro_common::Screen::Bottom));
        requests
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

        if self.settings.clocks || self.settings.ai {
            self.debug_overlay(ctx);
        }
        self.spawn_window(ctx, system);
        if self.panel_open {
            self.panel(ctx, system, fps, paused, &mut requests);
        }
        requests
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
          egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.8).show(ui, |ui| {
            egui::CollapsingHeader::new("Controls").default_open(true).show(ui, |ui| {
                let controls = &mut self.settings.controls;
                ui.checkbox(&mut controls.type_b, "Controller type B (RE5): LT aims, RT fires, right stick aims")
                    .on_hover_text("While aiming the right stick moves the aim and the left stick does nothing. LB stays strafe, RB still aims too.");
                ui.add_enabled_ui(melee_gate, |ui| {
                    ui.checkbox(&mut controls.ignore_melee_aiming, "No melee prompts while aiming");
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
                ui.checkbox(&mut self.settings.single_screen, "Single screen during a match");
                ui.add_enabled_ui(self.settings.single_screen, |ui| {
                    ui.checkbox(&mut self.settings.wide, "Top screen at 16:9");
                    region(ui, "Minimap", &mut self.settings.minimap);
                    region(ui, "Items", &mut self.settings.items);
                    if ui.button("Default places").clicked() {
                        let defaults = MercsSettings::default();
                        self.settings.minimap = defaults.minimap;
                        self.settings.items = defaults.items;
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
