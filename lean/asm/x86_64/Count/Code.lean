import Count.Machine

/-!
The code: its bytes, and the instructions that they decode to.
-/

namespace Count

open Kraken.X64

/-- The bytes of `count.s`, the same as in the file `count.bytes`. The `0xcc` stand
between two parts of the code and are never run. -/
def bytes : List UInt8 := [
  0xc5, 0xf9, 0x6e, 0xc2, 0x48, 0x83, 0xfe, 0x20, 0x0f, 0x82, 0x1e, 0x01, 0x00, 0x00, 0xc4, 0xe2,
  0x7d, 0x78, 0xc0, 0x48, 0x83, 0xfe, 0x40, 0x77, 0x45, 0xc5, 0xfd, 0x74, 0x0f, 0xc5, 0xfd, 0x74,
  0x54, 0x37, 0xe0, 0xc5, 0xfd, 0xd7, 0xc1, 0xc5, 0xfd, 0xd7, 0xd2, 0x83, 0xee, 0x20, 0xc4, 0xe2,
  0xc9, 0xf7, 0xd2, 0x48, 0x09, 0xd0, 0xf3, 0x48, 0x0f, 0xb8, 0xc0, 0xc5, 0xf8, 0x77, 0xc3, 0xcc,
  0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
  0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0x31, 0xc0,
  0x48, 0x89, 0xf1, 0x48, 0xc1, 0xe9, 0x07, 0x74, 0x66, 0xc5, 0xc9, 0xef, 0xf6, 0xba, 0x3f, 0x00,
  0x00, 0x00, 0x48, 0x39, 0xd1, 0x48, 0x0f, 0x42, 0xd1, 0x48, 0x29, 0xd1, 0xc5, 0xf1, 0xef, 0xc9,
  0xc5, 0xfd, 0x74, 0x17, 0xc5, 0xfd, 0x74, 0x5f, 0x20, 0xc5, 0xfd, 0x74, 0x67, 0x40, 0xc5, 0xfd,
  0x74, 0x6f, 0x60, 0xc5, 0xed, 0xfc, 0xd3, 0xc5, 0xdd, 0xfc, 0xe5, 0xc5, 0xed, 0xfc, 0xd4, 0xc5,
  0xf5, 0xf8, 0xca, 0x48, 0x83, 0xef, 0x80, 0x48, 0xff, 0xca, 0x75, 0xd4, 0xc5, 0xf5, 0xf6, 0xce,
  0xc4, 0xe3, 0x75, 0x46, 0xd1, 0x01, 0xc5, 0xf1, 0xd4, 0xca, 0xc5, 0xf1, 0x6d, 0xd1, 0xc5, 0xf1,
  0xd4, 0xca, 0xc4, 0xe1, 0xf9, 0x7e, 0xca, 0x48, 0x01, 0xd0, 0x48, 0x85, 0xc9, 0x75, 0x9e, 0x40,
  0xf6, 0xc6, 0x40, 0x74, 0x24, 0xc5, 0xfd, 0x74, 0x0f, 0xc5, 0xfd, 0x74, 0x57, 0x20, 0xc5, 0xfd,
  0xd7, 0xc9, 0xc5, 0xfd, 0xd7, 0xd2, 0x48, 0xc1, 0xe2, 0x20, 0x48, 0x09, 0xca, 0xf3, 0x48, 0x0f,
  0xb8, 0xd2, 0x48, 0x01, 0xd0, 0x48, 0x83, 0xc7, 0x40, 0x83, 0xe6, 0x3f, 0x74, 0x2a, 0xc5, 0xfd,
  0x74, 0x4c, 0x37, 0xc0, 0xc5, 0xfd, 0x74, 0x54, 0x37, 0xe0, 0xc5, 0xfd, 0xd7, 0xc9, 0xc5, 0xfd,
  0xd7, 0xd2, 0x48, 0xc1, 0xe2, 0x20, 0x48, 0x09, 0xca, 0xf7, 0xde, 0xc4, 0xe2, 0xcb, 0xf7, 0xd2,
  0xf3, 0x48, 0x0f, 0xb8, 0xd2, 0x48, 0x01, 0xd0, 0xc5, 0xf8, 0x77, 0xc3, 0xc4, 0xe2, 0x79, 0x78,
  0xc0, 0x83, 0xfe, 0x10, 0x72, 0x21, 0xc5, 0xf9, 0x74, 0x0f, 0xc5, 0xf9, 0x74, 0x54, 0x37, 0xf0,
  0xc5, 0xf9, 0xd7, 0xc1, 0xc5, 0xf9, 0xd7, 0xd2, 0x83, 0xee, 0x10, 0xc4, 0xe2, 0x49, 0xf7, 0xd2,
  0x09, 0xd0, 0xf3, 0x0f, 0xb8, 0xc0, 0xc3, 0x83, 0xfe, 0x08, 0x72, 0x2d, 0xc5, 0xfa, 0x7e, 0x0f,
  0xc5, 0xfa, 0x7e, 0x54, 0x37, 0xf8, 0xc5, 0xf1, 0x6c, 0xca, 0xc5, 0xf1, 0x74, 0xc8, 0xc5, 0xf9,
  0xd7, 0xc1, 0x89, 0xc2, 0xc1, 0xea, 0x08, 0x0f, 0xb6, 0xc0, 0x83, 0xee, 0x08, 0xc4, 0xe2, 0x49,
  0xf7, 0xd2, 0x09, 0xd0, 0xf3, 0x0f, 0xb8, 0xc0, 0xc3, 0x83, 0xfe, 0x04, 0x72, 0x30, 0xc5, 0xf9,
  0x6e, 0x0f, 0xc5, 0xf9, 0x6e, 0x54, 0x37, 0xfc, 0xc5, 0xf1, 0x62, 0xca, 0xc5, 0xf1, 0x74, 0xc8,
  0xc5, 0xf9, 0xd7, 0xc1, 0x89, 0xc2, 0xc1, 0xea, 0x04, 0x83, 0xe0, 0x0f, 0x83, 0xe2, 0x0f, 0x83,
  0xee, 0x04, 0xc4, 0xe2, 0x49, 0xf7, 0xd2, 0x09, 0xd0, 0xf3, 0x0f, 0xb8, 0xc0, 0xc3, 0x31, 0xc0,
  0x85, 0xf6, 0x74, 0x10, 0x31, 0xc9, 0x38, 0x54, 0x37, 0xff, 0x0f, 0x94, 0xc1, 0x01, 0xc8, 0x83,
  0xee, 0x01, 0x75, 0xf0, 0xc3]

/-- The memory operand `[b + d]`. -/
abbrev ptr (b : Reg64) (d : Int64) : AddrExpr :=
  { base := some (.reg b), idx := none, disp := .int64 d }

/-- The memory operand `[b + i + d]`. -/
abbrev ptr2 (b i : Reg64) (d : Int64) : AddrExpr :=
  { base := some (.reg b), idx := some { reg := i, scale := .W8 }, disp := .int64 d }

/-- The instructions: where each begins, what it is, its length, and for a jump the
distance to its target. The comments are what a disassembler says. -/
def listing : List (Nat × Decoded) := [
  -- vmovd xmm0, edx
  (0x000, ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm .mm0) (.reg (.low .rdx .W32))), 4, 0⟩),
  -- cmp rsi, 0x20
  (0x004, ⟨.regular .W64 .W64 (.cmp (.reg (.low .rsi .W64)) (.imm (.int64 32))), 4, 0⟩),
  -- jb 0x12c
  (0x008, ⟨.regular .W64 .W64 (.jcc .c "target"), 6, 286⟩),
  -- vpbroadcastb ymm0, xmm0
  (0x00e, ⟨.avx .W64 .W256 (.vpbroadcast .W8 (.ymm .mm0) (.xmm .mm0)), 5, 0⟩),
  -- cmp rsi, 0x40
  (0x013, ⟨.regular .W64 .W64 (.cmp (.reg (.low .rsi .W64)) (.imm (.int64 64))), 4, 0⟩),
  -- ja 0x05e
  (0x017, ⟨.regular .W64 .W64 (.jcc .a "target"), 2, 69⟩),
  -- vpcmpeqb ymm1, ymm0, [rdi]
  (0x019, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm1)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vpcmpeqb ymm2, ymm0, [rdi+rsi-0x20]
  (0x01d, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm0)) (.mem (ptr2 .rdi .rsi (-32)))), 6, 0⟩),
  -- vpmovmskb eax, ymm1
  (0x023, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rax .W32) (.ymm .mm1)), 4, 0⟩),
  -- vpmovmskb edx, ymm2
  (0x027, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rdx .W32) (.ymm .mm2)), 4, 0⟩),
  -- sub esi, 0x20
  (0x02b, ⟨.regular .W64 .W32 (.sub (.reg (.low .rsi .W32)) (.imm (.int64 32))), 3, 0⟩),
  -- shlx rdx, rdx, rsi
  (0x02e, ⟨.regular .W64 .W64 (.shlx (.low .rdx .W64) (.reg (.low .rdx .W64)) (.low .rsi .W64)), 5, 0⟩),
  -- or rax, rdx
  (0x033, ⟨.regular .W64 .W64 (.or (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- popcnt rax, rax
  (0x036, ⟨.regular .W64 .W64 (.popcnt (.low .rax .W64) (.reg (.low .rax .W64))), 5, 0⟩),
  -- vzeroupper
  (0x03b, ⟨.avx .W64 .W128 .vzeroupper, 3, 0⟩),
  -- ret
  (0x03e, ⟨.regular .W64 .W64 .ret, 1, 0⟩),
  -- xor eax, eax
  (0x05e, ⟨.regular .W64 .W32 (.xor (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rax .W32)))), 2, 0⟩),
  -- mov rcx, rsi
  (0x060, ⟨.regular .W64 .W64 (.mov (.reg (.low .rcx .W64)) (.regOrMem (.reg (.low .rsi .W64)))), 3, 0⟩),
  -- shr rcx, 0x7
  (0x063, ⟨.regular .W64 .W64 (.shr (.reg (.low .rcx .W64)) (.imm8 (.int64 7))), 4, 0⟩),
  -- je 0x0cf
  (0x067, ⟨.regular .W64 .W64 (.jcc .z "target"), 2, 102⟩),
  -- vpxor xmm6, xmm6, xmm6
  (0x069, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm6)) (.avx (.xmm .mm6)) (.avx (.xmm .mm6))), 4, 0⟩),
  -- mov edx, 0x3f
  (0x06d, ⟨.regular .W64 .W32 (.mov (.reg (.low .rdx .W32)) (.imm (.int64 63))), 5, 0⟩),
  -- cmp rcx, rdx
  (0x072, ⟨.regular .W64 .W64 (.cmp (.reg (.low .rcx .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- cmovb rdx, rcx
  (0x075, ⟨.regular .W64 .W64 (.cmovcc (.c) (.low .rdx .W64) (.reg (.low .rcx .W64))), 4, 0⟩),
  -- sub rcx, rdx
  (0x079, ⟨.regular .W64 .W64 (.sub (.reg (.low .rcx .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- vpxor xmm1, xmm1, xmm1
  (0x07c, ⟨.avx .W64 .W128 (.vpxor (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm1))), 4, 0⟩),
  -- vpcmpeqb ymm2, ymm0, [rdi]
  (0x080, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vpcmpeqb ymm3, ymm0, [rdi+0x20]
  (0x084, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm3)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 32))), 5, 0⟩),
  -- vpcmpeqb ymm4, ymm0, [rdi+0x40]
  (0x089, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm4)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 64))), 5, 0⟩),
  -- vpcmpeqb ymm5, ymm0, [rdi+0x60]
  (0x08e, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm5)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 96))), 5, 0⟩),
  -- vpaddb ymm2, ymm2, ymm3
  (0x093, ⟨.avx .W64 .W256 (.vpadd .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm2)) (.avx (.ymm .mm3))), 4, 0⟩),
  -- vpaddb ymm4, ymm4, ymm5
  (0x097, ⟨.avx .W64 .W256 (.vpadd .W8 (.avx (.ymm .mm4)) (.avx (.ymm .mm4)) (.avx (.ymm .mm5))), 4, 0⟩),
  -- vpaddb ymm2, ymm2, ymm4
  (0x09b, ⟨.avx .W64 .W256 (.vpadd .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm2)) (.avx (.ymm .mm4))), 4, 0⟩),
  -- vpsubb ymm1, ymm1, ymm2
  (0x09f, ⟨.avx .W64 .W256 (.vpsub .W8 (.avx (.ymm .mm1)) (.avx (.ymm .mm1)) (.avx (.ymm .mm2))), 4, 0⟩),
  -- sub rdi, 0xffffffffffffff80
  (0x0a3, ⟨.regular .W64 .W64 (.sub (.reg (.low .rdi .W64)) (.imm (.int64 (-128)))), 4, 0⟩),
  -- dec rdx
  (0x0a7, ⟨.regular .W64 .W64 (.dec (.reg (.low .rdx .W64))), 3, 0⟩),
  -- jne 0x080
  (0x0aa, ⟨.regular .W64 .W64 (.jcc .nz "target"), 2, -44⟩),
  -- vpsadbw ymm1, ymm1, ymm6
  (0x0ac, ⟨.avx .W64 .W256 (.vpsadbw (.avx (.ymm .mm1)) (.avx (.ymm .mm1)) (.avx (.ymm .mm6))), 4, 0⟩),
  -- vperm2i128 ymm2, ymm1, ymm1, 0x1
  (0x0b0, ⟨.avx .W64 .W256 (.vperm2i128 (.avx (.ymm .mm2)) (.avx (.ymm .mm1)) (.avx (.ymm .mm1)) (.int64 1)), 6, 0⟩),
  -- vpaddq xmm1, xmm1, xmm2
  (0x0b6, ⟨.avx .W64 .W128 (.vpadd .W64 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm2))), 4, 0⟩),
  -- vpunpckhqdq xmm2, xmm1, xmm1
  (0x0ba, ⟨.avx .W64 .W128 (.vpunpckh .W64 (.avx (.xmm .mm2)) (.avx (.xmm .mm1)) (.avx (.xmm .mm1))), 4, 0⟩),
  -- vpaddq xmm1, xmm1, xmm2
  (0x0be, ⟨.avx .W64 .W128 (.vpadd .W64 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm2))), 4, 0⟩),
  -- vmovq rdx, xmm1
  (0x0c2, ⟨.avx .W64 .W128 (.vmovOut .W64 (.reg (.low .rdx .W64)) (.xmm .mm1)), 5, 0⟩),
  -- add rax, rdx
  (0x0c7, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- test rcx, rcx
  (0x0ca, ⟨.regular .W64 .W64 (.test (.reg (.low .rcx .W64)) (.regOrMem (.reg (.low .rcx .W64)))), 3, 0⟩),
  -- jne 0x06d
  (0x0cd, ⟨.regular .W64 .W64 (.jcc .nz "target"), 2, -98⟩),
  -- test sil, 0x40
  (0x0cf, ⟨.regular .W64 .W8 (.test (.reg (.low .rsi .W8)) (.imm (.int64 64))), 4, 0⟩),
  -- je 0x0f9
  (0x0d3, ⟨.regular .W64 .W64 (.jcc .z "target"), 2, 36⟩),
  -- vpcmpeqb ymm1, ymm0, [rdi]
  (0x0d5, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm1)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vpcmpeqb ymm2, ymm0, [rdi+0x20]
  (0x0d9, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm0)) (.mem (ptr .rdi 32))), 5, 0⟩),
  -- vpmovmskb ecx, ymm1
  (0x0de, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rcx .W32) (.ymm .mm1)), 4, 0⟩),
  -- vpmovmskb edx, ymm2
  (0x0e2, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rdx .W32) (.ymm .mm2)), 4, 0⟩),
  -- shl rdx, 0x20
  (0x0e6, ⟨.regular .W64 .W64 (.shl (.reg (.low .rdx .W64)) (.imm8 (.int64 32))), 4, 0⟩),
  -- or rdx, rcx
  (0x0ea, ⟨.regular .W64 .W64 (.or (.reg (.low .rdx .W64)) (.regOrMem (.reg (.low .rcx .W64)))), 3, 0⟩),
  -- popcnt rdx, rdx
  (0x0ed, ⟨.regular .W64 .W64 (.popcnt (.low .rdx .W64) (.reg (.low .rdx .W64))), 5, 0⟩),
  -- add rax, rdx
  (0x0f2, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- add rdi, 0x40
  (0x0f5, ⟨.regular .W64 .W64 (.add (.reg (.low .rdi .W64)) (.imm (.int64 64))), 4, 0⟩),
  -- and esi, 0x3f
  (0x0f9, ⟨.regular .W64 .W32 (.and (.reg (.low .rsi .W32)) (.imm (.int64 63))), 3, 0⟩),
  -- je 0x128
  (0x0fc, ⟨.regular .W64 .W64 (.jcc .z "target"), 2, 42⟩),
  -- vpcmpeqb ymm1, ymm0, [rdi+rsi-0x40]
  (0x0fe, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm1)) (.avx (.ymm .mm0)) (.mem (ptr2 .rdi .rsi (-64)))), 6, 0⟩),
  -- vpcmpeqb ymm2, ymm0, [rdi+rsi-0x20]
  (0x104, ⟨.avx .W64 .W256 (.vpcmpeq .W8 (.avx (.ymm .mm2)) (.avx (.ymm .mm0)) (.mem (ptr2 .rdi .rsi (-32)))), 6, 0⟩),
  -- vpmovmskb ecx, ymm1
  (0x10a, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rcx .W32) (.ymm .mm1)), 4, 0⟩),
  -- vpmovmskb edx, ymm2
  (0x10e, ⟨.avx .W64 .W256 (.vpmovmskb (.low .rdx .W32) (.ymm .mm2)), 4, 0⟩),
  -- shl rdx, 0x20
  (0x112, ⟨.regular .W64 .W64 (.shl (.reg (.low .rdx .W64)) (.imm8 (.int64 32))), 4, 0⟩),
  -- or rdx, rcx
  (0x116, ⟨.regular .W64 .W64 (.or (.reg (.low .rdx .W64)) (.regOrMem (.reg (.low .rcx .W64)))), 3, 0⟩),
  -- neg esi
  (0x119, ⟨.regular .W64 .W32 (.neg (.reg (.low .rsi .W32))), 2, 0⟩),
  -- shrx rdx, rdx, rsi
  (0x11b, ⟨.regular .W64 .W64 (.shrx (.low .rdx .W64) (.reg (.low .rdx .W64)) (.low .rsi .W64)), 5, 0⟩),
  -- popcnt rdx, rdx
  (0x120, ⟨.regular .W64 .W64 (.popcnt (.low .rdx .W64) (.reg (.low .rdx .W64))), 5, 0⟩),
  -- add rax, rdx
  (0x125, ⟨.regular .W64 .W64 (.add (.reg (.low .rax .W64)) (.regOrMem (.reg (.low .rdx .W64)))), 3, 0⟩),
  -- vzeroupper
  (0x128, ⟨.avx .W64 .W128 .vzeroupper, 3, 0⟩),
  -- ret
  (0x12b, ⟨.regular .W64 .W64 .ret, 1, 0⟩),
  -- vpbroadcastb xmm0, xmm0
  (0x12c, ⟨.avx .W64 .W128 (.vpbroadcast .W8 (.xmm .mm0) (.xmm .mm0)), 5, 0⟩),
  -- cmp esi, 0x10
  (0x131, ⟨.regular .W64 .W32 (.cmp (.reg (.low .rsi .W32)) (.imm (.int64 16))), 3, 0⟩),
  -- jb 0x157
  (0x134, ⟨.regular .W64 .W64 (.jcc .c "target"), 2, 33⟩),
  -- vpcmpeqb xmm1, xmm0, [rdi]
  (0x136, ⟨.avx .W64 .W128 (.vpcmpeq .W8 (.avx (.xmm .mm1)) (.avx (.xmm .mm0)) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vpcmpeqb xmm2, xmm0, [rdi+rsi-0x10]
  (0x13a, ⟨.avx .W64 .W128 (.vpcmpeq .W8 (.avx (.xmm .mm2)) (.avx (.xmm .mm0)) (.mem (ptr2 .rdi .rsi (-16)))), 6, 0⟩),
  -- vpmovmskb eax, xmm1
  (0x140, ⟨.avx .W64 .W128 (.vpmovmskb (.low .rax .W32) (.xmm .mm1)), 4, 0⟩),
  -- vpmovmskb edx, xmm2
  (0x144, ⟨.avx .W64 .W128 (.vpmovmskb (.low .rdx .W32) (.xmm .mm2)), 4, 0⟩),
  -- sub esi, 0x10
  (0x148, ⟨.regular .W64 .W32 (.sub (.reg (.low .rsi .W32)) (.imm (.int64 16))), 3, 0⟩),
  -- shlx edx, edx, esi
  (0x14b, ⟨.regular .W64 .W32 (.shlx (.low .rdx .W32) (.reg (.low .rdx .W32)) (.low .rsi .W32)), 5, 0⟩),
  -- or eax, edx
  (0x150, ⟨.regular .W64 .W32 (.or (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rdx .W32)))), 2, 0⟩),
  -- popcnt eax, eax
  (0x152, ⟨.regular .W64 .W32 (.popcnt (.low .rax .W32) (.reg (.low .rax .W32))), 4, 0⟩),
  -- ret
  (0x156, ⟨.regular .W64 .W64 .ret, 1, 0⟩),
  -- cmp esi, 0x8
  (0x157, ⟨.regular .W64 .W32 (.cmp (.reg (.low .rsi .W32)) (.imm (.int64 8))), 3, 0⟩),
  -- jb 0x189
  (0x15a, ⟨.regular .W64 .W64 (.jcc .c "target"), 2, 45⟩),
  -- vmovq xmm1, [rdi]
  (0x15c, ⟨.avx .W64 .W128 (.vmovIn .W64 (.xmm .mm1) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vmovq xmm2, [rdi+rsi-0x8]
  (0x160, ⟨.avx .W64 .W128 (.vmovIn .W64 (.xmm .mm2) (.mem (ptr2 .rdi .rsi (-8)))), 6, 0⟩),
  -- vpunpcklqdq xmm1, xmm1, xmm2
  (0x166, ⟨.avx .W64 .W128 (.vpunpckl .W64 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm2))), 4, 0⟩),
  -- vpcmpeqb xmm1, xmm1, xmm0
  (0x16a, ⟨.avx .W64 .W128 (.vpcmpeq .W8 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm0))), 4, 0⟩),
  -- vpmovmskb eax, xmm1
  (0x16e, ⟨.avx .W64 .W128 (.vpmovmskb (.low .rax .W32) (.xmm .mm1)), 4, 0⟩),
  -- mov edx, eax
  (0x172, ⟨.regular .W64 .W32 (.mov (.reg (.low .rdx .W32)) (.regOrMem (.reg (.low .rax .W32)))), 2, 0⟩),
  -- shr edx, 0x8
  (0x174, ⟨.regular .W64 .W32 (.shr (.reg (.low .rdx .W32)) (.imm8 (.int64 8))), 3, 0⟩),
  -- movzx eax, al
  (0x177, ⟨.regular .W64 .W32 (.movzx (.reg (.low .rax .W32)) (.reg (.low .rax .W8))), 3, 0⟩),
  -- sub esi, 0x8
  (0x17a, ⟨.regular .W64 .W32 (.sub (.reg (.low .rsi .W32)) (.imm (.int64 8))), 3, 0⟩),
  -- shlx edx, edx, esi
  (0x17d, ⟨.regular .W64 .W32 (.shlx (.low .rdx .W32) (.reg (.low .rdx .W32)) (.low .rsi .W32)), 5, 0⟩),
  -- or eax, edx
  (0x182, ⟨.regular .W64 .W32 (.or (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rdx .W32)))), 2, 0⟩),
  -- popcnt eax, eax
  (0x184, ⟨.regular .W64 .W32 (.popcnt (.low .rax .W32) (.reg (.low .rax .W32))), 4, 0⟩),
  -- ret
  (0x188, ⟨.regular .W64 .W64 .ret, 1, 0⟩),
  -- cmp esi, 0x4
  (0x189, ⟨.regular .W64 .W32 (.cmp (.reg (.low .rsi .W32)) (.imm (.int64 4))), 3, 0⟩),
  -- jb 0x1be
  (0x18c, ⟨.regular .W64 .W64 (.jcc .c "target"), 2, 48⟩),
  -- vmovd xmm1, [rdi]
  (0x18e, ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm .mm1) (.mem (ptr .rdi 0))), 4, 0⟩),
  -- vmovd xmm2, [rdi+rsi-0x4]
  (0x192, ⟨.avx .W64 .W128 (.vmovIn .W32 (.xmm .mm2) (.mem (ptr2 .rdi .rsi (-4)))), 6, 0⟩),
  -- vpunpckldq xmm1, xmm1, xmm2
  (0x198, ⟨.avx .W64 .W128 (.vpunpckl .W32 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm2))), 4, 0⟩),
  -- vpcmpeqb xmm1, xmm1, xmm0
  (0x19c, ⟨.avx .W64 .W128 (.vpcmpeq .W8 (.avx (.xmm .mm1)) (.avx (.xmm .mm1)) (.avx (.xmm .mm0))), 4, 0⟩),
  -- vpmovmskb eax, xmm1
  (0x1a0, ⟨.avx .W64 .W128 (.vpmovmskb (.low .rax .W32) (.xmm .mm1)), 4, 0⟩),
  -- mov edx, eax
  (0x1a4, ⟨.regular .W64 .W32 (.mov (.reg (.low .rdx .W32)) (.regOrMem (.reg (.low .rax .W32)))), 2, 0⟩),
  -- shr edx, 0x4
  (0x1a6, ⟨.regular .W64 .W32 (.shr (.reg (.low .rdx .W32)) (.imm8 (.int64 4))), 3, 0⟩),
  -- and eax, 0xf
  (0x1a9, ⟨.regular .W64 .W32 (.and (.reg (.low .rax .W32)) (.imm (.int64 15))), 3, 0⟩),
  -- and edx, 0xf
  (0x1ac, ⟨.regular .W64 .W32 (.and (.reg (.low .rdx .W32)) (.imm (.int64 15))), 3, 0⟩),
  -- sub esi, 0x4
  (0x1af, ⟨.regular .W64 .W32 (.sub (.reg (.low .rsi .W32)) (.imm (.int64 4))), 3, 0⟩),
  -- shlx edx, edx, esi
  (0x1b2, ⟨.regular .W64 .W32 (.shlx (.low .rdx .W32) (.reg (.low .rdx .W32)) (.low .rsi .W32)), 5, 0⟩),
  -- or eax, edx
  (0x1b7, ⟨.regular .W64 .W32 (.or (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rdx .W32)))), 2, 0⟩),
  -- popcnt eax, eax
  (0x1b9, ⟨.regular .W64 .W32 (.popcnt (.low .rax .W32) (.reg (.low .rax .W32))), 4, 0⟩),
  -- ret
  (0x1bd, ⟨.regular .W64 .W64 .ret, 1, 0⟩),
  -- xor eax, eax
  (0x1be, ⟨.regular .W64 .W32 (.xor (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rax .W32)))), 2, 0⟩),
  -- test esi, esi
  (0x1c0, ⟨.regular .W64 .W32 (.test (.reg (.low .rsi .W32)) (.regOrMem (.reg (.low .rsi .W32)))), 2, 0⟩),
  -- je 0x1d4
  (0x1c2, ⟨.regular .W64 .W64 (.jcc .z "target"), 2, 16⟩),
  -- xor ecx, ecx
  (0x1c4, ⟨.regular .W64 .W32 (.xor (.reg (.low .rcx .W32)) (.regOrMem (.reg (.low .rcx .W32)))), 2, 0⟩),
  -- cmp [rdi+rsi-0x1], dl
  (0x1c6, ⟨.regular .W64 .W8 (.cmp (.mem (ptr2 .rdi .rsi (-1))) (.regOrMem (.reg (.low .rdx .W8)))), 4, 0⟩),
  -- sete cl
  (0x1ca, ⟨.regular .W64 .W8 (.setcc (.z) (.reg (.low .rcx .W8))), 3, 0⟩),
  -- add eax, ecx
  (0x1cd, ⟨.regular .W64 .W32 (.add (.reg (.low .rax .W32)) (.regOrMem (.reg (.low .rcx .W32)))), 2, 0⟩),
  -- sub esi, 0x1
  (0x1cf, ⟨.regular .W64 .W32 (.sub (.reg (.low .rsi .W32)) (.imm (.int64 1))), 3, 0⟩),
  -- jne 0x1c4
  (0x1d2, ⟨.regular .W64 .W64 (.jcc .nz "target"), 2, -16⟩),
  -- ret
  (0x1d4, ⟨.regular .W64 .W64 .ret, 1, 0⟩)]

/-- The code from its byte `k` on, and whatever `r` says after the end. -/
def codeFrom (k : Nat) (r : Nat → UInt8) (i : Nat) : UInt8 := bytes.getD (k + i) (r i)

/-- Closes a goal `a = b` where the kernel finds by computation that both sides are the
same. -/
elab "kernel_rfl" : tactic => do
  let goal ← Lean.Elab.Tactic.getMainGoal
  let some (α, a, _) := (← goal.getType).eq? | throwError "kernel_rfl: not an equality"
  let u ← Lean.Meta.getLevel α
  goal.assign (Lean.mkApp2 (.const ``Eq.refl [u]) α a)

theorem listing_map :
    listing.map (fun e r => decode (codeFrom e.1 r)) = listing.map (fun e _ => some e.2) := by
  kernel_rfl

/-- The bytes decode to the listing, whatever follows them. -/
theorem decode_listing {k : Nat} {d : Decoded} (h : (k, d) ∈ listing) (r : Nat → UInt8) :
    decode (codeFrom k r) = some d :=
  congrFun (List.map_eq_map_iff.mp listing_map (k, d) h) r

end Count
