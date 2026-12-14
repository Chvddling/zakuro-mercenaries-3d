//! MER_SAVE.dat (project doc claude/save-data.md): 0x20D0 bytes, no checksum, read at boot

use std::path::PathBuf;

pub const SAVE_NAME: &str = "MER_SAVE.dat";
pub const SAVE_SIZE: usize = 0x20D0;

/// where the running game keeps its save
pub fn save_path(system: &crate::System) -> PathBuf {
    system.services.fs.user_dir.join("savedata").join(format!("{:016X}", super::TITLE_ID)).join(SAVE_NAME)
}

fn fill(data: &mut [u8], from: usize, to: usize, byte: u8) {
    data[from..to].fill(byte);
}

/// everything unlocked (stages, characters, costumes, weapons, skills at their top level), records gone (ranks,
/// high scores, best runs' loadouts, medals, play counters); the header, last loadouts and the rest kept
pub fn unlock_everything(data: &mut [u8]) -> Result<(), String> {
    if data.len() != SAVE_SIZE {
        return Err(format!("the save is {} bytes, not {SAVE_SIZE}", data.len()));
    }
    // records
    fill(data, 0x0048, 0x0408, 0xFF); // best ranks, solo and duo
    fill(data, 0x0408, 0x1308, 0x00); // high scores, solo and duo
    fill(data, 0x1308, 0x1E48, 0xFF); // loadouts of the best runs
    fill(data, 0x1E74, 0x1EA8, 0x00); // medals
    fill(data, 0x1EC0, 0x1EE0, 0x00); // play counters the medals count
    // unlocks, as in a 100% save
    data[0x1E54] = 0x08; // stages
    fill(data, 0x1E58, 0x1E68, 0x01); // 16 characters and costumes
    fill(data, 0x1E68, 0x1E71, 0x01); // 9 weapons and loadouts
    fill(data, 0x1EE0, 0x1F51, 0x01); // 113 skill unlocks
    for skill in 0..29 {
        let at = 0x1F58 + skill * 12;
        data[at..at + 4].copy_from_slice(&2u32.to_le_bytes()); // level 2, the top
        data[at + 4..at + 8].copy_from_slice(&1u32.to_le_bytes()); // unlocked
        data[at + 8..at + 12].copy_from_slice(&0u32.to_le_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocks_and_clears() {
        let mut data = vec![0x33u8; SAVE_SIZE];
        unlock_everything(&mut data).unwrap();
        assert_eq!(data[0x1E54], 8);
        assert!(data[0x0408..0x1308].iter().all(|&b| b == 0));
        assert!(data[0x1EE0..0x1F51].iter().all(|&b| b == 1));
        assert_eq!(&data[0x1F58..0x1F64], &[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(data[0x0008], 0x33, "last loadouts kept");
        assert!(unlock_everything(&mut vec![0; 10]).is_err());
    }
}
