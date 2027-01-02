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

// meter_pixel(a2: job, a3: weights, a4: patch, a5: to), all neurons of a layer on one patch.
// `Job` and `Neuron` in Rust give the offsets. For each neuron, the sum above, then what
// `Multiplier::apply` does when `reduces` is true, and `Output::finish`.
    .p2align 4
    .global meter_pixel
    .type meter_pixel, @function
meter_pixel:
    entry a1, 32
    l32i a6, a2, 0                      // blocks - 1
    l32i a7, a2, 4                      // neuron
    l32i a8, a2, 8                      // neurons left
    l32i a9, a2, 12                     // zero point
    l32i a10, a2, 16                    // min
    l32i a11, a2, 20                    // max
    .p2align 4
.Lneuron:
    mov.n a12, a4
    addi.n a8, a8, -1
    ee.zero.accx
    ee.vld.128.ip q0, a3, 16
    ee.vld.128.ip q1, a12, 16
    nop.n                               // as above: the loop starts 20 bytes after .Lneuron
    nop.n
    loopnez a6, 1f
    ee.vmulas.s8.accx.ld.ip q0, a3, 16, q0, q1
    ee.vld.128.ip q1, a12, 16
1:
    ee.vmulas.s8.accx q0, q1
    l32i.n a13, a7, 0                   // bias
    l32i.n a14, a7, 4                   // value of the multiplier
    rur.accx_0 a12
    l32i.n a15, a7, 8                   // its shift, below 0
    add.n a12, a12, a13
    mulsh a2, a12, a14
    mull a12, a12, a14
    ssai 31
    src a2, a2, a12                     // product >> 31, then half a step
    extui a13, a12, 30, 1
    add.n a2, a2, a13
    srai a13, a2, 31
    add.n a2, a2, a13
    neg a15, a15
    addi.n a15, a15, -1
    ssr a15
    sra a2, a2
    addi.n a2, a2, 1
    srai a2, a2, 1
    add.n a2, a2, a9
    max a2, a2, a10
    min a2, a2, a11
    s8i a2, a5, 0
    addi.n a5, a5, 1
    addi a7, a7, 20
    bnez a8, .Lneuron
    retw
    .size meter_pixel, . - meter_pixel
