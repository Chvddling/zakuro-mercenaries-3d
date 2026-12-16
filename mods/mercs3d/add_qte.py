"""Adds the 2026-12-16 'grab escapes on the D-pad' hook to a code.ips: usage add_qte.py in.ips code.bin out.ips

The action command button resolver FUN_0049CC10 asks the control type (FUN_004D39A8) and, for a prompt that has
both a face button and a D-pad direction, takes the D-pad in type 2 (C). The call at 0x0049CC98 goes to a cave that
answers 2 while the flag word at 0x00811FA4 is set (Zakuro writes it, the patch ships it set), else the real one."""
import sys, struct
src, code_path, out = sys.argv[1:4]
code = open(code_path, 'rb').read()
BASE, AT, CAVE, TARGET = 0x100000, 0x0049CC98, 0x811F90, 0x004D39A8
bl = lambda at, to, cond=0xE: (cond << 28) | 0x0B000000 | (((to - (at + 8)) >> 2) & 0xFFFFFF)
b = lambda at, to: 0xEA000000 | (((to - (at + 8)) >> 2) & 0xFFFFFF)
assert struct.unpack_from('<I', code, AT - BASE)[0] == bl(AT, TARGET)
cave = [
    0xE59FC00C,        # ldr ip, [pc, #12]   ; flag at 0x811FA4
    0xE35C0000,        # cmp ip, #0
    0x13A00002,        # movne r0, #2        ; "type C": the D-pad
    0x112FFF1E,        # bxne lr
    b(CAVE + 16, TARGET),  # b FUN_004D39A8 (r0, r1 untouched)
    1,                 # flag, on
]
data = b''.join(struct.pack('<I', w) for w in cave)
assert code[CAVE - BASE:CAVE - BASE + len(data)] == bytes(len(data))
ips = open(src, 'rb').read(); assert ips[-3:] == b'EOF'
body = bytearray(ips[:-3])
for off, d in ((AT - BASE, struct.pack('<I', bl(AT, CAVE))), (CAVE - BASE, data)):
    body += off.to_bytes(3, 'big') + len(d).to_bytes(2, 'big') + d
open(out, 'wb').write(body + b'EOF')
print(hex(bl(AT, CAVE)), len(body) + 3)
