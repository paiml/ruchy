#!/usr/bin/env bash
# Validate README.md against the W3C SHACL shapes graph in contracts/readme-shape.shacl.ttl.
# Pure bash + awk (zero external dependencies). Reads all numeric thresholds and required
# sections directly from the .ttl SHACL shapes file (single source of truth).
#
# Usage:
#   bash scripts/verify-readme-shacl.sh [<readme.md>] [<shapes.shacl.ttl>]
#   bash scripts/verify-readme-shacl.sh --emit-ttl [<readme.md>]
#   bash scripts/verify-readme-shacl.sh --self-test

set -euo pipefail

shacl_limit() {
    local shapes="$1"
    local shape_name="$2"
    local path_name="$3"
    local pred="$4"
    awk -v sn="$shape_name" -v pn="$path_name" -v pr="$pred" '
        $0 ~ "^" sn "([[:space:]]|$)" { in_shape = 1; next }
        in_shape && /^[a-zA-Z0-9_-]+:[a-zA-Z0-9_-]+/ { in_shape = 0 }
        in_shape && $0 ~ "sh:path[[:space:]]+" pn { in_prop = 1; next }
        in_prop && /\]/ { in_prop = 0 }
        in_prop && $0 ~ pr "[[:space:]]+[0-9]+" {
            sub(".*" pr "[[:space:]]+", "")
            sub(/[^0-9].*/, "")
            print $0
            exit
        }
    ' "$shapes"
}

emit_ttl() {
    local md="$1"
    awk '
        BEGIN {
            print "@prefix readme: <https://paiml.com/ns/ruchy/readme#> ."
            print "@prefix xsd: <http://www.w3.org/2001/XMLSchema#> ."
            print ""
            in_code = 0; sec = 0; bul = 0; cell = 0; hero = 0; jargon = 0
        }
        {
            lines++
            if (/^```/) { in_code = !in_code; next }
            if (in_code) next
            if ($0 ~ /ruchy-hero\.svg/) hero++
            if (tolower($0) ~ /(septemmillennial|millennial yaml|quinquemillennial|quadrimillennial|apotheosis|sesquimillennial)/) jargon++
            if (/^## /) {
                sec++
                h = substr($0, 4)
                gsub(/"/, "\\\"", h)
                sec_h[sec] = h
                sec_len[sec] = length(substr($0, 4))
                next
            }
            if (/^- /) {
                bul++
                b = substr($0, 3)
                bul_len[bul] = length(b)
                bul_words[bul] = split(b, tmp, /[[:space:]]+/)
                next
            }
            if (/^\|/ && $0 !~ /^\|[-: |]+\|$/) {
                n = split($0, cols, "|")
                for (i = 2; i < n; i++) {
                    c = cols[i]
                    gsub(/^[[:space:]]+|[[:space:]]+$/, "", c)
                    cell++
                    cell_len[cell] = length(c)
                }
            }
        }
        END {
            printf "readme:thisDocument a readme:Document ;\n"
            printf "    readme:lineCount %d ;\n", lines
            printf "    readme:sectionCount %d ;\n", sec
            printf "    readme:heroImageCount %d ;\n", hero
            printf "    readme:bannedJargonCount %d .\n", jargon
            for (i = 1; i <= sec; i++) {
                printf "readme:section_%d a readme:Section ; readme:title \"%s\" ; readme:headingLength %d .\n", i, sec_h[i], sec_len[i]
            }
            for (i = 1; i <= bul; i++) {
                printf "readme:bullet_%d a readme:Bullet ; readme:wordCount %d ; readme:charLength %d .\n", i, bul_words[i], bul_len[i]
            }
            for (i = 1; i <= cell; i++) {
                printf "readme:cell_%d a readme:TableCell ; readme:charLength %d .\n", i, cell_len[i]
            }
        }
    ' "$md"
}

validate_readme() {
    local md="$1"
    local shapes="$2"
    local min_lines max_lines min_sec max_sec min_hero max_jargon
    local max_hlen max_pwords max_sbul max_bwords max_bchars max_cchars req_list

    [ -f "$md" ] || { echo "FAIL verify-readme-shacl: missing $md" >&2; return 1; }
    [ -f "$shapes" ] || { echo "FAIL verify-readme-shacl: missing shapes $shapes" >&2; return 1; }

    min_lines=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:lineCount" "sh:minInclusive")
    max_lines=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:lineCount" "sh:maxInclusive")
    min_sec=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:sectionCount" "sh:minInclusive")
    max_sec=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:sectionCount" "sh:maxInclusive")
    min_hero=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:heroImageCount" "sh:minInclusive")
    max_jargon=$(shacl_limit "$shapes" "readme:DocumentShape" "readme:bannedJargonCount" "sh:maxInclusive")
    max_hlen=$(shacl_limit "$shapes" "readme:SectionShape" "readme:headingLength" "sh:maxInclusive")
    max_pwords=$(shacl_limit "$shapes" "readme:SectionShape" "readme:paragraphMaxWords" "sh:maxInclusive")
    max_sbul=$(shacl_limit "$shapes" "readme:SectionShape" "readme:bulletCount" "sh:maxInclusive")
    max_bwords=$(shacl_limit "$shapes" "readme:BulletShape" "readme:wordCount" "sh:maxInclusive")
    max_bchars=$(shacl_limit "$shapes" "readme:BulletShape" "readme:charLength" "sh:maxInclusive")
    max_cchars=$(shacl_limit "$shapes" "readme:TableCellShape" "readme:charLength" "sh:maxInclusive")

    if [ -z "$max_lines" ] || [ -z "$max_bwords" ] || [ -z "$max_cchars" ]; then
        echo "FAIL verify-readme-shacl: anti-vacuity refused incomplete SHACL shapes graph $shapes" >&2
        return 1
    fi

    req_list=$(awk '
        /sh:path[[:space:]]+readme:requiredSection/ { in_req = 1; next }
        in_req && /\]/ { in_req = 0 }
        in_req && /sh:hasValue/ {
            s = $0
            sub(/.*sh:hasValue[[:space:]]+"/, "", s)
            sub(/".*/, "", s)
            if (out != "") out = out "|"
            out = out s
        }
        END { print out }
    ' "$shapes")

    awk \
        -v min_lines="$min_lines" -v max_lines="$max_lines" \
        -v min_sec="$min_sec" -v max_sec="$max_sec" \
        -v min_hero="$min_hero" -v max_jargon="$max_jargon" \
        -v max_hlen="$max_hlen" -v max_pwords="$max_pwords" -v max_sbul="$max_sbul" \
        -v max_bwords="$max_bwords" -v max_bchars="$max_bchars" -v max_cchars="$max_cchars" \
        -v req_list="$req_list" '
        function flush_para() {
            if (para_words > 0) {
                if (para_words > max_pwords) {
                    printf("SHACL VIOLATION [readme:SectionShape / readme:paragraphMaxWords] line %d: %d words > %d\n", para_start, para_words, max_pwords) > "/dev/stderr"
                    errs++
                }
                para_words = 0
            }
        }
        function flush_bullet() {
            if (in_bullet) {
                w = split(bul_txt, bw, /[[:space:]]+/)
                c = length(bul_txt)
                if (w > max_bwords) {
                    printf("SHACL VIOLATION [readme:BulletShape / readme:wordCount] line %d: %d words > %d\n", bul_line, w, max_bwords) > "/dev/stderr"
                    errs++
                }
                if (c > max_bchars) {
                    printf("SHACL VIOLATION [readme:BulletShape / readme:charLength] line %d: %d chars > %d\n", bul_line, c, max_bchars) > "/dev/stderr"
                    errs++
                }
                in_bullet = 0
                bul_txt = ""
            }
        }
        BEGIN {
            in_code = 0; lines = 0; sec = 0; hero = 0; jargon = 0; errs = 0
            cur_sbul = 0; para_words = 0; in_bullet = 0; bul_txt = ""
        }
        {
            lines++
            if (/^```/) {
                flush_para(); flush_bullet()
                in_code = !in_code
                next
            }
            if (in_code) next
            if ($0 ~ /ruchy-hero\.svg/) hero++
            if (tolower($0) ~ /(septemmillennial|millennial yaml|quinquemillennial|quadrimillennial|apotheosis|sesquimillennial)/) {
                printf("SHACL VIOLATION [readme:DocumentShape / readme:bannedJargonCount] line %d: banned jargon\n", NR) > "/dev/stderr"
                jargon++
                errs++
            }
            if (/^## /) {
                flush_para(); flush_bullet()
                if (sec > 0 && cur_sbul > max_sbul) {
                    printf("SHACL VIOLATION [readme:SectionShape / readme:bulletCount] section \"%s\": %d bullets > %d\n", cur_sec, cur_sbul, max_sbul) > "/dev/stderr"
                    errs++
                }
                sec++
                cur_sbul = 0
                cur_sec = substr($0, 4)
                seen_sec[cur_sec] = 1
                if (length(cur_sec) > max_hlen) {
                    printf("SHACL VIOLATION [readme:SectionShape / readme:headingLength] line %d: \"%s\" (%d > %d)\n", NR, cur_sec, length(cur_sec), max_hlen) > "/dev/stderr"
                    errs++
                }
                next
            }
            if (/^[[:space:]]*$/) {
                flush_para(); flush_bullet()
                next
            }
            if (/^- /) {
                flush_para(); flush_bullet()
                cur_sbul++
                in_bullet = 1
                bul_line = NR
                bul_txt = substr($0, 3)
                next
            }
            if (in_bullet && /^[[:space:]]+/) {
                t = $0
                sub(/^[[:space:]]+/, "", t)
                bul_txt = bul_txt " " t
                next
            }
            flush_bullet()
            if (/^\|/) {
                flush_para()
                if ($0 !~ /^\|[-: |]+\|$/) {
                    n = split($0, cols, "|")
                    for (i = 2; i < n; i++) {
                        cell = cols[i]
                        gsub(/^[[:space:]]+|[[:space:]]+$/, "", cell)
                        if (length(cell) > max_cchars) {
                            printf("SHACL VIOLATION [readme:TableCellShape / readme:charLength] line %d col %d: %d chars > %d\n", NR, i - 1, length(cell), max_cchars) > "/dev/stderr"
                            errs++
                        }
                    }
                }
                next
            }
            if (/^<|^\[!\[|^>/) {
                flush_para()
                next
            }
            if (para_words == 0) para_start = NR
            para_words += split($0, pw, /[[:space:]]+/)
        }
        END {
            flush_para(); flush_bullet()
            if (sec > 0 && cur_sbul > max_sbul) {
                printf("SHACL VIOLATION [readme:SectionShape / readme:bulletCount] section \"%s\": %d bullets > %d\n", cur_sec, cur_sbul, max_sbul) > "/dev/stderr"
                errs++
            }
            if (lines < min_lines || lines > max_lines) {
                printf("SHACL VIOLATION [readme:DocumentShape / readme:lineCount]: %d not in [%d, %d]\n", lines, min_lines, max_lines) > "/dev/stderr"
                errs++
            }
            if (sec < min_sec || sec > max_sec) {
                printf("SHACL VIOLATION [readme:DocumentShape / readme:sectionCount]: %d not in [%d, %d]\n", sec, min_sec, max_sec) > "/dev/stderr"
                errs++
            }
            if (hero < min_hero) {
                printf("SHACL VIOLATION [readme:DocumentShape / readme:heroImageCount]: %d < %d\n", hero, min_hero) > "/dev/stderr"
                errs++
            }
            nreq = split(req_list, reqs, "|")
            for (i = 1; i <= nreq; i++) {
                if (reqs[i] != "" && !(reqs[i] in seen_sec)) {
                    printf("SHACL VIOLATION [readme:DocumentShape / readme:requiredSection]: missing \"## %s\"\n", reqs[i]) > "/dev/stderr"
                    errs++
                }
            }
            if (errs > 0) {
                printf("FAIL verify-readme-shacl: %d SHACL violation(s) (sh:conforms false)\n", errs) > "/dev/stderr"
                exit 1
            }
            printf("PASS verify-readme-shacl: sh:conforms true (lines=%d, sections=%d, shapes=%s)\n", lines, sec, "contracts/readme-shape.shacl.ttl")
        }
    ' "$md"
}

self_test() {
    local tmp shapes
    shapes="contracts/readme-shape.shacl.ttl"
    tmp=$(mktemp -d)
    if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
        echo "SELF-TEST FAIL: invalid temp dir" >&2
        exit 1
    fi
    trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

    # 1. Empty/vacuous README must fail
    : > "$tmp/empty.md"
    if validate_readme "$tmp/empty.md" "$shapes" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: empty README was accepted" >&2
        exit 1
    fi

    # 2. Stream-of-consciousness bullet (> 35 words) must fail
    cp README.md "$tmp/long_bullet.md"
    printf '\n- one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty twentyone twentytwo twentythree twentyfour twentyfive twentysix twentyseven twentyeight twentynine thirty thirtyone thirtytwo thirtythree thirtyfour thirtyfive thirtysix\n' >> "$tmp/long_bullet.md"
    if validate_readme "$tmp/long_bullet.md" "$shapes" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: >35-word stream-of-consciousness bullet was accepted" >&2
        exit 1
    fi

    # 3. Oversized table cell (> 120 chars) must fail
    cp README.md "$tmp/long_cell.md"
    printf '\n| `ruchy x` | aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa |\n' >> "$tmp/long_cell.md"
    if validate_readme "$tmp/long_cell.md" "$shapes" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: >120-char table cell was accepted" >&2
        exit 1
    fi

    # 4. Banned wave jargon must fail
    cp README.md "$tmp/jargon.md"
    printf '\n- Septemmillennial wave hype\n' >> "$tmp/jargon.md"
    if validate_readme "$tmp/jargon.md" "$shapes" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: banned jargon was accepted" >&2
        exit 1
    fi

    # 5. Missing required section must fail
    sed 's/^## Documentation$/## Misc/' README.md > "$tmp/missing_sec.md"
    if validate_readme "$tmp/missing_sec.md" "$shapes" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: missing required section was accepted" >&2
        exit 1
    fi

    echo "SELF-TEST OK: verify-readme-shacl assertions passed (5/5)"
}

case "${1:-}" in
    --self-test) self_test ;;
    --emit-ttl) emit_ttl "${2:-README.md}" ;;
    *) validate_readme "${1:-README.md}" "${2:-contracts/readme-shape.shacl.ttl}" ;;
esac
