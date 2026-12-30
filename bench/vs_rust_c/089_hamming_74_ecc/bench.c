#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t bits[8] = {0};
    uint64_t recovered_sum = 0;
    uint64_t fixed_count = 0;
    for (uint64_t msg_id = 0; msg_id < 512; ++msg_id) {
        uint64_t nibble = (msg_id * 11 + 5) % 16;
        uint64_t d1 = nibble % 2;
        uint64_t d2 = (nibble / 2) % 2;
        uint64_t d3 = (nibble / 4) % 2;
        uint64_t d4 = (nibble / 8) % 2;
        bits[1] = (d1 + d2 + d4) % 2;
        bits[2] = (d1 + d3 + d4) % 2;
        bits[3] = d1;
        bits[4] = (d2 + d3 + d4) % 2;
        bits[5] = d2;
        bits[6] = d3;
        bits[7] = d4;
        uint64_t err_pos = (msg_id * 3 + 1) % 8;
        if (err_pos >= 1) {
            bits[err_pos] = 1 - bits[err_pos];
        }
        uint64_t s1 = (bits[1] + bits[3] + bits[5] + bits[7]) % 2;
        uint64_t s2 = (bits[2] + bits[3] + bits[6] + bits[7]) % 2;
        uint64_t s4 = (bits[4] + bits[5] + bits[6] + bits[7]) % 2;
        uint64_t syndrome = s1 + s2 * 2 + s4 * 4;
        if (syndrome >= 1 && syndrome <= 7) {
            bits[syndrome] = 1 - bits[syndrome];
            fixed_count += 1;
        }
        uint64_t decoded = bits[3] + bits[5] * 2 + bits[6] * 4 + bits[7] * 8;
        recovered_sum += decoded * ((msg_id % 9) + 1);
    }
    printf("%" PRIu64 "\n", recovered_sum * 1000 + fixed_count);
    return 0;
}
