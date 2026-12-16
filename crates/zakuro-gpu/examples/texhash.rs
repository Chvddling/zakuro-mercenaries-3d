//! `texhash <file> <offset> <width> <height> <format number>`: a texture's texture pack hashes, by its bytes and
//! as Citra uploaded it, for naming a pack's pictures w/o running the game
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&args[1]).unwrap();
    let offset: usize = args[2].parse().unwrap();
    let (width, height): (u32, u32) = (args[3].parse().unwrap(), args[4].parse().unwrap());
    let format = zakuro_gpu::texture::TextureFormat::from_raw(args[5].parse().unwrap());
    let mut rows = Vec::new();
    let data = &data[offset..];
    let bytes = zakuro_gpu::pack::hash(zakuro_gpu::pack::Hashing::Bytes, data, format, width, height, &mut rows);
    let laid = zakuro_gpu::pack::hash(zakuro_gpu::pack::Hashing::Rows, data, format, width, height, &mut rows);
    println!("bytes {:016X} rows {:016X}", bytes.unwrap_or(0), laid.unwrap_or(0));
}
