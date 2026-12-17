//! the controls and camera settings: the camera's FOV and distance, looking around w/ a stick, ignoring melee prompts
//! while aiming, and the enemies' animation level of detail. All of it writes the game's data each frame, or a literal
//! word in its code (3dsrecomp's code reads PC relative literals from memory, so a changed literal takes effect)

use super::mem::Mem;
use super::{local_player, STATE_MANAGER_VTABLE};
use zakuro_cpu::Bus;

/// sGameCamera
pub const S_GAME_CAMERA: u32 = 0x008B_E780;
pub const TPS_CAMERA_VTABLE: u32 = 0x0089_66C4;
pub const FPS_CAMERA_VTABLE: u32 = 0x0089_6508;
pub const TPS_ELEMENT_VTABLE: u32 = 0x0089_67F4;
pub const FPS_ELEMENT_VTABLE: u32 = 0x0089_674C;

/// NOT to be written: 0x008BE588 is the engine's shared zero 2D vector (55 places compare sticks against it), the
/// control slots copy it into mSurveyAnalog. Writing it in c12186c turned the player and threw the aim around.
/// The look around goes through the hook below instead.
///
/// the look around hook (code.ips, cave 0x00811F60): FUN_005B25A8 takes the camera controller's look pitch and yaw
/// (+0x1A8/+0x1AC, radians) from these while the flag isn't 0
pub const LOOK_HOOK: u32 = 0x0081_1F60;
pub const LOOK_HOOK_FIRST: u32 = 0xE59F_0010;
pub const LOOK_CALL: u32 = 0x005B_2754;
pub const LOOK_CALL_WORD: u32 = 0xEB09_7E01;
pub const LOOK_FLAG: u32 = 0x0081_1F78;
pub const LOOK_PITCH: u32 = 0x0081_1F7C;
pub const LOOK_YAW: u32 = 0x0081_1F80;

/// the aim stick's curve (5 points of in, out): the outputs scale the aim speed linearly
pub const AIM_CURVE: u32 = 0x008B_6314;

/// the player's aim input (+0xE38) for a circle pad push, measured w/ the curve at 1 (radial, 2026-12-14):
/// a soft first quarter, and a full push only gives 0.84; aim turns 108 degrees a second at 0.84 at either frame rate
pub const AIM_RESPONSE: [(f32, f32); 16] = [
    (0.25, 0.0),
    (0.30, 0.001),
    (0.35, 0.004),
    (0.40, 0.010),
    (0.45, 0.056),
    (0.50, 0.093),
    (0.55, 0.134),
    (0.60, 0.190),
    (0.65, 0.248),
    (0.70, 0.322),
    (0.75, 0.395),
    (0.80, 0.488),
    (0.85, 0.577),
    (0.90, 0.688),
    (0.95, 0.793),
    (1.00, 0.840),
];
pub const AIM_FULL: f32 = 0.84;
/// degrees a second at a full push w/ the curve at 1
pub const AIM_DEGREES: f32 = 108.3;

/// the circle pad push that gives the aim input `wanted` (0 to AIM_FULL)
pub fn aim_push_for(wanted: f32) -> f32 {
    if wanted <= 0.0 {
        return 0.0;
    }
    for pair in AIM_RESPONSE.windows(2) {
        let ((v0, g0), (v1, g1)) = (pair[0], pair[1]);
        if wanted <= g1 {
            return v0 + (v1 - v0) * ((wanted - g0) / (g1 - g0)).clamp(0.0, 1.0);
        }
    }
    1.0
}

/// the squared distances past which an enemy's animation updates every 2nd, 3rd, 4th update (cSkipModel, FUN_004EC658)
pub const ANIMATION_LOD: [u32; 3] = [0x004E_C59C, 0x004E_C5A0, 0x004E_C5A4];
pub const ANIMATION_LOD_VALUES: [f32; 3] = [1.0e6, 4.0e6, 9.0e6];

/// the [higher fov] patch's scale on the third person FOV, in its cave
pub const FOV_SCALE: u32 = 0x0081_1D10;
/// the melee gate patch (cave at 0x00811F14): while this word isn't 0, an aiming player gets no melee prompts
pub const MELEE_GATE: u32 = 0x0081_1F14;
pub const MELEE_FLAG: u32 = 0x0081_1F50;

/// rTPSCamera::cElement: FOV elevated/neutral/dipped, distance the same, the look around limits
pub const FOV_OFFSETS: [u32; 3] = [0x88, 0x94, 0xA0];
pub const DISTANCE_OFFSETS: [u32; 3] = [0x90, 0x9C, 0xA8];
/// left, right, up, down, in degrees
pub const SURVEY_OFFSETS: [u32; 4] = [0xAC, 0xB0, 0xB4, 0xB8];
/// rFPSCamera::cElement mFov
pub const FPS_FOV_OFFSET: u32 = 0x58;

/// the elements the third person camera uses walking around (it uses 1, 0 to 6 are copies) and aiming (11 to 16 and 20,
/// one per kind of weapon), and the game's own values for them
pub const MOVE_ELEMENTS: [u32; 7] = [0, 1, 2, 3, 4, 5, 6];
pub const AIM_ELEMENTS: [u32; 7] = [11, 12, 13, 14, 15, 16, 20];
pub const MOVE_FOV: [f32; 3] = [35.0, 35.0, 35.0];
pub const MOVE_DISTANCE: [f32; 3] = [-120.0, -120.0, -120.0];
pub const AIM_FOV: [f32; 3] = [36.0, 30.0, 36.0];
pub const AIM_DISTANCE: [f32; 3] = [-70.0, -70.0, -50.0];
pub const SURVEY_LIMITS: [f32; 4] = [60.0, 60.0, 30.0, 30.0];
pub const FPS_FOV: f32 = 30.0;

pub const UPPER_STATES: u32 = 0xD68;
pub const LOWER_STATES: u32 = 0x1060;

fn write(mem: &mut Mem, addr: u32, value: f32) {
    if mem.0.memory.is_writable(addr, 4) {
        if mem.0.memory.peek32(addr) != value.to_bits() {
            mem.0.memory.write32(addr, value.to_bits());
        }
    }
}

/// a word in the game's code
fn write_code(mem: &mut Mem, addr: u32, bits: u32) {
    if mem.0.memory.is_readable(addr, 4) && mem.0.memory.peek32(addr) != bits {
        mem.0.memory.write32_privileged(addr, bits);
    }
}

/// the cameras sGameCamera's controller switches between
fn camera(mem: &mut Mem, vtable: u32) -> Option<u32> {
    let manager = mem.ptr(S_GAME_CAMERA)?;
    let controller = mem.ptr(manager + 0x2C)?;
    let count = mem.u32(controller + 0x138)?.min(16);
    let list = mem.ptr(controller + 0x144)?;
    for i in 0..count {
        if let Some(camera) = mem.ptr(list + i * 4).filter(|&camera| mem.u32(camera) == Some(vtable)) {
            return Some(camera);
        }
    }
    None
}

/// a camera's resource elements, checked against their vtable
fn elements(mem: &mut Mem, camera_vtable: u32, element_vtable: u32) -> Option<Vec<u32>> {
    let camera = camera(mem, camera_vtable)?;
    let resource = mem.any_ptr(camera + 0xA4)?;
    let count = mem.u32(resource + 0x64)?.min(64);
    let list = mem.any_ptr(resource + 0x70)?;
    let elements: Vec<u32> = (0..count).map(|i| mem.any_ptr(list + i * 4).unwrap_or(0)).collect();
    elements.iter().all(|&element| element != 0 && mem.u32(element) == Some(element_vtable)).then_some(elements)
}

/// the camera values to show this frame; FOVs in degrees, distances positive (behind the player)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraValues {
    pub fov: f32,
    pub distance: f32,
    pub aim_fov: f32,
    pub aim_distance: f32,
    pub first_person_fov: f32,
    /// look around limits, degrees sideways and up and down
    pub look_sideways: f32,
    pub look_vertical: f32,
}

impl CameraValues {
    /// the game's own
    pub const GAME: CameraValues = CameraValues {
        fov: 35.0,
        distance: 120.0,
        aim_fov: 30.0,
        aim_distance: 70.0,
        first_person_fov: FPS_FOV,
        look_sideways: 60.0,
        look_vertical: 30.0,
    };
}

/// writes the camera values, `fov_scale` true leaves the [higher fov] patch's scale alone (the game's own camera),
/// false sets it to 1 so the FOVs given are the FOVs seen
pub fn set_camera(system: &mut crate::System, values: &CameraValues, own_fovs: bool) -> bool {
    let mut mem = Mem(system);
    // the scale is 1.4 when the patch is in, something else otherwise: then it isn't the patch's
    if let Some(scale) = mem.u32(FOV_SCALE).map(f32::from_bits) {
        if (1.0..=2.0).contains(&scale) {
            let wanted = if own_fovs { 1.0f32 } else { 1.4 };
            write_code(&mut mem, FOV_SCALE, wanted.to_bits());
        }
    }
    let Some(tps) = elements(&mut mem, TPS_CAMERA_VTABLE, TPS_ELEMENT_VTABLE) else { return false };
    for &index in &MOVE_ELEMENTS {
        let Some(&element) = tps.get(index as usize) else { continue };
        for (offset, game) in FOV_OFFSETS.iter().zip(MOVE_FOV) {
            write(&mut mem, element + offset, game / MOVE_FOV[1] * values.fov);
        }
        for (offset, game) in DISTANCE_OFFSETS.iter().zip(MOVE_DISTANCE) {
            write(&mut mem, element + offset, game / MOVE_DISTANCE[1].abs() * values.distance.abs());
        }
    }
    for &index in &AIM_ELEMENTS {
        let Some(&element) = tps.get(index as usize) else { continue };
        for (offset, game) in FOV_OFFSETS.iter().zip(AIM_FOV) {
            write(&mut mem, element + offset, game / AIM_FOV[1] * values.aim_fov);
        }
        for (offset, game) in DISTANCE_OFFSETS.iter().zip(AIM_DISTANCE) {
            write(&mut mem, element + offset, game / AIM_DISTANCE[1].abs() * values.aim_distance.abs());
        }
    }
    if let Some(fps) = elements(&mut mem, FPS_CAMERA_VTABLE, FPS_ELEMENT_VTABLE) {
        for element in fps {
            write(&mut mem, element + FPS_FOV_OFFSET, values.first_person_fov);
        }
    }
    true
}

/// the game's own camera back, the [higher fov] patch's scale too
pub fn reset_camera(system: &mut crate::System) {
    set_camera(system, &CameraValues::GAME, false);
}

/// whether the look around hook is in the code
pub fn has_look_hook(system: &mut crate::System) -> bool {
    let mut mem = Mem(system);
    mem.u32(LOOK_HOOK) == Some(LOOK_HOOK_FIRST) && mem.u32(LOOK_CALL) == Some(LOOK_CALL_WORD)
}

/// the camera's look around angles in radians (pitch, yaw), or the game's own w/ `on` false
pub fn set_look_angles(system: &mut crate::System, on: bool, pitch: f32, yaw: f32) {
    if !has_look_hook(system) {
        return;
    }
    let mut mem = Mem(system);
    write_code(&mut mem, LOOK_PITCH, if on { pitch } else { 0.0 }.to_bits());
    write_code(&mut mem, LOOK_YAW, if on { yaw } else { 0.0 }.to_bits());
    write_code(&mut mem, LOOK_FLAG, on as u32);
}

/// the aim speed, 1 the game's own: the aim curve's outputs, over a curve that's still the analog aim patch's line
pub fn set_aim_speed(system: &mut crate::System, speed: f32) {
    let mut mem = Mem(system);
    let xs: Vec<Option<f32>> = (0..5).map(|i| mem.u32(AIM_CURVE + i * 8).map(f32::from_bits)).collect();
    if xs != [Some(0.0), Some(1.0), Some(1.0), Some(1.0), Some(1.0)] {
        return;
    }
    for i in 1..5 {
        write(&mut mem, AIM_CURVE + i * 8 + 4, speed);
    }
}

/// full animation updates for enemies at any distance, or the game's own skipping
pub fn set_animation_lod(system: &mut crate::System, full: bool) {
    let mut mem = Mem(system);
    // only over the game's own values or ours, so a different version's code is left alone
    for (addr, game) in ANIMATION_LOD.iter().zip(ANIMATION_LOD_VALUES) {
        let now = mem.u32(*addr).map(f32::from_bits);
        if now == Some(game) || now == Some(f32::MAX) {
            write_code(&mut mem, *addr, if full { f32::MAX.to_bits() } else { game.to_bits() });
        }
    }
}

/// whether the melee gate patch is in the code
pub fn has_melee_gate(system: &mut crate::System) -> bool {
    let mut mem = Mem(system);
    mem.u32(MELEE_GATE) == Some(0xE351_0000) && mem.u32(MELEE_GATE + 4) == Some(0x012F_FF1E)
}

pub fn set_melee_gate(system: &mut crate::System, on: bool) {
    if has_melee_gate(system) {
        let mut mem = Mem(system);
        write_code(&mut mem, MELEE_FLAG, on as u32);
    }
}

/// the button prompts' resolver (FUN_0049CC10) asks the control type through a cave, mods/mercs3d/add_qte.py: while
/// the flag's set it hears type C, whose prompts (the grab escapes among them) take the D-pad over the face buttons
const QTE_HOOK: u32 = 0x0049_CC98;
const QTE_CAVE: u32 = 0x0081_1F90;
const QTE_FLAG: u32 = 0x0081_1FA4;

pub fn has_dpad_prompts(system: &mut crate::System) -> bool {
    let mut mem = Mem(system);
    mem.u32(QTE_HOOK) == Some(0xEB0D_D4BC) && mem.u32(QTE_CAVE) == Some(0xE59F_C00C)
}

pub fn set_dpad_prompts(system: &mut crate::System, on: bool) {
    if has_dpad_prompts(system) {
        let mut mem = Mem(system);
        write_code(&mut mem, QTE_FLAG, on as u32);
    }
}

/// what the local player does
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerNow {
    /// upper body state: 0 FullMoveWait, 1 Wait, 2 Aim, 3 Fire, 4 ChangeWeapon, 5 Reload, 6 UseItem
    pub upper: u32,
    /// lower body state: 0 WaitUpperUse, 1 Wait, 2 Move, 3 AboutFace, ...
    pub lower: u32,
    /// the third person camera's element, 11 to 16 and 20 while aiming
    pub camera_element: Option<u32>,
    pub position: [f32; 3],
}

impl PlayerNow {
    pub fn aiming(&self) -> bool {
        matches!(self.upper, 2 | 3) || self.camera_element.is_some_and(|element| AIM_ELEMENTS.contains(&element))
    }

    pub fn moving(&self) -> bool {
        self.lower == 2
    }
}

pub fn player_now(system: &mut crate::System) -> Option<PlayerNow> {
    let mut mem = Mem(system);
    let player = local_player(&mut mem)?;
    let state = |mem: &mut Mem, offset: u32| {
        (mem.u32(player + offset) == Some(STATE_MANAGER_VTABLE)).then(|| mem.u32(player + offset + 0x3C)).flatten()
    };
    let upper = state(&mut mem, UPPER_STATES)?;
    let lower = state(&mut mem, LOWER_STATES)?;
    let camera_element = camera(&mut mem, TPS_CAMERA_VTABLE).and_then(|camera| mem.u32(camera + 0x90));
    let position = mem.vec3(player + 0x40)?;
    Some(PlayerNow { upper, lower, camera_element, position })
}

/// a research helper: the third person camera's FOV, element, and distance to its target
pub fn probe_camera(system: &mut crate::System) -> String {
    let mut mem = Mem(system);
    let Some(camera) = camera(&mut mem, TPS_CAMERA_VTABLE) else { return "no camera".into() };
    let fov = mem.f32(camera + 0x10).unwrap_or(0.0);
    let (Some(eye), Some(target)) = (mem.vec3(camera + 0x18), mem.vec3(camera + 0x38)) else { return String::new() };
    let (dx, dy, dz) = (target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]);
    let view_heading = dx.atan2(dz).to_degrees();
    let view_pitch = (-dy).atan2(dx.hypot(dz)).to_degrees();
    let player_object = local_player(&mut mem);
    let facing = player_object.and_then(|p| Some(mem.f32(p + PLAYER_FORWARD_X)?.atan2(mem.f32(p + PLAYER_FORWARD_Z)?).to_degrees()));
    let aim_pitch = player_object.and_then(|p| mem.f32(p + PLAYER_AIM_PITCH)).map(f32::to_degrees);
    let player = player_object.and_then(|player| mem.vec3(player + 0x40)).unwrap_or(eye);
    let distance = ((eye[0] - player[0]).powi(2) + (eye[2] - player[2]).powi(2)).sqrt();
    let element = mem.u32(camera + 0x90).unwrap_or(99);
    let look = mem.ptr(camera + 0x48).map(|controller| (mem.f32(controller + 0x1A8).unwrap_or(0.0), mem.f32(controller + 0x1AC).unwrap_or(0.0)));
    format!("camera fov {fov:.1} flat distance to the player {distance:.1} element {element} look {look:?} view heading {view_heading:.1} pitch(down+) {view_pitch:.1} player facing {facing:?} aim pitch {aim_pitch:?}")
}

/// the player's forward row (x, z) and aim pitch (radians, negative up), for the camera probe
const PLAYER_FORWARD_X: u32 = 0x90;
const PLAYER_FORWARD_Z: u32 = 0x98;
const PLAYER_AIM_PITCH: u32 = 0xE48;

/// RE5's look around (FUN_00848260) driven from here each console frame. Aiming starting from the camera's
/// direction (RE5's FUN_00B83BD0) the game does itself: entering its aim state it turns the player to the look
/// around yaw and takes the look pitch as the aim pitch, reading the controller's angles from the frame before. So
/// the angles go to 0 the frame the aim button goes down: the game still turns into the old view, and the aiming
/// camera isn't turned a second time.
#[derive(Clone, Debug, Default)]
pub struct Re5Look {
    /// the angles shown, radians: pitch (down positive), yaw
    pub angles: (f32, f32),
}

#[derive(Clone, Copy, Debug)]
pub struct LookSettings {
    pub sideways_degrees: f32,
    pub vertical_degrees: f32,
    /// how much of the way the view goes each 30th of a second, 1 instant
    pub snappiness: f32,
    /// the stick's push is multiplied by this before it's an angle: above 1 the full angle comes before a full push
    pub sensitivity: f32,
    pub invert_x: bool,
    pub invert_y: bool,
}

impl Re5Look {
    /// `stick` the right stick, `aim_held` the aim button down now, `game_aiming` the game's state (a frame later)
    pub fn step(&mut self, system: &mut crate::System, stick: (f32, f32), aim_held: bool, game_aiming: bool, settings: &LookSettings) {
        if aim_held || game_aiming {
            self.angles = (0.0, 0.0);
        } else {
            let (x, y) = stick;
            let pushed = x.abs() > 0.3 || y.abs() > 0.3;
            let gain = settings.sensitivity.clamp(0.1, 4.0);
            let (x, y) = if pushed { ((x * gain).clamp(-1.0, 1.0), (y * gain).clamp(-1.0, 1.0)) } else { (0.0, 0.0) };
            let x = if settings.invert_x { -x } else { x };
            let y = if settings.invert_y { -y } else { y };
            let target = (-y * settings.vertical_degrees.to_radians(), -x * settings.sideways_degrees.to_radians());
            // per 30th of a second, two console frames
            let ease = 1.0 - (1.0 - settings.snappiness.clamp(0.02, 1.0)).sqrt();
            self.angles = (self.angles.0 + (target.0 - self.angles.0) * ease, self.angles.1 + (target.1 - self.angles.1) * ease);
        }
        set_look_angles(system, true, self.angles.0, self.angles.1);
    }

    pub fn stop(&mut self, system: &mut crate::System) {
        *self = Re5Look::default();
        set_look_angles(system, false, 0.0, 0.0);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RemapSettings {
    /// RE5's type B: LT aims, RT fires, the right stick aims while aiming
    pub type_b: bool,
    pub re5_aim: bool,
    pub aim_deadzone: f32,
    pub aim_smoothing: f32,
}

/// the controller as the game gets it: type B and the aiming stick. Aiming is the aim button held (R, or ZL in type B)
/// and nothing else: the game stays in its fire state for half a second after the button's let go, while the player
/// can already walk, so its state would hold the stick as an aiming stick that long
#[derive(Clone, Debug, Default)]
pub struct Remap {
    /// the aiming stick, smoothed
    aim: (f32, f32),
    /// RE5 aiming's speed up while the stick's held all the way, 0 to 1
    turbo: f32,
}

impl Remap {
    /// returns whether the aim button's held
    pub fn apply(&mut self, input: &mut crate::services::hid::InputState, in_match: bool, settings: &RemapSettings) -> bool {
        use crate::services::hid::PadState;
        let aiming = in_match && (input.buttons.contains(PadState::R) || (settings.type_b && input.buttons.contains(PadState::ZL)));
        let (right_x, right_y) = (input.c_stick_x, input.c_stick_y);
        // type B's strafe while aiming: the game's X held, the game gets its own (L + aim: the circle pad walks, the
        // aim holds still, FUN_006F95F4) w/ the left stick, X itself kept from it
        let strafing = settings.type_b && aiming && input.buttons.contains(PadState::X);
        if settings.type_b {
            if input.buttons.contains(PadState::ZL) {
                input.buttons |= PadState::R;
            }
            if aiming {
                if input.buttons.contains(PadState::ZR) {
                    input.buttons |= PadState::Y;
                }
                if strafing {
                    input.buttons.remove(PadState::X);
                    input.buttons |= PadState::L;
                } else {
                    input.circle_x = right_x;
                    input.circle_y = right_y;
                }
            }
        }
        if strafing {
            // the left stick as it is: walking, not aiming
            self.turbo = 0.0;
            self.aim = (0.0, 0.0);
            return aiming;
        }
        if aiming && settings.re5_aim {
            // RE5's controller aim (uPlIntel FUN_00B86180): 10% deadzone on each axis, half speed scaled by the push,
            // and a "turbo" that adds the other half while the stick's all the way out (+3 a second, -4 letting off)
            let dead = |axis: f32| if axis.abs() <= 0.1 { 0.0 } else { axis.signum() * ((axis.abs() - 0.1) / 0.9).min(1.0) };
            let (x, y) = (dead(input.circle_x), dead(input.circle_y));
            let length = x.hypot(y);
            let push = length.min(1.0);
            let step = 1.0 / 60.0;
            self.turbo = (self.turbo + if push >= 0.95 { 3.0 * step } else { -4.0 * step }).clamp(0.0, 1.0);
            let speed = (0.45 * self.turbo + 0.5 * push * 1.0526).clamp(0.0, 1.0);
            // the game's own stick reading has a soft first half and tops out at 0.84; the measured table undoes it
            let reach = aim_push_for(speed * AIM_FULL);
            let (x, y) = if length > 0.0 { (x / length * reach, y / length * reach) } else { (0.0, 0.0) };
            input.circle_x = x;
            input.circle_y = y;
            self.aim = (0.0, 0.0);
        } else if aiming {
            self.turbo = 0.0;
            let (x, y) = (input.circle_x, input.circle_y);
            let length = x.hypot(y);
            let dead = settings.aim_deadzone.clamp(0.0, 0.95);
            let scaled = if length <= dead { 0.0 } else { ((length - dead) / (1.0 - dead)).min(1.0) };
            let (x, y) = if length > 0.0 { (x / length * scaled, y / length * scaled) } else { (0.0, 0.0) };
            // the more smoothing, the less of the way it goes each frame; at 0 it's the stick as is
            let follow = 1.0 - settings.aim_smoothing.clamp(0.0, 0.95);
            self.aim = (self.aim.0 + (x - self.aim.0) * follow, self.aim.1 + (y - self.aim.1) * follow);
            input.circle_x = self.aim.0;
            input.circle_y = self.aim.1;
        } else {
            self.turbo = 0.0;
            self.aim = (0.0, 0.0);
        }
        aiming
    }
}

/// the player's facing quaternion's y and w (+0x50 x, +0x54 y, +0x58 z, +0x5C w): a turn about the vertical axis
const PLAYER_FACING_Y: u32 = 0x54;
const PLAYER_FACING_W: u32 = 0x5C;

/// the local player's heading in radians (0 = +z), from its facing quaternion
pub fn player_yaw(system: &mut crate::System) -> Option<f32> {
    let mut mem = Mem(system);
    let player = local_player(&mut mem)?;
    let (y, w) = (mem.f32(player + PLAYER_FACING_Y)?, mem.f32(player + PLAYER_FACING_W)?);
    Some(2.0 * y.atan2(w))
}

/// turns the local player by this many radians, its facing quaternion rewritten (the game builds the rest from it)
pub fn turn_player(system: &mut crate::System, radians: f32) -> bool {
    let Some(yaw) = player_yaw(system) else { return false };
    let mut mem = Mem(system);
    let Some(player) = local_player(&mut mem) else { return false };
    let yaw = yaw + radians;
    write(&mut mem, player + PLAYER_FACING_Y, (yaw / 2.0).sin());
    write(&mut mem, player + PLAYER_FACING_W, (yaw / 2.0).cos());
    true
}

/// the aim's pitch in radians (positive = down), while aiming
pub fn aim_pitch(system: &mut crate::System) -> Option<f32> {
    let mut mem = Mem(system);
    let player = local_player(&mut mem)?;
    mem.f32(player + PLAYER_AIM_PITCH)
}

/// the aim's pitch, radians, positive down: the player's (+0xE48, where the gun points) and the third person
/// camera's (its controller +0x194, where the aiming camera looks), which the game moves together from the stick
pub fn set_aim_pitch(system: &mut crate::System, radians: f32) -> bool {
    let mut mem = Mem(system);
    let Some(player) = local_player(&mut mem) else { return false };
    write(&mut mem, player + PLAYER_AIM_PITCH, radians);
    if let Some(controller) = camera(&mut mem, TPS_CAMERA_VTABLE).and_then(|camera| mem.ptr(camera + 0x48)) {
        write(&mut mem, controller + CAMERA_AIM_PITCH, radians);
    }
    true
}

/// the camera controller's aim pitch, following the player's while aiming
const CAMERA_AIM_PITCH: u32 = 0x194;

/// how far the aim goes up and down, radians (negative up): the aiming camera element's PitchMin and PitchMax
/// (+0x8C/+0xA4, degrees; -60 and 60 for the guns)
pub fn aim_pitch_limits(system: &mut crate::System) -> Option<(f32, f32)> {
    let mut mem = Mem(system);
    let camera = camera(&mut mem, TPS_CAMERA_VTABLE)?;
    let index = mem.u32(camera + 0x90)?;
    let resource = mem.ptr(camera + 0xA4)?;
    let count = mem.u32(resource + 0x64)?;
    (index < count).then_some(())?;
    let list = mem.ptr(resource + 0x70)?;
    let element = mem.ptr(list + index * 4)?;
    let (low, high) = (mem.f32(element + 0x8C)?, mem.f32(element + 0xA4)?);
    (-90.0..0.0).contains(&low).then_some(())?;
    (0.0..=90.0).contains(&high).then_some(())?;
    Some((low.to_radians(), high.to_radians()))
}
