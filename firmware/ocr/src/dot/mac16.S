// ESP32 (and ESP32-S3), 16-bit multiply-accumulate unit.
// `ldinc` adds 4 to the address, then loads two values.

// meter_dot(a2: a, a3: b, a4: blocks) -> a2
// Nothing is read beyond the last block. The `nop.n` puts the loop at the start of a word: see `pie.S`.
    .text
    .p2align 4
    .global meter_dot
    .type meter_dot, @function
meter_dot:
    entry a1, 16
    movi a5, 0
    wsr a5, acclo
    wsr a5, acchi
    addi a4, a4, -1
    addi a2, a2, -4
    addi a3, a3, -4
    ldinc m0, a2
    ldinc m2, a3
    nop.n
    loopnez a4, 1f
    mula.dd.ll.ldinc m1, a2, m0, m2
    mula.dd.hh.ldinc m3, a3, m0, m2
    mula.dd.ll.ldinc m0, a2, m1, m3
    mula.dd.hh.ldinc m2, a3, m1, m3
    mula.dd.ll.ldinc m1, a2, m0, m2
    mula.dd.hh.ldinc m3, a3, m0, m2
    mula.dd.ll.ldinc m0, a2, m1, m3
    mula.dd.hh.ldinc m2, a3, m1, m3
1:
    mula.dd.ll.ldinc m1, a2, m0, m2
    mula.dd.hh.ldinc m3, a3, m0, m2
    mula.dd.ll.ldinc m0, a2, m1, m3
    mula.dd.hh.ldinc m2, a3, m1, m3
    mula.dd.ll.ldinc m1, a2, m0, m2
    mula.dd.hh.ldinc m3, a3, m0, m2
    mula.dd.ll m1, m3
    mula.dd.hh m1, m3
    rsr a2, acclo
    retw
    .size meter_dot, . - meter_dot

// meter_pixel(a2: job, a3: weights, a4: patch, a5: to), all neurons of a layer on one patch: the same as in `pie.S`,
// with the sum above. After a sum, `a3` is where the next one starts.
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
    addi a3, a3, -4
    addi a4, a4, -4
    .p2align 4
.Lneuron:
    mov.n a12, a4
    addi.n a8, a8, -1
    movi.n a13, 0
    wsr a13, acclo
    wsr a13, acchi
    ldinc m0, a3
    ldinc m2, a12
    _nop                                // the loop starts 24 bytes after .Lneuron, at the start of a word
    loopnez a6, 1f
    mula.dd.ll.ldinc m1, a3, m0, m2
    mula.dd.hh.ldinc m3, a12, m0, m2
    mula.dd.ll.ldinc m0, a3, m1, m3
    mula.dd.hh.ldinc m2, a12, m1, m3
    mula.dd.ll.ldinc m1, a3, m0, m2
    mula.dd.hh.ldinc m3, a12, m0, m2
    mula.dd.ll.ldinc m0, a3, m1, m3
    mula.dd.hh.ldinc m2, a12, m1, m3
1:
    mula.dd.ll.ldinc m1, a3, m0, m2
    mula.dd.hh.ldinc m3, a12, m0, m2
    mula.dd.ll.ldinc m0, a3, m1, m3
    mula.dd.hh.ldinc m2, a12, m1, m3
    mula.dd.ll.ldinc m1, a3, m0, m2
    mula.dd.hh.ldinc m3, a12, m0, m2
    mula.dd.ll m1, m3
    mula.dd.hh m1, m3
    l32i.n a13, a7, 0                   // bias
    l32i.n a14, a7, 4                   // value of the multiplier
    rsr a12, acclo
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
    memw                                // as in `meter_widen`
    addi.n a5, a5, 1
    addi a7, a7, 20
    bnez a8, .Lneuron
    retw
    .size meter_pixel, . - meter_pixel

// meter_widen(a2: from, a3: to, a4: count), from 8 to 16 bits.
// `memw` is the workaround for the PSRAM of the first ESP32, should `to` be there.
// Its loop starts one byte after a word, and its first instruction has three: it fits.
    .p2align 4
    .global meter_widen
    .type meter_widen, @function
meter_widen:
    entry a1, 16
    srli a5, a4, 1
    loopnez a5, 2f
    l8ui a6, a2, 0
    l8ui a7, a2, 1
    sext a6, a6, 7
    sext a7, a7, 7
    s16i a6, a3, 0
    s16i a7, a3, 2
    memw
    addi a2, a2, 2
    addi a3, a3, 4
2:
    bbci a4, 0, 3f
    l8ui a6, a2, 0
    sext a6, a6, 7
    s16i a6, a3, 0
    memw
3:
    retw
    .size meter_widen, . - meter_widen
