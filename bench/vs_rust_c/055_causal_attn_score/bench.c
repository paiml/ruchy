#include <math.h>
#include <stdio.h>

int main(void) {
    enum { SEQ = 16, D_HEAD = 16 };
    double inv_sqrt_d = 1.0 / sqrt((double)D_HEAD);
    double q_mat[SEQ * D_HEAD];
    double k_mat[SEQ * D_HEAD];
    double v_mat[SEQ * D_HEAD];
    for (int t = 0; t < SEQ; ++t) {
        for (int d = 0; d < D_HEAD; ++d) {
            q_mat[t * D_HEAD + d] = (double)((t * 11 + d * 5 + 1) % 23) * 0.1 - 1.1;
            k_mat[t * D_HEAD + d] = (double)((t * 7 + d * 13 + 3) % 19) * 0.1 - 0.9;
            v_mat[t * D_HEAD + d] = (double)((t * 17 + d * 3 + 5) % 29) * 0.1 - 1.4;
        }
    }
    double attn_checksum = 0.0;
    double row_scores[SEQ];
    for (int qi = 0; qi < SEQ; ++qi) {
        double row_max = -1000000.0;
        for (int ki = 0; ki <= qi; ++ki) {
            double dot_qk = 0.0;
            for (int d = 0; d < D_HEAD; ++d) {
                dot_qk += q_mat[qi * D_HEAD + d] * k_mat[ki * D_HEAD + d];
            }
            double sc = dot_qk * inv_sqrt_d;
            row_scores[ki] = sc;
            if (sc > row_max) row_max = sc;
        }
        double z_sum = 0.0;
        for (int ki = 0; ki <= qi; ++ki) {
            double w = exp(row_scores[ki] - row_max);
            row_scores[ki] = w;
            z_sum += w;
        }
        for (int d = 0; d < D_HEAD; ++d) {
            double ctx = 0.0;
            for (int ki = 0; ki <= qi; ++ki) {
                ctx += (row_scores[ki] / z_sum) * v_mat[ki * D_HEAD + d];
            }
            attn_checksum += ctx * (double)((qi + d) % 5 + 1);
        }
    }
    printf("%.1f\n", rint(attn_checksum * 1000.0));
    return 0;
}
