//! `texpng <out dir> <file.tex>:<format number>...`: a game's MT Framework .tex (16 byte header: mip count, width,
//! height in its second word) as raw RGBA named like the picture a texture pack names for it, to make a pack from the game's files
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::Path::new(&args[1]);
    for spec in &args[2..] {
        let (file, format) = spec.rsplit_once(':').expect("file:format");
        let data = std::fs::read(file).unwrap();
        let word = u32::from_le_bytes(data[8..12].try_into().unwrap());
        let (width, height) = ((word >> 6) & 0x1FFF, word >> 19);
        let format = zakuro_gpu::texture::TextureFormat::from_raw(format.parse().unwrap());
        let texels = &data[16..];
        let mut rows = Vec::new();
        let hash = zakuro_gpu::pack::hash(zakuro_gpu::pack::Hashing::Rows, texels, format, width, height, &mut rows).unwrap();
        // raw RGBA rows, top first as a pack's picture has them, for another tool to make a PNG of
        let mut picture = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                picture.extend_from_slice(&zakuro_gpu::texture::sample_texel(texels, format, width, x, y));
            }
        }
        let name = format!("tex1_{width}x{height}_{hash:016X}_{}_mip0.rgba", raw_number(format));
        std::fs::write(out.join(&name), picture).unwrap();
        println!("{file} -> {name}");
    }
}

fn raw_number(format: zakuro_gpu::texture::TextureFormat) -> u32 {
    (0..14).find(|&n| zakuro_gpu::texture::TextureFormat::from_raw(n) == format).unwrap()
}
