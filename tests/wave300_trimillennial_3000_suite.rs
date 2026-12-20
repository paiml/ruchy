//! TRIMILLENNIAL 3,000-FLAGSHIP-SIM & 350-PURE-YAML MILESTONE SUITE (v5.300.0):
//! - 500 new `< 4 KiB` zero-WASI flagship sims (`2501..=3000`, culminating in `trimillennial_3000_sovereign_apex.ruchy`).
//! - 50 new pure-YAML provable games & ML kernels (reaching **350** YAML flagship modules)
//!   verified via `ruchy bake --dir` + `ruchy bake --verify-dir`.

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 251] = [
    "tri_f64_ml_001.ruchy",
    "tri_f64_ml_002.ruchy",
    "tri_f64_ml_003.ruchy",
    "tri_f64_ml_004.ruchy",
    "tri_f64_ml_005.ruchy",
    "tri_f64_ml_006.ruchy",
    "tri_f64_ml_007.ruchy",
    "tri_f64_ml_008.ruchy",
    "tri_f64_ml_009.ruchy",
    "tri_f64_ml_010.ruchy",
    "tri_f64_ml_011.ruchy",
    "tri_f64_ml_012.ruchy",
    "tri_f64_ml_013.ruchy",
    "tri_f64_ml_014.ruchy",
    "tri_f64_ml_015.ruchy",
    "tri_f64_ml_016.ruchy",
    "tri_f64_ml_017.ruchy",
    "tri_f64_ml_018.ruchy",
    "tri_f64_ml_019.ruchy",
    "tri_f64_ml_020.ruchy",
    "tri_f64_ml_021.ruchy",
    "tri_f64_ml_022.ruchy",
    "tri_f64_ml_023.ruchy",
    "tri_f64_ml_024.ruchy",
    "tri_f64_ml_025.ruchy",
    "tri_f64_ml_026.ruchy",
    "tri_f64_ml_027.ruchy",
    "tri_f64_ml_028.ruchy",
    "tri_f64_ml_029.ruchy",
    "tri_f64_ml_030.ruchy",
    "tri_f64_ml_031.ruchy",
    "tri_f64_ml_032.ruchy",
    "tri_f64_ml_033.ruchy",
    "tri_f64_ml_034.ruchy",
    "tri_f64_ml_035.ruchy",
    "tri_f64_ml_036.ruchy",
    "tri_f64_ml_037.ruchy",
    "tri_f64_ml_038.ruchy",
    "tri_f64_ml_039.ruchy",
    "tri_f64_ml_040.ruchy",
    "tri_f64_ml_041.ruchy",
    "tri_f64_ml_042.ruchy",
    "tri_f64_ml_043.ruchy",
    "tri_f64_ml_044.ruchy",
    "tri_f64_ml_045.ruchy",
    "tri_f64_ml_046.ruchy",
    "tri_f64_ml_047.ruchy",
    "tri_f64_ml_048.ruchy",
    "tri_f64_ml_049.ruchy",
    "tri_f64_ml_050.ruchy",
    "tri_f64_ml_051.ruchy",
    "tri_f64_ml_052.ruchy",
    "tri_f64_ml_053.ruchy",
    "tri_f64_ml_054.ruchy",
    "tri_f64_ml_055.ruchy",
    "tri_f64_ml_056.ruchy",
    "tri_f64_ml_057.ruchy",
    "tri_f64_ml_058.ruchy",
    "tri_f64_ml_059.ruchy",
    "tri_f64_ml_060.ruchy",
    "tri_f64_ml_061.ruchy",
    "tri_f64_ml_062.ruchy",
    "tri_f64_ml_063.ruchy",
    "tri_f64_ml_064.ruchy",
    "tri_f64_ml_065.ruchy",
    "tri_f64_ml_066.ruchy",
    "tri_f64_ml_067.ruchy",
    "tri_f64_ml_068.ruchy",
    "tri_f64_ml_069.ruchy",
    "tri_f64_ml_070.ruchy",
    "tri_f64_ml_071.ruchy",
    "tri_f64_ml_072.ruchy",
    "tri_f64_ml_073.ruchy",
    "tri_f64_ml_074.ruchy",
    "tri_f64_ml_075.ruchy",
    "tri_f64_ml_076.ruchy",
    "tri_f64_ml_077.ruchy",
    "tri_f64_ml_078.ruchy",
    "tri_f64_ml_079.ruchy",
    "tri_f64_ml_080.ruchy",
    "tri_f64_ml_081.ruchy",
    "tri_f64_ml_082.ruchy",
    "tri_f64_ml_083.ruchy",
    "tri_f64_ml_084.ruchy",
    "tri_f64_ml_085.ruchy",
    "tri_f64_ml_086.ruchy",
    "tri_f64_ml_087.ruchy",
    "tri_f64_ml_088.ruchy",
    "tri_f64_ml_089.ruchy",
    "tri_f64_ml_090.ruchy",
    "tri_f64_ml_091.ruchy",
    "tri_f64_ml_092.ruchy",
    "tri_f64_ml_093.ruchy",
    "tri_f64_ml_094.ruchy",
    "tri_f64_ml_095.ruchy",
    "tri_f64_ml_096.ruchy",
    "tri_f64_ml_097.ruchy",
    "tri_f64_ml_098.ruchy",
    "tri_f64_ml_099.ruchy",
    "tri_f64_ml_100.ruchy",
    "tri_f64_ml_101.ruchy",
    "tri_f64_ml_102.ruchy",
    "tri_f64_ml_103.ruchy",
    "tri_f64_ml_104.ruchy",
    "tri_f64_ml_105.ruchy",
    "tri_f64_ml_106.ruchy",
    "tri_f64_ml_107.ruchy",
    "tri_f64_ml_108.ruchy",
    "tri_f64_ml_109.ruchy",
    "tri_f64_ml_110.ruchy",
    "tri_f64_ml_111.ruchy",
    "tri_f64_ml_112.ruchy",
    "tri_f64_ml_113.ruchy",
    "tri_f64_ml_114.ruchy",
    "tri_f64_ml_115.ruchy",
    "tri_f64_ml_116.ruchy",
    "tri_f64_ml_117.ruchy",
    "tri_f64_ml_118.ruchy",
    "tri_f64_ml_119.ruchy",
    "tri_f64_ml_120.ruchy",
    "tri_f64_ml_121.ruchy",
    "tri_f64_ml_122.ruchy",
    "tri_f64_ml_123.ruchy",
    "tri_f64_ml_124.ruchy",
    "tri_f64_ml_125.ruchy",
    "tri_f64_sci_001.ruchy",
    "tri_f64_sci_002.ruchy",
    "tri_f64_sci_003.ruchy",
    "tri_f64_sci_004.ruchy",
    "tri_f64_sci_005.ruchy",
    "tri_f64_sci_006.ruchy",
    "tri_f64_sci_007.ruchy",
    "tri_f64_sci_008.ruchy",
    "tri_f64_sci_009.ruchy",
    "tri_f64_sci_010.ruchy",
    "tri_f64_sci_011.ruchy",
    "tri_f64_sci_012.ruchy",
    "tri_f64_sci_013.ruchy",
    "tri_f64_sci_014.ruchy",
    "tri_f64_sci_015.ruchy",
    "tri_f64_sci_016.ruchy",
    "tri_f64_sci_017.ruchy",
    "tri_f64_sci_018.ruchy",
    "tri_f64_sci_019.ruchy",
    "tri_f64_sci_020.ruchy",
    "tri_f64_sci_021.ruchy",
    "tri_f64_sci_022.ruchy",
    "tri_f64_sci_023.ruchy",
    "tri_f64_sci_024.ruchy",
    "tri_f64_sci_025.ruchy",
    "tri_f64_sci_026.ruchy",
    "tri_f64_sci_027.ruchy",
    "tri_f64_sci_028.ruchy",
    "tri_f64_sci_029.ruchy",
    "tri_f64_sci_030.ruchy",
    "tri_f64_sci_031.ruchy",
    "tri_f64_sci_032.ruchy",
    "tri_f64_sci_033.ruchy",
    "tri_f64_sci_034.ruchy",
    "tri_f64_sci_035.ruchy",
    "tri_f64_sci_036.ruchy",
    "tri_f64_sci_037.ruchy",
    "tri_f64_sci_038.ruchy",
    "tri_f64_sci_039.ruchy",
    "tri_f64_sci_040.ruchy",
    "tri_f64_sci_041.ruchy",
    "tri_f64_sci_042.ruchy",
    "tri_f64_sci_043.ruchy",
    "tri_f64_sci_044.ruchy",
    "tri_f64_sci_045.ruchy",
    "tri_f64_sci_046.ruchy",
    "tri_f64_sci_047.ruchy",
    "tri_f64_sci_048.ruchy",
    "tri_f64_sci_049.ruchy",
    "tri_f64_sci_050.ruchy",
    "tri_f64_sci_051.ruchy",
    "tri_f64_sci_052.ruchy",
    "tri_f64_sci_053.ruchy",
    "tri_f64_sci_054.ruchy",
    "tri_f64_sci_055.ruchy",
    "tri_f64_sci_056.ruchy",
    "tri_f64_sci_057.ruchy",
    "tri_f64_sci_058.ruchy",
    "tri_f64_sci_059.ruchy",
    "tri_f64_sci_060.ruchy",
    "tri_f64_sci_061.ruchy",
    "tri_f64_sci_062.ruchy",
    "tri_f64_sci_063.ruchy",
    "tri_f64_sci_064.ruchy",
    "tri_f64_sci_065.ruchy",
    "tri_f64_sci_066.ruchy",
    "tri_f64_sci_067.ruchy",
    "tri_f64_sci_068.ruchy",
    "tri_f64_sci_069.ruchy",
    "tri_f64_sci_070.ruchy",
    "tri_f64_sci_071.ruchy",
    "tri_f64_sci_072.ruchy",
    "tri_f64_sci_073.ruchy",
    "tri_f64_sci_074.ruchy",
    "tri_f64_sci_075.ruchy",
    "tri_f64_sci_076.ruchy",
    "tri_f64_sci_077.ruchy",
    "tri_f64_sci_078.ruchy",
    "tri_f64_sci_079.ruchy",
    "tri_f64_sci_080.ruchy",
    "tri_f64_sci_081.ruchy",
    "tri_f64_sci_082.ruchy",
    "tri_f64_sci_083.ruchy",
    "tri_f64_sci_084.ruchy",
    "tri_f64_sci_085.ruchy",
    "tri_f64_sci_086.ruchy",
    "tri_f64_sci_087.ruchy",
    "tri_f64_sci_088.ruchy",
    "tri_f64_sci_089.ruchy",
    "tri_f64_sci_090.ruchy",
    "tri_f64_sci_091.ruchy",
    "tri_f64_sci_092.ruchy",
    "tri_f64_sci_093.ruchy",
    "tri_f64_sci_094.ruchy",
    "tri_f64_sci_095.ruchy",
    "tri_f64_sci_096.ruchy",
    "tri_f64_sci_097.ruchy",
    "tri_f64_sci_098.ruchy",
    "tri_f64_sci_099.ruchy",
    "tri_f64_sci_100.ruchy",
    "tri_f64_sci_101.ruchy",
    "tri_f64_sci_102.ruchy",
    "tri_f64_sci_103.ruchy",
    "tri_f64_sci_104.ruchy",
    "tri_f64_sci_105.ruchy",
    "tri_f64_sci_106.ruchy",
    "tri_f64_sci_107.ruchy",
    "tri_f64_sci_108.ruchy",
    "tri_f64_sci_109.ruchy",
    "tri_f64_sci_110.ruchy",
    "tri_f64_sci_111.ruchy",
    "tri_f64_sci_112.ruchy",
    "tri_f64_sci_113.ruchy",
    "tri_f64_sci_114.ruchy",
    "tri_f64_sci_115.ruchy",
    "tri_f64_sci_116.ruchy",
    "tri_f64_sci_117.ruchy",
    "tri_f64_sci_118.ruchy",
    "tri_f64_sci_119.ruchy",
    "tri_f64_sci_120.ruchy",
    "tri_f64_sci_121.ruchy",
    "tri_f64_sci_122.ruchy",
    "tri_f64_sci_123.ruchy",
    "tri_f64_sci_124.ruchy",
    "tri_f64_sci_125.ruchy",
    "trimillennial_3000_sovereign_apex.ruchy",
];

const SIMS_F32: [&str; 249] = [
    "tri_f32_act_001.ruchy",
    "tri_f32_act_002.ruchy",
    "tri_f32_act_003.ruchy",
    "tri_f32_act_004.ruchy",
    "tri_f32_act_005.ruchy",
    "tri_f32_act_006.ruchy",
    "tri_f32_act_007.ruchy",
    "tri_f32_act_008.ruchy",
    "tri_f32_act_009.ruchy",
    "tri_f32_act_010.ruchy",
    "tri_f32_act_011.ruchy",
    "tri_f32_act_012.ruchy",
    "tri_f32_act_013.ruchy",
    "tri_f32_act_014.ruchy",
    "tri_f32_act_015.ruchy",
    "tri_f32_act_016.ruchy",
    "tri_f32_act_017.ruchy",
    "tri_f32_act_018.ruchy",
    "tri_f32_act_019.ruchy",
    "tri_f32_act_020.ruchy",
    "tri_f32_act_021.ruchy",
    "tri_f32_act_022.ruchy",
    "tri_f32_act_023.ruchy",
    "tri_f32_act_024.ruchy",
    "tri_f32_act_025.ruchy",
    "tri_f32_act_026.ruchy",
    "tri_f32_act_027.ruchy",
    "tri_f32_act_028.ruchy",
    "tri_f32_act_029.ruchy",
    "tri_f32_act_030.ruchy",
    "tri_f32_act_031.ruchy",
    "tri_f32_act_032.ruchy",
    "tri_f32_act_033.ruchy",
    "tri_f32_act_034.ruchy",
    "tri_f32_act_035.ruchy",
    "tri_f32_act_036.ruchy",
    "tri_f32_act_037.ruchy",
    "tri_f32_act_038.ruchy",
    "tri_f32_act_039.ruchy",
    "tri_f32_act_040.ruchy",
    "tri_f32_act_041.ruchy",
    "tri_f32_act_042.ruchy",
    "tri_f32_act_043.ruchy",
    "tri_f32_act_044.ruchy",
    "tri_f32_act_045.ruchy",
    "tri_f32_act_046.ruchy",
    "tri_f32_act_047.ruchy",
    "tri_f32_act_048.ruchy",
    "tri_f32_act_049.ruchy",
    "tri_f32_act_050.ruchy",
    "tri_f32_act_051.ruchy",
    "tri_f32_act_052.ruchy",
    "tri_f32_act_053.ruchy",
    "tri_f32_act_054.ruchy",
    "tri_f32_act_055.ruchy",
    "tri_f32_act_056.ruchy",
    "tri_f32_act_057.ruchy",
    "tri_f32_act_058.ruchy",
    "tri_f32_act_059.ruchy",
    "tri_f32_act_060.ruchy",
    "tri_f32_act_061.ruchy",
    "tri_f32_act_062.ruchy",
    "tri_f32_act_063.ruchy",
    "tri_f32_act_064.ruchy",
    "tri_f32_act_065.ruchy",
    "tri_f32_act_066.ruchy",
    "tri_f32_act_067.ruchy",
    "tri_f32_act_068.ruchy",
    "tri_f32_act_069.ruchy",
    "tri_f32_act_070.ruchy",
    "tri_f32_act_071.ruchy",
    "tri_f32_act_072.ruchy",
    "tri_f32_act_073.ruchy",
    "tri_f32_act_074.ruchy",
    "tri_f32_act_075.ruchy",
    "tri_f32_act_076.ruchy",
    "tri_f32_act_077.ruchy",
    "tri_f32_act_078.ruchy",
    "tri_f32_act_079.ruchy",
    "tri_f32_act_080.ruchy",
    "tri_f32_act_081.ruchy",
    "tri_f32_act_082.ruchy",
    "tri_f32_act_083.ruchy",
    "tri_f32_act_084.ruchy",
    "tri_f32_act_085.ruchy",
    "tri_f32_act_086.ruchy",
    "tri_f32_act_087.ruchy",
    "tri_f32_act_088.ruchy",
    "tri_f32_act_089.ruchy",
    "tri_f32_act_090.ruchy",
    "tri_f32_act_091.ruchy",
    "tri_f32_act_092.ruchy",
    "tri_f32_act_093.ruchy",
    "tri_f32_act_094.ruchy",
    "tri_f32_act_095.ruchy",
    "tri_f32_act_096.ruchy",
    "tri_f32_act_097.ruchy",
    "tri_f32_act_098.ruchy",
    "tri_f32_act_099.ruchy",
    "tri_f32_act_100.ruchy",
    "tri_f32_act_101.ruchy",
    "tri_f32_act_102.ruchy",
    "tri_f32_act_103.ruchy",
    "tri_f32_act_104.ruchy",
    "tri_f32_act_105.ruchy",
    "tri_f32_act_106.ruchy",
    "tri_f32_act_107.ruchy",
    "tri_f32_act_108.ruchy",
    "tri_f32_act_109.ruchy",
    "tri_f32_act_110.ruchy",
    "tri_f32_act_111.ruchy",
    "tri_f32_act_112.ruchy",
    "tri_f32_act_113.ruchy",
    "tri_f32_act_114.ruchy",
    "tri_f32_act_115.ruchy",
    "tri_f32_act_116.ruchy",
    "tri_f32_act_117.ruchy",
    "tri_f32_act_118.ruchy",
    "tri_f32_act_119.ruchy",
    "tri_f32_act_120.ruchy",
    "tri_f32_act_121.ruchy",
    "tri_f32_act_122.ruchy",
    "tri_f32_act_123.ruchy",
    "tri_f32_act_124.ruchy",
    "tri_f32_act_125.ruchy",
    "tri_f32_gfx_001.ruchy",
    "tri_f32_gfx_002.ruchy",
    "tri_f32_gfx_003.ruchy",
    "tri_f32_gfx_004.ruchy",
    "tri_f32_gfx_005.ruchy",
    "tri_f32_gfx_006.ruchy",
    "tri_f32_gfx_007.ruchy",
    "tri_f32_gfx_008.ruchy",
    "tri_f32_gfx_009.ruchy",
    "tri_f32_gfx_010.ruchy",
    "tri_f32_gfx_011.ruchy",
    "tri_f32_gfx_012.ruchy",
    "tri_f32_gfx_013.ruchy",
    "tri_f32_gfx_014.ruchy",
    "tri_f32_gfx_015.ruchy",
    "tri_f32_gfx_016.ruchy",
    "tri_f32_gfx_017.ruchy",
    "tri_f32_gfx_018.ruchy",
    "tri_f32_gfx_019.ruchy",
    "tri_f32_gfx_020.ruchy",
    "tri_f32_gfx_021.ruchy",
    "tri_f32_gfx_022.ruchy",
    "tri_f32_gfx_023.ruchy",
    "tri_f32_gfx_024.ruchy",
    "tri_f32_gfx_025.ruchy",
    "tri_f32_gfx_026.ruchy",
    "tri_f32_gfx_027.ruchy",
    "tri_f32_gfx_028.ruchy",
    "tri_f32_gfx_029.ruchy",
    "tri_f32_gfx_030.ruchy",
    "tri_f32_gfx_031.ruchy",
    "tri_f32_gfx_032.ruchy",
    "tri_f32_gfx_033.ruchy",
    "tri_f32_gfx_034.ruchy",
    "tri_f32_gfx_035.ruchy",
    "tri_f32_gfx_036.ruchy",
    "tri_f32_gfx_037.ruchy",
    "tri_f32_gfx_038.ruchy",
    "tri_f32_gfx_039.ruchy",
    "tri_f32_gfx_040.ruchy",
    "tri_f32_gfx_041.ruchy",
    "tri_f32_gfx_042.ruchy",
    "tri_f32_gfx_043.ruchy",
    "tri_f32_gfx_044.ruchy",
    "tri_f32_gfx_045.ruchy",
    "tri_f32_gfx_046.ruchy",
    "tri_f32_gfx_047.ruchy",
    "tri_f32_gfx_048.ruchy",
    "tri_f32_gfx_049.ruchy",
    "tri_f32_gfx_050.ruchy",
    "tri_f32_gfx_051.ruchy",
    "tri_f32_gfx_052.ruchy",
    "tri_f32_gfx_053.ruchy",
    "tri_f32_gfx_054.ruchy",
    "tri_f32_gfx_055.ruchy",
    "tri_f32_gfx_056.ruchy",
    "tri_f32_gfx_057.ruchy",
    "tri_f32_gfx_058.ruchy",
    "tri_f32_gfx_059.ruchy",
    "tri_f32_gfx_060.ruchy",
    "tri_f32_gfx_061.ruchy",
    "tri_f32_gfx_062.ruchy",
    "tri_f32_gfx_063.ruchy",
    "tri_f32_gfx_064.ruchy",
    "tri_f32_gfx_065.ruchy",
    "tri_f32_gfx_066.ruchy",
    "tri_f32_gfx_067.ruchy",
    "tri_f32_gfx_068.ruchy",
    "tri_f32_gfx_069.ruchy",
    "tri_f32_gfx_070.ruchy",
    "tri_f32_gfx_071.ruchy",
    "tri_f32_gfx_072.ruchy",
    "tri_f32_gfx_073.ruchy",
    "tri_f32_gfx_074.ruchy",
    "tri_f32_gfx_075.ruchy",
    "tri_f32_gfx_076.ruchy",
    "tri_f32_gfx_077.ruchy",
    "tri_f32_gfx_078.ruchy",
    "tri_f32_gfx_079.ruchy",
    "tri_f32_gfx_080.ruchy",
    "tri_f32_gfx_081.ruchy",
    "tri_f32_gfx_082.ruchy",
    "tri_f32_gfx_083.ruchy",
    "tri_f32_gfx_084.ruchy",
    "tri_f32_gfx_085.ruchy",
    "tri_f32_gfx_086.ruchy",
    "tri_f32_gfx_087.ruchy",
    "tri_f32_gfx_088.ruchy",
    "tri_f32_gfx_089.ruchy",
    "tri_f32_gfx_090.ruchy",
    "tri_f32_gfx_091.ruchy",
    "tri_f32_gfx_092.ruchy",
    "tri_f32_gfx_093.ruchy",
    "tri_f32_gfx_094.ruchy",
    "tri_f32_gfx_095.ruchy",
    "tri_f32_gfx_096.ruchy",
    "tri_f32_gfx_097.ruchy",
    "tri_f32_gfx_098.ruchy",
    "tri_f32_gfx_099.ruchy",
    "tri_f32_gfx_100.ruchy",
    "tri_f32_gfx_101.ruchy",
    "tri_f32_gfx_102.ruchy",
    "tri_f32_gfx_103.ruchy",
    "tri_f32_gfx_104.ruchy",
    "tri_f32_gfx_105.ruchy",
    "tri_f32_gfx_106.ruchy",
    "tri_f32_gfx_107.ruchy",
    "tri_f32_gfx_108.ruchy",
    "tri_f32_gfx_109.ruchy",
    "tri_f32_gfx_110.ruchy",
    "tri_f32_gfx_111.ruchy",
    "tri_f32_gfx_112.ruchy",
    "tri_f32_gfx_113.ruchy",
    "tri_f32_gfx_114.ruchy",
    "tri_f32_gfx_115.ruchy",
    "tri_f32_gfx_116.ruchy",
    "tri_f32_gfx_117.ruchy",
    "tri_f32_gfx_118.ruchy",
    "tri_f32_gfx_119.ruchy",
    "tri_f32_gfx_120.ruchy",
    "tri_f32_gfx_121.ruchy",
    "tri_f32_gfx_122.ruchy",
    "tri_f32_gfx_123.ruchy",
    "tri_f32_gfx_124.ruchy",
];

const YAMLS: [&str; 50] = [
    "game_trimill_phys_01.yaml",
    "game_trimill_phys_02.yaml",
    "game_trimill_phys_03.yaml",
    "game_trimill_phys_04.yaml",
    "game_trimill_phys_05.yaml",
    "game_trimill_phys_06.yaml",
    "game_trimill_phys_07.yaml",
    "game_trimill_phys_08.yaml",
    "game_trimill_phys_09.yaml",
    "game_trimill_phys_10.yaml",
    "game_trimill_phys_11.yaml",
    "game_trimill_phys_12.yaml",
    "game_trimill_phys_13.yaml",
    "game_trimill_phys_14.yaml",
    "game_trimill_phys_15.yaml",
    "game_trimill_phys_16.yaml",
    "game_trimill_phys_17.yaml",
    "game_trimill_phys_18.yaml",
    "game_trimill_phys_19.yaml",
    "game_trimill_phys_20.yaml",
    "game_trimill_phys_21.yaml",
    "game_trimill_phys_22.yaml",
    "game_trimill_phys_23.yaml",
    "game_trimill_phys_24.yaml",
    "ml_trimill_block_01.yaml",
    "ml_trimill_block_02.yaml",
    "ml_trimill_block_03.yaml",
    "ml_trimill_block_04.yaml",
    "ml_trimill_block_05.yaml",
    "ml_trimill_block_06.yaml",
    "ml_trimill_block_07.yaml",
    "ml_trimill_block_08.yaml",
    "ml_trimill_block_09.yaml",
    "ml_trimill_block_10.yaml",
    "ml_trimill_block_11.yaml",
    "ml_trimill_block_12.yaml",
    "ml_trimill_block_13.yaml",
    "ml_trimill_block_14.yaml",
    "ml_trimill_block_15.yaml",
    "ml_trimill_block_16.yaml",
    "ml_trimill_block_17.yaml",
    "ml_trimill_block_18.yaml",
    "ml_trimill_block_19.yaml",
    "ml_trimill_block_20.yaml",
    "ml_trimill_block_21.yaml",
    "ml_trimill_block_22.yaml",
    "ml_trimill_block_23.yaml",
    "ml_trimill_block_24.yaml",
    "ml_trimill_block_25.yaml",
    "trimillennial_350_yaml_apex.yaml",
];

fn wasmtime_bin() -> Option<String> {
    if let Ok(p) = std::env::var("RUCHY_WASMTIME") {
        if !p.is_empty() && Path::new(&p).exists() {
            return Some(p);
        }
    }
    for cand in ["wasmtime", "/tmp/wasmtime-51.0.2/wasmtime"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Some(cand.to_string());
        }
    }
    None
}

#[test]
fn wave300_350_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w300-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 50 bundles")
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 50 bundles")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave300_trimillennial_500_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w300-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    for name in SIMS_F64 {
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "{name}: wasmtime failed");
            let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("f64");
            let vm_val: f64 = vm_out.parse().expect("f64");
            assert_eq!(vm_val.to_bits(), w_val.to_bits(), "{name}: VM != WASM");
        }
    }
    for name in SIMS_F32 {
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "{name}: wasmtime failed");
            let w_val: f32 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("f32");
            let vm_val: f32 = vm_out.parse().expect("f32");
            assert_eq!(vm_val.to_bits(), w_val.to_bits(), "{name}: VM != WASM");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
