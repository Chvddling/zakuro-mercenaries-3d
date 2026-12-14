.syntax unified
.arm
.fpu vfpv2
.text
@ assembled at 0x00811E70
cave_evt:                    @ FUN_004FB59C replacement: no new events when no new whole frame was entered
  stmdb sp!,{r4,r5,r6,lr}
  add r4,r0,#0x278
  vldr s0,[r0,#0x2c4]
  mov r5,r1
  vcvt.s32.f32 s0,s0
  vmov r3,s0
  vldr s0,[r0,#0x2c8]
  mov r0,r4
  vcvt.s32.f32 s0,s0
  vmov r2,s0
  cmp r2,r3
  moveq r0,#0
  ldmiaeq sp!,{r4,r5,r6,pc}
  bl ext_644554
  add r1,r4,r5,lsl #2
  ldr r1,[r1,#0x118]
  bic r0,r0,r1
  ldmia sp!,{r4,r5,r6,pc}
turn_walk:                   @ was vldr s0,[pc] (4 deg) at 0x510CA8, enemy r5
  vldr s0,lit_walk
  vldr s14,[r5,#0x14]
  vmul.f32 s0,s0,s14
  bx lr
turn_run_a:                  @ was cmp r0,#2 at 0x50D84C, s18 = turn limit, enemy r6
  vldr s14,[r6,#0x14]
  vmul.f32 s18,s18,s14
  cmp r0,#2
  bx lr
turn_run_b:                  @ was vldr s0,[pc] at 0x50D928, enemy r6
  vldr s0,lit_walk
  vldr s14,[r6,#0x14]
  vmul.f32 s0,s0,s14
  bx lr
turn_aim_a:                  @ BowGun 0x5343E0 / Rocket 0x549498, enemy r5
  vldr s0,lit_aim_a
  vldr s14,[r5,#0x14]
  vmul.f32 s0,s0,s14
  bx lr
turn_aim_b:                  @ BowGun 0x53440C / Rocket 0x5494C4, enemy r5
  vldr s0,lit_aim_b
  vldr s14,[r5,#0x14]
  vmul.f32 s0,s0,s14
  bx lr
turn_50a7d0:                 @ was vmov s0,s18 at 0x50A7D0, enemy r4
  vldr s14,[r4,#0x14]
  vmul.f32 s0,s18,s14
  bx lr
melee_gate:                  @ was cmp r1,#0 at 0x587D08 (r0 player, r1 enemy)
  cmp r1,#0
  bxeq lr
  ldr r12,flag_melee
  cmp r12,#0
  beq 1f
  stmdb sp!,{r0,r1,r2,r3,r4,lr}
  bl ext_589e80
  cmp r0,#0
  ldmia sp!,{r0,r1,r2,r3,r4,lr}
  bxne lr
1:
  stmdb sp!,{r4,r5,r6,r7,r8,r9,r10,lr}
  b ext_587d14
lit_walk:  .float 0.06981317698955536
lit_aim_a: .float 0.12217305600643158
lit_aim_b: .float 0.027925271540880203
flag_melee: .word 0
