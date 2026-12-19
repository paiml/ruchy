# Ruchy 5.0 proof

> **Experimental.** Ruchy 5.0 is a full rewrite and is subject to change. Pin your version.

One script checks every claim in the Ruchy 5.0 announcement, from a bare
machine to each example. It installs `ruchy =5.0.0` from crates.io into a
scratch folder (and a private Rust toolchain if you have none), runs every
example, and prints each source file and its real output.

```
bash prove-ruchy-5.sh
```

If your machine refuses temp files on the root disk:

```
WORK_BASE=/path/on/a/data/disk bash prove-ruchy-5.sh
```

`isqrt.yaml` is the contract shown in the demo video. The script checks that it
is byte-identical to the copy it runs.

## What the demo video types

The video is a real terminal recording of this repo at a pinned commit. These
are the only things typed in it:

```
vim -R isqrt.yaml
:q
bash prove-ruchy-5.sh
```

Exit codes: 0 all checks pass, 1 a check failed, 2 a prerequisite is missing.
