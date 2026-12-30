#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { N_ITEMS = 48, CAP = 200 };
    uint64_t dp[CAP + 1];
    for (int c = 0; c <= CAP; ++c) dp[c] = 0;
    for (int item = 0; item < N_ITEMS; ++item) {
        int wt = ((item * 13 + 5) % 23) + 3;
        uint64_t val = (uint64_t)(((item * 29 + 11) % 47) + 10);
        for (int c = CAP; c >= wt; --c) {
            uint64_t take = dp[c - wt] + val;
            if (take > dp[c]) {
                dp[c] = take;
            }
        }
    }
    printf("%llu\n", (unsigned long long)dp[CAP]);
    return 0;
}
