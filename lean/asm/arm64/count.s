// count: how many bytes of a slice equal a given byte.
//
//   extern "C" fn count(ptr: *const u8, len: usize, byte: u8) -> usize
//
//   in      x0 = ptr, x1 = len, low 8 bits of x2 = byte, x30 = return address
//   out     x0 = the count
//   uses    x1 x2 x8-x11, v0-v7 v16-v28: all of them free for a callee.
//           No stack, no store, no flags or registers a caller relies on.
//
// The words of this file are proven in Count/ (see README.md). A comparison
// gives -1 in each lane that is equal and 0 elsewhere, so subtracting it from
// a counter adds one where the bytes are equal.

        .text
        .globl  count
        .p2align 6
        .type   count, %function
count:
        add     x8, x0, #0              // x8 = next byte to look at
        movz    x0, #0                  // x0 = count so far
        dup     v0.16b, w2              // v0 = the byte, 16 times
        and     x9, x1, #-256           // x9 = bytes left in whole turns of 256
        cbz     x9, .Lrest
        movz    x11, #16128             // the largest block: 63 turns

// A block: at most 63 turns, so that four counters fit one byte per lane.
.Lblock:
        subs    xzr, x9, x11
        csel    x10, x9, x11, lo        // x10 = bytes of this block
        sub     x9, x9, x10
        movi    v1.2d, #0               // 16 counters of 16 lanes, all 0
        movi    v2.2d, #0
        movi    v3.2d, #0
        movi    v4.2d, #0
        movi    v5.2d, #0
        movi    v6.2d, #0
        movi    v7.2d, #0
        movi    v16.2d, #0
        movi    v17.2d, #0
        movi    v18.2d, #0
        movi    v19.2d, #0
        movi    v20.2d, #0
        movi    v21.2d, #0
        movi    v22.2d, #0
        movi    v23.2d, #0
        movi    v24.2d, #0

// A turn: 256 bytes, 16 to each counter.
.Lturn:
        ldp     q25, q26, [x8, #0]
        ldp     q27, q28, [x8, #32]
        cmeq    v25.16b, v25.16b, v0.16b
        cmeq    v26.16b, v26.16b, v0.16b
        cmeq    v27.16b, v27.16b, v0.16b
        cmeq    v28.16b, v28.16b, v0.16b
        sub     v1.16b, v1.16b, v25.16b
        sub     v2.16b, v2.16b, v26.16b
        sub     v3.16b, v3.16b, v27.16b
        sub     v4.16b, v4.16b, v28.16b
        ldp     q25, q26, [x8, #64]
        ldp     q27, q28, [x8, #96]
        cmeq    v25.16b, v25.16b, v0.16b
        cmeq    v26.16b, v26.16b, v0.16b
        cmeq    v27.16b, v27.16b, v0.16b
        cmeq    v28.16b, v28.16b, v0.16b
        sub     v5.16b, v5.16b, v25.16b
        sub     v6.16b, v6.16b, v26.16b
        sub     v7.16b, v7.16b, v27.16b
        sub     v16.16b, v16.16b, v28.16b
        ldp     q25, q26, [x8, #128]
        ldp     q27, q28, [x8, #160]
        cmeq    v25.16b, v25.16b, v0.16b
        cmeq    v26.16b, v26.16b, v0.16b
        cmeq    v27.16b, v27.16b, v0.16b
        cmeq    v28.16b, v28.16b, v0.16b
        sub     v17.16b, v17.16b, v25.16b
        sub     v18.16b, v18.16b, v26.16b
        sub     v19.16b, v19.16b, v27.16b
        sub     v20.16b, v20.16b, v28.16b
        ldp     q25, q26, [x8, #192]
        ldp     q27, q28, [x8, #224]
        cmeq    v25.16b, v25.16b, v0.16b
        cmeq    v26.16b, v26.16b, v0.16b
        cmeq    v27.16b, v27.16b, v0.16b
        cmeq    v28.16b, v28.16b, v0.16b
        sub     v21.16b, v21.16b, v25.16b
        sub     v22.16b, v22.16b, v26.16b
        sub     v23.16b, v23.16b, v27.16b
        sub     v24.16b, v24.16b, v28.16b
        add     x8, x8, #256
        sub     x10, x10, #256
        cbnz    x10, .Lturn

// The end of a block: the 16 counters become one number, added to x0.
        add     v1.16b, v1.16b, v2.16b  // lanes up to 126
        add     v3.16b, v3.16b, v4.16b
        add     v5.16b, v5.16b, v6.16b
        add     v7.16b, v7.16b, v16.16b
        add     v17.16b, v17.16b, v18.16b
        add     v19.16b, v19.16b, v20.16b
        add     v21.16b, v21.16b, v22.16b
        add     v23.16b, v23.16b, v24.16b
        add     v1.16b, v1.16b, v3.16b  // lanes up to 252
        add     v5.16b, v5.16b, v7.16b
        add     v17.16b, v17.16b, v19.16b
        add     v21.16b, v21.16b, v23.16b
        uaddlv  h1, v1.16b              // the sum of 16 lanes, up to 4032
        uaddlv  h5, v5.16b
        uaddlv  h17, v17.16b
        uaddlv  h21, v21.16b
        add     v1.2d, v1.2d, v5.2d
        add     v17.2d, v17.2d, v21.2d
        add     v1.2d, v1.2d, v17.2d
        fmov    x10, d1
        add     x0, x0, x10
        cbnz    x9, .Lblock

// Fewer than 256 bytes are left. One counter, v1, for all of it but the last 7.
.Lrest:
        and     x1, x1, #255
        cbz     x1, .Ldone
        movi    v1.2d, #0
        and     x9, x1, #192
        cbz     x9, .Lunder64
.Lsixtyfour:                            // 64 bytes a turn, 1 to 3 turns
        ldp     q25, q26, [x8, #0]
        ldp     q27, q28, [x8, #32]
        cmeq    v25.16b, v25.16b, v0.16b
        cmeq    v26.16b, v26.16b, v0.16b
        cmeq    v27.16b, v27.16b, v0.16b
        cmeq    v28.16b, v28.16b, v0.16b
        add     v25.16b, v25.16b, v26.16b
        add     v27.16b, v27.16b, v28.16b
        add     v25.16b, v25.16b, v27.16b
        sub     v1.16b, v1.16b, v25.16b
        add     x8, x8, #64
        sub     x9, x9, #64
        cbnz    x9, .Lsixtyfour
.Lunder64:
        and     x1, x1, #63
        cbz     x1, .Lsum
        and     x9, x1, #48
        cbz     x9, .Lunder16
.Lsixteen:                              // 16 bytes a turn, 1 to 3 turns
        ldr     q25, [x8], #16
        cmeq    v25.16b, v25.16b, v0.16b
        sub     v1.16b, v1.16b, v25.16b
        sub     x9, x9, #16
        cbnz    x9, .Lsixteen
.Lunder16:
        and     x9, x1, #8
        cbz     x9, .Lsum
        ldr     d25, [x8], #8           // 8 bytes, once
        cmeq    v25.8b, v25.8b, v0.8b
        sub     v1.16b, v1.16b, v25.16b
.Lsum:
        uaddlv  h1, v1.16b              // lanes up to 16
        fmov    x10, d1
        add     x0, x0, x10
        and     x1, x1, #7
        cbz     x1, .Ldone
        and     x2, x2, #255
.Lbyte:                                 // single bytes, 1 to 7 turns
        ldrb    w10, [x8], #1
        subs    wzr, w10, w2
        csinc   x0, x0, x0, ne          // one more if equal
        sub     x1, x1, #1
        cbnz    x1, .Lbyte
.Ldone:
        ret
        .size   count, .-count
