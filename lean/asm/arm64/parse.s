// parse: the sum of all numbers in a text.
//
//   extern "C" fn parse(ptr: *const u8, len: usize) -> u64
//
//   in      x0 = ptr, x1 = len, x30 = return address
//   out     x0 = the sum
//   uses    x1 x2 x8-x15, v0-v7 v16-v29, flags: all of them free for a callee.
//           No stack, no store. Base NEON only.
//
// Not proven yet, only tested against the plain code below.
//
// A byte from 48 up is a digit with the value byte - 48 (so 0 to 207), any other
// byte ends a number. All sums are modulo 2^64. In plain code:
//
//       for each byte:  if it is a digit:  field = field * 10 + digit
//                       if not:            sum += field, field = 0
//       sum += field at the end.
//
// The same sum without a field: each digit counts for itself, by a weight of 10^e
// if e digits follow it directly. A digit looks only at bytes behind it, so a text
// may be cut anywhere, even inside a number.
//
// Here the bytes go in pairs a b. If both are digits, then b has weight 10^e and a
// has 10 * 10^e, for the e digits behind b. So a pair is one value
//
//       T = a + b + 9 a [b is a digit]
//
// and it needs a weight only if b is a digit; if not, a and b count once. With
// 10^e = 1 + 9 [e >= 1] + 90 [e >= 2] + ... the sum is
//
//       S0 + 9 S1 + 90 S2 + 900 S3 + 9000 S4 + 90000 S5
//
// where S0 adds all T, and Sk for k = 1 to 5 the T of the pairs whose b is a digit
// with k or more digits behind it. That holds if no T but 0 has six or more.
//
// 32 bytes make 16 pairs: E tells for each if a is a digit, O if b is one. The k-th
// byte behind b is an a of a later pair for k = 1, 3, 5 and a b for k = 2, 4, 6. So
// each step needs E and O of the next 32 bytes as well: it reads these, and adds
// the sums of the 32 bytes before.
//
// The invariant, at .Lstart, and with x9 for x8 at .Lblock:
//
//       x0 + parse(bytes from x8 to the end) = parse(whole text).
//
// A block that the sums cannot do is done again in small ones, which grow as long as
// all goes well; a small one that fails is done byte by byte.

        .text
        .globl  parse
        .p2align 6
        .type   parse, %function
parse:
        add     x8, x0, #0              // x8 = next byte to read
        movz    x0, #0                  // x0 = sum so far
        movz    x10, #10
        movz    x2, #16                 // x2 = most turns of a block
        movi    v7.16b, #48
        movi    v16.16b, #9
        movz    x12, #0x0100
        movk    x12, #0x0302, lsl #16
        movk    x12, #0x0504, lsl #32
        movk    x12, #0x0706, lsl #48
        orr     x13, x12, #0x0808080808080808
        ins     v29.d[0], x12
        ins     v29.d[1], x13           // v29 = 0, 1, ... 15

// From here on x1 = bytes from x8 to the end.
.Lstart:
        add     x9, x8, #0              // x9 = first byte of the block
        add     x11, x8, x1             // x11 = the end
        movi    v17.2d, #0              // v17 = largest a + b of each lane
        subs    xzr, x1, #32
        b.lo    .Lunder32
        ldp     q24, q25, [x8, #0]
        add     x8, x8, #32

// E, O and T of the first 32 bytes in v18, v19, v20.
.Lfirst:
        uzp1    v26.16b, v24.16b, v25.16b // the bytes a
        uzp2    v27.16b, v24.16b, v25.16b // the bytes b
        cmhs    v18.16b, v26.16b, v7.16b // E = 255 if a is a digit
        cmhs    v19.16b, v27.16b, v7.16b // O = 255 if b is a digit
        uqsub   v26.16b, v26.16b, v7.16b // the value of a, 0 if no digit
        uqsub   v27.16b, v27.16b, v7.16b // the value of b
        uqadd   v20.16b, v26.16b, v27.16b // a + b
        and     v27.16b, v19.16b, v16.16b // 9 if b is a digit
        umax    v17.16b, v17.16b, v20.16b
        mla     v20.16b, v26.16b, v27.16b // T

// A block: sums in v0-v5, first 0. The 32 bytes before x8 are read and wait in v18,
// v19, v20. At most x2 turns of 64 bytes, 16 or fewer, and 3 steps of the tail: 35
// times at most 2 * 230 fits 16 bits.
.Lblock:
        movi    v0.2d, #0
        movi    v1.2d, #0
        movi    v2.2d, #0
        movi    v3.2d, #0
        movi    v4.2d, #0
        movi    v5.2d, #0
        movi    v6.2d, #0
        sub     x1, x11, x8
        lsr     x12, x1, #6             // turns left
        cbz     x12, .Ltail
        subs    xzr, x12, x2
        csel    x13, x12, x2, lo        // turns of this block

// A turn: two steps, the second with v18-v20 and v21-v23 exchanged.
.Lturn:
        ldp     q24, q25, [x8, #0]
        uzp1    v26.16b, v24.16b, v25.16b
        uzp2    v27.16b, v24.16b, v25.16b
        cmhs    v21.16b, v26.16b, v7.16b
        cmhs    v22.16b, v27.16b, v7.16b
        uqsub   v26.16b, v26.16b, v7.16b
        uqsub   v27.16b, v27.16b, v7.16b
        uqadd   v23.16b, v26.16b, v27.16b
        and     v27.16b, v22.16b, v16.16b
        umax    v17.16b, v17.16b, v23.16b
        mla     v23.16b, v26.16b, v27.16b
        uadalp  v0.8h, v20.16b          // S0
        and     v20.16b, v20.16b, v19.16b // drop T if b is no digit
        ext     v28.16b, v18.16b, v21.16b, #1 // E of the next pair
        and     v20.16b, v20.16b, v28.16b // drop T if that is no digit
        uadalp  v1.8h, v20.16b          // S1
        ext     v28.16b, v19.16b, v22.16b, #1 // O of the next pair
        and     v20.16b, v20.16b, v28.16b
        uadalp  v2.8h, v20.16b          // S2
        ext     v28.16b, v18.16b, v21.16b, #2
        and     v20.16b, v20.16b, v28.16b
        uadalp  v3.8h, v20.16b          // S3
        ext     v28.16b, v19.16b, v22.16b, #2
        and     v20.16b, v20.16b, v28.16b
        uadalp  v4.8h, v20.16b          // S4
        ext     v28.16b, v18.16b, v21.16b, #3
        and     v20.16b, v20.16b, v28.16b
        uadalp  v5.8h, v20.16b          // S5
        ext     v28.16b, v19.16b, v22.16b, #3
        and     v20.16b, v20.16b, v28.16b
        orr     v6.16b, v6.16b, v20.16b // not 0: a number is too long
        ldp     q24, q25, [x8, #32]
        uzp1    v26.16b, v24.16b, v25.16b
        uzp2    v27.16b, v24.16b, v25.16b
        cmhs    v18.16b, v26.16b, v7.16b
        cmhs    v19.16b, v27.16b, v7.16b
        uqsub   v26.16b, v26.16b, v7.16b
        uqsub   v27.16b, v27.16b, v7.16b
        uqadd   v20.16b, v26.16b, v27.16b
        and     v27.16b, v19.16b, v16.16b
        umax    v17.16b, v17.16b, v20.16b
        mla     v20.16b, v26.16b, v27.16b
        uadalp  v0.8h, v23.16b
        and     v23.16b, v23.16b, v22.16b
        ext     v28.16b, v21.16b, v18.16b, #1
        and     v23.16b, v23.16b, v28.16b
        uadalp  v1.8h, v23.16b
        ext     v28.16b, v22.16b, v19.16b, #1
        and     v23.16b, v23.16b, v28.16b
        uadalp  v2.8h, v23.16b
        ext     v28.16b, v21.16b, v18.16b, #2
        and     v23.16b, v23.16b, v28.16b
        uadalp  v3.8h, v23.16b
        ext     v28.16b, v22.16b, v19.16b, #2
        and     v23.16b, v23.16b, v28.16b
        uadalp  v4.8h, v23.16b
        ext     v28.16b, v21.16b, v18.16b, #3
        and     v23.16b, v23.16b, v28.16b
        uadalp  v5.8h, v23.16b
        ext     v28.16b, v22.16b, v19.16b, #3
        and     v23.16b, v23.16b, v28.16b
        orr     v6.16b, v6.16b, v23.16b
        add     x8, x8, #64
        sub     x13, x13, #1
        cbnz    x13, .Lturn
        sub     x1, x11, x8
        subs    xzr, x1, #64
        b.hs    .Lsum

// Fewer than 64 bytes from x8: steps of 32, the bytes after the end taken as 0.
.Ltail:
        movi    v24.2d, #0
        movi    v25.2d, #0
        cbz     x1, .Lzero
        subs    xzr, x1, #32
        b.lo    .Lpart
        ldp     q24, q25, [x8, #0]
        sub     x1, x1, #32
        add     x8, x8, #32
        b       .Lstep

// The last x1 bytes, 1 to 31 of them, from the last 32 of the text.
.Lpart:
        sub     x12, x11, #32
        ldp     q26, q27, [x12, #0]
        movz    x12, #32
        sub     x12, x12, x1
        dup     v28.16b, w12            // 32 - x1
        add     v24.16b, v29.16b, v28.16b
        movi    v28.16b, #16
        add     v25.16b, v24.16b, v28.16b
        tbl     v24.16b, {v26.16b, v27.16b}, v24.16b
        tbl     v25.16b, {v26.16b, v27.16b}, v25.16b
        movz    x1, #0
        b       .Lstep

// No byte left: one more step for the 32 that wait.
.Lzero:
        add     x8, x11, #32
.Lstep:
        uzp1    v26.16b, v24.16b, v25.16b
        uzp2    v27.16b, v24.16b, v25.16b
        cmhs    v21.16b, v26.16b, v7.16b
        cmhs    v22.16b, v27.16b, v7.16b
        uqsub   v26.16b, v26.16b, v7.16b
        uqsub   v27.16b, v27.16b, v7.16b
        uqadd   v23.16b, v26.16b, v27.16b
        and     v27.16b, v22.16b, v16.16b
        umax    v17.16b, v17.16b, v23.16b
        mla     v23.16b, v26.16b, v27.16b
        uadalp  v0.8h, v20.16b
        and     v20.16b, v20.16b, v19.16b
        ext     v28.16b, v18.16b, v21.16b, #1
        and     v20.16b, v20.16b, v28.16b
        uadalp  v1.8h, v20.16b
        ext     v28.16b, v19.16b, v22.16b, #1
        and     v20.16b, v20.16b, v28.16b
        uadalp  v2.8h, v20.16b
        ext     v28.16b, v18.16b, v21.16b, #2
        and     v20.16b, v20.16b, v28.16b
        uadalp  v3.8h, v20.16b
        ext     v28.16b, v19.16b, v22.16b, #2
        and     v20.16b, v20.16b, v28.16b
        uadalp  v4.8h, v20.16b
        ext     v28.16b, v18.16b, v21.16b, #3
        and     v20.16b, v20.16b, v28.16b
        uadalp  v5.8h, v20.16b
        ext     v28.16b, v19.16b, v22.16b, #3
        and     v20.16b, v20.16b, v28.16b
        orr     v6.16b, v6.16b, v20.16b
        orr     v18.16b, v21.16b, v21.16b
        orr     v19.16b, v22.16b, v22.16b
        orr     v20.16b, v23.16b, v23.16b
        subs    xzr, x8, x11
        b.ls    .Ltail

// Were the sums right? With a + b at most 23, T is at most 10 * 23.
.Lsum:
        movi    v28.16b, #24
        cmhs    v28.16b, v17.16b, v28.16b // a + b of 24 or more
        orr     v28.16b, v28.16b, v6.16b
        uaddlv  h28, v28.16b
        fmov    x12, d28
        cbnz    x12, .Lslow
        uaddlv  s0, v0.8h
        uaddlv  s1, v1.8h
        uaddlv  s2, v2.8h
        uaddlv  s3, v3.8h
        uaddlv  s4, v4.8h
        uaddlv  s5, v5.8h
        fmov    x12, d5
        fmov    x13, d4
        madd    x12, x12, x10, x13
        fmov    x13, d3
        madd    x12, x12, x10, x13
        fmov    x13, d2
        madd    x12, x12, x10, x13
        fmov    x13, d1
        madd    x12, x12, x10, x13
        fmov    x13, d0
        add     x12, x12, x12, lsl #3   // times 9
        add     x12, x12, x13
        add     x0, x0, x12
        movz    x12, #16
        add     x2, x2, x2
        subs    xzr, x2, x12
        csel    x2, x2, x12, lo         // twice as many turns next time
        sub     x9, x8, #32
        subs    xzr, x9, x11
        b.lo    .Lblock
        ret

// A block that went wrong, from x9 to x8 - 32 (the last 32 bytes read are not in the
// sums): again from its start in small blocks, or byte by byte if it is one.
.Lslow:
        sub     x12, x8, x9
        subs    xzr, x12, #192
        b.ls    .Lsmall
        movz    x2, #1
        add     x8, x9, #0
        sub     x1, x11, x8
        b       .Lstart
.Lsmall:
        sub     x8, x8, #32

// Byte by byte from x9 to x8, and then on to the end of the number.
.Lplain:
        movz    x12, #0
.Lbyte:
        ldrb    w13, [x9], #1
        subs    x13, x13, #48
        madd    x14, x12, x10, x13      // x12 = field
        csel    x15, xzr, x12, hs       // what to add: 0, or the field
        csel    x12, x14, xzr, hs       // the new field
        add     x0, x0, x15
        subs    xzr, x9, x8
        b.ne    .Lbyte
.Lmore:
        subs    x1, x11, x8
        b.eq    .Lout
        ldrb    w13, [x8, #0]
        subs    x13, x13, #48
        b.lo    .Lout
        madd    x12, x12, x10, x13
        add     x8, x8, #1
        b       .Lmore
.Lout:
        add     x0, x0, x12
        b       .Lstart

// Fewer than 32 bytes: from 16 up as the last bytes of a block that is read by two
// loads of 16, below byte by byte.
.Lunder32:
        cbz     x1, .Ldone
        add     x8, x11, #0
        subs    xzr, x1, #16
        b.lo    .Lplain
        ldr     q24, [x9, #0]
        sub     x12, x11, #16
        ldr     q26, [x12, #0]
        movz    x12, #32
        sub     x12, x12, x1
        dup     v28.16b, w12
        add     v28.16b, v29.16b, v28.16b
        tbl     v25.16b, {v26.16b}, v28.16b
        b       .Lfirst
.Ldone:
        ret
        .size   parse, .-parse
