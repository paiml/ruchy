#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

static uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

int main(void) {
    uint32_t w[64];
    for (uint32_t i = 0; i < 16; ++i) {
        w[i] = (uint32_t)((uint64_t)i * 2654435761ull + 1013904223ull);
    }
    for (int i = 16; i < 64; ++i) {
        uint32_t w15 = w[i - 15];
        uint32_t s0 = rotr32(w15, 7u) ^ rotr32(w15, 18u) ^ (w15 >> 3);
        uint32_t w2 = w[i - 2];
        uint32_t s1 = rotr32(w2, 17u) ^ rotr32(w2, 19u) ^ (w2 >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = 0x6a09e667u;
    uint32_t b = 0xbb67ae85u;
    uint32_t c = 0x3c6ef372u;
    uint32_t d = 0xa54ff53au;
    uint32_t e = 0x510e527fu;
    uint32_t f = 0x9b05688cu;
    uint32_t g = 0x1f83d9abu;
    uint32_t h = 0x5be0cd19u;
    for (uint32_t r = 0; r < 64; ++r) {
        uint32_t k_r = 1116352408u + r * 39724107u;
        uint32_t big_s1 = rotr32(e, 6u) ^ rotr32(e, 11u) ^ rotr32(e, 25u);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + big_s1 + ch + k_r + w[r];
        uint32_t big_s0 = rotr32(a, 2u) ^ rotr32(a, 13u) ^ rotr32(a, 22u);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = big_s0 + maj;
        h = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }
    uint32_t h0 = 0x6a09e667u + a;
    uint32_t h1 = 0xbb67ae85u + b;
    uint32_t h2 = 0x3c6ef372u + c;
    uint32_t h3 = 0xa54ff53au + d;
    printf("%" PRIu32 "\n", (h0 ^ h1) ^ (h2 ^ h3));
    return 0;
}
