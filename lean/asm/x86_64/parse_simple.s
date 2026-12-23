# parse: the sum of all numbers in a text. The short version: less code to prove
# than parse.s, and slower.
#
#   extern "C" fn parse(ptr: *const u8, len: usize) -> u64
#
#   in      rdi = ptr, rsi = len, [rsp] = return address
#   out     rax = the sum
#   uses    rcx rdx rsi rdi, ymm0-ymm15, flags: all of them free for a callee.
#           No stack but the return address, no store.
#   needs   AVX2. The caller has to check for it.
#
# Lean proves that it returns this sum, for the bytes in parse_simple.bytes: see
# README.md.
#
# A byte from 48 up is a digit with the value byte - 48 (so 0 to 207), any other
# byte ends a number. All sums are modulo 2^64. In plain code:
#
#       for each byte:  if it is a digit:  field = field * 10 + digit
#                       if not:            sum += field, field = 0
#       sum += field at the end.
#
# The same sum without a field: each digit counts for itself, by a weight of 10^e
# if e digits follow it directly. And 10^e = 1 + 9 [e >= 1] + 90 [e >= 2] + 900
# [e >= 3] + ..., so
#
#       sum = S0 + 9 S1 + 90 S2 + 900 S3 + 9000 S4 + 90000 S5
#
# where Sk adds the values of the digits that have k or more digits behind them.
# That holds if no digit but 0 has six or more behind it.
#
# A digit looks only at bytes behind it, so a text may be cut anywhere, even inside
# a number. ymm0 to ymm5 hold S0 to S5, each as four sums of 64 bits. The invariant,
# at .Lturn:
#
#       rax + S0 + 9 S1 + ... + 90000 S5 + parse(the rsi bytes from rdi)
#           = parse(whole text).
#
# There is no bound to keep: all of it is modulo 2^64.

        .intel_syntax noprefix
        .text
        .globl  parse
        .p2align 6
        .type   parse, @function
parse:
        xor     eax, eax
        mov     ecx, 0x30303030
        vmovd   xmm6, ecx
        vpbroadcastd ymm6, xmm6         # ymm6 = 48, 32 times
        vpxor   xmm7, xmm7, xmm7
        vpxor   xmm0, xmm0, xmm0
        vpxor   xmm1, xmm1, xmm1
        vpxor   xmm2, xmm2, xmm2
        vpxor   xmm3, xmm3, xmm3
        vpxor   xmm4, xmm4, xmm4
        vpxor   xmm5, xmm5, xmm5

# A turn: the values of 32 bytes in ymm8, then in ymm9 to ymm14 those of them that
# have a digit 1, 2, ... 6 places on, and at all places between.
.Lturn:
        cmp     rsi, 38
        jb      .Lnumber
        vmovdqu ymm8, [rdi]
        vpor    ymm15, ymm8, [rdi + 6]  # the 38 bytes, joined by "or"
        vpcmpgtb ymm9, ymm6, ymm8       # 255 if the byte is no digit
        vpsubb  ymm8, ymm8, ymm6
        vpandn  ymm8, ymm9, ymm8
        vpcmpgtb ymm9, ymm6, [rdi + 1]
        vpandn  ymm9, ymm9, ymm8
        vpcmpgtb ymm10, ymm6, [rdi + 2]
        vpandn  ymm10, ymm10, ymm9
        vpcmpgtb ymm11, ymm6, [rdi + 3]
        vpandn  ymm11, ymm11, ymm10
        vpcmpgtb ymm12, ymm6, [rdi + 4]
        vpandn  ymm12, ymm12, ymm11
        vpcmpgtb ymm13, ymm6, [rdi + 5]
        vpandn  ymm13, ymm13, ymm12
        vpcmpgtb ymm14, ymm6, [rdi + 6]
        vpandn  ymm14, ymm14, ymm13
        vpcmpgtb ymm14, ymm14, ymm7     # a number too long
        vpor    ymm14, ymm14, ymm15     # or a byte of 128 or more, for which the
        vpmovmskb ecx, ymm14            # comparisons are wrong: they are signed
        test    ecx, ecx
        jne     .Lnumber
        vpsadbw ymm8, ymm8, ymm7        # add the bytes, 8 to a sum
        vpaddq  ymm0, ymm0, ymm8
        vpsadbw ymm9, ymm9, ymm7
        vpaddq  ymm1, ymm1, ymm9
        vpsadbw ymm10, ymm10, ymm7
        vpaddq  ymm2, ymm2, ymm10
        vpsadbw ymm11, ymm11, ymm7
        vpaddq  ymm3, ymm3, ymm11
        vpsadbw ymm12, ymm12, ymm7
        vpaddq  ymm4, ymm4, ymm12
        vpsadbw ymm13, ymm13, ymm7
        vpaddq  ymm5, ymm5, ymm13
        add     rdi, 32
        sub     rsi, 32
        jmp     .Lturn

# One number, byte by byte: near the end, or if a turn could not be done.
# The bytes in front of it are never run. They put the jumps of its loop where older
# Intel processors are not slow at them: none crosses a multiple of 32, or ends at one.
        .p2align 5, 0xcc
.Lnumber:
        xor     edx, edx                # rdx = field
.Ldigit:
        sub     rsi, 1
        jb      .Lend
        movzx   ecx, byte ptr [rdi]
        add     rdi, 1
        sub     ecx, 48
        jb      .Lnext
        lea     rdx, [rdx + 4*rdx]
        lea     rdx, [rcx + 2*rdx]
        jmp     .Ldigit
.Lnext:
        add     rax, rdx
        jmp     .Lturn

# rax + field + S0 + 9 (S1 + 10 (S2 + 10 (S3 + 10 (S4 + 10 S5)))), in each of the
# four lanes, and then the sum of these. 10 x is 2 x + 8 x, 9 x is x + 8 x.
.Lend:
        add     rax, rdx
        vpsllq  ymm8, ymm5, 3
        vpaddq  ymm5, ymm5, ymm5
        vpaddq  ymm5, ymm5, ymm8
        vpaddq  ymm4, ymm4, ymm5
        vpsllq  ymm8, ymm4, 3
        vpaddq  ymm4, ymm4, ymm4
        vpaddq  ymm4, ymm4, ymm8
        vpaddq  ymm3, ymm3, ymm4
        vpsllq  ymm8, ymm3, 3
        vpaddq  ymm3, ymm3, ymm3
        vpaddq  ymm3, ymm3, ymm8
        vpaddq  ymm2, ymm2, ymm3
        vpsllq  ymm8, ymm2, 3
        vpaddq  ymm2, ymm2, ymm2
        vpaddq  ymm2, ymm2, ymm8
        vpaddq  ymm1, ymm1, ymm2
        vpsllq  ymm8, ymm1, 3
        vpaddq  ymm1, ymm1, ymm8
        vpaddq  ymm0, ymm0, ymm1
        vperm2i128 ymm1, ymm0, ymm0, 1
        vpaddq  ymm0, ymm0, ymm1
        vpunpckhqdq xmm1, xmm0, xmm0
        vpaddq  xmm0, xmm0, xmm1
        vmovq   rcx, xmm0
        add     rax, rcx
        vzeroupper
        ret
        .size   parse, .-parse
        .section .note.GNU-stack, "", @progbits
