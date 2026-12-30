#include <math.h>
#include <stdio.h>

static double lerp_d(double a, double b, double t) {
    return a + (b - a) * t;
}

int main(void) {
    enum { DIM = 16 };
    double field[DIM * DIM];
    for (int y = 0; y < DIM; ++y) {
        for (int x = 0; x < DIM; ++x) {
            field[y * DIM + x] = (double)((y * 7 + x * 11) % 37) * 0.25;
        }
    }
    double total = 0.0;
    for (int qy = 0; qy < DIM - 1; ++qy) {
        for (int qx = 0; qx < DIM - 1; ++qx) {
            double u = (double)((qx + 1) % 4) * 0.25;
            double v = (double)((qy + 2) % 4) * 0.25;
            double top = lerp_d(field[qy * DIM + qx], field[qy * DIM + qx + 1], u);
            double bot = lerp_d(field[(qy + 1) * DIM + qx], field[(qy + 1) * DIM + qx + 1], u);
            total += lerp_d(top, bot, v);
        }
    }
    printf("%.1f\n", round(total * 100.0));
    return 0;
}
