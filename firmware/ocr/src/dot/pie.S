// ESP32-S3, vector instructions. meter_dot(a2: a, a3: b, a4: blocks) -> a2
// Nothing is read beyond the last block.
//
// The first instruction of a hardware loop must not cross two words of the memory, or the chip may
// find it illegal. The assembler does not take care of it: hence the alignment and the `nop.n`,
// which put the loop at 20 bytes from the start.
    .text
    .p2align 4
    .global meter_dot
    .type meter_dot, @function
meter_dot:
    entry a1, 16
    addi a4, a4, -1
    ee.zero.accx
    ee.vld.128.ip q0, a2, 16
    ee.vld.128.ip q1, a3, 16
    nop.n
    loopnez a4, 1f
    ee.vmulas.s8.accx.ld.ip q0, a2, 16, q0, q1
    ee.vld.128.ip q1, a3, 16
1:
    ee.vmulas.s8.accx q0, q1
    rur.accx_0 a2
    retw
    .size meter_dot, . - meter_dot
