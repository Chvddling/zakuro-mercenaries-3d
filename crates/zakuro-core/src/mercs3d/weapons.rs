//! the player's item pack (player +0xDDC): 9 slots of item pointers at +0x04, the slot in hand at +0x2C, the last gun
//! at +0x38. Slots 0 to 2 are the guns, 3 the first aid spray, 4 and 5 the grenades (the bottom screen's grid shows
//! them in two columns: 0 1 2 down the left, 3 4 5 down the right). D-pad up and down cycle the guns
//! (FUN_004FF1B4 w/ slot 9), the grenade patch puts slot 4 on D-pad right and 5 on left

use super::local_player;
use super::mem::Mem;

const ITEM_PACK: u32 = 0xDDC;
const SLOTS: u32 = 0x04;
const IN_HAND: u32 = 0x2C;
const LAST_GUN: u32 = 0x38;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weapons {
    /// the slot in hand
    pub in_hand: u32,
    /// the gun the player had last, where up and down go from a grenade or the spray
    pub last_gun: u32,
    /// which of slots 0 to 5 hold an item (a used-up grenade's slot is empty, its icon stays on the grid at 0)
    pub filled: [bool; 6],
}

impl Weapons {
    /// the slot D-pad up (`down` false) or down would switch to, as FUN_004FF1B4 picks it: the next gun in
    /// 0 1 2 order, round from the end, skipping empty slots, from a grenade or the spray the last gun
    pub fn cycle(&self, down: bool) -> Option<u32> {
        let mut slot = self.in_hand;
        for _ in 0..5 {
            slot = if slot > 2 {
                self.last_gun
            } else if down {
                (slot + 1) % 3
            } else if slot == 0 {
                2
            } else {
                slot - 1
            };
            if slot < 6 && self.filled[slot as usize] {
                return (slot != self.in_hand).then_some(slot);
            }
        }
        None
    }
}

pub fn weapons(system: &mut crate::System) -> Option<Weapons> {
    let mut mem = Mem(system);
    let player = local_player(&mut mem)?;
    let pack = mem.ptr(player + ITEM_PACK)?;
    let in_hand = mem.u32(pack + IN_HAND)?;
    let last_gun = mem.u32(pack + LAST_GUN)?;
    let mut filled = [false; 6];
    for (slot, filled) in filled.iter_mut().enumerate() {
        *filled = mem.u32(pack + SLOTS + slot as u32 * 4)? != 0;
    }
    (in_hand < 9).then_some(Weapons { in_hand, last_gun, filled })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_like_the_game() {
        let all = Weapons { in_hand: 0, last_gun: 0, filled: [true; 6] };
        assert_eq!(all.cycle(true), Some(1));
        assert_eq!(all.cycle(false), Some(2));
        let rifle = Weapons { in_hand: 2, ..all };
        assert_eq!((rifle.cycle(false), rifle.cycle(true)), (Some(1), Some(0)));
        let one_gun = Weapons { in_hand: 0, last_gun: 0, filled: [true, false, false, true, true, true] };
        assert_eq!((one_gun.cycle(false), one_gun.cycle(true)), (None, None));
        let grenade = Weapons { in_hand: 4, last_gun: 1, filled: [true; 6] };
        assert_eq!((grenade.cycle(false), grenade.cycle(true)), (Some(1), Some(1)));
    }
}
