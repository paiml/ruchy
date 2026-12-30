#include <math.h>
#include <stdio.h>

static double cross2d(double ox, double oy, double ax, double ay, double bx, double by) {
    return (ax - ox) * (by - oy) - (ay - oy) * (bx - ox);
}

int main(void) {
    enum { N_PTS = 24 };
    double px[N_PTS];
    double py[N_PTS];
    for (int i = 0; i < N_PTS; ++i) {
        px[i] = (double)((i * 29 + 7) % 83);
        py[i] = (double)((i * 43 + 13) % 79);
    }
    for (int i = 0; i < N_PTS; ++i) {
        for (int j = i + 1; j < N_PTS; ++j) {
            if (px[j] < px[i] || (px[j] == px[i] && py[j] < py[i])) {
                double tx = px[i];
                double ty = py[i];
                px[i] = px[j];
                py[i] = py[j];
                px[j] = tx;
                py[j] = ty;
            }
        }
    }
    double hx[N_PTS * 2];
    double hy[N_PTS * 2];
    int h_len = 0;
    for (int i = 0; i < N_PTS; ++i) {
        while (h_len >= 2 &&
               cross2d(hx[h_len - 2], hy[h_len - 2], hx[h_len - 1], hy[h_len - 1], px[i], py[i]) <=
                   0.0) {
            h_len -= 1;
        }
        hx[h_len] = px[i];
        hy[h_len] = py[i];
        h_len += 1;
    }
    int lower_sz = h_len + 1;
    for (int rev = 1; rev < N_PTS; ++rev) {
        int idx = (N_PTS - 1) - rev;
        while (h_len >= lower_sz &&
               cross2d(hx[h_len - 2], hy[h_len - 2], hx[h_len - 1], hy[h_len - 1], px[idx],
                       py[idx]) <= 0.0) {
            h_len -= 1;
        }
        hx[h_len] = px[idx];
        hy[h_len] = py[idx];
        h_len += 1;
    }
    int hull_verts = (h_len > 1) ? (h_len - 1) : h_len;
    double area2 = 0.0;
    for (int i = 0; i < hull_verts; ++i) {
        int nxt = (i + 1 < hull_verts) ? (i + 1) : 0;
        area2 += hx[i] * hy[nxt] - hx[nxt] * hy[i];
    }
    printf("%.1f\n", rint(fabs(area2)));
    return 0;
}
