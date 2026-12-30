#include <math.h>
#include <stdio.h>

static double rosen_obj(double px, double py) {
    double t1 = 1.0 - px;
    double t2 = py - px * px;
    return t1 * t1 + 10.0 * t2 * t2;
}

static void shrink_simplex(double vx[3], double vy[3], double vf[3], int best, int mid,
                           int worst) {
    vx[mid] = vx[best] + 0.5 * (vx[mid] - vx[best]);
    vy[mid] = vy[best] + 0.5 * (vy[mid] - vy[best]);
    vf[mid] = rosen_obj(vx[mid], vy[mid]);
    vx[worst] = vx[best] + 0.5 * (vx[worst] - vx[best]);
    vy[worst] = vy[best] + 0.5 * (vy[worst] - vy[best]);
    vf[worst] = rosen_obj(vx[worst], vy[worst]);
}

static void simplex_step(double vx[3], double vy[3], double vf[3]) {
    int best = 0;
    int worst = 0;
    for (int k = 1; k < 3; ++k) {
        if (vf[k] < vf[best]) best = k;
        if (vf[k] >= vf[worst]) worst = k;
    }
    int mid = 3 - best - worst;
    double cx = 0.5 * (vx[best] + vx[mid]);
    double cy = 0.5 * (vy[best] + vy[mid]);
    double rx = cx + (cx - vx[worst]);
    double ry = cy + (cy - vy[worst]);
    double rf = rosen_obj(rx, ry);
    if (rf < vf[best]) {
        double ex = cx + 2.0 * (rx - cx);
        double ey = cy + 2.0 * (ry - cy);
        double ef = rosen_obj(ex, ey);
        vx[worst] = (ef < rf) ? ex : rx;
        vy[worst] = (ef < rf) ? ey : ry;
        vf[worst] = (ef < rf) ? ef : rf;
        return;
    }
    if (rf < vf[mid]) {
        vx[worst] = rx;
        vy[worst] = ry;
        vf[worst] = rf;
        return;
    }
    double kx = cx + 0.5 * (vx[worst] - cx);
    double ky = cy + 0.5 * (vy[worst] - cy);
    double kf = rosen_obj(kx, ky);
    if (kf < vf[worst]) {
        vx[worst] = kx;
        vy[worst] = ky;
        vf[worst] = kf;
    } else {
        shrink_simplex(vx, vy, vf, best, mid, worst);
    }
}

int main(void) {
    double vx[3] = {-1.2, -0.5, -0.9};
    double vy[3] = {1.0, 1.4, 0.3};
    double vf[3];
    for (int k = 0; k < 3; ++k) vf[k] = rosen_obj(vx[k], vy[k]);
    for (int iter = 0; iter < 60; ++iter) simplex_step(vx, vy, vf);
    int b_idx = 0;
    for (int k = 1; k < 3; ++k) {
        if (vf[k] < vf[b_idx]) b_idx = k;
    }
    printf("%.1f\n", rint((vx[b_idx] + vy[b_idx] + vf[b_idx]) * 10000.0));
    return 0;
}
