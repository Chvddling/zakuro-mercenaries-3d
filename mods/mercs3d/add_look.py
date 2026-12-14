"""Adds the 2026-12-14 RE5 look-around hook to a code.ips: usage add_look.py in.ips cave2.bin code.bin out.ips"""
import sys, struct
src, cave_path, code_path, out = sys.argv[1:5]
code = open(code_path, 'rb').read()
BASE, AT, CAVE = 0x100000, 0x005B2754, 0x811F60
assert struct.unpack_from('<I', code, AT - BASE)[0] == 0xE5950048
bl = 0xEB000000 | (((CAVE - (AT + 8)) >> 2) & 0xFFFFFF)
cave = open(cave_path, 'rb').read()
assert code[CAVE - BASE:CAVE - BASE + len(cave)] == bytes(len(cave))
ips = open(src, 'rb').read(); assert ips[-3:] == b'EOF'
body = bytearray(ips[:-3])
for off, data in ((AT - BASE, struct.pack('<I', bl)), (CAVE - BASE, cave)):
    body += off.to_bytes(3, 'big') + len(data).to_bytes(2, 'big') + data
open(out, 'wb').write(body + b'EOF')
print(hex(bl), len(body) + 3)
