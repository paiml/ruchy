//! What `cases.ruchy` gives, for the test of the writer.

use trueno_gpu::ptx::{PtxArithmetic, PtxComparison, PtxControl, PtxKernel, PtxReg, PtxType};

pub fn whole() -> PtxKernel {
    // ruchy replace cases.ruchy:whole ptx
    PtxKernel::new("whole")
        .param(PtxType::U32, "x0")
        .param(PtxType::U32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u32("x0");
            let p_x1 = k.load_param_u32("x1");
            let v1 = k.mov_u32_imm(1);
            let v2 = k.add_u32_reg(i, v1);
            let v3 = k.setp_lt_u32(v2, i);
            k.branch_if(v3, "fault");
            let v4 = k.mov_u32_imm(0);
            let v5 = k.mov_u32_imm(1);
            let v6 = k.setp_eq_u32(v2, v4);
            let v7 = k.selp_u32(v6, v5, v2);
            let v8 = k.mov_u32_imm(4294967295);
            let v9 = k.div_u32_reg(v8, v7);
            let v10 = k.setp_gt_u32(p_x1, v9);
            k.branch_if(v10, "fault");
            let v11 = k.mul_u32_reg(p_x1, v2);
            let v12 = k.add_u32_reg(p_x0, v11);
            let v13 = k.setp_lt_u32(v12, p_x0);
            k.branch_if(v13, "fault");
            let v14 = k.setp_lt_u32(v12, i);
            k.branch_if(v14, "fault");
            let v15 = k.sub_u32_reg(v12, i);
            let v16 = k.mov_u32_imm(1);
            let v17 = k.add_u32_reg(p_x1, v16);
            let v18 = k.setp_lt_u32(v17, p_x1);
            k.branch_if(v18, "fault");
            let v19 = k.mov_u32_imm(0);
            let v20 = k.setp_eq_u32(v17, v19);
            k.branch_if(v20, "fault");
            let v21 = k.div_u32_reg(v15, v17);
            let v22 = k.mov_u32_imm(1);
            let v23 = k.add_u32_reg(p_x0, v22);
            let v24 = k.setp_lt_u32(v23, p_x0);
            k.branch_if(v24, "fault");
            let v25 = k.mov_u32_imm(0);
            let v26 = k.setp_eq_u32(v23, v25);
            k.branch_if(v26, "fault");
            let v27 = k.rem_u32_reg(v12, v23);
            let v28 = k.add_u32_reg(v21, v27);
            let v29 = k.setp_lt_u32(v28, v21);
            k.branch_if(v29, "fault");
            let v30 = k.setp_lt_u32(v28, p_x0);
            let v31 = k.mov_u32_imm(1);
            let v32 = k.mov_u32_imm(0);
            let v33 = k.selp_u32(v30, v31, v32);
            let v34 = k.mov_reg(v33, PtxType::U32);
            let v35 = k.setp_ge_u32_imm(v34, 1);
            k.branch_if_not(v35, "else1");
            let v36 = k.mov_u32_imm(3);
            let v37 = k.setp_gt_u32(p_x1, v36);
            let v38 = k.mov_u32_imm(1);
            let v39 = k.mov_u32_imm(0);
            let v40 = k.selp_u32(v37, v38, v39);
            k.mov_u32_reg(v34, v40);
            k.label("else1");
            let v41 = k.setp_ge_u32_imm(v34, 1);
            k.branch_if_not(v41, "else2");
            let v42 = k.mov_f32_imm(0.5);
            let v43 = k.mov_reg(v42, PtxType::F32);
            k.branch("end2");
            k.label("else2");
            let v44 = k.setp_eq_u32(v28, p_x1);
            let v45 = k.mov_u32_imm(1);
            let v46 = k.mov_u32_imm(0);
            let v47 = k.selp_u32(v44, v45, v46);
            let v48 = k.mov_reg(v47, PtxType::U32);
            let v49 = k.setp_ge_u32_imm(v48, 1);
            k.branch_if_not(v49, "else3");
            k.branch("end3");
            k.label("else3");
            let v50 = k.mov_u32_imm(7);
            let v51 = k.setp_ne_u32(v28, v50);
            let v52 = k.mov_u32_imm(1);
            let v53 = k.mov_u32_imm(0);
            let v54 = k.selp_u32(v51, v52, v53);
            k.mov_u32_reg(v48, v54);
            k.label("end3");
            let v55 = k.setp_ge_u32_imm(v48, 1);
            k.branch_if_not(v55, "else4");
            let v56 = k.mov_f32_imm(1.5);
            let v57 = k.mov_reg(v56, PtxType::F32);
            k.branch("end4");
            k.label("else4");
            let v58 = k.mov_f32_imm(2.5);
            k.mov_f32_reg(v57, v58);
            k.label("end4");
            k.mov_f32_reg(v43, v57);
            k.label("end2");
            let v59 = k.load_param_u64("out");
            let v60 = k.mul_wide_u32(i, 4);
            let v61 = k.add_u64(v59, v60);
            k.st_global_f32(v61, v43);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn divide() -> PtxKernel {
    // ruchy replace cases.ruchy:divide ptx
    PtxKernel::new("divide")
        .param(PtxType::U32, "x0")
        .param(PtxType::U32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u32("x0");
            let p_x1 = k.load_param_u32("x1");
            let v1 = k.mov_u32_imm(0);
            let v2 = k.setp_eq_u32(p_x1, v1);
            k.branch_if(v2, "fault");
            let v3 = k.div_u32_reg(p_x0, p_x1);
            let v4 = k.mov_u32_imm(0);
            let v5 = k.setp_eq_u32(p_x1, v4);
            k.branch_if(v5, "fault");
            let v6 = k.rem_u32_reg(p_x0, p_x1);
            let v7 = k.add_u32_reg(v3, v6);
            let v8 = k.setp_lt_u32(v7, v3);
            k.branch_if(v8, "fault");
            let v9 = k.setp_ge_u32(v7, i);
            k.branch_if_not(v9, "else1");
            let v10 = k.mov_f32_imm(1.0);
            let v11 = k.mov_reg(v10, PtxType::F32);
            k.branch("end1");
            k.label("else1");
            let v12 = k.mov_u32_imm(858993459);
            let v13 = k.setp_gt_u32(p_x0, v12);
            k.branch_if(v13, "fault");
            let v14 = k.mul_u32(p_x0, 5);
            let v15 = k.mov_u32_imm(0);
            let v16 = k.mov_u32_imm(0);
            let v17 = k.mov_u32_imm(1);
            let v18 = k.setp_eq_u32(v15, v16);
            let v19 = k.selp_u32(v18, v17, v15);
            let v20 = k.mov_u32_imm(4294967295);
            let v21 = k.div_u32_reg(v20, v19);
            let v22 = k.setp_gt_u32(p_x1, v21);
            k.branch_if(v22, "fault");
            let v23 = k.mul_u32_reg(p_x1, v15);
            let v24 = k.mov_u32_imm(9);
            let v25 = k.add_u32_reg(v23, v24);
            let v26 = k.setp_lt_u32(v25, v23);
            k.branch_if(v26, "fault");
            let v27 = k.setp_le_u32(v14, v25);
            k.branch_if_not(v27, "else2");
            let v28 = k.mov_f32_imm(2.0);
            let v29 = k.mov_reg(v28, PtxType::F32);
            k.branch("end2");
            k.label("else2");
            let v30 = k.mov_f32_imm(3.0);
            k.mov_f32_reg(v29, v30);
            k.label("end2");
            k.mov_f32_reg(v11, v29);
            k.label("end1");
            let v31 = k.load_param_u64("out");
            let v32 = k.mul_wide_u32(i, 4);
            let v33 = k.add_u64(v31, v32);
            k.st_global_f32(v33, v11);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn floats() -> PtxKernel {
    // ruchy replace cases.ruchy:floats ptx
    PtxKernel::new("floats")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::U64, "x1")
        .param(PtxType::U32, "x1_len")
        .param(PtxType::F32, "x2")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_u64("x1");
            let p_x1_len = k.load_param_u32("x1_len");
            let p_x2 = k.load_param_f32("x2");
            let v1 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v1, "fault");
            let v2 = k.mul_wide_u32(i, 4);
            let v3 = k.add_u64(p_x0, v2);
            let v4 = k.ld_global_f32(v3);
            let v5 = k.mov_f32_imm(-0.0);
            let v6 = k.fma_f32(v4, p_x2, v5);
            let v7 = k.setp_ge_u32(i, p_x1_len);
            k.branch_if(v7, "fault");
            let v8 = k.mul_wide_u32(i, 4);
            let v9 = k.add_u64(p_x1, v8);
            let v10 = k.ld_global_f32(v9);
            let v11 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v11, "fault");
            let v12 = k.mul_wide_u32(i, 4);
            let v13 = k.add_u64(p_x0, v12);
            let v14 = k.ld_global_f32(v13);
            let v15 = k.div_f32(v10, v14);
            let v16 = k.mov_f32_imm(1.0);
            let v17 = k.fma_f32(v6, v16, v15);
            let v18 = k.setp_ge_u32(i, p_x1_len);
            k.branch_if(v18, "fault");
            let v19 = k.mul_wide_u32(i, 4);
            let v20 = k.add_u64(p_x1, v19);
            let v21 = k.ld_global_f32(v20);
            let v22 = k.mov_f32_imm(-1.0);
            let v23 = k.fma_f32(v21, v22, v17);
            let v24 = k.abs_f32(v23);
            let v25 = k.sqrt_f32(v24);
            let v26 = k.setp_eq_f32(v17, v25);
            let v27 = k.setp_lt_f32(v17, v25);
            let v28 = k.or_pred(v26, v27);
            k.branch_if_not(v28, "else1");
            let v29 = k.fma_f32(v17, v25, p_x2);
            let v30 = k.mov_reg(v29, PtxType::F32);
            k.branch("end1");
            k.label("else1");
            let v31 = k.setp_ge_u32(i, p_x1_len);
            k.branch_if(v31, "fault");
            let v32 = k.mul_wide_u32(i, 4);
            let v33 = k.add_u64(p_x1, v32);
            let v34 = k.ld_global_f32(v33);
            let v35 = k.setp_eq_f32(v17, v34);
            let v36 = k.setp_gt_f32(v17, v34);
            let v37 = k.or_pred(v35, v36);
            k.branch_if_not(v37, "else2");
            let v38 = k.neg_f32(v25);
            let v39 = k.mov_reg(v38, PtxType::F32);
            k.branch("end2");
            k.label("else2");
            let v40 = k.setp_eq_f32(v25, p_x2);
            let v41 = k.mov_u32_imm(1);
            let v42 = k.mov_u32_imm(0);
            let v43 = k.selp_u32(v40, v41, v42);
            let v44 = k.mov_reg(v43, PtxType::U32);
            let v45 = k.setp_ge_u32_imm(v44, 1);
            k.branch_if_not(v45, "else3");
            k.branch("end3");
            k.label("else3");
            let v46 = k.setp_lt_f32(v17, p_x2);
            let v47 = k.mov_u32_imm(1);
            let v48 = k.mov_u32_imm(0);
            let v49 = k.selp_u32(v46, v48, v47);
            let v50 = k.setp_ge_u32_imm(v49, 1);
            let v51 = k.mov_u32_imm(1);
            let v52 = k.mov_u32_imm(0);
            let v53 = k.selp_u32(v50, v51, v52);
            k.mov_u32_reg(v44, v53);
            k.label("end3");
            let v54 = k.setp_ge_u32_imm(v44, 1);
            k.branch_if_not(v54, "else4");
            let v55 = k.mov_reg(v17, PtxType::F32);
            k.branch("end4");
            k.label("else4");
            let v56 = k.mov_f32_imm(1e-45);
            k.mov_f32_reg(v55, v56);
            k.label("end4");
            k.mov_f32_reg(v39, v55);
            k.label("end2");
            k.mov_f32_reg(v30, v39);
            k.label("end1");
            let v57 = k.load_param_u64("out");
            let v58 = k.mul_wide_u32(i, 4);
            let v59 = k.add_u64(v57, v58);
            k.st_global_f32(v59, v30);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn largest() -> PtxKernel {
    // ruchy replace cases.ruchy:largest ptx
    PtxKernel::new("largest")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::F32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_f32("x1");
            let v1 = k.mov_reg(p_x1, PtxType::F32);
            let v2 = k.mov_reg(i, PtxType::U32);
            let v3 = k.setp_lt_u32(v2, p_x0_len);
            k.branch_if_not(v3, "checked1");
            let v4 = k.mov_u32_imm(1);
            let v5 = k.sub_u32_reg(p_x0_len, v2);
            let v6 = k.sub_u32_reg(v5, v4);
            let v7 = k.add_u32_reg(v2, v6);
            let v8 = k.setp_ge_u32(v7, p_x0_len);
            k.branch_if(v8, "fault");
            k.label("checked1");
            k.label("loop1");
            let v9 = k.setp_lt_u32(v2, p_x0_len);
            k.branch_if_not(v9, "end1");
            let v10 = k.mul_wide_u32(v2, 4);
            let v11 = k.add_u64(p_x0, v10);
            let v12 = k.ld_global_f32(v11);
            let v13 = k.setp_gt_f32(v12, v1);
            k.branch_if_not(v13, "else2");
            let v14 = k.mul_wide_u32(v2, 4);
            let v15 = k.add_u64(p_x0, v14);
            let v16 = k.ld_global_f32(v15);
            k.mov_f32_reg(v1, v16);
            k.label("else2");
            let v17 = k.mul_wide_u32(v2, 4);
            let v18 = k.add_u64(p_x0, v17);
            let v19 = k.ld_global_f32(v18);
            let v20 = k.setp_eq_f32(v19, p_x1);
            let v21 = k.setp_lt_f32(v19, p_x1);
            let v22 = k.or_pred(v20, v21);
            k.branch_if_not(v22, "else3");
            let v23 = k.mov_f32_imm(-1.0);
            let v24 = k.fma_f32(p_x1, v23, v1);
            k.mov_f32_reg(v1, v24);
            k.label("else3");
            k.add_u32_inplace(v2, 1);
            k.branch("loop1");
            k.label("end1");
            let v25 = k.mov_reg(v1, PtxType::F32);
            let v26 = k.load_param_u64("out");
            let v27 = k.mul_wide_u32(i, 4);
            let v28 = k.add_u64(v26, v27);
            k.st_global_f32(v28, v25);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn summed() -> PtxKernel {
    // ruchy replace cases.ruchy:summed ptx
    PtxKernel::new("summed")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::F32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_f32("x1");
            let v1 = k.mov_reg(p_x1, PtxType::F32);
            let v2 = k.mov_reg(i, PtxType::U32);
            let v3 = k.setp_lt_u32(v2, p_x0_len);
            k.branch_if_not(v3, "checked1");
            let v4 = k.mov_u32_imm(1);
            let v5 = k.sub_u32_reg(p_x0_len, v2);
            let v6 = k.sub_u32_reg(v5, v4);
            let v7 = k.add_u32_reg(v2, v6);
            let v8 = k.setp_ge_u32(v7, p_x0_len);
            k.branch_if(v8, "fault");
            k.label("checked1");
            let v9 = k.mov_u32_imm(7);
            let v10 = k.setp_le_u32(p_x0_len, v9);
            k.branch_if(v10, "loop1");
            let v11 = k.sub_u32_reg(p_x0_len, v9);
            k.label("wide1");
            let v12 = k.setp_lt_u32(v2, v11);
            k.branch_if_not(v12, "loop1");
            let v13 = k.mul_wide_u32(v2, 4);
            let v14 = k.add_u64(p_x0, v13);
            let v15 = k.ld_global_f32(v14);
            let v16 = k.mov_f32_imm(1.0);
            let v17 = k.fma_f32(v1, v16, v15);
            k.mov_f32_reg(v1, v17);
            k.add_u32_inplace(v2, 1);
            let v18 = k.mul_wide_u32(v2, 4);
            let v19 = k.add_u64(p_x0, v18);
            let v20 = k.ld_global_f32(v19);
            let v21 = k.mov_f32_imm(1.0);
            let v22 = k.fma_f32(v1, v21, v20);
            k.mov_f32_reg(v1, v22);
            k.add_u32_inplace(v2, 1);
            let v23 = k.mul_wide_u32(v2, 4);
            let v24 = k.add_u64(p_x0, v23);
            let v25 = k.ld_global_f32(v24);
            let v26 = k.mov_f32_imm(1.0);
            let v27 = k.fma_f32(v1, v26, v25);
            k.mov_f32_reg(v1, v27);
            k.add_u32_inplace(v2, 1);
            let v28 = k.mul_wide_u32(v2, 4);
            let v29 = k.add_u64(p_x0, v28);
            let v30 = k.ld_global_f32(v29);
            let v31 = k.mov_f32_imm(1.0);
            let v32 = k.fma_f32(v1, v31, v30);
            k.mov_f32_reg(v1, v32);
            k.add_u32_inplace(v2, 1);
            let v33 = k.mul_wide_u32(v2, 4);
            let v34 = k.add_u64(p_x0, v33);
            let v35 = k.ld_global_f32(v34);
            let v36 = k.mov_f32_imm(1.0);
            let v37 = k.fma_f32(v1, v36, v35);
            k.mov_f32_reg(v1, v37);
            k.add_u32_inplace(v2, 1);
            let v38 = k.mul_wide_u32(v2, 4);
            let v39 = k.add_u64(p_x0, v38);
            let v40 = k.ld_global_f32(v39);
            let v41 = k.mov_f32_imm(1.0);
            let v42 = k.fma_f32(v1, v41, v40);
            k.mov_f32_reg(v1, v42);
            k.add_u32_inplace(v2, 1);
            let v43 = k.mul_wide_u32(v2, 4);
            let v44 = k.add_u64(p_x0, v43);
            let v45 = k.ld_global_f32(v44);
            let v46 = k.mov_f32_imm(1.0);
            let v47 = k.fma_f32(v1, v46, v45);
            k.mov_f32_reg(v1, v47);
            k.add_u32_inplace(v2, 1);
            let v48 = k.mul_wide_u32(v2, 4);
            let v49 = k.add_u64(p_x0, v48);
            let v50 = k.ld_global_f32(v49);
            let v51 = k.mov_f32_imm(1.0);
            let v52 = k.fma_f32(v1, v51, v50);
            k.mov_f32_reg(v1, v52);
            k.add_u32_inplace(v2, 1);
            k.branch("wide1");
            k.label("loop1");
            let v53 = k.setp_lt_u32(v2, p_x0_len);
            k.branch_if_not(v53, "end1");
            let v54 = k.mul_wide_u32(v2, 4);
            let v55 = k.add_u64(p_x0, v54);
            let v56 = k.ld_global_f32(v55);
            let v57 = k.mov_f32_imm(1.0);
            let v58 = k.fma_f32(v1, v57, v56);
            k.mov_f32_reg(v1, v58);
            k.add_u32_inplace(v2, 1);
            k.branch("loop1");
            k.label("end1");
            let v59 = k.mov_reg(v1, PtxType::F32);
            let v60 = k.load_param_u64("out");
            let v61 = k.mul_wide_u32(i, 4);
            let v62 = k.add_u64(v60, v61);
            k.st_global_f32(v62, v59);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn matched() -> PtxKernel {
    // ruchy replace cases.ruchy:matched ptx
    PtxKernel::new("matched")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::U32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_u32("x1");
            let v1 = k.rem_u32(i, 4);
            let v2 = k.mov_u32_imm(0);
            let v3 = k.setp_eq_u32(v1, v2);
            k.branch_if_not(v3, "end2");
            let v4 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v4, "fault");
            let v5 = k.mul_wide_u32(i, 4);
            let v6 = k.add_u64(p_x0, v5);
            let v7 = k.ld_global_f32(v6);
            let v8 = k.mov_reg(v7, PtxType::F32);
            k.branch("end1");
            k.label("end2");
            let v9 = k.mov_u32_imm(1);
            let v10 = k.setp_eq_u32(v1, v9);
            k.branch_if_not(v10, "end3");
            let v11 = k.setp_ge_u32(p_x1, p_x0_len);
            k.branch_if(v11, "fault");
            let v12 = k.mul_wide_u32(p_x1, 4);
            let v13 = k.add_u64(p_x0, v12);
            let v14 = k.ld_global_f32(v13);
            k.mov_f32_reg(v8, v14);
            k.branch("end1");
            k.label("end3");
            let v15 = k.mov_u32_imm(2);
            let v16 = k.setp_eq_u32(v1, v15);
            k.branch_if_not(v16, "end4");
            let v17 = k.mov_u32_imm(2);
            let v18 = k.setp_gt_u32(p_x1, v17);
            k.branch_if_not(v18, "else5");
            let v19 = k.mov_u32_imm(0);
            let v20 = k.setp_ge_u32(v19, p_x0_len);
            k.branch_if(v20, "fault");
            let v21 = k.mul_wide_u32(v19, 4);
            let v22 = k.add_u64(p_x0, v21);
            let v23 = k.ld_global_f32(v22);
            let v24 = k.mov_reg(v23, PtxType::F32);
            k.branch("end5");
            k.label("else5");
            let v25 = k.mov_u32_imm(1);
            let v26 = k.setp_ge_u32(v25, p_x0_len);
            k.branch_if(v26, "fault");
            let v27 = k.mul_wide_u32(v25, 4);
            let v28 = k.add_u64(p_x0, v27);
            let v29 = k.ld_global_f32(v28);
            k.mov_f32_reg(v24, v29);
            k.label("end5");
            k.mov_f32_reg(v8, v24);
            k.branch("end1");
            k.label("end4");
            let v30 = k.mov_u32_imm(1);
            let v31 = k.setp_lt_u32(p_x0_len, v30);
            k.branch_if(v31, "fault");
            let v32 = k.sub_u32_reg(p_x0_len, v30);
            let v33 = k.setp_ge_u32(v32, p_x0_len);
            k.branch_if(v33, "fault");
            let v34 = k.mul_wide_u32(v32, 4);
            let v35 = k.add_u64(p_x0, v34);
            let v36 = k.ld_global_f32(v35);
            k.mov_f32_reg(v8, v36);
            k.label("end1");
            let v37 = k.load_param_u64("out");
            let v38 = k.mul_wide_u32(i, 4);
            let v39 = k.add_u64(v37, v38);
            k.st_global_f32(v39, v8);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn needs() -> PtxKernel {
    // ruchy replace cases.ruchy:needs ptx
    PtxKernel::new("needs")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::U32, "x1")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_u32("x1");
            let v1 = k.setp_lt_u32(p_x1, p_x0_len);
            let v2 = k.mov_u32_imm(1);
            let v3 = k.mov_u32_imm(0);
            let v4 = k.selp_u32(v1, v2, v3);
            let v5 = k.mov_reg(v4, PtxType::U32);
            let v6 = k.setp_ge_u32_imm(v5, 1);
            k.branch_if_not(v6, "else1");
            let v7 = k.mov_u32_imm(9);
            let v8 = k.setp_lt_u32(i, v7);
            let v9 = k.mov_u32_imm(1);
            let v10 = k.mov_u32_imm(0);
            let v11 = k.selp_u32(v8, v9, v10);
            k.mov_u32_reg(v5, v11);
            k.label("else1");
            let v12 = k.setp_ge_u32_imm(v5, 1);
            k.branch_if_not(v12, "fault");
            let v13 = k.setp_ge_u32(p_x1, p_x0_len);
            k.branch_if(v13, "fault");
            let v14 = k.mul_wide_u32(p_x1, 4);
            let v15 = k.add_u64(p_x0, v14);
            let v16 = k.ld_global_f32(v15);
            let v17 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v17, "fault");
            let v18 = k.mul_wide_u32(i, 4);
            let v19 = k.add_u64(p_x0, v18);
            let v20 = k.ld_global_f32(v19);
            let v21 = k.mov_f32_imm(1.0);
            let v22 = k.fma_f32(v16, v21, v20);
            let v23 = k.load_param_u64("out");
            let v24 = k.mul_wide_u32(i, 4);
            let v25 = k.add_u64(v23, v24);
            k.st_global_f32(v25, v22);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn rows() -> PtxKernel {
    // ruchy replace cases.ruchy:rows ptx
    PtxKernel::new("rows")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::U64, "x1")
        .param(PtxType::U32, "x1_len")
        .param(PtxType::U32, "x2")
        .param(PtxType::U32, "x3")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_u64("x1");
            let p_x1_len = k.load_param_u32("x1_len");
            let p_x2 = k.load_param_u32("x2");
            let p_x3 = k.load_param_u32("x3");
            let v1 = k.mov_f32_imm(0.0);
            let v2 = k.mov_reg(v1, PtxType::F32);
            let v3 = k.mov_reg(i, PtxType::U32);
            let v4 = k.setp_lt_u32(v3, p_x2);
            k.branch_if_not(v4, "checked1");
            let v5 = k.mov_u32_imm(1);
            let v6 = k.sub_u32_reg(p_x2, v3);
            let v7 = k.sub_u32_reg(v6, v5);
            let v8 = k.div_u32(v7, 3);
            let v9 = k.mul_u32(v8, 3);
            let v10 = k.add_u32_reg(v3, v9);
            let v11 = k.setp_ge_u32(v10, p_x0_len);
            k.branch_if(v11, "fault");
            let v12 = k.setp_ge_u32(v10, p_x1_len);
            k.branch_if(v12, "fault");
            let v13 = k.mov_u32_imm(4294967292);
            let v14 = k.setp_gt_u32(v10, v13);
            k.branch_if(v14, "fault");
            k.label("checked1");
            k.label("loop1");
            let v15 = k.setp_lt_u32(v3, p_x2);
            k.branch_if_not(v15, "end1");
            let v16 = k.rem_u32(v3, 2);
            let v17 = k.mov_u32_imm(1);
            let v18 = k.setp_eq_u32(v16, v17);
            k.branch_if_not(v18, "else2");
            let v19 = k.mul_wide_u32(v3, 4);
            let v20 = k.add_u64(p_x1, v19);
            let v21 = k.ld_global_f32(v20);
            let v22 = k.mov_f32_imm(1.0);
            let v23 = k.fma_f32(v2, v22, v21);
            k.mov_f32_reg(v2, v23);
            k.label("else2");
            let v24 = k.mul_wide_u32(v3, 4);
            let v25 = k.add_u64(p_x0, v24);
            let v26 = k.ld_global_f32(v25);
            let v27 = k.mul_wide_u32(v3, 4);
            let v28 = k.add_u64(p_x1, v27);
            let v29 = k.ld_global_f32(v28);
            let v30 = k.mov_f32_imm(-0.0);
            let v31 = k.fma_f32(v26, v29, v30);
            let v32 = k.mov_f32_imm(1.0);
            let v33 = k.fma_f32(v2, v32, v31);
            k.mov_f32_reg(v2, v33);
            let v34 = k.mov_u32_imm(3);
            let v35 = k.add_u32_reg(v3, v34);
            k.mov_u32_reg(v3, v35);
            k.branch("loop1");
            k.label("end1");
            k.mov_u32_reg(v3, i);
            k.label("loop3");
            let v36 = k.setp_lt_u32(v3, p_x2);
            k.branch_if_not(v36, "end3");
            let v37 = k.mov_u32_imm(1);
            let v38 = k.add_u32_reg(v3, v37);
            let v39 = k.setp_lt_u32(v38, v3);
            k.branch_if(v39, "fault");
            k.mov_u32_reg(v3, v38);
            let v40 = k.setp_ge_u32(v3, p_x0_len);
            k.branch_if(v40, "fault");
            let v41 = k.mul_wide_u32(v3, 4);
            let v42 = k.add_u64(p_x0, v41);
            let v43 = k.ld_global_f32(v42);
            let v44 = k.mov_f32_imm(-1.0);
            let v45 = k.fma_f32(v43, v44, v2);
            k.mov_f32_reg(v2, v45);
            k.branch("loop3");
            k.label("end3");
            k.mov_u32_reg(v3, i);
            k.label("loop4");
            let v46 = k.setp_lt_u32(v3, p_x2);
            k.branch_if_not(v46, "end4");
            let v47 = k.setp_ge_u32(v3, p_x0_len);
            k.branch_if(v47, "fault");
            let v48 = k.mul_wide_u32(v3, 4);
            let v49 = k.add_u64(p_x0, v48);
            let v50 = k.ld_global_f32(v49);
            let v51 = k.mov_f32_imm(1.0);
            let v52 = k.fma_f32(v2, v51, v50);
            k.mov_f32_reg(v2, v52);
            let v53 = k.mov_u32_imm(1);
            let v54 = k.add_u32_reg(p_x3, v53);
            let v55 = k.setp_lt_u32(v54, p_x3);
            k.branch_if(v55, "fault");
            let v56 = k.add_u32_reg(v3, v54);
            let v57 = k.setp_lt_u32(v56, v3);
            k.branch_if(v57, "fault");
            k.mov_u32_reg(v3, v56);
            k.branch("loop4");
            k.label("end4");
            let v58 = k.mov_reg(p_x2, PtxType::U32);
            k.mov_u32_reg(v3, i);
            k.label("loop5");
            let v59 = k.setp_lt_u32(v3, v58);
            k.branch_if_not(v59, "end5");
            let v60 = k.setp_ge_u32(v3, p_x1_len);
            k.branch_if(v60, "fault");
            let v61 = k.mul_wide_u32(v3, 4);
            let v62 = k.add_u64(p_x1, v61);
            let v63 = k.ld_global_f32(v62);
            let v64 = k.mov_f32_imm(1.0);
            let v65 = k.fma_f32(v2, v64, v63);
            k.mov_f32_reg(v2, v65);
            let v66 = k.mov_u32_imm(1);
            let v67 = k.setp_lt_u32(v58, v66);
            k.branch_if(v67, "fault");
            let v68 = k.sub_u32_reg(v58, v66);
            k.mov_u32_reg(v58, v68);
            let v69 = k.mov_u32_imm(2);
            let v70 = k.add_u32_reg(v3, v69);
            let v71 = k.setp_lt_u32(v70, v3);
            k.branch_if(v71, "fault");
            k.mov_u32_reg(v3, v70);
            k.branch("loop5");
            k.label("end5");
            let v72 = k.mov_reg(v2, PtxType::F32);
            let v73 = k.load_param_u64("out");
            let v74 = k.mul_wide_u32(i, 4);
            let v75 = k.add_u64(v73, v74);
            k.st_global_f32(v75, v72);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}

pub fn nested() -> PtxKernel {
    // ruchy replace cases.ruchy:nested ptx
    PtxKernel::new("nested")
        .param(PtxType::U64, "x0")
        .param(PtxType::U32, "x0_len")
        .param(PtxType::U32, "x1")
        .param(PtxType::U32, "x2")
        .param(PtxType::U64, "out")
        .param(PtxType::U32, "out_len")
        .param(PtxType::U64, "flag")
        .build(|k| {
            let group = k.special_reg(PtxReg::CtaIdX);
            let size = k.special_reg(PtxReg::NtidX);
            let thread = k.special_reg(PtxReg::TidX);
            let i = k.mad_lo_u32(group, size, thread);
            let out_len = k.load_param_u32("out_len");
            let extra = k.setp_ge_u32(i, out_len);
            k.branch_if(extra, "done");
            let p_x0 = k.load_param_u64("x0");
            let p_x0_len = k.load_param_u32("x0_len");
            let p_x1 = k.load_param_u32("x1");
            let p_x2 = k.load_param_u32("x2");
            let v1 = k.mov_f32_imm(0.0);
            let v2 = k.mov_reg(v1, PtxType::F32);
            let v3 = k.mov_u32_imm(0);
            let v4 = k.mov_reg(v3, PtxType::U32);
            k.label("loop1");
            let v5 = k.setp_lt_u32(v4, p_x1);
            k.branch_if_not(v5, "end1");
            let v6 = k.mov_u32_imm(0);
            let v7 = k.mov_u32_imm(1);
            let v8 = k.setp_eq_u32(p_x2, v6);
            let v9 = k.selp_u32(v8, v7, p_x2);
            let v10 = k.mov_u32_imm(4294967295);
            let v11 = k.div_u32_reg(v10, v9);
            let v12 = k.setp_gt_u32(v4, v11);
            k.branch_if(v12, "fault");
            let v13 = k.mul_u32_reg(v4, p_x2);
            let v14 = k.mov_reg(v13, PtxType::U32);
            let v15 = k.add_u32_reg(v14, p_x2);
            let v16 = k.setp_lt_u32(v15, v14);
            k.branch_if(v16, "fault");
            let v17 = k.setp_lt_u32(v14, v15);
            k.branch_if_not(v17, "checked2");
            let v18 = k.mov_u32_imm(1);
            let v19 = k.sub_u32_reg(v15, v14);
            let v20 = k.sub_u32_reg(v19, v18);
            let v21 = k.add_u32_reg(v14, v20);
            let v22 = k.setp_ge_u32(v21, p_x0_len);
            k.branch_if(v22, "fault");
            let v23 = k.mov_u32_imm(4294967294);
            let v24 = k.setp_gt_u32(v21, v23);
            k.branch_if(v24, "fault");
            k.label("checked2");
            let v25 = k.mov_u32_imm(7);
            let v26 = k.setp_le_u32(v15, v25);
            k.branch_if(v26, "loop2");
            let v27 = k.sub_u32_reg(v15, v25);
            k.label("wide2");
            let v28 = k.setp_lt_u32(v14, v27);
            k.branch_if_not(v28, "loop2");
            let v29 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v29, "fault");
            let v30 = k.mul_wide_u32(i, 4);
            let v31 = k.add_u64(p_x0, v30);
            let v32 = k.ld_global_f32(v31);
            let v33 = k.mul_wide_u32(v14, 4);
            let v34 = k.add_u64(p_x0, v33);
            let v35 = k.ld_global_f32(v34);
            let v36 = k.fma_f32(v2, v32, v35);
            k.mov_f32_reg(v2, v36);
            let v37 = k.mov_u32_imm(1);
            let v38 = k.add_u32_reg(v14, v37);
            k.mov_u32_reg(v14, v38);
            let v39 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v39, "fault");
            let v40 = k.mul_wide_u32(i, 4);
            let v41 = k.add_u64(p_x0, v40);
            let v42 = k.ld_global_f32(v41);
            let v43 = k.mul_wide_u32(v14, 4);
            let v44 = k.add_u64(p_x0, v43);
            let v45 = k.ld_global_f32(v44);
            let v46 = k.fma_f32(v2, v42, v45);
            k.mov_f32_reg(v2, v46);
            let v47 = k.mov_u32_imm(1);
            let v48 = k.add_u32_reg(v14, v47);
            k.mov_u32_reg(v14, v48);
            let v49 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v49, "fault");
            let v50 = k.mul_wide_u32(i, 4);
            let v51 = k.add_u64(p_x0, v50);
            let v52 = k.ld_global_f32(v51);
            let v53 = k.mul_wide_u32(v14, 4);
            let v54 = k.add_u64(p_x0, v53);
            let v55 = k.ld_global_f32(v54);
            let v56 = k.fma_f32(v2, v52, v55);
            k.mov_f32_reg(v2, v56);
            let v57 = k.mov_u32_imm(1);
            let v58 = k.add_u32_reg(v14, v57);
            k.mov_u32_reg(v14, v58);
            let v59 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v59, "fault");
            let v60 = k.mul_wide_u32(i, 4);
            let v61 = k.add_u64(p_x0, v60);
            let v62 = k.ld_global_f32(v61);
            let v63 = k.mul_wide_u32(v14, 4);
            let v64 = k.add_u64(p_x0, v63);
            let v65 = k.ld_global_f32(v64);
            let v66 = k.fma_f32(v2, v62, v65);
            k.mov_f32_reg(v2, v66);
            let v67 = k.mov_u32_imm(1);
            let v68 = k.add_u32_reg(v14, v67);
            k.mov_u32_reg(v14, v68);
            let v69 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v69, "fault");
            let v70 = k.mul_wide_u32(i, 4);
            let v71 = k.add_u64(p_x0, v70);
            let v72 = k.ld_global_f32(v71);
            let v73 = k.mul_wide_u32(v14, 4);
            let v74 = k.add_u64(p_x0, v73);
            let v75 = k.ld_global_f32(v74);
            let v76 = k.fma_f32(v2, v72, v75);
            k.mov_f32_reg(v2, v76);
            let v77 = k.mov_u32_imm(1);
            let v78 = k.add_u32_reg(v14, v77);
            k.mov_u32_reg(v14, v78);
            let v79 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v79, "fault");
            let v80 = k.mul_wide_u32(i, 4);
            let v81 = k.add_u64(p_x0, v80);
            let v82 = k.ld_global_f32(v81);
            let v83 = k.mul_wide_u32(v14, 4);
            let v84 = k.add_u64(p_x0, v83);
            let v85 = k.ld_global_f32(v84);
            let v86 = k.fma_f32(v2, v82, v85);
            k.mov_f32_reg(v2, v86);
            let v87 = k.mov_u32_imm(1);
            let v88 = k.add_u32_reg(v14, v87);
            k.mov_u32_reg(v14, v88);
            let v89 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v89, "fault");
            let v90 = k.mul_wide_u32(i, 4);
            let v91 = k.add_u64(p_x0, v90);
            let v92 = k.ld_global_f32(v91);
            let v93 = k.mul_wide_u32(v14, 4);
            let v94 = k.add_u64(p_x0, v93);
            let v95 = k.ld_global_f32(v94);
            let v96 = k.fma_f32(v2, v92, v95);
            k.mov_f32_reg(v2, v96);
            let v97 = k.mov_u32_imm(1);
            let v98 = k.add_u32_reg(v14, v97);
            k.mov_u32_reg(v14, v98);
            let v99 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v99, "fault");
            let v100 = k.mul_wide_u32(i, 4);
            let v101 = k.add_u64(p_x0, v100);
            let v102 = k.ld_global_f32(v101);
            let v103 = k.mul_wide_u32(v14, 4);
            let v104 = k.add_u64(p_x0, v103);
            let v105 = k.ld_global_f32(v104);
            let v106 = k.fma_f32(v2, v102, v105);
            k.mov_f32_reg(v2, v106);
            let v107 = k.mov_u32_imm(1);
            let v108 = k.add_u32_reg(v14, v107);
            k.mov_u32_reg(v14, v108);
            k.branch("wide2");
            k.label("loop2");
            let v109 = k.setp_lt_u32(v14, v15);
            k.branch_if_not(v109, "end2");
            let v110 = k.setp_ge_u32(i, p_x0_len);
            k.branch_if(v110, "fault");
            let v111 = k.mul_wide_u32(i, 4);
            let v112 = k.add_u64(p_x0, v111);
            let v113 = k.ld_global_f32(v112);
            let v114 = k.mul_wide_u32(v14, 4);
            let v115 = k.add_u64(p_x0, v114);
            let v116 = k.ld_global_f32(v115);
            let v117 = k.fma_f32(v2, v113, v116);
            k.mov_f32_reg(v2, v117);
            let v118 = k.mov_u32_imm(1);
            let v119 = k.add_u32_reg(v14, v118);
            k.mov_u32_reg(v14, v119);
            k.branch("loop2");
            k.label("end2");
            k.add_u32_inplace(v4, 1);
            k.branch("loop1");
            k.label("end1");
            let v120 = k.mov_reg(v2, PtxType::F32);
            let v121 = k.load_param_u64("out");
            let v122 = k.mul_wide_u32(i, 4);
            let v123 = k.add_u64(v121, v122);
            k.st_global_f32(v123, v120);
            k.branch("done");
            k.label("done");
            k.ret();
            k.label("fault");
            let flag = k.load_param_u64("flag");
            let one = k.mov_u32_imm(1);
            k.st_global_u32(flag, one);
            k.ret();
        })
}
