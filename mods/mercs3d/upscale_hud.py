"""Makes the high-res HUD pack (Zakuro's data folder: mercs3d/hud-hires) from the game's own files.

1. Extract the textures listed in hud_textures.txt from the RomFS:
     examples/romfs_ls <rom.3ds> <path w/o the leading slash> <out.tex>
2. Name them like a texture pack (MT Framework .tex, format by the header's byte 13: 3 RGBA8 -> 0, 0x10 IA4 -> 9,
   1 RGBA4 -> 4):
     cargo run --release -p zakuro-gpu --example texpng -- <dir> <file.tex>:<format>...
   which writes raw RGBA; make PNGs of them (Pillow: Image.frombytes('RGBA', (w, h), data)).
3. Upscale 4x:  MODEL=RealESRGAN_x4plus.pth OUT=<pack dir>/ python3 upscale_hud.py <png>...
   (pip install torch spandrel scipy pillow; the model is Real-ESRGAN's RealESRGAN_x4plus.pth)

The pictures are the game's art, upscaled: they stay on the player's computer, not in this repository.
"""
import os
import sys

import numpy as np
import torch
from PIL import Image
from scipy import ndimage
from spandrel import ModelLoader

torch.set_num_threads(os.cpu_count() or 2)
model = ModelLoader().load_from_file(os.environ.get("MODEL", "RealESRGAN_x4plus.pth")).eval()
out_dir = os.environ.get("OUT", "hud-hires/")


def run(rgb):
    """HxWx3 bytes, 4 times the size"""
    tensor = torch.from_numpy(rgb).float().div(255).permute(2, 0, 1)[None]
    with torch.no_grad():
        out = model(tensor)
    return out[0].permute(1, 2, 0).clamp(0, 1).mul(255).round().byte().numpy()


for path in sys.argv[1:]:
    pixels = np.array(Image.open(path).convert("RGBA"))
    rgb, alpha = pixels[..., :3].copy(), pixels[..., 3]
    # the colour under see-through pixels would bleed into the edges: the nearest seen colour goes there
    seen = alpha > 0
    if seen.any() and not seen.all():
        nearest = ndimage.distance_transform_edt(~seen, return_distances=False, return_indices=True)
        rgb = rgb[nearest[0], nearest[1]]
    up = np.dstack([run(rgb), run(np.repeat(alpha[..., None], 3, axis=2)).mean(axis=2).round().astype(np.uint8)])
    Image.fromarray(up, "RGBA").save(os.path.join(out_dir, os.path.basename(path)))
    print("done", os.path.basename(path), flush=True)
