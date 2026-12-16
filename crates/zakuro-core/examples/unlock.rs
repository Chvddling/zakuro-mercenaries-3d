//! `unlock <MER_SAVE.dat>` unlocks everything in a save, records cleared
fn main() {
    let path = std::env::args().nth(1).expect("usage: unlock <MER_SAVE.dat>");
    let mut data = std::fs::read(&path).unwrap();
    zakuro_core::mercs3d::save::unlock_everything(&mut data).unwrap();
    std::fs::write(&path, data).unwrap();
}
