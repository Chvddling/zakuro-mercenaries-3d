//! `romfs_ls rom.3ds [dir]` lists the game's RomFS, or dumps a file w/ `romfs_ls rom.3ds path out`
fn walk(system: &zakuro_core::System, fs: &zakuro_fs::romfs::RomFs, dir: &zakuro_fs::romfs::DirEntry, path: &str) {
    for (_, file) in fs.files(dir) {
        println!("{path}/{} {}", file.name, file.data_size);
    }
    for (_, sub) in fs.subdirs(dir) {
        walk(system, fs, &sub, &format!("{path}/{}", sub.name));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let system = zakuro_core::loader::load(&args[1], Default::default()).unwrap();
    if let (Some(path), Some(out)) = (args.get(2), args.get(3)) {
        std::fs::write(out, zakuro_core::mercs3d::rom_file(&system, path).expect("no such file")).unwrap();
        return;
    }
    let title = system.title.as_ref().unwrap();
    let fs = title.romfs.as_ref().unwrap();
    walk(&system, fs, &fs.root().unwrap(), "");
}
