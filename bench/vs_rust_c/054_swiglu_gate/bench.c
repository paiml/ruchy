#include <math.h>
#include <stdio.h>

static double swiglu_elem(double gate_v, double up_v) {
    double swish = gate_v / (1.0 + exp(-gate_v));
    return swish * up_v;
}

int main(void) {
    enum { FFN_DIM = 1024 };
    double gate_buf[FFN_DIM];
    double up_buf[FFN_DIM];
    for (int k = 0; k < FFN_DIM; ++k) {
        gate_buf[k] = (double)((k * 19 + 3) % 67) * 0.12 - 4.0;
        up_buf[k] = (double)((k * 23 + 11) % 59) * 0.1 - 2.9;
    }
    double ffn_out = 0.0;
    for (int k = 0; k < FFN_DIM; ++k) {
        double act = swiglu_elem(gate_buf[k], up_buf[k]);
        double proj_w = (double)((k * 7 + 1) % 13) * 0.05 - 0.3;
        ffn_out += act * proj_w;
    }
    printf("%.1f\n", rint(ffn_out * 1000.0));
    return 0;
}
