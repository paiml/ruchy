#include <math.h>
#include <stdio.h>

static double rmsnorm_row(const double *hidden, const double *gamma, int row_off, int dim) {
    double sq_sum = 0.0;
    for (int d = 0; d < dim; ++d) {
        double v = hidden[row_off + d];
        sq_sum += v * v;
    }
    double inv_rms = 1.0 / sqrt(sq_sum / (double)dim + 1.0e-6);
    double row_out = 0.0;
    for (int d = 0; d < dim; ++d) {
        double normed = hidden[row_off + d] * inv_rms * gamma[d];
        row_out += normed * (double)(d % 7 + 1);
    }
    return row_out;
}

int main(void) {
    enum { SEQ = 16, DIM = 64 };
    double hidden[SEQ * DIM];
    double gamma[DIM];
    for (int d = 0; d < DIM; ++d) {
        gamma[d] = 0.75 + (double)((d * 5 + 1) % 11) * 0.05;
    }
    for (int t = 0; t < SEQ; ++t) {
        for (int d = 0; d < DIM; ++d) {
            hidden[t * DIM + d] = (double)((t * 31 + d * 13 + 7) % 53) * 0.1 - 2.5;
        }
    }
    double total = 0.0;
    for (int t = 0; t < SEQ; ++t) {
        total += rmsnorm_row(hidden, gamma, t * DIM, DIM);
    }
    printf("%.1f\n", rint(total * 1000.0));
    return 0;
}
