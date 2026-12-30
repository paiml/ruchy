#include <math.h>
#include <stdio.h>

static double duffing_accel(double pos, double vel) {
    return -0.15 * vel - 2.0 * pos - 0.3 * pos * pos * pos;
}

int main(void) {
    enum { STEPS = 400 };
    double dt = 0.025;
    double y = 1.25;
    double v = 0.0;
    double energy_trace = 0.0;
    for (int step = 0; step < STEPS; ++step) {
        double k1y = v;
        double k1v = duffing_accel(y, v);
        double k2y = v + 0.5 * dt * k1v;
        double k2v = duffing_accel(y + 0.5 * dt * k1y, k2y);
        double k3y = v + 0.5 * dt * k2v;
        double k3v = duffing_accel(y + 0.5 * dt * k2y, k3y);
        double k4y = v + dt * k3v;
        double k4v = duffing_accel(y + dt * k3y, k4y);
        y += (dt / 6.0) * (k1y + 2.0 * k2y + 2.0 * k3y + k4y);
        v += (dt / 6.0) * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
        energy_trace += 0.5 * v * v + y * y;
    }
    printf("%.1f\n", rint(energy_trace * 1000.0));
    return 0;
}
