// parse: the sum of all numbers in a text. The short version: less code to prove
// than parse.s, and slower.
//
//   extern "C" fn parse(ptr: *const u8, len: usize) -> u64
//
//   in      x0 = ptr, x1 = len, x30 = return address
//   out     x0 = the sum
//   uses    x1 x8-x11, v0-v7 v16-v31, flags: all of them free for a callee.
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
// The invariant, at .Lturn, for the two sums of 64 bits in v31:
//
//       x0 + v31.d[0] + v31.d[1] + parse(the x1 bytes from x8) = parse(whole text).
//
// A turn does 64 bytes, and starts its own S0 to S5 from nothing. So there is no
// bound on the number of turns.

        .text
        .globl  parse
        .p2align 6
        .type   parse, %function
parse:
        add     x8, x0, #0              // x8 = next byte to read
        movz    x0, #0
        movi    v31.2d, #0
        movi    v7.16b, #48
        movi    v16.16b, #9
        movi    v17.16b, #0xc0
        movi    v5.8h, #10
        movi    v3.4s, #10
        movi    v6.4s, #9
        movz    w9, #900
        dup     v4.4s, w9

.Lturn:
        subs    xzr, x1, #72
        b.lo    .Lnumber
        ldp     q18, q19, [x8, #0]
        ldp     q20, q21, [x8, #32]
        ldr     d22, [x8, #64]          // the 8 bytes behind the 64

// v0 is 0 if each of the 64 bytes is under 64. Then a digit is at most 15, so T is
// at most 165, and fits a byte.
        orr     v0.16b, v18.16b, v19.16b
        orr     v1.16b, v20.16b, v21.16b
        orr     v0.16b, v0.16b, v1.16b
        and     v0.16b, v0.16b, v17.16b

// Each a: v23 v24, and v27 for the bytes behind. Each b: v25 v26, and v28.
        uzp1    v23.16b, v18.16b, v19.16b
        uzp2    v25.16b, v18.16b, v19.16b
        uzp1    v24.16b, v20.16b, v21.16b
        uzp2    v26.16b, v20.16b, v21.16b
        uzp1    v27.16b, v22.16b, v22.16b
        uzp2    v28.16b, v22.16b, v22.16b
// 255 for a digit. Each a: v18 v19 v20. Each b: v21 v22 v29.
        cmhs    v18.16b, v23.16b, v7.16b
        cmhs    v19.16b, v24.16b, v7.16b
        cmhs    v20.16b, v27.16b, v7.16b
        cmhs    v21.16b, v25.16b, v7.16b
        cmhs    v22.16b, v26.16b, v7.16b
        cmhs    v29.16b, v28.16b, v7.16b
// The values, 0 for no digit; then T in v25 v26.
        uqsub   v23.16b, v23.16b, v7.16b
        uqsub   v24.16b, v24.16b, v7.16b
        uqsub   v25.16b, v25.16b, v7.16b
        uqsub   v26.16b, v26.16b, v7.16b
        and     v1.16b, v21.16b, v16.16b
        add     v25.16b, v25.16b, v23.16b
        mla     v25.16b, v23.16b, v1.16b
        and     v1.16b, v22.16b, v16.16b
        add     v26.16b, v26.16b, v24.16b
        mla     v26.16b, v24.16b, v1.16b

// S0 to S5 in v23 v24 v27 v28 v30 v2, each as eight sums of four T, at most 660.
// Before each, v25 v26 lose the T that have too few digits behind them.
        uaddlp  v23.8h, v25.16b
        uadalp  v23.8h, v26.16b
        and     v25.16b, v25.16b, v21.16b
        and     v26.16b, v26.16b, v22.16b
        ext     v1.16b, v18.16b, v19.16b, #1
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v19.16b, v20.16b, #1
        and     v26.16b, v26.16b, v1.16b
        uaddlp  v24.8h, v25.16b
        uadalp  v24.8h, v26.16b
        ext     v1.16b, v21.16b, v22.16b, #1
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v22.16b, v29.16b, #1
        and     v26.16b, v26.16b, v1.16b
        uaddlp  v27.8h, v25.16b
        uadalp  v27.8h, v26.16b
        ext     v1.16b, v18.16b, v19.16b, #2
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v19.16b, v20.16b, #2
        and     v26.16b, v26.16b, v1.16b
        uaddlp  v28.8h, v25.16b
        uadalp  v28.8h, v26.16b
        ext     v1.16b, v21.16b, v22.16b, #2
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v22.16b, v29.16b, #2
        and     v26.16b, v26.16b, v1.16b
        uaddlp  v30.8h, v25.16b
        uadalp  v30.8h, v26.16b
        ext     v1.16b, v18.16b, v19.16b, #3
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v19.16b, v20.16b, #3
        and     v26.16b, v26.16b, v1.16b
        uaddlp  v2.8h, v25.16b
        uadalp  v2.8h, v26.16b
        ext     v1.16b, v21.16b, v22.16b, #3
        and     v25.16b, v25.16b, v1.16b
        ext     v1.16b, v22.16b, v29.16b, #3
        and     v26.16b, v26.16b, v1.16b

// What is left in v25 v26 has six or more digits behind it.
        orr     v25.16b, v25.16b, v26.16b
        orr     v0.16b, v0.16b, v25.16b
        umov    x9, v0.d[0]
        umov    x10, v0.d[1]
        orr     x9, x9, x10
        cbnz    x9, .Lnumber

// S0 + 9 (S1 + 10 S2) + 900 (S3 + 10 (S4 + 10 S5)), added to v31.
        mla     v24.8h, v27.8h, v5.8h
        mla     v30.8h, v2.8h, v5.8h
        uaddlp  v23.4s, v23.8h
        uaddlp  v24.4s, v24.8h
        uaddlp  v28.4s, v28.8h
        uaddlp  v30.4s, v30.8h
        mla     v28.4s, v30.4s, v3.4s
        mla     v23.4s, v24.4s, v6.4s
        mla     v23.4s, v28.4s, v4.4s
        uadalp  v31.2d, v23.4s
        add     x8, x8, #64
        sub     x1, x1, #64
        b       .Lturn

// One number, byte by byte: near the end, or if a turn could not be done.
.Lnumber:
        movz    x9, #0                  // x9 = field
        movz    x10, #10
.Ldigit:
        cbz     x1, .Lend
        ldrb    w11, [x8], #1
        sub     x1, x1, #1
        subs    w11, w11, #48
        b.lo    .Lnext
        madd    x9, x9, x10, x11
        b       .Ldigit
.Lnext:
        add     x0, x0, x9
        b       .Lturn

.Lend:
        add     x0, x0, x9
        umov    x9, v31.d[0]
        umov    x10, v31.d[1]
        add     x0, x0, x9
        add     x0, x0, x10
        ret
        .size   parse, .-parse
