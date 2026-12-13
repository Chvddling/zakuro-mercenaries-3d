//! Resident Evil: The Mercenaries 3D (USA, Rev 1) specific help: what the game shows, its enemies,
//! its starting points. Everything here reads (and in a few places writes) the game's own memory.

pub mod mem;

/// the title these addresses are for
pub const TITLE_ID: u64 = 0x0004_0000_0003_5900;

pub const S_ENEMY: u32 = 0x008D_594C;
pub const ENEMY_LIST: u32 = 0x20;
pub const CHICKEN_VTABLE: u32 = 0x0088_4894;
pub const STATE_MANAGER_VTABLE: u32 = 0x0088_8348;

/// every object on the sEnemy list (the chicken included), at most 64
pub fn enemy_objects(mem: &mut mem::Mem) -> Vec<u32> {
    let mut out = Vec::new();
    let Some(manager) = mem.ptr(S_ENEMY) else { return out };
    let sentinel = manager + ENEMY_LIST;
    let mut node = mem.ptr(sentinel + 4);
    while let Some(at) = node.filter(|&at| at != sentinel) {
        if out.len() >= 64 {
            break;
        }
        if let Some(owner) = mem.ptr(at + 0x10) {
            out.push(owner);
        }
        node = mem.ptr(at + 4);
    }
    out
}

/// what one enemy is doing right now
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Enemy {
    pub object: u32,
    pub class: String,
    pub position: [f32; 3],
    pub state: Option<u32>,
    pub state_name: String,
    pub previous: Option<u32>,
    pub chicken: bool,
}

/// the state manager an enemy points to at +0xCF0: +0x30 states, +0x34 count, +0x3C current, +0x40 previous
pub const ENEMY_STATE_MANAGER: u32 = 0xCF0;

pub fn enemies(system: &mut crate::System) -> Vec<Enemy> {
    let mut mem = mem::Mem(system);
    let objects = enemy_objects(&mut mem);
    objects
        .into_iter()
        .map(|object| {
            let chicken = mem.u32(object) == Some(CHICKEN_VTABLE);
            let class = mem.class_name(object).unwrap_or_else(|| format!("{object:08X}"));
            let position = mem.vec3(object + 0x40).unwrap_or_default();
            let mut enemy = Enemy { object, class, position, chicken, ..Default::default() };
            if let Some(manager) = mem.ptr(object + ENEMY_STATE_MANAGER).filter(|&m| mem.u32(m) == Some(STATE_MANAGER_VTABLE)) {
                let now = mem.u32(manager + 0x3C);
                let before = mem.u32(manager + 0x40);
                enemy.state = now.filter(|&n| n < 512);
                enemy.previous = before.filter(|&n| n < 512);
                if let (Some(states), Some(now)) = (mem.ptr(manager + 0x30), enemy.state) {
                    if let Some(state) = mem.ptr(states + now * 4) {
                        enemy.state_name = mem.class_name(state).unwrap_or_default();
                    }
                }
            }
            enemy
        })
        .collect()
}

/// a research helper: the state manager words of every enemy
pub fn probe_state_managers(system: &mut crate::System) -> String {
    let list = enemies(system);
    let mut mem = mem::Mem(system);
    let mut text = String::new();
    if let Some(main) = mem.ptr(0x008B_E7C0) {
        text += &format!("sMain fps {:?} max {:?}\n", mem.f32(main + 0x2C), mem.f32(main + 0x30));
    }
    drop(mem);
    text += &format!("screen {:?} player {:?} start {:?}\ndots {:?}\n", screen(system), player_position(system), start_points(system), minimap_dots(system));
    let mut mem = mem::Mem(system);
    for enemy in list {
        let manager = mem.ptr(enemy.object + ENEMY_STATE_MANAGER).unwrap_or(0);
        let words: Vec<String> = (0..0x18).map(|i| format!("{:08X}", mem.u32(manager + i * 4).unwrap_or(0))).collect();
        text += &format!("{:08X} {} {:?} {:?}/{:?} {}  [{}]\n", enemy.object, enemy.class, enemy.position, enemy.state, enemy.previous, enemy.state_name, words.join(" "));
    }
    text
}

pub const S_MAIN: u32 = 0x008B_E7C0;

/// sets the game's frame cap: 60 updates a second of half steps, or the original 30.
/// the baked 60 fps fixes look at the step, so they turn themselves off at 30.
/// a cheat named like "60 fps" is kept in step so the two never fight.
pub fn set_sixty(system: &mut crate::System, sixty: bool) {
    for cheat in system.cheats.iter_mut() {
        let name = cheat.name.to_ascii_lowercase().replace(' ', "");
        if name.contains("60fps") {
            cheat.enabled = sixty;
        }
    }
    let mut mem = mem::Mem(system);
    if let Some(main) = mem.ptr(S_MAIN) {
        let max: f32 = if sixty { 60.0 } else { 30.0 };
        if mem.f32(main + 0x2C) == Some(30.0) && mem.0.memory.is_writable(main + 0x30, 4) {
            use zakuro_cpu::Bus;
            mem.0.memory.write32(main + 0x30, max.to_bits());
        }
    }
}

/// whether the game runs at 60 updates a second right now
pub fn is_sixty(system: &mut crate::System) -> bool {
    let mut mem = mem::Mem(system);
    mem.ptr(S_MAIN).and_then(|main| mem.f32(main + 0x30)).is_some_and(|max| max > 45.0)
}

pub const S_ID_COCKPIT: u32 = 0x008D_586C;
pub const S_GAME_AREA: u32 = 0x008B_E77C;
pub const S_PLAYER: u32 = 0x008D_589C;
pub const S_MISSION: u32 = 0x008D_58D4;
pub const S_NETWORK: u32 = 0x008B_E7C8;
pub const MAP_TABLE: u32 = 0x008D_F158;
pub const MAP_OFFSET: u32 = 0x008B_5B08;
pub const RESULT_SCENE_VTABLE: u32 = 0x0087_F738;
pub const POINT_DATA_VTABLE: u32 = 0x0089_7D80;

/// which kind of screen the game shows, for the single screen layout
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// menus, loading, pause: both screens matter
    #[default]
    Other,
    /// playing a match: the bottom screen only holds the minimap and the items
    Match,
    /// the results after a match
    Results,
}

/// the cockpit's map unit and its texture, when the minimap is up
fn cockpit_map(mem: &mut mem::Mem) -> Option<(u32, u32, u32)> {
    let cockpit = mem.ptr(S_ID_COCKPIT)?;
    let sub = mem.ptr(cockpit + 0x28)?;
    let map = mem.ptr(sub + 0x188)?;
    (mem.u32(map + 0x158)? & 1 != 0).then_some(())?;
    let texture = mem.ptr(map + 0x180)?;
    (mem.u32(texture + 0x58)? & 1 != 0).then_some(())?;
    Some((cockpit, map, texture))
}

pub fn screen(system: &mut crate::System) -> Screen {
    let mut mem = mem::Mem(system);
    let results = mem
        .ptr(S_GAME_AREA)
        .and_then(|area| mem.ptr(area + 0x3828))
        .and_then(|scene| mem.u32(scene))
        .is_some_and(|vtable| vtable == RESULT_SCENE_VTABLE);
    if results {
        return Screen::Results;
    }
    let Some((cockpit, _, _)) = cockpit_map(&mut mem) else { return Screen::Other };
    let paused = mem.ptr(cockpit + 0x3C).and_then(|pause| mem.u32(pause + 0x158)).is_some_and(|flags| flags & 1 != 0);
    if paused { Screen::Other } else { Screen::Match }
}

/// the player on this console
pub fn local_player(mem: &mut mem::Mem) -> Option<u32> {
    let manager = mem.ptr(S_PLAYER)?;
    let sentinel = manager + 0x1C;
    let mut node = mem.ptr(sentinel + 4)?;
    for _ in 0..8 {
        if node == sentinel {
            break;
        }
        if let Some(chara) = mem.ptr(node + 0x10) {
            if mem.u8(chara + 0xCC0) == Some(1) {
                return Some(chara);
            }
        }
        node = mem.ptr(node + 4)?;
    }
    None
}

pub fn player_position(system: &mut crate::System) -> Option<[f32; 3]> {
    let mut mem = mem::Mem(system);
    let player = local_player(&mut mem)?;
    mem.vec3(player + 0x40)
}

/// an enemy on the minimap, in bottom screen pixels (320x240)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    /// the enemy it stands for
    pub object: u32,
    pub x: f32,
    pub y: f32,
    /// more than a floor above or below the player
    pub other_floor: bool,
}

pub const MINIMAP_CENTER: (f32, f32) = (240.0, 120.0);
pub const MINIMAP_RADIUS: f32 = 69.0;
pub const FLOOR_HEIGHT: f32 = 250.0;

/// the game's world to map conversion (FUN_004ACFB8): a scale for each sign of X and Z
fn map_axis(table: &[f32; 8], value: f32, axis: usize) -> f32 {
    let a = table[axis];
    if a != 0.0 && (a > 0.0) == (value > 0.0) {
        return -(value / (a * 100.0)) * table[4 + axis];
    }
    let b = table[2 + axis];
    if b != 0.0 && (b > 0.0) == (value > 0.0) {
        return -(value / (b * 100.0)) * table[6 + axis];
    }
    0.0
}

/// where the enemies are on the bottom screen's minimap, none when the minimap isn't up
pub fn minimap_dots(system: &mut crate::System) -> Vec<Dot> {
    let mut dots = Vec::new();
    let mut mem = mem::Mem(system);
    let Some((_, map, texture)) = cockpit_map(&mut mem) else { return dots };
    let Some(stage) = mem.u32(map + 0x17C).filter(|&stage| stage <= 15) else { return dots };
    let mut table = [0f32; 8];
    for (i, entry) in table.iter_mut().enumerate() {
        let Some(value) = mem.f32(MAP_TABLE + stage * 0x20 + i as u32 * 4) else { return dots };
        *entry = value;
    }
    let (Some(off_x), Some(off_y), Some(tex_x), Some(tex_y)) =
        (mem.f32(MAP_OFFSET), mem.f32(MAP_OFFSET + 4), mem.f32(texture + 0x90), mem.f32(texture + 0x94))
    else {
        return dots;
    };
    let (player_x, player_y) = (tex_x - off_x, tex_y - off_y);
    let player_height = local_player(&mut mem).and_then(|player| mem.f32(player + 0x44));
    for enemy in enemy_objects(&mut mem) {
        if mem.u32(enemy) == Some(CHICKEN_VTABLE) {
            continue;
        }
        let Some([x, y, z]) = mem.vec3(enemy + 0x40) else { continue };
        let dx = player_x - map_axis(&table, x, 0);
        let dy = player_y - map_axis(&table, z, 1);
        if dx.abs() <= MINIMAP_RADIUS && dy.abs() <= MINIMAP_RADIUS {
            let other_floor = player_height.is_some_and(|height| (y - height).abs() > FLOOR_HEIGHT);
            dots.push(Dot { object: enemy, x: MINIMAP_CENTER.0 + dx, y: MINIMAP_CENTER.1 + dy, other_floor });
        }
    }
    dots
}

/// a starting point the game is about to choose from
#[derive(Clone, Debug, PartialEq)]
pub struct StartPoint {
    pub address: u32,
    pub position: [f32; 3],
    pub yaw: f32,
    pub used: bool,
}

/// the mission's starting points: (mission id, rStartPosition address, points), when it has two or more
pub fn start_points(system: &mut crate::System) -> Option<(u32, u32, Vec<StartPoint>)> {
    let mut mem = mem::Mem(system);
    let mission = mem.ptr(S_MISSION)?;
    let start = mem.any_ptr(mission + 0x60)?;
    let count = mem.u32(start + 0x64).filter(|count| (2..=8).contains(count))?;
    let points = mem.any_ptr(start + 0x70)?;
    let mut out = Vec::new();
    for i in 0..count {
        let address = mem.any_ptr(points + i * 4)?;
        (mem.u32(address)? == POINT_DATA_VTABLE).then_some(())?;
        out.push(StartPoint { address, position: mem.vec3(address + 8)?, yaw: mem.f32(address + 0x28)?, used: mem.u8(address + 0x30)? != 0 });
    }
    let id = mem.u32(mission + 0x18)?;
    Some((id, start, out))
}

/// leaves only the chosen point free, so the game's picker (FUN_005DF580) takes it
pub fn choose_start_point(system: &mut crate::System, points: &[StartPoint], chosen: usize) {
    let mut mem = mem::Mem(system);
    for (i, point) in points.iter().enumerate() {
        if i != chosen {
            mem.write_u8(point.address + 0x30, 1);
        }
    }
}

/// online co-op, where the host picks the points
pub fn in_coop(system: &mut crate::System) -> bool {
    let mut mem = mem::Mem(system);
    mem.ptr(S_NETWORK).and_then(|network| mem.ptr(network + 0x5C)).and_then(|session| mem.u32(session + 0xA10)).is_some_and(|active| active != 0)
}

/// "Mission 2-3" for 0x0102
pub fn mission_name(id: u32) -> String {
    format!("Mission {}-{}", ((id >> 8) & 0xFF) + 1, (id & 0xFF) + 1)
}

/// this update's step in 1/mFps units: 1.0 at 30 updates a second, 0.5 at 60
pub fn delta_step(system: &mut crate::System) -> Option<f32> {
    let mut mem = mem::Mem(system);
    let main = mem.ptr(S_MAIN)?;
    mem.f32(main + 0x5C)
}

/// the match's remaining time in seconds, as the top screen counts it down (sMission+0x68)
pub fn match_timer(system: &mut crate::System) -> Option<f32> {
    let mut mem = mem::Mem(system);
    let mission = mem.ptr(S_MISSION)?;
    mem.f32(mission + 0x68).filter(|time| (0.0..=3600.0).contains(time))
}
