import Count.Machine

/-!
The machine code of `count.s`, and the same program for the small machine.
-/

namespace Count

/-- The instruction words, in the order in which they lie in memory. The same
words are in `count.words`. -/
def words : List (BitVec 32) := [
  -- count:
  0x91000008#32,  --   0  add x8, x0, #0
  0xd2800000#32,  --   1  movz x0, #0
  0x4e010c40#32,  --   2  dup v0.16b, w2
  0x9278dc29#32,  --   3  and x9, x1, #-256
  0xb4000ac9#32,  --   4  cbz x9, .Lrest
  0xd287e00b#32,  --   5  movz x11, #16128
  -- .Lblock:
  0xeb0b013f#32,  --   6  subs xzr, x9, x11
  0x9a8b312a#32,  --   7  csel x10, x9, x11, lo
  0xcb0a0129#32,  --   8  sub x9, x9, x10
  0x6f00e401#32,  --   9  movi v1.2d, #0
  0x6f00e402#32,  --  10  movi v2.2d, #0
  0x6f00e403#32,  --  11  movi v3.2d, #0
  0x6f00e404#32,  --  12  movi v4.2d, #0
  0x6f00e405#32,  --  13  movi v5.2d, #0
  0x6f00e406#32,  --  14  movi v6.2d, #0
  0x6f00e407#32,  --  15  movi v7.2d, #0
  0x6f00e410#32,  --  16  movi v16.2d, #0
  0x6f00e411#32,  --  17  movi v17.2d, #0
  0x6f00e412#32,  --  18  movi v18.2d, #0
  0x6f00e413#32,  --  19  movi v19.2d, #0
  0x6f00e414#32,  --  20  movi v20.2d, #0
  0x6f00e415#32,  --  21  movi v21.2d, #0
  0x6f00e416#32,  --  22  movi v22.2d, #0
  0x6f00e417#32,  --  23  movi v23.2d, #0
  0x6f00e418#32,  --  24  movi v24.2d, #0
  -- .Lturn:
  0xad406919#32,  --  25  ldp q25, q26, [x8, #0]
  0xad41711b#32,  --  26  ldp q27, q28, [x8, #32]
  0x6e208f39#32,  --  27  cmeq v25.16b, v25.16b, v0.16b
  0x6e208f5a#32,  --  28  cmeq v26.16b, v26.16b, v0.16b
  0x6e208f7b#32,  --  29  cmeq v27.16b, v27.16b, v0.16b
  0x6e208f9c#32,  --  30  cmeq v28.16b, v28.16b, v0.16b
  0x6e398421#32,  --  31  sub v1.16b, v1.16b, v25.16b
  0x6e3a8442#32,  --  32  sub v2.16b, v2.16b, v26.16b
  0x6e3b8463#32,  --  33  sub v3.16b, v3.16b, v27.16b
  0x6e3c8484#32,  --  34  sub v4.16b, v4.16b, v28.16b
  0xad426919#32,  --  35  ldp q25, q26, [x8, #64]
  0xad43711b#32,  --  36  ldp q27, q28, [x8, #96]
  0x6e208f39#32,  --  37  cmeq v25.16b, v25.16b, v0.16b
  0x6e208f5a#32,  --  38  cmeq v26.16b, v26.16b, v0.16b
  0x6e208f7b#32,  --  39  cmeq v27.16b, v27.16b, v0.16b
  0x6e208f9c#32,  --  40  cmeq v28.16b, v28.16b, v0.16b
  0x6e3984a5#32,  --  41  sub v5.16b, v5.16b, v25.16b
  0x6e3a84c6#32,  --  42  sub v6.16b, v6.16b, v26.16b
  0x6e3b84e7#32,  --  43  sub v7.16b, v7.16b, v27.16b
  0x6e3c8610#32,  --  44  sub v16.16b, v16.16b, v28.16b
  0xad446919#32,  --  45  ldp q25, q26, [x8, #128]
  0xad45711b#32,  --  46  ldp q27, q28, [x8, #160]
  0x6e208f39#32,  --  47  cmeq v25.16b, v25.16b, v0.16b
  0x6e208f5a#32,  --  48  cmeq v26.16b, v26.16b, v0.16b
  0x6e208f7b#32,  --  49  cmeq v27.16b, v27.16b, v0.16b
  0x6e208f9c#32,  --  50  cmeq v28.16b, v28.16b, v0.16b
  0x6e398631#32,  --  51  sub v17.16b, v17.16b, v25.16b
  0x6e3a8652#32,  --  52  sub v18.16b, v18.16b, v26.16b
  0x6e3b8673#32,  --  53  sub v19.16b, v19.16b, v27.16b
  0x6e3c8694#32,  --  54  sub v20.16b, v20.16b, v28.16b
  0xad466919#32,  --  55  ldp q25, q26, [x8, #192]
  0xad47711b#32,  --  56  ldp q27, q28, [x8, #224]
  0x6e208f39#32,  --  57  cmeq v25.16b, v25.16b, v0.16b
  0x6e208f5a#32,  --  58  cmeq v26.16b, v26.16b, v0.16b
  0x6e208f7b#32,  --  59  cmeq v27.16b, v27.16b, v0.16b
  0x6e208f9c#32,  --  60  cmeq v28.16b, v28.16b, v0.16b
  0x6e3986b5#32,  --  61  sub v21.16b, v21.16b, v25.16b
  0x6e3a86d6#32,  --  62  sub v22.16b, v22.16b, v26.16b
  0x6e3b86f7#32,  --  63  sub v23.16b, v23.16b, v27.16b
  0x6e3c8718#32,  --  64  sub v24.16b, v24.16b, v28.16b
  0x91040108#32,  --  65  add x8, x8, #256
  0xd104014a#32,  --  66  sub x10, x10, #256
  0xb5fffaca#32,  --  67  cbnz x10, .Lturn
  0x4e228421#32,  --  68  add v1.16b, v1.16b, v2.16b
  0x4e248463#32,  --  69  add v3.16b, v3.16b, v4.16b
  0x4e2684a5#32,  --  70  add v5.16b, v5.16b, v6.16b
  0x4e3084e7#32,  --  71  add v7.16b, v7.16b, v16.16b
  0x4e328631#32,  --  72  add v17.16b, v17.16b, v18.16b
  0x4e348673#32,  --  73  add v19.16b, v19.16b, v20.16b
  0x4e3686b5#32,  --  74  add v21.16b, v21.16b, v22.16b
  0x4e3886f7#32,  --  75  add v23.16b, v23.16b, v24.16b
  0x4e238421#32,  --  76  add v1.16b, v1.16b, v3.16b
  0x4e2784a5#32,  --  77  add v5.16b, v5.16b, v7.16b
  0x4e338631#32,  --  78  add v17.16b, v17.16b, v19.16b
  0x4e3786b5#32,  --  79  add v21.16b, v21.16b, v23.16b
  0x6e303821#32,  --  80  uaddlv h1, v1.16b
  0x6e3038a5#32,  --  81  uaddlv h5, v5.16b
  0x6e303a31#32,  --  82  uaddlv h17, v17.16b
  0x6e303ab5#32,  --  83  uaddlv h21, v21.16b
  0x4ee58421#32,  --  84  add v1.2d, v1.2d, v5.2d
  0x4ef58631#32,  --  85  add v17.2d, v17.2d, v21.2d
  0x4ef18421#32,  --  86  add v1.2d, v1.2d, v17.2d
  0x9e66002a#32,  --  87  fmov x10, d1
  0x8b0a0000#32,  --  88  add x0, x0, x10
  0xb5fff5a9#32,  --  89  cbnz x9, .Lblock
  -- .Lrest:
  0x92401c21#32,  --  90  and x1, x1, #255
  0xb4000541#32,  --  91  cbz x1, .Ldone
  0x6f00e401#32,  --  92  movi v1.2d, #0
  0x927a0429#32,  --  93  and x9, x1, #192
  0xb40001c9#32,  --  94  cbz x9, .Lunder64
  -- .Lsixtyfour:
  0xad406919#32,  --  95  ldp q25, q26, [x8, #0]
  0xad41711b#32,  --  96  ldp q27, q28, [x8, #32]
  0x6e208f39#32,  --  97  cmeq v25.16b, v25.16b, v0.16b
  0x6e208f5a#32,  --  98  cmeq v26.16b, v26.16b, v0.16b
  0x6e208f7b#32,  --  99  cmeq v27.16b, v27.16b, v0.16b
  0x6e208f9c#32,  -- 100  cmeq v28.16b, v28.16b, v0.16b
  0x4e3a8739#32,  -- 101  add v25.16b, v25.16b, v26.16b
  0x4e3c877b#32,  -- 102  add v27.16b, v27.16b, v28.16b
  0x4e3b8739#32,  -- 103  add v25.16b, v25.16b, v27.16b
  0x6e398421#32,  -- 104  sub v1.16b, v1.16b, v25.16b
  0x91010108#32,  -- 105  add x8, x8, #64
  0xd1010129#32,  -- 106  sub x9, x9, #64
  0xb5fffe89#32,  -- 107  cbnz x9, .Lsixtyfour
  -- .Lunder64:
  0x92401421#32,  -- 108  and x1, x1, #63
  0xb40001a1#32,  -- 109  cbz x1, .Lsum
  0x927c0429#32,  -- 110  and x9, x1, #48
  0xb40000c9#32,  -- 111  cbz x9, .Lunder16
  -- .Lsixteen:
  0x3cc10519#32,  -- 112  ldr q25, [x8], #16
  0x6e208f39#32,  -- 113  cmeq v25.16b, v25.16b, v0.16b
  0x6e398421#32,  -- 114  sub v1.16b, v1.16b, v25.16b
  0xd1004129#32,  -- 115  sub x9, x9, #16
  0xb5ffff89#32,  -- 116  cbnz x9, .Lsixteen
  -- .Lunder16:
  0x927d0029#32,  -- 117  and x9, x1, #8
  0xb4000089#32,  -- 118  cbz x9, .Lsum
  0xfc408519#32,  -- 119  ldr d25, [x8], #8
  0x2e208f39#32,  -- 120  cmeq v25.8b, v25.8b, v0.8b
  0x6e398421#32,  -- 121  sub v1.16b, v1.16b, v25.16b
  -- .Lsum:
  0x6e303821#32,  -- 122  uaddlv h1, v1.16b
  0x9e66002a#32,  -- 123  fmov x10, d1
  0x8b0a0000#32,  -- 124  add x0, x0, x10
  0x92400821#32,  -- 125  and x1, x1, #7
  0xb40000e1#32,  -- 126  cbz x1, .Ldone
  0x92401c42#32,  -- 127  and x2, x2, #255
  -- .Lbyte:
  0x3840150a#32,  -- 128  ldrb w10, [x8], #1
  0x6b02015f#32,  -- 129  subs wzr, w10, w2
  0x9a801400#32,  -- 130  csinc x0, x0, x0, ne
  0xd1000421#32,  -- 131  sub x1, x1, #1
  0xb5ffff81#32,  -- 132  cbnz x1, .Lbyte
  -- .Ldone:
  0xd65f03c0#32]  -- 133  ret

/-- The same program for the small machine, but for the last word, `ret`. -/
def code : List I := [
  -- count:
  .addi 8 0 0,  -- 0
  .movz 0 0,  -- 1
  .dup 0 2,  -- 2
  .andi 9 1 1#1 56#6 55#6,  -- 3
  .cbz 9 90,  -- 4
  .movz 11 16128,  -- 5
  -- .Lblock:
  .cmp 9 11,  -- 6
  .cselLo 10 9 11,  -- 7
  .sub 9 9 10,  -- 8
  .movi0 1,  -- 9
  .movi0 2,  -- 10
  .movi0 3,  -- 11
  .movi0 4,  -- 12
  .movi0 5,  -- 13
  .movi0 6,  -- 14
  .movi0 7,  -- 15
  .movi0 16,  -- 16
  .movi0 17,  -- 17
  .movi0 18,  -- 18
  .movi0 19,  -- 19
  .movi0 20,  -- 20
  .movi0 21,  -- 21
  .movi0 22,  -- 22
  .movi0 23,  -- 23
  .movi0 24,  -- 24
  -- .Lturn:
  .ldp 25 26 8 0,  -- 25
  .ldp 27 28 8 2,  -- 26
  .cmeq 25 25 0,  -- 27
  .cmeq 26 26 0,  -- 28
  .cmeq 27 27 0,  -- 29
  .cmeq 28 28 0,  -- 30
  .vsub 1 1 25,  -- 31
  .vsub 2 2 26,  -- 32
  .vsub 3 3 27,  -- 33
  .vsub 4 4 28,  -- 34
  .ldp 25 26 8 4,  -- 35
  .ldp 27 28 8 6,  -- 36
  .cmeq 25 25 0,  -- 37
  .cmeq 26 26 0,  -- 38
  .cmeq 27 27 0,  -- 39
  .cmeq 28 28 0,  -- 40
  .vsub 5 5 25,  -- 41
  .vsub 6 6 26,  -- 42
  .vsub 7 7 27,  -- 43
  .vsub 16 16 28,  -- 44
  .ldp 25 26 8 8,  -- 45
  .ldp 27 28 8 10,  -- 46
  .cmeq 25 25 0,  -- 47
  .cmeq 26 26 0,  -- 48
  .cmeq 27 27 0,  -- 49
  .cmeq 28 28 0,  -- 50
  .vsub 17 17 25,  -- 51
  .vsub 18 18 26,  -- 52
  .vsub 19 19 27,  -- 53
  .vsub 20 20 28,  -- 54
  .ldp 25 26 8 12,  -- 55
  .ldp 27 28 8 14,  -- 56
  .cmeq 25 25 0,  -- 57
  .cmeq 26 26 0,  -- 58
  .cmeq 27 27 0,  -- 59
  .cmeq 28 28 0,  -- 60
  .vsub 21 21 25,  -- 61
  .vsub 22 22 26,  -- 62
  .vsub 23 23 27,  -- 63
  .vsub 24 24 28,  -- 64
  .addi 8 8 256,  -- 65
  .subi 10 10 256,  -- 66
  .cbnz 10 25,  -- 67
  .vadd 1 1 2,  -- 68
  .vadd 3 3 4,  -- 69
  .vadd 5 5 6,  -- 70
  .vadd 7 7 16,  -- 71
  .vadd 17 17 18,  -- 72
  .vadd 19 19 20,  -- 73
  .vadd 21 21 22,  -- 74
  .vadd 23 23 24,  -- 75
  .vadd 1 1 3,  -- 76
  .vadd 5 5 7,  -- 77
  .vadd 17 17 19,  -- 78
  .vadd 21 21 23,  -- 79
  .uaddlv 1 1,  -- 80
  .uaddlv 5 5,  -- 81
  .uaddlv 17 17,  -- 82
  .uaddlv 21 21,  -- 83
  .vadd2 1 1 5,  -- 84
  .vadd2 17 17 21,  -- 85
  .vadd2 1 1 17,  -- 86
  .fmov 10 1,  -- 87
  .add 0 0 10,  -- 88
  .cbnz 9 6,  -- 89
  -- .Lrest:
  .andi 1 1 1#1 0#6 7#6,  -- 90
  .cbz 1 133,  -- 91
  .movi0 1,  -- 92
  .andi 9 1 1#1 58#6 1#6,  -- 93
  .cbz 9 108,  -- 94
  -- .Lsixtyfour:
  .ldp 25 26 8 0,  -- 95
  .ldp 27 28 8 2,  -- 96
  .cmeq 25 25 0,  -- 97
  .cmeq 26 26 0,  -- 98
  .cmeq 27 27 0,  -- 99
  .cmeq 28 28 0,  -- 100
  .vadd 25 25 26,  -- 101
  .vadd 27 27 28,  -- 102
  .vadd 25 25 27,  -- 103
  .vsub 1 1 25,  -- 104
  .addi 8 8 64,  -- 105
  .subi 9 9 64,  -- 106
  .cbnz 9 95,  -- 107
  -- .Lunder64:
  .andi 1 1 1#1 0#6 5#6,  -- 108
  .cbz 1 122,  -- 109
  .andi 9 1 1#1 60#6 1#6,  -- 110
  .cbz 9 117,  -- 111
  -- .Lsixteen:
  .ldrQ 25 8 16,  -- 112
  .cmeq 25 25 0,  -- 113
  .vsub 1 1 25,  -- 114
  .subi 9 9 16,  -- 115
  .cbnz 9 112,  -- 116
  -- .Lunder16:
  .andi 9 1 1#1 61#6 0#6,  -- 117
  .cbz 9 122,  -- 118
  .ldrD 25 8 8,  -- 119
  .cmeq8 25 25 0,  -- 120
  .vsub 1 1 25,  -- 121
  -- .Lsum:
  .uaddlv 1 1,  -- 122
  .fmov 10 1,  -- 123
  .add 0 0 10,  -- 124
  .andi 1 1 1#1 0#6 2#6,  -- 125
  .cbz 1 133,  -- 126
  .andi 2 2 1#1 0#6 7#6,  -- 127
  -- .Lbyte:
  .ldrB 10 8 1,  -- 128
  .cmpw 10 2,  -- 129
  .csincNe 0 0 0,  -- 130
  .subi 1 1 1,  -- 131
  .cbnz 1 128]  -- 132

/-- The model decodes each word to the instruction in `code`. -/
theorem decoded :
    words.map decode_raw_inst = code.mapIdx (fun i x => some (arm i x)) ++
      [some (.BR (.Uncond_branch_reg
        { opc := 0b0010#4, op2 := 0b11111#5, op3 := 0b000000#6, Rn := 30#5, op4 := 0b00000#5 }))] := by
  decide +kernel

theorem code_ok : ∀ p ∈ code.mapIdx ok, p = true := by decide +kernel

end Count
