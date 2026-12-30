#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 256, K_TOP = 8 };
    double scores[N];
    int picked[N];
    for (int i = 0; i < N; ++i) {
        double term = (double)((i * 53 + 17) % 251) * 0.125;
        double wave = sin((double)i * 0.15) * 4.0;
        scores[i] = term + wave;
        picked[i] = 0;
    }
    double weighted = 0.0;
    for (int rank = 0; rank < K_TOP; ++rank) {
        int best_pos = 0;
        double best_val = -1000000.0;
        for (int i = 0; i < N; ++i) {
            if (!picked[i] && scores[i] > best_val) {
                best_val = scores[i];
                best_pos = i;
            }
        }
        picked[best_pos] = 1;
        weighted += best_val * (double)(K_TOP - rank) + (double)best_pos * 0.01;
    }
    printf("%.1f\n", rint(weighted * 1000.0));
    return 0;
}
