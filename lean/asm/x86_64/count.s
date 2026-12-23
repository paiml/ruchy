# count: how many bytes of a slice equal a given byte.
#
#   extern "C" fn count(ptr: *const u8, len: usize, byte: u8) -> usize
#
#   in      rdi = ptr, rsi = len, low 8 bits of rdx = byte, [rsp] = return address
#   out     rax = the count
#   uses    rcx rdx rsi rdi, ymm0-ymm6, flags: all of them free for a callee.
#           No stack but the return address, no store.
#   needs   AVX2, BMI2 and POPCNT. The caller has to check for them.
#
# The bytes of this file are proven in Count/ (see README.md). A comparison gives
# 255 in each byte that is equal and 0 elsewhere. The long inputs subtract these
# from byte counters: minus 255 is plus 1. The others gather the top bits of the
# comparison into a mask, bit i for byte i, and count its bits. Two loads that
# overlap give two masks that agree where they overlap, so "or" joins them.

        .intel_syntax noprefix
        .text
        .globl  count
        .p2align 6
        .type   count, @function
count:
        vmovd   xmm0, edx
        cmp     rsi, 32
        jb      .Lunder32
        vpbroadcastb ymm0, xmm0         # ymm0 = the byte, 32 times
        cmp     rsi, 64
        ja      .Lover64

# 32 to 64 bytes: the first 32 and the last 32.
        vpcmpeqb ymm1, ymm0, [rdi]
        vpcmpeqb ymm2, ymm0, [rdi + rsi - 32]
        vpmovmskb eax, ymm1
        vpmovmskb edx, ymm2
        sub     esi, 32
        shlx    rdx, rdx, rsi           # the second mask starts at byte len - 32
        or      rax, rdx
        popcnt  rax, rax
        vzeroupper
        ret

# More than 64 bytes. First whole turns of 128, in blocks of at most 63 turns, so
# that four comparisons a turn fit one byte counter: 4 * 63 = 252.
        .p2align 5, 0xcc
        .fill   30, 1, 0xcc             # puts .Lturn at a multiple of 32
.Lover64:
        xor     eax, eax                # rax = count so far
        mov     rcx, rsi
        shr     rcx, 7                  # rcx = turns left
        je      .Ltail
        vpxor   xmm6, xmm6, xmm6        # ymm6 = 0
.Lblock:
        mov     edx, 63
        cmp     rcx, rdx
        cmovb   rdx, rcx                # rdx = turns of this block
        sub     rcx, rdx
        vpxor   xmm1, xmm1, xmm1        # ymm1 = 32 counters, all 0
.Lturn:
        vpcmpeqb ymm2, ymm0, [rdi]
        vpcmpeqb ymm3, ymm0, [rdi + 32]
        vpcmpeqb ymm4, ymm0, [rdi + 64]
        vpcmpeqb ymm5, ymm0, [rdi + 96]
        vpaddb  ymm2, ymm2, ymm3
        vpaddb  ymm4, ymm4, ymm5
        vpaddb  ymm2, ymm2, ymm4
        vpsubb  ymm1, ymm1, ymm2
        sub     rdi, -128
        dec     rdx
        jne     .Lturn
        vpsadbw ymm1, ymm1, ymm6        # the sums of 8 counters each, in 4 lanes
        vperm2i128 ymm2, ymm1, ymm1, 1  # the upper half down
        vpaddq  xmm1, xmm1, xmm2
        vpunpckhqdq xmm2, xmm1, xmm1
        vpaddq  xmm1, xmm1, xmm2
        vmovq   rdx, xmm1
        add     rax, rdx
        test    rcx, rcx
        jne     .Lblock

# Fewer than 128 bytes are left at rdi. First 64 of them, if there are so many.
.Ltail:
        test    sil, 64
        je      .Llast
        vpcmpeqb ymm1, ymm0, [rdi]
        vpcmpeqb ymm2, ymm0, [rdi + 32]
        vpmovmskb ecx, ymm1
        vpmovmskb edx, ymm2
        shl     rdx, 32
        or      rdx, rcx
        popcnt  rdx, rdx
        add     rax, rdx
        add     rdi, 64
# Then the last 64 bytes of the slice. The first of them are counted already.
.Llast:
        and     esi, 63                 # rsi = bytes that are not counted yet
        je      .Ldone
        vpcmpeqb ymm1, ymm0, [rdi + rsi - 64]
        vpcmpeqb ymm2, ymm0, [rdi + rsi - 32]
        vpmovmskb ecx, ymm1
        vpmovmskb edx, ymm2
        shl     rdx, 32
        or      rdx, rcx
        neg     esi
        shrx    rdx, rdx, rsi           # drops the 64 - rsi low bits
        popcnt  rdx, rdx
        add     rax, rdx
.Ldone:
        vzeroupper
        ret

# 16 to 31 bytes: the first 16 and the last 16.
.Lunder32:
        vpbroadcastb xmm0, xmm0
        cmp     esi, 16
        jb      .Lunder16
        vpcmpeqb xmm1, xmm0, [rdi]
        vpcmpeqb xmm2, xmm0, [rdi + rsi - 16]
        vpmovmskb eax, xmm1
        vpmovmskb edx, xmm2
        sub     esi, 16
        shlx    edx, edx, esi
        or      eax, edx
        popcnt  eax, eax
        ret

# 8 to 15 bytes: the first 8 and the last 8 in one register.
.Lunder16:
        cmp     esi, 8
        jb      .Lunder8
        vmovq   xmm1, qword ptr [rdi]
        vmovq   xmm2, qword ptr [rdi + rsi - 8]
        vpunpcklqdq xmm1, xmm1, xmm2
        vpcmpeqb xmm1, xmm1, xmm0
        vpmovmskb eax, xmm1
        mov     edx, eax
        shr     edx, 8
        movzx   eax, al
        sub     esi, 8
        shlx    edx, edx, esi
        or      eax, edx
        popcnt  eax, eax
        ret

# 4 to 7 bytes: the first 4 and the last 4 in one register, above them 8 zeros.
.Lunder8:
        cmp     esi, 4
        jb      .Lunder4
        vmovd   xmm1, dword ptr [rdi]
        vmovd   xmm2, dword ptr [rdi + rsi - 4]
        vpunpckldq xmm1, xmm1, xmm2
        vpcmpeqb xmm1, xmm1, xmm0
        vpmovmskb eax, xmm1
        mov     edx, eax
        shr     edx, 4
        and     eax, 15
        and     edx, 15
        sub     esi, 4
        shlx    edx, edx, esi
        or      eax, edx
        popcnt  eax, eax
        ret

# 0 to 3 bytes, one by one from the end.
.Lunder4:
        xor     eax, eax
        test    esi, esi
        je      .Lnone
.Lbyte:
        xor     ecx, ecx
        cmp     byte ptr [rdi + rsi - 1], dl
        sete    cl
        add     eax, ecx
        sub     esi, 1
        jne     .Lbyte
.Lnone:
        ret
        .size   count, .-count
        .section .note.GNU-stack, "", @progbits
