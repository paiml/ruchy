# WebAssembly

`ruchy wasm <file>` packs a checked program into the ruchy runtime built
for `wasm32-wasip1`. `build.sh` builds that runtime; the variable
`RUCHY_WASM_RUNTIME` names it to `ruchy wasm`.

No WebAssembly runtime is in the build of ruchy. The tests that run a
module (`tests/wasm.rs`, ignored unless asked for) use one outside
binary, pinned in `runtime.pin`, and named to them by the variable
`RUCHY_WASMTIME`:

    wasm/build.sh
    RUCHY_WASM_RUNTIME=$PWD/target/wasm32-wasip1/release/ruchy.wasm \
    RUCHY_WASMTIME=/path/to/wasmtime \
    cargo test --test wasm -- --ignored

## Stack

The runtime is linked with 64 MiB of stack in its own memory. The host
keeps a second stack for calls, and the module needs room there too:
the program is parsed and checked again when the module starts, and
those passes are recursive. A sum of 999 terms inside 60 `if`s needs
between 512 KiB and 2 MiB of it. wasmtime gives 512 KiB by default, so
for such a program it is run with `-W max-wasm-stack=4194304`, as the
tests run it. A module that has too little stack traps; it does not
print a wrong answer.
