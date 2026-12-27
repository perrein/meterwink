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
