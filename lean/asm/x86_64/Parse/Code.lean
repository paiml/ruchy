import Asm.Code

/-!
The code: its bytes, and the instructions that they decode to.
-/

namespace Parse

open Kraken.X64 Asm

/-- The bytes of `parse_simple.s`, the same as in the file `parse_simple.bytes`. The `0xcc`
stand between two parts of the code and are never run. -/
def bytes : List UInt8 := [
  0x31, 0xc0, 0xb9, 0x30, 0x30, 0x30, 0x30, 0xc5, 0xf9, 0x6e, 0xf1, 0xc4, 0xe2, 0x7d, 0x58, 0xf6,
  0xc5, 0xc1, 0xef, 0xff, 0xc5, 0xf9, 0xef, 0xc0, 0xc5, 0xf1, 0xef, 0xc9, 0xc5, 0xe9, 0xef, 0xd2,
  0xc5, 0xe1, 0xef, 0xdb, 0xc5, 0xd9, 0xef, 0xe4, 0xc5, 0xd1, 0xef, 0xed, 0x48, 0x83, 0xfe, 0x26,
  0x0f, 0x82, 0xaa, 0x00, 0x00, 0x00, 0xc5, 0x7e, 0x6f, 0x07, 0xc5, 0x3d, 0xeb, 0x7f, 0x06, 0xc4,
  0x41, 0x4d, 0x64, 0xc8, 0xc5, 0x3d, 0xf8, 0xc6, 0xc4, 0x41, 0x35, 0xdf, 0xc0, 0xc5, 0x4d, 0x64,
  0x4f, 0x01, 0xc4, 0x41, 0x35, 0xdf, 0xc8, 0xc5, 0x4d, 0x64, 0x57, 0x02, 0xc4, 0x41, 0x2d, 0xdf,
  0xd1, 0xc5, 0x4d, 0x64, 0x5f, 0x03, 0xc4, 0x41, 0x25, 0xdf, 0xda, 0xc5, 0x4d, 0x64, 0x67, 0x04,
  0xc4, 0x41, 0x1d, 0xdf, 0xe3, 0xc5, 0x4d, 0x64, 0x6f, 0x05, 0xc4, 0x41, 0x15, 0xdf, 0xec, 0xc5,
  0x4d, 0x64, 0x77, 0x06, 0xc4, 0x41, 0x0d, 0xdf, 0xf5, 0xc5, 0x0d, 0x64, 0xf7, 0xc4, 0x41, 0x0d,
  0xeb, 0xf7, 0xc4, 0xc1, 0x7d, 0xd7, 0xce, 0x85, 0xc9, 0x75, 0x45, 0xc5, 0x3d, 0xf6, 0xc7, 0xc5,
  0xbd, 0xd4, 0xc0, 0xc5, 0x35, 0xf6, 0xcf, 0xc5, 0xb5, 0xd4, 0xc9, 0xc5, 0x2d, 0xf6, 0xd7, 0xc5,
  0xad, 0xd4, 0xd2, 0xc5, 0x25, 0xf6, 0xdf, 0xc5, 0xa5, 0xd4, 0xdb, 0xc5, 0x1d, 0xf6, 0xe7, 0xc5,
  0x9d, 0xd4, 0xe4, 0xc5, 0x15, 0xf6, 0xef, 0xc5, 0x95, 0xd4, 0xed, 0x48, 0x83, 0xc7, 0x20, 0x48,
  0x83, 0xee, 0x20, 0xe9, 0x54, 0xff, 0xff, 0xff, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
  0x31, 0xd2, 0x48, 0x83, 0xee, 0x01, 0x72, 0x1e, 0x0f, 0xb6, 0x0f, 0x48, 0x83, 0xc7, 0x01, 0x83,
  0xe9, 0x30, 0x72, 0x0a, 0x48, 0x8d, 0x14, 0x92, 0x48, 0x8d, 0x14, 0x51, 0xeb, 0xe4, 0x48, 0x01,
  0xd0, 0xe9, 0x26, 0xff, 0xff, 0xff, 0x48, 0x01, 0xd0, 0xc5, 0xbd, 0x73, 0xf5, 0x03, 0xc5, 0xd5,
  0xd4, 0xed, 0xc5, 0xbd, 0xd4, 0xed, 0xc5, 0xdd, 0xd4, 0xe5, 0xc5, 0xbd, 0x73, 0xf4, 0x03, 0xc5,
  0xdd, 0xd4, 0xe4, 0xc5, 0xbd, 0xd4, 0xe4, 0xc5, 0xe5, 0xd4, 0xdc, 0xc5, 0xbd, 0x73, 0xf3, 0x03,
  0xc5, 0xe5, 0xd4, 0xdb, 0xc5, 0xbd, 0xd4, 0xdb, 0xc5, 0xed, 0xd4, 0xd3, 0xc5, 0xbd, 0x73, 0xf2,
  0x03, 0xc5, 0xed, 0xd4, 0xd2, 0xc5, 0xbd, 0xd4, 0xd2, 0xc5, 0xf5, 0xd4, 0xca, 0xc5, 0xbd, 0x73,
  0xf1, 0x03, 0xc5, 0xbd, 0xd4, 0xc9, 0xc5, 0xfd, 0xd4, 0xc1, 0xc4, 0xe3, 0x7d, 0x46, 0xc8, 0x01,
  0xc5, 0xfd, 0xd4, 0xc1, 0xc5, 0xf9, 0x6d, 0xc8, 0xc5, 0xf9, 0xd4, 0xc1, 0xc4, 0xe1, 0xf9, 0x7e,
  0xc1, 0x48, 0x01, 0xc8, 0xc5, 0xf8, 0x77, 0xc3]

/-- The instructions: where each begins, what it is, its length, and for a jump the
distance to its target. The comments are what a disassembler says. -/
def listing : List (Nat × Decoded) := [
  -- xor eax, eax
  (0x000, ⟨.regular .W64 .W32 (.xor (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rax .W32)))), 2, 0⟩),
  -- mov ecx, 0x30303030
  (0x002, ⟨.regular .W64 .W32 (.mov (.reg (.low .rcx .W32)) (.imm (.int64 808464432))), 5, 0⟩),
  -- vmovd xmm6, ecx
  (0x007, ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm .mm6) (.reg (.low .rcx .W32))), 4, 0⟩),
  -- vpbroadcastd ymm6, xmm6
  (0x00b, ⟨.avx .W64 .W256 (.vpbroadcast .W32 (.ymm .mm6) (.xmm .mm6)), 5, 0⟩),
  -- vpxor xmm7, xmm7, xmm7
  (0x010, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm7)) (.avx (.xmm .mm7)) (.avx (.xmm .mm7))), 4, 0⟩),
  -- vpxor xmm0, xmm0, xmm0
  (0x014, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm0)) (.avx (.xmm .mm0)) (.avx (.xmm .mm0))), 4, 0⟩),
  -- vpxor xmm1, xmm1, xmm1
  (0x018, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm1))), 4, 0⟩),
  -- vpxor xmm2, xmm2, xmm2
  (0x01c, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm2)) (.avx (.xmm .mm2)) (.avx (.xmm .mm2))), 4, 0⟩),
  -- vpxor xmm3, xmm3, xmm3
  (0x020, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm3)) (.avx (.xmm .mm3)) (.avx (.xmm .mm3))), 4, 0⟩),
  -- vpxor xmm4, xmm4, xmm4
  (0x024, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm4)) (.avx (.xmm .mm4)) (.avx (.xmm .mm4))), 4, 0⟩),
  -- vpxor xmm5, xmm5, xmm5
  (0x028, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm5)) (.avx (.xmm .mm5)) (.avx (.xmm .mm5))), 4, 0⟩),
  -- cmp rsi, 0x26
  (0x02c, ⟨.regular .W64 .W64 (.cmp (.reg (.low .rsi .W64)) (.imm (.int64 38))), 4, 0⟩),
  -- jb 0x0e0
  (0x030, ⟨.regular .W64 .W64 (.jcc .c "target"), 6, 170⟩),
  -- vmovdqu ymm8, [rdi]
  (0x036, ⟨.avx .W64 .W256 (.vmovdqu (.avx (.ymm .mm8)) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vpor ymm15, ymm8, [rdi+0x6]
  (0x03a, ⟨.avx .W64 .W256 (.vpor (.avx (.ymm .mm15)) (.avx (.ymm .mm8)) (.mem (ptr .rdi 6))), 5, 0⟩),
  -- vpcmpgtb ymm9, ymm6, ymm8
  (0x03f, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm9)) (.avx (.ymm .mm6)) (.avx (.ymm .mm8))), 5, 0⟩),
  -- vpsubb ymm8, ymm8, ymm6
  (0x044, ⟨.avx .W64 .W256 (.vpsub .W8 (.avx (.ymm .mm8)) (.avx (.ymm .mm8)) (.avx (.ymm .mm6))), 4, 0⟩),
  -- vpandn ymm8, ymm9, ymm8
  (0x048, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm8)) (.avx (.ymm .mm9)) (.avx (.ymm .mm8))), 5, 0⟩),
  -- vpcmpgtb ymm9, ymm6, [rdi+0x1]
  (0x04d, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm9)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 1))), 5, 0⟩),
  -- vpandn ymm9, ymm9, ymm8
  (0x052, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm9)) (.avx (.ymm .mm9)) (.avx (.ymm .mm8))), 5, 0⟩),
  -- vpcmpgtb ymm10, ymm6, [rdi+0x2]
  (0x057, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm10)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 2))), 5, 0⟩),
  -- vpandn ymm10, ymm10, ymm9
  (0x05c, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm10)) (.avx (.ymm .mm10)) (.avx (.ymm .mm9))), 5, 0⟩),
  -- vpcmpgtb ymm11, ymm6, [rdi+0x3]
  (0x061, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm11)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 3))), 5, 0⟩),
  -- vpandn ymm11, ymm11, ymm10
  (0x066, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm11)) (.avx (.ymm .mm11)) (.avx (.ymm .mm10))), 5, 0⟩),
  -- vpcmpgtb ymm12, ymm6, [rdi+0x4]
  (0x06b, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm12)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 4))), 5, 0⟩),
  -- vpandn ymm12, ymm12, ymm11
  (0x070, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm12)) (.avx (.ymm .mm12)) (.avx (.ymm .mm11))), 5, 0⟩),
  -- vpcmpgtb ymm13, ymm6, [rdi+0x5]
  (0x075, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm13)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 5))), 5, 0⟩),
  -- vpandn ymm13, ymm13, ymm12
  (0x07a, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm13)) (.avx (.ymm .mm13)) (.avx (.ymm .mm12))), 5, 0⟩),
  -- vpcmpgtb ymm14, ymm6, [rdi+0x6]
  (0x07f, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm14)) (.avx (.ymm .mm6)) (.mem (ptr .rdi 6))), 5, 0⟩),
  -- vpandn ymm14, ymm14, ymm13
  (0x084, ⟨.avx .W64 .W256 (.vpandn (.avx (.ymm .mm14)) (.avx (.ymm .mm14)) (.avx (.ymm .mm13))), 5, 0⟩),
  -- vpcmpgtb ymm14, ymm14, ymm7
  (0x089, ⟨.avx .W64 .W256 (.vpcmpgt .W8 (.avx (.ymm .mm14)) (.avx (.ymm .mm14)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpor ymm14, ymm14, ymm15
  (0x08d, ⟨.avx .W64 .W256 (.vpor (.avx (.ymm .mm14)) (.avx (.ymm .mm14)) (.avx (.ymm .mm15))), 5, 0⟩),
  -- vpmovmskb ecx, ymm14
  (0x092, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rcx .W32) (.ymm .mm14)), 5, 0⟩),
  -- test ecx, ecx
  (0x097, ⟨.regular .W64 .W32 (.test (.reg (.low .rcx .W32)) (.regOrMem (.reg (.low .rcx .W32)))), 2, 0⟩),
  -- jne 0x0e0
  (0x099, ⟨.regular .W64 .W64 (.jcc .nz "target"), 2, 69⟩),
  -- vpsadbw ymm8, ymm8, ymm7
  (0x09b, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm8)) (.avx (.ymm .mm8)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm0, ymm8, ymm0
  (0x09f, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm0)) (.avx (.ymm .mm8)) (.avx (.ymm .mm0))), 4, 0⟩),
  -- vpsadbw ymm9, ymm9, ymm7
  (0x0a3, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm9)) (.avx (.ymm .mm9)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm1, ymm9, ymm1
  (0x0a7, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm1)) (.avx (.ymm .mm9)) (.avx (.ymm .mm1))), 4, 0⟩),
  -- vpsadbw ymm10, ymm10, ymm7
  (0x0ab, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm10)) (.avx (.ymm .mm10)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm2, ymm10, ymm2
  (0x0af, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm2)) (.avx (.ymm .mm10)) (.avx (.ymm .mm2))), 4, 0⟩),
  -- vpsadbw ymm11, ymm11, ymm7
  (0x0b3, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm11)) (.avx (.ymm .mm11)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm3, ymm11, ymm3
  (0x0b7, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm3)) (.avx (.ymm .mm11)) (.avx (.ymm .mm3))), 4, 0⟩),
  -- vpsadbw ymm12, ymm12, ymm7
  (0x0bb, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm12)) (.avx (.ymm .mm12)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm4, ymm12, ymm4
  (0x0bf, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm4)) (.avx (.ymm .mm12)) (.avx (.ymm .mm4))), 4, 0⟩),
  -- vpsadbw ymm13, ymm13, ymm7
  (0x0c3, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm13)) (.avx (.ymm .mm13)) (.avx (.ymm .mm7))), 4, 0⟩),
  -- vpaddq ymm5, ymm13, ymm5
  (0x0c7, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm5)) (.avx (.ymm .mm13)) (.avx (.ymm .mm5))), 4, 0⟩),
  -- add rdi, 0x20
  (0x0cb, ⟨.regular .W64 .W64 (.add (.reg (.low .rdi .W64)) (.imm (.int64 32))), 4, 0⟩),
  -- sub rsi, 0x20
  (0x0cf, ⟨.regular .W64 .W64 (.sub (.reg (.low .rsi .W64)) (.imm (.int64 32))), 4, 0⟩),
  -- jmp 0x02c
  (0x0d3, ⟨.regular .W64 .W64 (.jmp (.rel (.int64 (-172)))), 5, 0⟩),
  -- xor edx, edx
  (0x0e0, ⟨.regular .W64 .W32 (.xor (.reg (.low .rdx .W32)) (.regOrMem (.reg (.low .rdx .W32)))), 2, 0⟩),
  -- sub rsi, 0x1
  (0x0e2, ⟨.regular .W64 .W64 (.sub (.reg (.low .rsi .W64)) (.imm (.int64 1))), 4, 0⟩),
  -- jb 0x106
  (0x0e6, ⟨.regular .W64 .W64 (.jcc .c "target"), 2, 30⟩),
  -- movzx ecx, [rdi]
  (0x0e8, ⟨.regular .W64 .W32 (.movzx (.reg (.low .rcx .W32)) (RegOrMem.mem (w := .W8) (ptr .rdi 0))), 3, 0⟩),
  -- add rdi, 0x1
  (0x0eb, ⟨.regular .W64 .W64 (.add (.reg (.low .rdi .W64)) (.imm (.int64 1))), 4, 0⟩),
  -- sub ecx, 0x30
  (0x0ef, ⟨.regular .W64 .W32 (.sub (.reg (.low .rcx .W32)) (.imm (.int64 48))), 3, 0⟩),
  -- jb 0x0fe
  (0x0f2, ⟨.regular .W64 .W64 (.jcc .c "target"), 2, 10⟩),
  -- lea rdx, [rdx+rdx*4]
  (0x0f4, ⟨.regular .W64 .W64 (.lea (.low .rdx .W64) (scaled .rdx .rdx .W32 0)), 4, 0⟩),
  -- lea rdx, [rcx+rdx*2]
  (0x0f8, ⟨.regular .W64 .W64 (.lea (.low .rdx .W64) (scaled .rcx .rdx .W16 0)), 4, 0⟩),
  -- jmp 0x0e2
  (0x0fc, ⟨.regular .W64 .W64 (.jmp (.rel (.int64 (-28)))), 2, 0⟩),
  -- add rax, rdx
  (0x0fe, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- jmp 0x02c
  (0x101, ⟨.regular .W64 .W64 (.jmp (.rel (.int64 (-218)))), 5, 0⟩),
  -- add rax, rdx
  (0x106, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- vpsllq ymm8, ymm5, 0x3
  (0x109, ⟨.avx .W64 .W256 (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm .mm5)) (.imm8 (.int64 3))), 5, 0⟩),
  -- vpaddq ymm5, ymm5, ymm5
  (0x10e, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm5)) (.avx (.ymm .mm5)) (.avx (.ymm .mm5))), 4, 0⟩),
  -- vpaddq ymm5, ymm8, ymm5
  (0x112, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm5)) (.avx (.ymm .mm8)) (.avx (.ymm .mm5))), 4, 0⟩),
  -- vpaddq ymm4, ymm4, ymm5
  (0x116, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm4)) (.avx (.ymm .mm4)) (.avx (.ymm .mm5))), 4, 0⟩),
  -- vpsllq ymm8, ymm4, 0x3
  (0x11a, ⟨.avx .W64 .W256 (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm .mm4)) (.imm8 (.int64 3))), 5, 0⟩),
  -- vpaddq ymm4, ymm4, ymm4
  (0x11f, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm4)) (.avx (.ymm .mm4)) (.avx (.ymm .mm4))), 4, 0⟩),
  -- vpaddq ymm4, ymm8, ymm4
  (0x123, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm4)) (.avx (.ymm .mm8)) (.avx (.ymm .mm4))), 4, 0⟩),
  -- vpaddq ymm3, ymm3, ymm4
  (0x127, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm3)) (.avx (.ymm .mm3)) (.avx (.ymm .mm4))), 4, 0⟩),
  -- vpsllq ymm8, ymm3, 0x3
  (0x12b, ⟨.avx .W64 .W256 (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm .mm3)) (.imm8 (.int64 3))), 5, 0⟩),
  -- vpaddq ymm3, ymm3, ymm3
  (0x130, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm3)) (.avx (.ymm .mm3)) (.avx (.ymm .mm3))), 4, 0⟩),
  -- vpaddq ymm3, ymm8, ymm3
  (0x134, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm3)) (.avx (.ymm .mm8)) (.avx (.ymm .mm3))), 4, 0⟩),
  -- vpaddq ymm2, ymm2, ymm3
  (0x138, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm2)) (.avx (.ymm .mm2)) (.avx (.ymm .mm3))), 4, 0⟩),
  -- vpsllq ymm8, ymm2, 0x3
  (0x13c, ⟨.avx .W64 .W256 (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm .mm2)) (.imm8 (.int64 3))), 5, 0⟩),
  -- vpaddq ymm2, ymm2, ymm2
  (0x141, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm2)) (.avx (.ymm .mm2)) (.avx (.ymm .mm2))), 4, 0⟩),
  -- vpaddq ymm2, ymm8, ymm2
  (0x145, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm2)) (.avx (.ymm .mm8)) (.avx (.ymm .mm2))), 4, 0⟩),
  -- vpaddq ymm1, ymm1, ymm2
  (0x149, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm1)) (.avx (.ymm .mm1)) (.avx (.ymm .mm2))), 4, 0⟩),
  -- vpsllq ymm8, ymm1, 0x3
  (0x14d, ⟨.avx .W64 .W256 (.vpsll .W64 (.avx (.ymm .mm8)) (.avx (.ymm .mm1)) (.imm8 (.int64 3))), 5, 0⟩),
  -- vpaddq ymm1, ymm8, ymm1
  (0x152, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm1)) (.avx (.ymm .mm8)) (.avx (.ymm .mm1))), 4, 0⟩),
  -- vpaddq ymm0, ymm0, ymm1
  (0x156, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm0)) (.avx (.ymm .mm0)) (.avx (.ymm .mm1))), 4, 0⟩),
  -- vperm2i128 ymm1, ymm0, ymm0, 0x1
  (0x15a, ⟨.avx .W64 .W256 (.vperm2i128 (.avx (.ymm .mm1)) (.avx (.ymm .mm0)) (.avx (.ymm .mm0)) (.int64 1)), 6, 0⟩),
  -- vpaddq ymm0, ymm0, ymm1
  (0x160, ⟨.avx .W64 .W256 (.vpadd .W64 (.avx (.ymm .mm0)) (.avx (.ymm .mm0)) (.avx (.ymm .mm1))), 4, 0⟩),
  -- vpunpckhqdq xmm1, xmm0, xmm0
  (0x164, ⟨.avx .W64 .W128 (.vpunpckh .W64 (.avx (.xmm .mm1)) (.avx (.xmm .mm0)) (.avx (.xmm .mm0))), 4, 0⟩),
  -- vpaddq xmm0, xmm0, xmm1
  (0x168, ⟨.avx .W64 .W128 (.vpadd .W64 (.avx (.xmm .mm0)) (.avx (.xmm .mm0)) (.avx (.xmm .mm1))), 4, 0⟩),
  -- vmovq rcx, xmm0
  (0x16c, ⟨.avx .W64 .W128 (.vmovOut .W64 (.reg (.low .rcx .W64)) (.xmm .mm0)), 5, 0⟩),
  -- add rax, rcx
  (0x171, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rcx .W64)))), 3, 0⟩),
  -- vzeroupper
  (0x174, ⟨.avx .W64 .W128 .vzeroupper, 3, 0⟩),
  -- ret
  (0x177, ⟨.regular .W64 .W64 .ret, 1, 0⟩)]

theorem listing_map :
    listing.map (fun e r => decode (codeFrom bytes e.1 r)) = listing.map fun e _ => some e.2 := by
  kernel_rfl

/-- The code of `parse_simple.s`. -/
def code : Code := ⟨bytes, listing, listing_map⟩

end Parse
