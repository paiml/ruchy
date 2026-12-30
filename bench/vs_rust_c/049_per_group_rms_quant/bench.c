#include <math.h>
#include <stdio.h>

static double group_rms_quant_fidelity(const double *vec, int base, int gsz) {
    double ms = 0.0;
    for (int i = 0; i < gsz; ++i) {
        double x = vec[base + i];
        ms += x * x;
    }
    double rms = sqrt(ms / (double)gsz + 1.0e-5);
    double dot_prod = 0.0;
    for (int i = 0; i < gsz; ++i) {
        double norm_x = vec[base + i] / rms;
        double q4 = rint(norm_x * 3.5);
        if (q4 < -7.0) q4 = -7.0;
        if (q4 > 7.0) q4 = 7.0;
        double recon = (q4 / 3.5) * rms;
        dot_prod += vec[base + i] * recon;
    }
    return dot_prod;
}

int main(void) {
    enum { GROUPS = 64, GSZ = 16 };
    double acts[GROUPS * GSZ];
    for (int g = 0; g < GROUPS; ++g) {
        for (int i = 0; i < GSZ; ++i) {
            acts[g * GSZ + i] = (double)((g * 37 + i * 13 + 5) % 61) * 0.0625 - 1.875;
        }
    }
    double fidelity = 0.0;
    for (int g = 0; g < GROUPS; ++g) {
        fidelity += group_rms_quant_fidelity(acts, g * GSZ, GSZ);
    }
    printf("%.1f\n", rint(fidelity * 100.0));
    return 0;
}
