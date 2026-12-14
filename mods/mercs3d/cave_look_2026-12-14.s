.syntax unified
.arm
.fpu vfpv2
.text
@ assembled at 0x00811F60. FUN_005B25A8 (look around apply) stores s16/s17 to camera controller +0x1A8/+0x1AC;
@ its `ldr r0,[r5,#0x48]` at 0x005B2754 becomes `bl look_store`: while look_flag isn't 0 the angles come from here,
@ written by Zakuro each frame (RE5 style look around)
look_store:
  ldr r0, look_flag
  cmp r0, #0
  vldrne s16, look_pitch
  vldrne s17, look_yaw
  ldr r0, [r5, #0x48]
  bx lr
look_flag:  .word 0
look_pitch: .float 0
look_yaw:   .float 0
