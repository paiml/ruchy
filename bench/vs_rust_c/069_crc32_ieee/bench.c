#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint32_t poly = 0xedb88320u;
    uint32_t crc = 0xffffffffu;
    for (uint32_t idx = 0; idx < 128; ++idx) {
        uint32_t msg_byte = (idx * 73u + 41u) & 0xffu;
        crc ^= msg_byte;
        for (int bit = 0; bit < 8; ++bit) {
            if ((crc & 1u) == 1u) {
                crc = (crc >> 1) ^ poly;
            } else {
                crc >>= 1;
            }
        }
    }
    printf("%" PRIu32 "\n", ~crc);
    return 0;
}
