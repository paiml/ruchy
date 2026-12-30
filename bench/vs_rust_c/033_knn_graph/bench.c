#include <math.h>
#include <stdio.h>

int main(void) {
    const float pts[5][2] = {{0.0f, 0.0f}, {1.0f, 0.0f}, {0.0f, 2.0f}, {3.0f, 4.0f}, {6.0f, 0.0f}};
    float total = 0.0f;
    for (int i = 0; i < 5; ++i) {
        float best1 = 1e30f, best2 = 1e30f;
        for (int j = 0; j < 5; ++j) {
            if (i == j) continue;
            float dx = pts[i][0] - pts[j][0];
            float dy = pts[i][1] - pts[j][1];
            float d = dx * dx + dy * dy;
            if (d < best1) {
                best2 = best1;
                best1 = d;
            } else if (d < best2) {
                best2 = d;
            }
        }
        total += best1 + best2;
    }
    printf("%.1f\n", round((double)total * 100.0));
    return 0;
}
