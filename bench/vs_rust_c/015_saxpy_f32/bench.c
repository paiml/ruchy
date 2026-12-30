#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 1024 };
    float xs[N];
    float ys[N];
    for (int i = 0; i < N; ++i) {
        xs[i] = (float)((i % 8) + 1) * 0.25f;
        ys[i] = (float)((i * 3) % 12) * 0.5f;
    }
    float total = 0.0f;
    for (int i = 0; i < N; ++i) {
        ys[i] = 1.5f * xs[i] + ys[i];
        total += ys[i];
    }
    printf("%.1f\n", round((double)total * 16.0));
    return 0;
}
