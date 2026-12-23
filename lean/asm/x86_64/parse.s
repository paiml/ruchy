# parse: the sum of all numbers in a text.
#
#   extern "C" fn parse(ptr: *const u8, len: usize) -> u64
#
#   in      rdi = ptr, rsi = len, [rsp] = return address
#   out     rax = the sum
#   uses    rcx rdx rsi rdi r8-r11, ymm0-ymm12, flags: all of them free for a
#           callee. No stack but the return address, no store.
#   needs   AVX2. The caller has to check for it.
#
# Not proven yet, only tested against the plain code below.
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
# That holds if no digit but 0 has six or more behind it. A turn finds these values
# for 32 bytes at once: it takes the values, and for k = 1, 2, ... 6 it sets to 0
# those whose byte k places on is no digit.
#
# A digit looks only at bytes behind it, so a text may be cut anywhere, even inside
# a number. The invariant, at .Lstart, .Lzero and .Lsum when the block is added:
#
#       rax + parse(bytes from rdi to the end) = parse(whole text).
#
# A block that the sums cannot do is done again in small ones, which grow as long as
# all goes well; a small one that fails is done byte by byte.

        .intel_syntax noprefix
        .text
        .globl  parse
        .p2align 6
        .type   parse, @function
parse:
        xor     eax, eax                # rax = sum so far
        mov     ecx, 0x30303030
        vmovd   xmm7, ecx
        vpbroadcastd ymm7, xmm7         # ymm7 = 48, 32 times
        mov     r10d, 26                # r10 = most turns of a block

# From here on rdi = next byte, rsi = bytes from there to the end.
.Lstart:
        mov     r8, rdi                 # r8 = first byte of the block
        lea     r11, [rdi + rsi]        # r11 = the end
        cmp     rsi, 38
        jb      .Lunder38
        lea     r9, [r11 - 32]          # r9 = the last 32 bytes
        vpxor   xmm6, xmm6, xmm6
        vpxor   xmm10, xmm10, xmm10
        and     esi, 31                 # rsi = bytes of the first turn

# A block: sums in ymm0-ymm5, first 0. If rsi is not 0, it starts with a turn for
# the first rsi bytes, so that whole turns of 32 are left. It reads 38 bytes.
.Lzero:
        vpxor   xmm0, xmm0, xmm0
        vpxor   xmm1, xmm1, xmm1
        vpxor   xmm2, xmm2, xmm2
        vpxor   xmm3, xmm3, xmm3
        vpxor   xmm4, xmm4, xmm4
        vpxor   xmm5, xmm5, xmm5
        test    esi, esi
        je      .Lblock
        movabs  rcx, 0x0706050403020100
        vmovq   xmm11, rcx
        movabs  rcx, 0x0f0e0d0c0b0a0908
        vmovq   xmm12, rcx
        vpunpcklqdq xmm11, xmm11, xmm12 # 0, 1, ... 15
        mov     ecx, 0x10101010
        vmovd   xmm12, ecx
        vpbroadcastd xmm12, xmm12
        vpaddb  xmm12, xmm12, xmm11     # 16, 17, ... 31
        vperm2i128 ymm11, ymm11, ymm12, 0x20
        vmovd   xmm12, esi
        vpbroadcastb ymm12, xmm12
        vpcmpgtb ymm12, ymm12, ymm11    # 255 in the first rsi bytes
        vmovdqu ymm8, [rdi]
        vpor    ymm6, ymm6, ymm8        # ymm6 = all bytes, joined by "or"
        vpsubusb ymm8, ymm8, ymm7       # the values, 0 if no digit
        vpand   ymm8, ymm8, ymm12       # values only: all digits stay digits
        vpaddusb ymm0, ymm0, ymm8       # stays at 255 if the sum is larger
        vpcmpgtb ymm9, ymm7, [rdi + 1]  # 255 if the next byte is no digit
        vpandn  ymm8, ymm9, ymm8        # keep the values with a digit behind
        vpaddb  ymm1, ymm1, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 2]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm2, ymm2, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 3]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm3, ymm3, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 4]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm4, ymm4, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 5]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm5, ymm5, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 6]
        vpandn  ymm8, ymm9, ymm8
        vpor    ymm10, ymm10, ymm8      # not 0: a number is too long
        add     rdi, rsi

# Then at most r10 whole turns, 26 or fewer: with the first and the last 28, and
# 28 * 9 = 252 fits a byte. (A sum that does not is seen in ymm0, whose bytes are
# never smaller than those of the other sums.)
.Lblock:
        mov     rcx, r9
        sub     rcx, rdi
        shr     rcx, 5                  # turns before the last one
        je      .Llast
        mov     rdx, r10
        cmp     rcx, rdx
        cmovb   rdx, rcx                # turns of this block

.Lturn:
        vmovdqu ymm8, [rdi]
        vpor    ymm6, ymm6, ymm8
        vpsubusb ymm8, ymm8, ymm7
        vpaddusb ymm0, ymm0, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 1]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm1, ymm1, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 2]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm2, ymm2, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 3]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm3, ymm3, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 4]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm4, ymm4, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 5]
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm5, ymm5, ymm8
        vpcmpgtb ymm9, ymm7, [rdi + 6]
        vpandn  ymm8, ymm9, ymm8
        vpor    ymm10, ymm10, ymm8
        add     rdi, 32
        dec     rdx
        jne     .Lturn
        vpor    ymm6, ymm6, [rdi - 26]  # with the 6 bytes after the block
        cmp     rdi, r9
        jne     .Lsum

# The last 32 bytes: the bytes behind them are taken as 0.
.Llast:
        vmovdqu ymm11, [rdi]
        vpor    ymm6, ymm6, ymm11
        vperm2i128 ymm12, ymm11, ymm11, 0x81 # high half, then 0
        vpsubusb ymm8, ymm11, ymm7
        vpaddusb ymm0, ymm0, ymm8
        vpalignr ymm9, ymm12, ymm11, 1  # the bytes 1 place on, then 0
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm1, ymm1, ymm8
        vpalignr ymm9, ymm12, ymm11, 2
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm2, ymm2, ymm8
        vpalignr ymm9, ymm12, ymm11, 3
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm3, ymm3, ymm8
        vpalignr ymm9, ymm12, ymm11, 4
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm4, ymm4, ymm8
        vpalignr ymm9, ymm12, ymm11, 5
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpaddb  ymm5, ymm5, ymm8
        vpalignr ymm9, ymm12, ymm11, 6
        vpcmpgtb ymm9, ymm7, ymm9
        vpandn  ymm8, ymm9, ymm8
        vpor    ymm10, ymm10, ymm8
        mov     rdi, r11

# Were the sums right? The compare is signed, so it is wrong for bytes of 128 and
# more: these are left to .Lplain too.
.Lsum:
        vpxor   xmm9, xmm9, xmm9
        vpcmpeqb ymm8, ymm8, ymm8
        vpcmpeqb ymm8, ymm8, ymm0       # a sum of 255 or more
        vpcmpgtb ymm11, ymm10, ymm9     # a number too long
        vpor    ymm8, ymm8, ymm11
        vpor    ymm8, ymm8, ymm6        # a byte of 128 or more
        vpmovmskb ecx, ymm8
        test    ecx, ecx
        jne     .Lslow
        vpsadbw ymm0, ymm0, ymm9        # add the 32 bytes: 4 sums of 8
        vpsadbw ymm1, ymm1, ymm9
        vpsadbw ymm2, ymm2, ymm9
        vpsadbw ymm3, ymm3, ymm9
        vpsadbw ymm4, ymm4, ymm9
        vpsadbw ymm5, ymm5, ymm9
        vpsllq  ymm1, ymm1, 16
        vpsllq  ymm2, ymm2, 32
        vpsllq  ymm4, ymm4, 16
        vpsllq  ymm5, ymm5, 32
        vpor    ymm0, ymm0, ymm1        # each sum is below 2^16 / 4,
        vpor    ymm3, ymm3, ymm4        # so three fit one lane
        vpor    ymm0, ymm0, ymm2
        vpor    ymm3, ymm3, ymm5
        vpunpcklqdq ymm1, ymm0, ymm3
        vpunpckhqdq ymm2, ymm0, ymm3
        vpaddq  ymm1, ymm1, ymm2
        vperm2i128 ymm2, ymm1, ymm1, 1
        vpaddq  xmm1, xmm1, xmm2
        vmovq   rcx, xmm1               # rcx = S0, S1, S2, 16 bits each
        vpunpckhqdq xmm1, xmm1, xmm1
        vmovq   rdx, xmm1               # rdx = S3, S4, S5
        movzx   esi, cx
        add     rax, rsi
        shr     rcx, 16
        movzx   esi, cx
        imul    esi, esi, 9
        add     rax, rsi
        shr     rcx, 16
        imul    ecx, ecx, 90
        add     rax, rcx
        movzx   esi, dx
        imul    esi, esi, 900
        add     rax, rsi
        shr     rdx, 16
        movzx   esi, dx
        imul    esi, esi, 9000
        add     rax, rsi
        shr     rdx, 16
        imul    edx, edx, 90000
        add     rax, rdx
        mov     ecx, 26
        add     r10, r10
        cmp     r10, rcx
        cmova   r10, rcx                # twice as many turns next time
        mov     r8, rdi
        xor     esi, esi
        cmp     rdi, r11
        jne     .Lzero
.Ldone:
        vzeroupper
        ret
        .p2align 5, 0xcc
        .fill   4, 1, 0xcc

# A block that went wrong, from r8 to rdi: again from its start in small blocks, or
# byte by byte if it is one. The bytes in between put .Lbyte where no jump lies on
# or ends at a multiple of 32, which makes loops slow on some processors.
.Lslow:
        mov     rcx, rdi
        sub     rcx, r8
        cmp     rcx, 128
        jbe     .Lplain
        mov     r10d, 1
        mov     rdi, r8
        mov     rsi, r11
        sub     rsi, r8
        jmp     .Lstart

# Fewer than 38 bytes: byte by byte.
.Lunder38:
        mov     rdi, r11
        test    rsi, rsi
        je      .Ldone

# Byte by byte from r8 to rdi, and then on to the end of the number.
.Lplain:
        xor     edx, edx
        xor     r10d, r10d
.Lbyte:
        movzx   ecx, byte ptr [r8]
        lea     rsi, [rdx + 4*rdx]      # rdx = field
        sub     ecx, 48
        lea     rsi, [rcx + 2*rsi]
        cmovae  rdx, r10                # what to add: the field, or 0
        cmovb   rsi, r10                # the new field
        add     rax, rdx
        mov     rdx, rsi
        add     r8, 1
        cmp     r8, rdi
        jne     .Lbyte
.Lmore:
        cmp     rdi, r11
        je      .Lout
        movzx   ecx, byte ptr [rdi]
        sub     ecx, 48
        jb      .Lout
        lea     rdx, [rdx + 4*rdx]
        lea     rdx, [rcx + 2*rdx]
        add     rdi, 1
        jmp     .Lmore
.Lout:
        mov     r10d, 1
        add     rax, rdx
        mov     rsi, r11
        sub     rsi, rdi
        jne     .Lstart
        jmp     .Ldone
        .size   parse, .-parse
        .section .note.GNU-stack, "", @progbits
