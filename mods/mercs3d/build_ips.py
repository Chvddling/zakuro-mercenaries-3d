"""Adds the 2026-12-14 patches (event helper, enemy turn rates, melee gate, Wesker on the Debug button)
to the existing code.ips. usage: build_ips.py old.ips cave.bin code.bin out.ips"""
import sys, struct
old, cave_path, code_path, out = sys.argv[1:5]
code = open(code_path, 'rb').read()
BASE, CAVE = 0x100000, 0x811E70
def branch(at, to, link):
    off = (to - (at + 8)) >> 2
    return (0xEB000000 if link else 0xEA000000) | (off & 0xFFFFFF)
writes = {
    0x004FB59C: branch(0x004FB59C, 0x811E70, False),  # event helper
    0x00510CA8: branch(0x00510CA8, 0x811EB8, True),   # Walk turn
    0x0050D84C: branch(0x0050D84C, 0x811EC8, True),   # Run turn (s18)
    0x0050D928: branch(0x0050D928, 0x811ED8, True),   # Run turn 2
    0x005343E0: branch(0x005343E0, 0x811EE8, True),   # BowGun aim
    0x0053440C: branch(0x0053440C, 0x811EF8, True),
    0x00549498: branch(0x00549498, 0x811EE8, True),   # Rocket aim
    0x005494C4: branch(0x005494C4, 0x811EF8, True),
    0x0050A7D0: branch(0x0050A7D0, 0x811F08, True),
    0x00587D08: branch(0x00587D08, 0x811F14, False),  # melee gate
    0x006F8A94: 0xE2000001,  # Wesker: Debug button (engine bit 1) instead of D-pad Right
    0x006F8A98: 0xE1A02000,
}
expect = {0x004FB59C: 0xE92D4070, 0x00510CA8: 0xED9F0A32, 0x0050D84C: 0xE3500002, 0x0050D928: None,
          0x005343E0: None, 0x0053440C: None, 0x00549498: None, 0x005494C4: None, 0x0050A7D0: None,
          0x00587D08: 0xE3510000, 0x006F8A94: 0xE2000020, 0x006F8A98: 0xE1A022A0}
recs = []
for a, v in sorted(writes.items()):
    cur = struct.unpack_from('<I', code, a - BASE)[0]
    if expect.get(a) is not None: assert cur == expect[a], (hex(a), hex(cur))
    print(f'{a:08X} {cur:08X} -> {v:08X}')
    recs.append((a - BASE, struct.pack('<I', v)))
cave = open(cave_path, 'rb').read()
assert code[CAVE - BASE: CAVE - BASE + len(cave)] == bytes(len(cave)), 'cave not empty'
recs.append((CAVE - BASE, cave))
ips = open(old, 'rb').read()
assert ips[:5] == b'PATCH' and ips[-3:] == b'EOF'
body = bytearray(ips[:-3])
for off, data in recs:
    body += off.to_bytes(3, 'big') + len(data).to_bytes(2, 'big') + data
body += b'EOF'
open(out, 'wb').write(body)
print(len(recs), 'records added', len(body), 'bytes')
