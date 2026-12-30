#include <math.h>
#include <stdio.h>

static double q8_block_err(const double *signal, int offset, int blk_sz) {
    double peak_abs = 0.0;
    for (int lane = 0; lane < blk_sz; ++lane) {
        double mag = fabs(signal[offset + lane]);
        if (mag > peak_abs) {
            peak_abs = mag;
        }
    }
    double inv_scale = (peak_abs > 0.0) ? (127.0 / peak_abs) : 0.0;
    double fwd_scale = peak_abs / 127.0;
    double sq_err = 0.0;
    for (int lane = 0; lane < blk_sz; ++lane) {
        double orig = signal[offset + lane];
        double quant = rint(orig * inv_scale);
        if (quant < -127.0) quant = -127.0;
        if (quant > 127.0) quant = 127.0;
        double recon = quant * fwd_scale;
        double diff = orig - recon;
        sq_err += diff * diff;
    }
    return sq_err;
}

int main(void) {
    enum { BLOCKS = 32, BLK_SZ = 32, TOTAL = BLOCKS * BLK_SZ };
    double weights[TOTAL];
    for (int pos = 0; pos < TOTAL; ++pos) {
        weights[pos] = ((double)((pos * 19 + 7) % 97) - 48.13) * 0.03125;
    }
    double err_accum = 0.0;
    for (int blk = 0; blk < BLOCKS; ++blk) {
        err_accum += q8_block_err(weights, blk * BLK_SZ, BLK_SZ);
    }
    printf("%.1f\n", rint(err_accum * 100000.0));
    return 0;
}
