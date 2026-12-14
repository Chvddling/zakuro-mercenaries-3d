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

/// the look around input: a vector the control slots copy each frame (mSurveyAnalog), nothing writes it on a 3DS
pub const SURVEY_ANALOG: u32 = 0x008B_E588;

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
        let limits = [values.look_sideways, values.look_sideways, values.look_vertical, values.look_vertical];
        for (offset, limit) in SURVEY_OFFSETS.iter().zip(limits) {
            write(&mut mem, element + offset, limit);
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

/// the look around input, -1 to 1 each way; the game turns the view toward it, and back when it's 0
pub fn set_look(system: &mut crate::System, x: f32, y: f32) {
    let mut mem = Mem(system);
    write(&mut mem, SURVEY_ANALOG, x.clamp(-1.0, 1.0));
    write(&mut mem, SURVEY_ANALOG + 4, y.clamp(-1.0, 1.0));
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
    let _ = target;
    let player = local_player(&mut mem).and_then(|player| mem.vec3(player + 0x40)).unwrap_or(eye);
    let distance = ((eye[0] - player[0]).powi(2) + (eye[2] - player[2]).powi(2)).sqrt();
    let element = mem.u32(camera + 0x90).unwrap_or(99);
    let look = mem.ptr(camera + 0x48).map(|controller| (mem.f32(controller + 0x1A8).unwrap_or(0.0), mem.f32(controller + 0x1AC).unwrap_or(0.0)));
    format!("camera fov {fov:.1} flat distance to the player {distance:.1} element {element} look {look:?}")
}
