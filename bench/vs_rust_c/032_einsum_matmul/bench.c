#include <math.h>
#include <stdio.h>

int main(void) {
    const float a[6] = {1.0f, 2.0f, 3.0f, 4.0f, 5.0f, 6.0f};
    const float b[6] = {2.0f, 1.0f, 0.5f, 3.0f, 1.5f, 2.5f};
    float total = 0.0f;
    for (int i = 0; i < 2; ++i) {
        for (int k = 0; k < 2; ++k) {
            float s = 0.0f;
            for (int j = 0; j < 3; ++j) {
                s += a[i * 3 + j] * b[j * 2 + k];
            }
            total += s;
        }
    }
    printf("%.1f\n", round((double)total * 100.0));
    return 0;
}
