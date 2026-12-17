//! match replays: a state saved as the match starts, then every frame's input, played back from that state
//!
//! A replay is a folder in the data folder's mercs3d/replays:
//! - start.state, the game as the match started (the frame after the screen first shows the match)
//! - inputs.txt, a line a frame: the frontend's input (buttons, sticks, touch, tilt) and mouse and keyboard play's
//!   (actions held and pressed, the mouse's movement), b4 the Mercs remapping, so playing it back runs the same remap
//! - settings-<frame>.toml, the Mercs settings from that frame on (they change how input turns into the game's)
//! - meta.toml, what the list shows
//!
//! A replay is kept when the match reaches the results screen (time up w/ a rank or all enemies down), dropped when
//! the player dies or quits (the game asks to continue or goes back to the menus), restarts, or loads a state.

use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};
use zakuro_core::mercs3d::MatchInfo;
use zakuro_core::services::hid::{InputState, PadState};

use crate::mercs3d::MercsSettings;
use crate::mercs3d_mouse::MkFrame;

/// frames kept after the results screen shows, so the replay ends on it
const RESULTS_TAIL: u64 = 180;
/// a state kept every this many frames while watching, to seek back w/o going from the start
const KEYFRAME_EVERY: u64 = 1200;
const RECORDING_PREFIX: &str = ".recording-";

/// what the list shows of a replay
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayMeta {
    /// the player's own title, empty for the default one
    pub name: String,
    pub note: String,
    /// Chris, Jill...
    pub character: String,
    pub mission: u32,
    pub stage: Option<u32>,
    pub score: u32,
    /// seconds since 1970 when it was saved
    pub recorded: i64,
    pub frames: u64,
    /// the match's own clock at the end
    pub seconds: f32,
    /// the zakuro build that made it
    pub version: String,
}

impl ReplayMeta {
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let stage = self.stage.map(stage_name).map(|stage| format!(" · {stage}")).unwrap_or_default();
        format!("{} · {}{stage}", self.character, mission_label(self.mission))
    }
}

/// "Mission 3-2", "Mission EX-4"
pub fn mission_label(id: u32) -> String {
    let level = (id >> 8) & 0xFF;
    let number = (id & 0xFF) + 1;
    if level >= 5 { format!("Mission EX-{number}") } else { format!("Mission {}-{number}", level + 1) }
}

/// the stages as the game's text names them (MER_MSG stage_name_00 to 11)
pub fn stage_name(stage: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "Public Assembly",
        "Public Assembly (Night)",
        "The Mines",
        "Missile Area",
        "Ship Deck",
        "Prison",
        "Village",
        "Village (Night)",
        "Old Castle (Night)",
        "Old Castle",
        "Deserted Island (Evening)",
        "Deserted Island",
    ];
    NAMES.get(stage as usize).copied().unwrap_or("Unknown stage")
}

/// "uPl< Chris >" -> "Chris"
pub fn character_name(class: &str) -> String {
    let name = class.trim_start_matches("uPl").trim_matches(|c: char| c == '<' || c == '>' || c.is_whitespace());
    match name {
        "" => "Unknown".into(),
        "Hunk" | "HUNK" => "HUNK".into(),
        other => other.to_owned(),
    }
}

/// one frame's input
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub input: InputState,
    pub mk: MkFrame,
}

impl Frame {
    fn line(&self) -> String {
        let input = &self.input;
        let (x, y) = input.touch.map_or((-1, -1), |(x, y)| (x as i32, y as i32));
        format!(
            "{:x} {:?} {:?} {x} {y} {:?} {:?} {:?} {:?} {:x} {:x} {:?} {:?}",
            input.buttons.bits(),
            input.circle_x,
            input.circle_y,
            input.tilt[0],
            input.tilt[1],
            input.c_stick_x,
            input.c_stick_y,
            self.mk.held,
            self.mk.tapped,
            self.mk.dx,
            self.mk.dy
        )
    }

    fn parse(line: &str) -> Option<Frame> {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [buttons, cx, cy, tx, ty, tilt_x, tilt_y, sx, sy, held, tapped, dx, dy] = f[..] else { return None };
        let (tx, ty): (i32, i32) = (tx.parse().ok()?, ty.parse().ok()?);
        Some(Frame {
            input: InputState {
                buttons: PadState::from_bits_retain(u32::from_str_radix(buttons, 16).ok()?),
                circle_x: cx.parse().ok()?,
                circle_y: cy.parse().ok()?,
                touch: (tx >= 0 && ty >= 0).then_some((tx as u16, ty as u16)),
                tilt: [tilt_x.parse().ok()?, tilt_y.parse().ok()?],
                c_stick_x: sx.parse().ok()?,
                c_stick_y: sy.parse().ok()?,
            },
            mk: MkFrame {
                held: u32::from_str_radix(held, 16).ok()?,
                tapped: u32::from_str_radix(tapped, 16).ok()?,
                dx: dx.parse().ok()?,
                dy: dy.parse().ok()?,
            },
        })
    }
}

/// a match being recorded
pub struct Recording {
    dir: PathBuf,
    out: Option<BufWriter<File>>,
    frames: u64,
    settings: Option<MercsSettings>,
    /// the start state, written on another thread
    writing: Option<JoinHandle<std::io::Result<()>>>,
    /// how the match stood last
    pub info: MatchInfo,
    /// the frame the results screen showed at
    results_at: Option<u64>,
    kept: bool,
}

impl Recording {
    fn start(root: &Path, state: Vec<u8>) -> std::io::Result<Recording> {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
        let dir = root.join(format!("{RECORDING_PREFIX}{stamp}"));
        std::fs::create_dir_all(&dir)?;
        let out = BufWriter::new(File::create(dir.join("inputs.txt"))?);
        let path = dir.join("start.state");
        let writing = std::thread::spawn(move || std::fs::write(path, state));
        Ok(Recording { dir, out: Some(out), frames: 0, settings: None, writing: Some(writing), info: MatchInfo::default(), results_at: None, kept: false })
    }

    /// the input of the frame about to run, w/ the settings it runs under
    fn record(&mut self, frame: &Frame, settings: &MercsSettings) {
        if self.settings.as_ref() != Some(settings) {
            let path = self.dir.join(format!("settings-{}.toml", self.frames));
            if let Err(error) = toml::to_string(settings).map_err(|e| e.to_string()).and_then(|text| std::fs::write(path, text).map_err(|e| e.to_string())) {
                log::warn!("replay: could not write the settings, {error}");
            }
            self.settings = Some(settings.clone());
        }
        if let Some(out) = &mut self.out {
            if writeln!(out, "{}", frame.line()).is_err() {
                log::warn!("replay: could not write the inputs");
                self.out = None;
            }
        }
        self.frames += 1;
    }

    /// done: the folder gets its name and the list's line, the replay's kept
    fn finish(mut self, root: &Path) -> Result<ReplayEntry, String> {
        let mut out = self.out.take().ok_or("the inputs couldn't be written")?;
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        if let Some(writing) = self.writing.take() {
            writing.join().map_err(|_| "the start state's writer failed".to_owned())?.map_err(|e| e.to_string())?;
        }
        let meta = ReplayMeta {
            name: String::new(),
            note: String::new(),
            character: character_name(&self.info.character),
            mission: self.info.mission,
            stage: self.info.stage,
            score: self.info.score,
            recorded: chrono::Utc::now().timestamp(),
            frames: self.frames,
            seconds: self.info.elapsed,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        };
        std::fs::write(self.dir.join("meta.toml"), toml::to_string(&meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let name = self.dir.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(RECORDING_PREFIX)).unwrap_or("replay").to_owned();
        let dir = root.join(name);
        std::fs::rename(&self.dir, &dir).map_err(|e| e.to_string())?;
        self.kept = true;
        let size = folder_size(&dir);
        Ok(ReplayEntry { dir, meta, size })
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if !self.kept {
            self.out = None;
            if let Some(writing) = self.writing.take() {
                let _ = writing.join();
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map(|entries| entries.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

/// a replay in the list
#[derive(Clone, Debug)]
pub struct ReplayEntry {
    pub dir: PathBuf,
    pub meta: ReplayMeta,
    pub size: u64,
}

impl ReplayEntry {
    pub fn save_meta(&self) -> Result<(), String> {
        let text = toml::to_string(&self.meta).map_err(|e| e.to_string())?;
        std::fs::write(self.dir.join("meta.toml"), text).map_err(|e| e.to_string())
    }
}

/// how fast the frontend should run frames while a replay plays
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// times the console's speed
    Speed(f32),
    /// as fast as it goes, nothing shown, seeking
    Seek,
    /// stopped at the end
    Hold,
}

/// a replay being watched
pub struct Playback {
    pub entry: ReplayEntry,
    frames: Vec<Frame>,
    /// the settings each part was played w/, by the frame they start at
    settings: Vec<(u64, MercsSettings)>,
    /// the next frame to run
    pub at: u64,
    pub speed: f32,
    pub paused: bool,
    seek_to: Option<u64>,
    /// states along the way, the first the start
    keyframes: Vec<(u64, Vec<u8>)>,
    /// the game as it was b4 watching, and the player's own settings
    return_state: Vec<u8>,
    pub own_settings: MercsSettings,
    told_end: bool,
}

impl Playback {
    pub fn frames(&self) -> u64 {
        self.frames.len() as u64
    }

    pub fn ended(&self) -> bool {
        self.at >= self.frames()
    }

    pub fn seeking(&self) -> bool {
        self.seek_to.is_some()
    }

    pub fn seek(&mut self, frame: u64) {
        self.told_end = false;
        self.seek_to = Some(frame.min(self.frames()));
    }

    /// the settings a frame plays under
    fn settings_at(&self, frame: u64) -> Option<&MercsSettings> {
        self.settings.iter().rev().find(|(from, _)| *from <= frame).map(|(_, s)| s)
    }
}

/// what Mercs asks of the replays each frame
pub enum Step {
    /// recording or nothing: the frame plays as the player plays it
    Live,
    /// the frame's input from the replay, w/ these settings
    Play(Frame, Box<Option<MercsSettings>>),
    /// the game was set back to a state, the screen's to be read again
    Reloaded,
}

#[derive(Default)]
pub struct Replays {
    root: Option<PathBuf>,
    pub list: Vec<ReplayEntry>,
    pub recording: Option<Recording>,
    pub playback: Option<Playback>,
    /// a match was going on last frame, and its clock then
    was_running: bool,
    last_elapsed: f32,
    /// a message for the tab
    pub notice: Option<String>,
}

impl Replays {
    pub fn new(data_dir: Option<&Path>) -> Replays {
        let root = data_dir.map(|dir| dir.join("mercs3d").join("replays"));
        // a game started from a state in the middle of a match isn't recorded, the next match is
        // (w/ ZAKURO_REPLAY_TEST_END it is, for testing)
        let was_running = std::env::var_os("ZAKURO_REPLAY_TEST_END").is_none();
        let mut replays = Replays { root, was_running, ..Default::default() };
        // recordings cut short by the game closing
        if let Some(root) = &replays.root {
            for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().starts_with(RECORDING_PREFIX) {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
        replays.refresh();
        replays
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn refresh(&mut self) {
        let Some(root) = &self.root else { return };
        let mut list: Vec<ReplayEntry> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .filter_map(|entry| {
                let dir = entry.path();
                let meta: ReplayMeta = toml::from_str(&std::fs::read_to_string(dir.join("meta.toml")).ok()?).ok()?;
                let size = folder_size(&dir);
                Some(ReplayEntry { dir, meta, size })
            })
            .collect();
        list.sort_by(|a, b| b.meta.recorded.cmp(&a.meta.recorded));
        self.list = list;
    }

    pub fn playing(&self) -> bool {
        self.playback.is_some()
    }

    pub fn pace(&self) -> Option<Pace> {
        let playback = self.playback.as_ref()?;
        Some(if playback.seeking() {
            Pace::Seek
        } else if playback.ended() || playback.paused {
            Pace::Hold
        } else {
            Pace::Speed(playback.speed)
        })
    }

    /// a save state loaded: the match it was isn't one any more, and the one loaded isn't recorded either (the next
    /// match is)
    pub fn interrupted(&mut self) {
        if self.recording.take().is_some() {
            log::info!("replay: the recording stopped, a state was loaded");
        }
        self.was_running = true;
        self.last_elapsed = 0.0;
    }

    /// after a frame ran: starts, keeps or drops the recording by how the match goes; true when one just started
    pub fn after_frame(&mut self, system: &mut zakuro_core::System, screen: zakuro_core::mercs3d::Screen, paused: bool) -> bool {
        use zakuro_core::mercs3d::Screen;
        if let Some(playback) = &mut self.playback {
            if playback.ended() && !playback.told_end && !playback.seeking() {
                playback.told_end = true;
                log::info!("replay: played to the end, {} frames: {:?} at {:?}", playback.at, zakuro_core::mercs3d::match_info(system), zakuro_core::mercs3d::player_position(system));
            }
            return false;
        }
        if self.root.is_none() {
            return false;
        }
        let running = screen == Screen::Match || paused;
        let info = if running || screen == Screen::Results { zakuro_core::mercs3d::match_info(system) } else { None };
        let restarted = running && self.was_running && info.as_ref().is_some_and(|info| info.elapsed + 1.0 < self.last_elapsed);
        if restarted {
            log::info!("replay: the match started over, its recording is dropped");
            self.recording = None;
        }
        let started = running && (!self.was_running || restarted) && self.start(system);
        if let Some(info) = &info {
            self.last_elapsed = info.elapsed;
        }
        self.was_running = running;

        let Some(recording) = &mut self.recording else { return started };
        if running {
            if let Some(info) = info.clone() {
                recording.info = MatchInfo { character: if info.character.is_empty() { recording.info.character.clone() } else { info.character }, ..info };
            }
        }
        // ZAKURO_REPLAY_TEST_END=<frames> takes the results screen as shown that many frames in, to test w/o playing a match out
        let test_end = std::env::var("ZAKURO_REPLAY_TEST_END").ok().and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| recording.frames >= n);
        if screen == Screen::Results || test_end {
            if recording.results_at.is_none() {
                recording.results_at = Some(recording.frames);
                if let Some(info) = info.filter(|info| info.score >= recording.info.score) {
                    recording.info.score = info.score;
                }
                log::info!("replay: the match ended on the results screen");
            }
        }
        let tail = if std::env::var_os("ZAKURO_REPLAY_TEST_END").is_some() { 0 } else { RESULTS_TAIL };
        let tail_done = recording.results_at.is_some_and(|at| recording.frames >= at + tail);
        if tail_done {
            log::info!("replay: the last frame recorded, {} frames: {:?} at {:?}", recording.frames, zakuro_core::mercs3d::match_info(system), zakuro_core::mercs3d::player_position(system));
        }
        let left_results = !running && screen != Screen::Results;
        if tail_done || left_results {
            let recording = self.recording.take().expect("checked");
            if recording.results_at.is_none() {
                log::info!("replay: the match ended w/o the results screen, its recording is dropped");
                return started;
            }
            let root = self.root.clone().expect("checked");
            match recording.finish(&root) {
                Ok(entry) => {
                    log::info!("replay: saved {} to {}", entry.meta.title(), entry.dir.display());
                    self.notice = Some(format!("Replay saved: {}", entry.meta.title()));
                    self.refresh();
                }
                Err(error) => {
                    log::warn!("replay: could not save the replay, {error}");
                    self.notice = Some(format!("The replay couldn't be saved: {error}"));
                }
            }
        }
        started
    }

    fn start(&mut self, system: &mut zakuro_core::System) -> bool {
        let Some(root) = self.root.clone() else { return false };
        let state = match system.save_state() {
            Ok(state) => state,
            Err(error) => {
                log::warn!("replay: no recording, the state couldn't be saved, {error}");
                return false;
            }
        };
        match Recording::start(&root, state) {
            Ok(recording) => {
                log::info!("replay: recording the match");
                self.recording = Some(recording);
                true
            }
            Err(error) => {
                log::warn!("replay: no recording, {error}");
                false
            }
        }
    }

    /// the frame about to run: recorded, or taken from the replay
    pub fn before_frame(&mut self, system: &mut zakuro_core::System, frame: &Frame, settings: &MercsSettings) -> Step {
        if let Some(recording) = &mut self.recording {
            recording.record(frame, settings);
            return Step::Live;
        }
        let Some(playback) = &mut self.playback else { return Step::Live };
        if let Some(target) = playback.seek_to {
            if target < playback.at {
                // back to the last state b4 the target, then forward from there
                let (from, state) = playback.keyframes.iter().rev().find(|(at, _)| *at <= target).cloned().unwrap_or_else(|| playback.keyframes[0].clone());
                if let Err(error) = system.load_state(&state) {
                    log::warn!("replay: could not go back, {error}");
                    playback.seek_to = None;
                    return Step::Live;
                }
                playback.at = from;
                return Step::Reloaded;
            }
            if target == playback.at {
                playback.seek_to = None;
            }
        }
        if playback.ended() {
            return Step::Live;
        }
        if playback.at % KEYFRAME_EVERY == 0 && playback.at > 0 && !playback.keyframes.iter().any(|(at, _)| *at == playback.at) {
            if let Ok(state) = system.save_state() {
                playback.keyframes.push((playback.at, state));
                playback.keyframes.sort_by_key(|(at, _)| *at);
            }
        }
        let at = playback.at;
        let frame = playback.frames[at as usize];
        let changed = playback.settings.iter().any(|(from, _)| *from == at) || at == 0;
        let settings = changed.then(|| playback.settings_at(at).cloned()).flatten();
        playback.at += 1;
        Step::Play(frame, Box::new(settings))
    }

    /// starts watching a replay: the game as it is now is kept to come back to
    pub fn watch(&mut self, system: &mut zakuro_core::System, entry: &ReplayEntry, own_settings: &MercsSettings) -> Result<(), String> {
        let read = |name: &str| std::fs::read(entry.dir.join(name)).map_err(|e| format!("{name}: {e}"));
        let start = read("start.state")?;
        let inputs = BufReader::new(File::open(entry.dir.join("inputs.txt")).map_err(|e| format!("inputs.txt: {e}"))?);
        let mut frames = Vec::new();
        for line in inputs.lines() {
            let line = line.map_err(|e| e.to_string())?;
            frames.push(Frame::parse(&line).ok_or_else(|| format!("a bad line in inputs.txt: {line}"))?);
        }
        let mut settings: Vec<(u64, MercsSettings)> = std::fs::read_dir(&entry.dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter_map(|file| {
                let name = file.file_name().to_string_lossy().into_owned();
                let from: u64 = name.strip_prefix("settings-")?.strip_suffix(".toml")?.parse().ok()?;
                let text = std::fs::read_to_string(file.path()).ok()?;
                Some((from, toml::from_str(&text).ok()?))
            })
            .collect();
        settings.sort_by_key(|(from, _)| *from);
        if settings.first().is_none_or(|(from, _)| *from != 0) {
            settings.insert(0, (0, own_settings.clone()));
        }
        let return_state = system.save_state()?;
        system.load_state(&start)?;
        self.recording = None;
        self.was_running = true;
        self.playback = Some(Playback {
            entry: entry.clone(),
            frames,
            settings,
            at: 0,
            speed: 1.0,
            paused: false,
            seek_to: None,
            keyframes: vec![(0, start)],
            return_state,
            own_settings: own_settings.clone(),
            told_end: false,
        });
        Ok(())
    }

    /// back from watching: the game as it was, and the player's settings
    pub fn stop_watching(&mut self, system: &mut zakuro_core::System) -> Option<MercsSettings> {
        let playback = self.playback.take()?;
        if let Err(error) = system.load_state(&playback.return_state) {
            log::warn!("replay: could not go back to the game, {error}");
        }
        // back in the middle of a match isn't a match starting
        self.was_running = true;
        self.last_elapsed = 0.0;
        Some(playback.own_settings)
    }

    /// from the start again
    pub fn restart(&mut self) {
        if let Some(playback) = &mut self.playback {
            playback.seek(0);
            playback.paused = false;
            playback.told_end = false;
        }
    }

    pub fn delete(&mut self, index: usize) -> Result<(), String> {
        let entry = self.list.get(index).ok_or("no such replay")?;
        std::fs::remove_dir_all(&entry.dir).map_err(|e| e.to_string())?;
        self.list.remove(index);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let frame = Frame {
            input: InputState {
                buttons: PadState::A | PadState::R,
                circle_x: 0.25,
                circle_y: -1.0,
                touch: Some((12, 200)),
                tilt: [0.0, 0.5],
                c_stick_x: 0.1,
                c_stick_y: 0.0,
            },
            mk: MkFrame { held: 0x21, tapped: 1, dx: 3.5, dy: -0.25 },
        };
        assert_eq!(Frame::parse(&frame.line()), Some(frame));
        let still = Frame::default();
        assert_eq!(Frame::parse(&still.line()), Some(still));
    }

    #[test]
    fn names() {
        assert_eq!(character_name("uPl< Chris >"), "Chris");
        assert_eq!(mission_label(0x0201), "Mission 3-2");
        assert_eq!(mission_label(0x0503), "Mission EX-4");
        assert_eq!(stage_name(2), "The Mines");
    }
}
