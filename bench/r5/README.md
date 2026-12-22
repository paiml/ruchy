# R3 and R5 benchmark set (not frozen)

Programs for requirements R3 and R5 of
`docs/specifications/ruchy-5.0-diet.md`: how soon `ruchy run` shows the
result of an edit, and how fast its machine code runs.

The set is 12 programs. Eight come from `corpus/`: `calls`, `cholesky`,
`float`, `fold`, `list`, `loop`, `record` and `vector`. Four are here:
`collatz`, `gather`, `matmul` and `sieve`. Each has a reference in safe
Rust that uses only `std` and prints the same value. The one for
`cholesky` is here, the others are next to their programs.

One author wrote both sides. The set is not frozen until two people who
wrote neither side have reviewed it.

## How to measure

On a quiet host, held to one core `N`:

```
taskset -c N cargo test --release --test r5 -- --ignored --nocapture --test-threads=1
taskset -c N cargo test --release --test r3 -- --ignored --nocapture
taskset -c N cargo test --release --lib the_rate_of_code_generation -- --ignored --nocapture
```

The first two print their numbers on any host, but give no verdict where
the 1-minute load at the start is 1.0 or more, or where the run is not
held to one core.

- **R5, machine code**: each engine runs a program 5 times and the median
  counts. The geometric mean over the set must be at least 3 times the
  speed of the interpreter, and no program may take longer than its limit
  in `absolute.tsv`.
- **R5, first result**: from the start of the process to the first byte
  it prints, the median of 50 starts, under 10 ms.
- **R5, code generation**: at least 1,000,000 operations of the
  intermediate representation a second on one core.
- **R3**: a number in `main` is edited 10 times. The time from the edit to
  the result, the median, must be less with `ruchy run` than with
  `cargo build --release` and a run of the reference, with and without
  incremental compilation.

`absolute.tsv` holds the longest a program may take on a kind of machine,
a tenth more than it took there on a quiet host. The limits were taken
from the machine code of v5.21.0, not of an earlier release, so they
guard against getting slower from here and say nothing about the past.
There are none for x86-64 yet: no quiet x86-64 host has been measured,
and the test fails there.

## Results on arm64

Cortex-X925, one core, 2026-12-22, load 0.70 to 0.73 at the start.

R5 is met: the geometric mean is 8.30 times the interpreter, every
program is within its limit, the first result comes after 0.61 ms, and
5,531,055 operations a second become machine code (4,631,609 with the
bytecode they are made from).

| Program | Interpreter, ms | Machine code, ms | Times |
|---|---|---|---|
| `calls` | 48.27 | 4.77 | 10.11 |
| `cholesky` | 5.15 | 3.35 | 1.54 |
| `collatz` | 211.47 | 12.73 | 16.62 |
| `float` | 371.70 | 22.24 | 16.71 |
| `fold` | 61.20 | 34.01 | 1.80 |
| `gather` | 34.38 | 2.63 | 13.06 |
| `list` | 167.51 | 44.40 | 3.77 |
| `loop` | 427.91 | 24.83 | 17.23 |
| `matmul` | 40.04 | 2.29 | 17.49 |
| `record` | 88.41 | 27.00 | 3.27 |
| `sieve` | 31.58 | 1.91 | 16.51 |
| `vector` | 43.51 | 2.55 | 17.09 |

`cholesky` and `fold` gain least. `cholesky` spends its time in a
built-in that both engines call, and the machine code of `fold` goes
through the interpreter's `fold` for every element.

R3 is met: `ruchy run` is sooner than cargo on every program, by 1.8
times on `list` at the least. The last column divides the faster of the
two cargo builds by `ruchy run`.

| Program | `ruchy run`, ms | cargo, ms | cargo, incremental, ms | Reference alone, ms | Times |
|---|---|---|---|---|---|
| `calls` | 7.0 | 68.0 | 68.4 | 0.5 | 9.7 |
| `cholesky` | 4.1 | 79.2 | 78.7 | 0.3 | 19.3 |
| `collatz` | 13.6 | 72.1 | 76.1 | 1.4 | 5.3 |
| `float` | 23.6 | 73.4 | 75.7 | 6.6 | 3.1 |
| `fold` | 35.3 | 76.7 | 77.1 | 0.8 | 2.2 |
| `gather` | 3.6 | 84.7 | 81.1 | 0.8 | 22.4 |
| `list` | 48.0 | 89.1 | 86.6 | 11.9 | 1.8 |
| `loop` | 26.3 | 74.3 | 75.9 | 3.2 | 2.8 |
| `matmul` | 3.3 | 93.3 | 98.6 | 0.3 | 28.4 |
| `record` | 27.2 | 70.0 | 72.0 | 0.5 | 2.6 |
| `sieve` | 4.0 | 81.1 | 82.1 | 0.7 | 20.5 |
| `vector` | 3.3 | 77.4 | 77.6 | 0.5 | 23.1 |

The references themselves run faster than `ruchy run` on every program.
R3 is about the time from an edit to its result, which for cargo is
mostly the build.
