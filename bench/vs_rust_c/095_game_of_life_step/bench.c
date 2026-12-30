#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

enum { DIM = 16 };

static uint64_t count_neighbors(const uint64_t board[DIM * DIM], int r, int c) {
    int r_up = (r == 0) ? (DIM - 1) : (r - 1);
    int r_dn = (r + 1 == DIM) ? 0 : (r + 1);
    int c_lt = (c == 0) ? (DIM - 1) : (c - 1);
    int c_rt = (c + 1 == DIM) ? 0 : (c + 1);
    return board[r_up * DIM + c_lt] + board[r_up * DIM + c] + board[r_up * DIM + c_rt] +
           board[r * DIM + c_lt] + board[r * DIM + c_rt] + board[r_dn * DIM + c_lt] +
           board[r_dn * DIM + c] + board[r_dn * DIM + c_rt];
}

static void life_step(uint64_t board[DIM * DIM], uint64_t next_b[DIM * DIM]) {
    for (int r = 0; r < DIM; ++r) {
        for (int c = 0; c < DIM; ++c) {
            uint64_t nb = count_neighbors(board, r, c);
            uint64_t alive = board[r * DIM + c];
            next_b[r * DIM + c] =
                (alive == 1u) ? ((nb == 2u || nb == 3u) ? 1u : 0u) : ((nb == 3u) ? 1u : 0u);
        }
    }
    for (int idx = 0; idx < DIM * DIM; ++idx) {
        board[idx] = next_b[idx];
    }
}

int main(void) {
    uint64_t board[DIM * DIM];
    uint64_t next_b[DIM * DIM];
    for (int r = 0; r < DIM; ++r) {
        for (int c = 0; c < DIM; ++c) {
            int seed = (r * 13 + c * 7 + r * c) % 5;
            board[r * DIM + c] = (seed < 2) ? 1u : 0u;
        }
    }
    for (int gen = 0; gen < 25; ++gen) {
        life_step(board, next_b);
    }
    uint64_t cell_hash = 0;
    uint64_t live_total = 0;
    for (int idx = 0; idx < DIM * DIM; ++idx) {
        if (board[idx] == 1u) {
            live_total += 1;
            cell_hash += (uint64_t)(idx + 1) * 17u;
        }
    }
    printf("%" PRIu64 "\n", live_total * 1000000u + cell_hash);
    return 0;
}
