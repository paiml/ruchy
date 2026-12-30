#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { LEN = 64 };
    uint64_t keys[LEN];
    for (int i = 0; i < LEN; ++i) {
        keys[i] = (uint64_t)((i * 53 + 29) % 251);
    }
    for (int pass = 0; pass < 64; ++pass) {
        int parity = pass % 2;
        for (int pair = 0; pair < 32; ++pair) {
            int left = pair * 2 + parity;
            if (left + 1 < LEN && keys[left] > keys[left + 1]) {
                uint64_t tmp = keys[left];
                keys[left] = keys[left + 1];
                keys[left + 1] = tmp;
            }
        }
    }
    uint64_t weighted = 0;
    for (int i = 0; i < LEN; ++i) {
        weighted += keys[i] * (uint64_t)(i + 1);
    }
    printf("%llu\n", (unsigned long long)weighted);
    return 0;
}
