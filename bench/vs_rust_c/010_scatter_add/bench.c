#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { SLOTS = 64 };
    uint64_t ledger[SLOTS] = {0};
    for (int ev = 0; ev < 1024; ++ev) {
        int target = (ev * 29 + 13) % SLOTS;
        uint64_t payload = (uint64_t)((ev % 31) + 2);
        ledger[target] += payload;
    }
    uint64_t hash = 0;
    for (int s = 0; s < SLOTS; ++s) {
        hash += ledger[s] * (uint64_t)(s + 3);
    }
    printf("%llu\n", (unsigned long long)hash);
    return 0;
}
