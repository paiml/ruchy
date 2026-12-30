#include <math.h>
#include <stdint.h>
#include <stdio.h>

static double decode_fp16(uint16_t bits) {
    uint16_t sign_bit = (bits >> 15) & 1u;
    uint16_t exp_field = (bits >> 10) & 0x1fu;
    uint16_t mant_field = bits & 0x3ffu;
    double mag;
    if (exp_field == 31u) {
        mag = 0.0;
    } else if (exp_field == 0u) {
        mag = (double)mant_field * pow(2.0, -24.0);
    } else {
        double e_unbiased = (double)exp_field - 15.0;
        mag = (1.0 + (double)mant_field / 1024.0) * pow(2.0, e_unbiased);
    }
    return (sign_bit == 1u) ? -mag : mag;
}

int main(void) {
    double total_decoded = 0.0;
    for (int sample = 0; sample < 512; ++sample) {
        int s = (sample / 256) % 2;
        int e = (sample * 5 + 3) % 20;
        int m = (sample * 73 + 19) % 1024;
        uint16_t half_bits = (uint16_t)(s * 32768 + e * 1024 + m);
        total_decoded += decode_fp16(half_bits);
    }
    printf("%.1f\n", rint(total_decoded * 64.0));
    return 0;
}
