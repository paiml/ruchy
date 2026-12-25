//! Wave 7 P7-P9: Direct WASM `Vec<Int>` unary `-v` (normal + `i64::MIN` overflow parity)
//! and full 10-flagship Direct-WASM zero-WASI / VM == JIT JSON parity registry gate.

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_vec_int_unary_neg_normal_and_min_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [10, -25, 7]
  let b : Vec Int 3 := -a
  b[0] + b[1] + b[2]
"#;
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w7_vec_int_neg.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "8");

    // Negating i64::MIN must fault (return 0 early), not wrap
    let min_src = r#"
def main : Int :=
  let m : Int := -9223372036854775807 - 1
  let a : Vec Int 1 := [m]
  let b : Vec Int 1 := -a
  b[0] + 1
"#;
    let p2 = parse(min_src).expect("parse");
    let c2 = check(&p2).expect("check");
    let m2 = lower(&c2);
    let w2 = emit::emit_direct(&m2, &[]).expect("direct wasm");
    let tmp2 = std::env::temp_dir().join("ruchy_w7_vec_int_neg_min.wasm");
    std::fs::write(&tmp2, &w2).unwrap();
    let out2 = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp2)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp2);
    assert!(out2.status.success());
    assert_eq!(String::from_utf8(out2.stdout).unwrap().trim(), "0");
}

#[test]
fn all_flagship_wasm_sims_zero_wasi_and_vm_jit_json_parity() {
    let sims = [
        "examples/wasm/lockstep_wave.ruchy",
        "examples/wasm/verlet_spring.ruchy",
        "examples/wasm/rule110_ca.ruchy",
        "examples/wasm/heat_diffusion_2d.ruchy",
        "examples/wasm/game_of_life.ruchy",
        "examples/wasm/boids_1d.ruchy",
        "examples/wasm/nbody_gravity.ruchy",
        "examples/wasm/lorenz_attractor.ruchy",
        "examples/wasm/gray_scott_rd.ruchy",
        "examples/wasm/wave_2d_fdtd.ruchy",
        "examples/wasm/ising_2d.ruchy",
        "examples/wasm/lattice_boltzmann_1d.ruchy",
        "examples/wasm/kalman_1d.ruchy",
        "examples/wasm/pid_controller.ruchy",
        "examples/wasm/option_binomial.ruchy",
        "examples/wasm/signal_fir_filter.ruchy",
        "examples/wasm/markov_chain.ruchy",
        "examples/wasm/pendulum_rk4.ruchy",
        "examples/wasm/epidemic_sir.ruchy",
        "examples/wasm/lotka_volterra.ruchy",
        "examples/wasm/complex_oscillator.ruchy",
        "examples/wasm/ray_sphere_trace.ruchy",
        "examples/wasm/state_machine_fsm.ruchy",
        "examples/wasm/schrodinger_1d.ruchy",
        "examples/wasm/cellular_traffic.ruchy",
        "examples/wasm/particle_swarm_vec.ruchy",
        "examples/wasm/simpson_quadrature.ruchy",
        "examples/wasm/bisection_root.ruchy",
        "examples/wasm/spring_cloth_1d.ruchy",
        "examples/wasm/matrix_2d_stencil.ruchy",
        "examples/wasm/dft_spectrum.ruchy",
        "examples/wasm/monte_carlo_pi.ruchy",
        "examples/wasm/verlet_pendulum_2d.ruchy",
        "examples/wasm/pagerank_graph.ruchy",
        "examples/wasm/rk4_orbital_2body.ruchy",
        "examples/wasm/black_scholes_mc.ruchy",
        "examples/wasm/bezier_curve_eval.ruchy",
        "examples/wasm/huffman_tree_sum.ruchy",
        "examples/wasm/crc32_checksum.ruchy",
        "examples/wasm/k_means_1d.ruchy",
        "examples/wasm/gaussian_elim_3x3.ruchy",
        "examples/wasm/newton_raphson_sys.ruchy",
        "examples/wasm/prime_sieve_count.ruchy",
        "examples/wasm/runge_kutta_sir_age.ruchy",
        "examples/wasm/bellman_ford_path.ruchy",
        "examples/wasm/floyd_warshall_4x4.ruchy",
        "examples/wasm/knapsack_01_dp.ruchy",
        "examples/wasm/levenshtein_edit.ruchy",
        "examples/wasm/conjugate_gradient.ruchy",
        "examples/wasm/mandelbrot_escape.ruchy",
        "examples/wasm/fwht_transform.ruchy",
        "examples/wasm/viterbi_hmm.ruchy",
        "examples/wasm/qr_householder_3x3.ruchy",
        "examples/wasm/svd_2x2_jacobi.ruchy",
        "examples/wasm/advection_1d_upwind.ruchy",
        "examples/wasm/simplex_lp_2d.ruchy",
        "examples/wasm/cholesky_3x3_manual.ruchy",
        "examples/wasm/kalman_filter_1d.ruchy",
        "examples/wasm/romberg_integration.ruchy",
        "examples/wasm/dijkstra_6node.ruchy",
        "examples/wasm/power_iteration_3x3.ruchy",
        "examples/wasm/tridiagonal_thomas.ruchy",
        "examples/wasm/lagrange_interp.ruchy",
        "examples/wasm/gaussian_quadrature_5pt.ruchy",
        "examples/wasm/prim_mst_6node.ruchy",
        "examples/wasm/jacobi_iter_4x4.ruchy",
        "examples/wasm/gauss_seidel_4x4.ruchy",
        "examples/wasm/horner_poly_deriv.ruchy",
        "examples/wasm/median_of_nine.ruchy",
        "examples/wasm/bellman_opt_1d.ruchy",
        "examples/wasm/fft_radix2_8pt.ruchy",
        "examples/wasm/lu_decomp_3x3.ruchy",
        "examples/wasm/secant_root.ruchy",
        "examples/wasm/kmeans_2d_3cluster.ruchy",
        "examples/wasm/toposort_dag_6node.ruchy",
        "examples/wasm/crank_nicolson_1d.ruchy",
        "examples/wasm/chebyshev_eval.ruchy",
        "examples/wasm/brent_golden_min.ruchy",
        "examples/wasm/warshall_transitive.ruchy",
        "examples/wasm/rle_compress_checksum.ruchy",
        "examples/wasm/heapsort_10.ruchy",
        "examples/wasm/kmp_pattern_count.ruchy",
        "examples/wasm/newton_sqrt_batch.ruchy",
        "examples/wasm/simpson_2d_integral.ruchy",
        "examples/wasm/markov_stationary_4.ruchy",
        "examples/wasm/mergesort_8.ruchy",
        "examples/wasm/lcs_dp_6x6.ruchy",
        "examples/wasm/cubic_spline_eval.ruchy",
        "examples/wasm/newton_poly_complex.ruchy",
        "examples/wasm/floyd_cycle_rho.ruchy",
        "examples/wasm/quicksort_10.ruchy",
        "examples/wasm/convex_hull_area.ruchy",
        "examples/wasm/bessel_j0_series.ruchy",
        "examples/wasm/erf_taylor_approx.ruchy",
        "examples/wasm/levinson_durbin_4.ruchy",
        "examples/wasm/sobel_edge_5x5.ruchy",
        "examples/wasm/median_filter_1d.ruchy",
        "examples/wasm/ackermann_bounded.ruchy",
        "examples/wasm/extended_gcd_inv.ruchy",
        "examples/wasm/damped_spring_rk4.ruchy",
    ];
    for path in sims {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let prog = parse(&src).unwrap_or_else(|e| panic!("parse {path}: {e}"));
        let checked = check(&prog).unwrap_or_else(|e| panic!("check {path}: {e}"));
        let module = lower(&checked);
        let wasm = emit::emit_direct(&module, &[]).unwrap_or_else(|e| panic!("wasm {path}: {e}"));
        assert!(
            wasm.len() < 4096,
            "{path} exceeded 4 KiB budget: {} bytes",
            wasm.len()
        );
        assert!(
            !wasm.windows(4).any(|w| w == b"wasi"),
            "{path} leaked WASI import"
        );

        let mut vm_out = Vec::new();
        let mut vm_err = Vec::new();
        assert_eq!(
            cli::run(
                &[
                    "run".into(),
                    "--engine".into(),
                    "vm".into(),
                    "--format".into(),
                    "json".into(),
                    path.into(),
                ],
                &mut vm_out,
                &mut vm_err,
            ),
            0
        );
        let mut jit_out = Vec::new();
        let mut jit_err = Vec::new();
        assert_eq!(
            cli::run(
                &[
                    "run".into(),
                    "--engine".into(),
                    "jit".into(),
                    "--format".into(),
                    "json".into(),
                    path.into(),
                ],
                &mut jit_out,
                &mut jit_err,
            ),
            0
        );
        let vm_s = String::from_utf8(vm_out)
            .unwrap()
            .replace("\"engine\":\"vm\"", "\"engine\":\"X\"");
        let jit_s = String::from_utf8(jit_out)
            .unwrap()
            .replace("\"engine\":\"jit\"", "\"engine\":\"X\"");
        assert_eq!(vm_s, jit_s, "VM != JIT JSON output on {path}");
    }
}
