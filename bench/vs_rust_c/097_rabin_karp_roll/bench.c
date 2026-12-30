#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

enum { HAY_LEN = 512, NDL_LEN = 8 };

static int exact_match(const uint64_t haystack[HAY_LEN], const uint64_t needle[NDL_LEN],
                       int start) {
    for (int k = 0; k < NDL_LEN; ++k) {
        if (haystack[start + k] != needle[k]) return 0;
    }
    return 1;
}

static void init_inputs(uint64_t needle[NDL_LEN], uint64_t haystack[HAY_LEN]) {
    for (int k = 0; k < NDL_LEN; ++k) {
        needle[k] = (uint64_t)(((k * 3 + 2) % 7) + 1);
    }
    for (int i = 0; i < HAY_LEN; ++i) {
        int slot = i % 29;
        haystack[i] = (slot < NDL_LEN) ? needle[slot] : (uint64_t)(((i * 11 + 4) % 7) + 1);
    }
}

int main(void) {
    const uint64_t base = 31u;
    const uint64_t prime = 1000000007u;
    uint64_t needle[NDL_LEN];
    uint64_t haystack[HAY_LEN];
    init_inputs(needle, haystack);
    uint64_t high_pow = 1;
    for (int k = 1; k < NDL_LEN; ++k) high_pow = (high_pow * base) % prime;
    uint64_t ndl_hash = 0;
    uint64_t win_hash = 0;
    for (int k = 0; k < NDL_LEN; ++k) {
        ndl_hash = (ndl_hash * base + needle[k]) % prime;
        win_hash = (win_hash * base + haystack[k]) % prime;
    }
    uint64_t verified_hits = 0;
    uint64_t idx_sum = 0;
    int windows = HAY_LEN - NDL_LEN + 1;
    for (int start = 0; start < windows; ++start) {
        if (win_hash == ndl_hash && exact_match(haystack, needle, start)) {
            verified_hits += 1;
            idx_sum += (uint64_t)start;
        }
        if (start + NDL_LEN < HAY_LEN) {
            uint64_t lead = (haystack[start] * high_pow) % prime;
            uint64_t sub = (win_hash + prime - lead) % prime;
            win_hash = (sub * base + haystack[start + NDL_LEN]) % prime;
        }
    }
    printf("%" PRIu64 "\n", verified_hits * 100000u + idx_sum + (win_hash % 997u));
    return 0;
}
