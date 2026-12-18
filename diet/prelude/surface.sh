#!/usr/bin/env bash
# Lists the public functions of the five dependency-free aprender crates,
# one per line, as `crate::file::[Type::]name`. A function of a public
# trait is listed under the trait. Test modules are left out.
#
# usage: surface.sh <aprender checkout> > surface.txt
set -euo pipefail

src="${1:?usage: surface.sh <aprender checkout>}"
rev="$(git -C "${src}" rev-parse HEAD)"
printf '# aprender %s\n' "${rev}"
for crate in tensor rand solve sparse fft; do
    dir="${src}/crates/aprender-${crate}/src"
    find "${dir}" -name '*.rs' -print | LC_ALL=C sort | while IFS= read -r file; do
        stem="$(basename "${file}" .rs)"
        awk -v prefix="${crate}::${stem}" '
            # What follows the generic parameters of an `impl`; they nest.
            function after_generics(s,   depth, i, c) {
                if (substr(s, 1, 1) != "<") return s
                depth = 0
                for (i = 1; i <= length(s); i++) {
                    c = substr(s, i, 1)
                    if (c == "<") depth++
                    if (c == ">" && --depth == 0) return substr(s, i + 1)
                }
                return ""
            }
            /^#\[cfg\(test\)\]/ { gated = 1; next }
            gated && /^mod [a-z_]+ *\{/ { gated = 0; skipping = 1; next }
            skipping && /^}/ { skipping = 0; next }
            skipping { next }
            gated && (/^ *$/ || /^#\[/) { next }
            { gated = 0 }
            /^impl/ {
                line = $0
                sub(/^impl/, "", line)
                line = after_generics(line)
                sub(/^ */, "", line)
                if (line ~ / for /) { owner = ""; in_block = 1; next }
                sub(/[<{ ].*$/, "", line)
                owner = line; in_block = 1; next
            }
            /^pub trait / {
                line = $0
                sub(/^pub trait */, "", line)
                sub(/[<:{ ].*$/, "", line)
                owner = line; in_block = 2; next
            }
            /^}/ { owner = ""; in_block = 0; next }
            {
                line = $0
                public = (line ~ /^ *pub ((const|async|unsafe|extern "[^"]*") )*fn /)
                in_trait = (in_block == 2 && line ~ /^ *((const|async|unsafe) )*fn /)
                if (!public && !in_trait) next
                sub(/^ *(pub )?((const|async|unsafe|extern "[^"]*") )*fn */, "", line)
                sub(/[<(].*$/, "", line)
                if (in_block && owner == "") next
                if (in_block) print prefix "::" owner "::" line
                else print prefix "::" line
            }
        ' "${file}"
    done
done
