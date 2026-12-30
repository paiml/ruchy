#include <math.h>
#include <stdio.h>

enum { NB = 8 };

static void compute_accel(const double bx[NB], const double by[NB], const double mass[NB],
                          double soft2, double ax[NB], double ay[NB]) {
    for (int i = 0; i < NB; ++i) {
        double fx = 0.0;
        double fy = 0.0;
        for (int j = 0; j < NB; ++j) {
            if (i != j) {
                double rx = bx[j] - bx[i];
                double ry = by[j] - by[i];
                double d2 = rx * rx + ry * ry + soft2;
                double inv_d3 = 1.0 / (d2 * sqrt(d2));
                fx += mass[j] * rx * inv_d3;
                fy += mass[j] * ry * inv_d3;
            }
        }
        ax[i] = fx;
        ay[i] = fy;
    }
}

static double total_energy(const double bx[NB], const double by[NB], const double bvx[NB],
                           const double bvy[NB], const double mass[NB], double soft2) {
    double kinetic = 0.0;
    for (int i = 0; i < NB; ++i) {
        kinetic += 0.5 * mass[i] * (bvx[i] * bvx[i] + bvy[i] * bvy[i]);
    }
    double potential = 0.0;
    for (int i = 0; i < NB; ++i) {
        for (int j = i + 1; j < NB; ++j) {
            double rx = bx[j] - bx[i];
            double ry = by[j] - by[i];
            potential += (mass[i] * mass[j]) / sqrt(rx * rx + ry * ry + soft2);
        }
    }
    return kinetic + potential;
}

int main(void) {
    const double dt = 0.05;
    const double soft2 = 0.25;
    double bx[NB], by[NB], bvx[NB], bvy[NB];
    double ax[NB], ay[NB], ax_new[NB], ay_new[NB], mass[NB];
    for (int i = 0; i < NB; ++i) {
        bx[i] = ((double)i - 3.5) * 1.15;
        by[i] = (double)((i * 5 + 1) % 7) * 0.65 - 1.8;
        bvx[i] = -0.12 * by[i];
        bvy[i] = 0.12 * bx[i];
        mass[i] = 0.8 + 0.15 * (double)(i % 4);
    }
    compute_accel(bx, by, mass, soft2, ax, ay);
    for (int step = 0; step < 40; ++step) {
        for (int i = 0; i < NB; ++i) {
            bx[i] += bvx[i] * dt + 0.5 * ax[i] * dt * dt;
            by[i] += bvy[i] * dt + 0.5 * ay[i] * dt * dt;
        }
        compute_accel(bx, by, mass, soft2, ax_new, ay_new);
        for (int i = 0; i < NB; ++i) {
            bvx[i] += 0.5 * (ax[i] + ax_new[i]) * dt;
            bvy[i] += 0.5 * (ay[i] + ay_new[i]) * dt;
            ax[i] = ax_new[i];
            ay[i] = ay_new[i];
        }
    }
    printf("%.1f\n", rint(total_energy(bx, by, bvx, bvy, mass, soft2) * 10000.0));
    return 0;
}
