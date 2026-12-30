#include <math.h>
#include <stdio.h>

int main(void) {
    enum { NS = 4 };
    const double scx[NS] = {-0.85, 0.95, 0.05, -0.15};
    const double scy[NS] = {0.35, -0.25, 0.85, -0.95};
    const double scz[NS] = {0.4, 0.9, 1.4, 0.7};
    const double srad[NS] = {0.75, 0.85, 0.65, 0.6};
    const double lx = 0.5773502691896257;
    const double ly = 0.5773502691896257;
    const double lz = -0.5773502691896257;
    double radiance = 0.0;
    for (int py = 0; py < 16; ++py) {
        for (int px = 0; px < 16; ++px) {
            double dx0 = ((double)px - 7.5) * 0.22;
            double dy0 = ((double)py - 7.5) * 0.22;
            double dz0 = 3.0;
            double rlen = sqrt(dx0 * dx0 + dy0 * dy0 + dz0 * dz0);
            double dx = dx0 / rlen;
            double dy = dy0 / rlen;
            double dz = dz0 / rlen;
            double best_t = 1000.0;
            int hit_id = 99;
            for (int s = 0; s < NS; ++s) {
                double ocx = -scx[s];
                double ocy = -scy[s];
                double ocz = -4.5 - scz[s];
                double b_dot = ocx * dx + ocy * dy + ocz * dz;
                double c_val = ocx * ocx + ocy * ocy + ocz * ocz - srad[s] * srad[s];
                double disc = b_dot * b_dot - c_val;
                if (disc > 0.0) {
                    double t_hit = -b_dot - sqrt(disc);
                    if (t_hit > 0.01 && t_hit < best_t) {
                        best_t = t_hit;
                        hit_id = s;
                    }
                }
            }
            if (hit_id < NS) {
                double hx = dx * best_t;
                double hy = dy * best_t;
                double hz = -4.5 + dz * best_t;
                double inv_r = 1.0 / srad[hit_id];
                double nx = (hx - scx[hit_id]) * inv_r;
                double ny = (hy - scy[hit_id]) * inv_r;
                double nz = (hz - scz[hit_id]) * inv_r;
                double ndl = nx * lx + ny * ly + nz * lz;
                double shade = (ndl > 0.0) ? ndl : 0.0;
                radiance += 0.15 + shade * 0.85;
            } else {
                radiance += 0.02;
            }
        }
    }
    printf("%.1f\n", rint(radiance * 1000.0));
    return 0;
}
