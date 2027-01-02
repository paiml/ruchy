# Ruchy 5.0 Tutorials

Every example in `docs/tutorials/examples/` is verified against the `ruchy 5.x`
binary by `scripts/verify-tutorials.sh`.

## 1. Basics: Functions, Loops, and `let mut`

File: `examples/01_basics.ruchy` (output: `385`)

```ruchy
def square (x : Int) : Int := x * x

def main : Int :=
  let mut acc := 0
  for i in 1..11 do
    acc := acc + square i
  acc
```

Run: `ruchy run docs/tutorials/examples/01_basics.ruchy`

## 2. Sum Types, Exhaustive `match`, and `total def`

File: `examples/02_types_and_total.ruchy` (output: `55`)

```ruchy
type Shape := | Circle Int | Rect Int Int

total def fact (n : Nat) : Nat :=
  match n
  | 0 => 1
  | k + 1 => (k + 1) * fact k

def area_bound (s : Shape) : Int :=
  match s
  | Circle r => 3 * r * r
  | Rect w h => w * h

def main : Int :=
  let a := area_bound (Rect 6 7)
  let b := area_bound (Circle 2)
  a + b + (if fact 5 == 120 then 1 else 0)
```

## 3. Contracts (`requires`) and `Fin n` Safe Indexing

File: `examples/03_contracts_and_fin.ruchy` (output: `10.0`)

```ruchy
def clamped_sum (a : Vec f64 n) (k : Fin n) : f64
  requires a.len > 0 :=
  a[k] + sum a

def main : f64 :=
  let v := [2.0, 2.0, 2.0, 2.0]
  clamped_sum v (fin v 2)
```

Inspect obligations: `ruchy prove docs/tutorials/examples/03_contracts_and_fin.ruchy`

## 4. Built-In `aprender 0.82.0` Prelude

File: `examples/04_aprender_prelude.ruchy` (output: `4.0`)

```ruchy
def main : f64 :=
  match cholesky [4.0, 2.0, 2.0, 5.0] 2
  | Ok l => l[0] + l[3]
  | Err _ => 0.0
```

## 5. Built-In Unit Testing (`ruchy test`)

File: `examples/05_tests.ruchy`

```ruchy
def add (a : Int) (b : Int) : Int := a + b

def test_add_positive : Bool := add 20 22 == 42

def test_add_zero : Bool := add 7 0 == 7

def main : Int := add 20 22
```

Run tests: `ruchy test docs/tutorials/examples/05_tests.ruchy`

## 6. Three Skins (Terse, YAML, and English: Written `.en` & Spoken `.voice`)

Files: `examples/06_skins.{ruchy,yaml,en,voice}` — all three skins (including
both written and spoken English forms) lower to byte-identical canonical IR
(`ruchy ir`).

## 7. Pure-YAML Provable ML Kernel & Deterministic Sim Bake (`ruchy bake`)

File: `examples/07_yaml_bake_kernel.yaml` (output: `1.1525744017685635`)

```yaml
---
def: gated_activation
args:
  x: f64
  g: f64
returns: f64
total: true
body: |
  gelu_f64 x + silu_f64 g
---
def: main
returns: f64
export: true
total: true
body: |
  gated_activation 1.0 0.5
```

Bake & verify: `ruchy bake --out /tmp/kernel-bundle docs/tutorials/examples/07_yaml_bake_kernel.yaml && ruchy bake --verify /tmp/kernel-bundle`

## 8. Mixed-Precision FP32/FP64 & Self-Improving `.apr` RL Policy (`ruchy policy`)

File: `examples/08_mixed_precision_shader.ruchy` (output: `2.921350344873795`)

```ruchy
def main : f64 :=
  let h := f32_to_f64 (hypot_f32 (f64_to_f32 3.0) (f64_to_f32 4.0))
  lerp_f64 h (erf_f64 1.0) 0.5
```

Train, verify, evaluate & run with policy:
```bash
ruchy policy --train /tmp/tuner.apr docs/tutorials/examples/08_mixed_precision_shader.ruchy
ruchy policy --verify /tmp/tuner.apr
ruchy run --policy /tmp/tuner.apr docs/tutorials/examples/08_mixed_precision_shader.ruchy
```

## Verification

```bash
RUCHY=/path/to/ruchy ./scripts/verify-tutorials.sh --self-test
RUCHY=/path/to/ruchy ./scripts/verify-tutorials.sh
```

## 9. Faster/Safer Generated Rust (`ruchy build`), Embedded LM (`ruchy lm`), Two-Binary Self-Play & Hugging Face Export

See [`examples/09_lm_vs_rust_and_bake.ruchy`](examples/09_lm_vs_rust_and_bake.ruchy):

```bash
# 1. Build a compact, bounds-elided native binary (and compare against 30 Rust baselines in examples/vs_rust/)
ruchy build --size --prove -o /tmp/dot4 docs/tutorials/examples/09_lm_vs_rust_and_bake.ruchy
/tmp/dot4

# 2. Bake a zero-framework offline HTML5 Canvas + <4 KiB Direct WASM replay host
ruchy bake --strict --html /tmp/paddle.html examples/yaml/sovereign_paddle_game.yaml

# 3. Pretrain the embedded deterministic causal Transformer LM & run two-binary self-play
ruchy lm --init /tmp/init.apr --seed 42
ruchy lm --pretrain /tmp/init.apr corpus --steps 32 --out /tmp/teacher.apr
ruchy lm --self-play /tmp/teacher.apr /tmp/teacher.apr --rounds 8 --out /tmp/promoted.apr

# 4. Package a SHA-256-sealed Hugging Face model + dataset bundle
ruchy run scripts/export-hf-bundle.ruchy -- --out /tmp/hf-bundle --lm /tmp/promoted.apr
```

## 10. 5-Artifact Teacher/Student Self-Play (`.ruchy`, `.rs`, `.lean`, `.rt`, `.contract.yaml`) & Hot-Loop Speedups

See [`examples/10_self_play_5_artifacts_and_speedup.ruchy`](examples/10_self_play_5_artifacts_and_speedup.ruchy):

```bash
# 1. Run two-binary self-play emitting all 5 artifacts + SHA-256-sealed triples.jsonl
ruchy lm --init /tmp/init.apr --seed 42
ruchy lm --self-play /tmp/init.apr /tmp/init.apr --rounds 6 --out /tmp/out.apr --emit-dir /tmp/triples

# 2. Package the full 1,071-file verified corpus + 5-tuple self-play manifest for Hugging Face
ruchy run scripts/export-hf-bundle.ruchy -- --out /tmp/hf-bundle --lm /tmp/out.apr --triples /tmp/triples

# 3. Verify the dual-host median-of-11 hot-loop runtime speedup receipt (x86_64 + ARM64)
bash scripts/verify-vs-rust-speedup.sh --self-test
bash scripts/verify-vs-rust-speedup.sh
```

## 11. Pure-YAML `< 2 KiB` Direct WASM ML Kernels & HTML5 Canvas Sim/Shader Bake

File: [`examples/11_pure_yaml_ml_kernels_and_html_bake.yaml`](examples/11_pure_yaml_ml_kernels_and_html_bake.yaml)

```bash
# 1. Run and verify zero-FMA deterministic output
ruchy run docs/tutorials/examples/11_pure_yaml_ml_kernels_and_html_bake.yaml

# 2. Bake a < 2 KiB Direct WASM ML inference/fine-tuning kernel bundle (verified byte-identical x86_64 == ARM64)
ruchy bake --out /tmp/adamw-bundle examples/yaml/sovereign_adamw_finetune_step.yaml
ruchy bake --verify /tmp/adamw-bundle

# 3. Bake a zero-framework offline HTML5 Canvas + < 2 KiB Direct WASM game/sim/shader
ruchy bake --strict --html /tmp/breakout.html examples/yaml/sovereign_breakout_game.yaml
ruchy bake --strict --html /tmp/nbody.html examples/yaml/sovereign_nbody_leapfrog_sim.yaml
```
