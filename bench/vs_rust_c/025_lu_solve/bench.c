#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 3 };
    float a[3][4] = {
        {2.0f, 1.0f, -1.0f, 8.0f},
        {-3.0f, -1.0f, 2.0f, -11.0f},
        {-2.0f, 1.0f, 2.0f, -3.0f}
    };
    for (int col = 0; col < N; ++col) {
        int piv = col;
        for (int row = col + 1; row < N; ++row) {
            if (fabsf(a[row][col]) > fabsf(a[piv][col])) {
                piv = row;
            }
        }
        if (piv != col) {
            for (int k = 0; k <= N; ++k) {
                float t = a[col][k];
                a[col][k] = a[piv][k];
                a[piv][k] = t;
            }
        }
        for (int row = col + 1; row < N; ++row) {
            float f = a[row][col] / a[col][col];
            for (int k = col; k <= N; ++k) {
                a[row][k] -= f * a[col][k];
            }
        }
    }
    float x[3] = {0};
    for (int i = N - 1; i >= 0; --i) {
        float s = a[i][N];
        for (int k = i + 1; k < N; ++k) {
            s -= a[i][k] * x[k];
        }
        x[i] = s / a[i][i];
    }
    printf("%.1f\n", round((double)(x[0] + x[1] + x[2]) * 1000.0));
    return 0;
}
