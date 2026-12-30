const DIM: usize = 16;

fn count_neighbors(board: &[u64; DIM * DIM], r: usize, c: usize) -> u64 {
    let r_up = if r == 0 { DIM - 1 } else { r - 1 };
    let r_dn = if r + 1 == DIM { 0 } else { r + 1 };
    let c_lt = if c == 0 { DIM - 1 } else { c - 1 };
    let c_rt = if c + 1 == DIM { 0 } else { c + 1 };
    board[r_up * DIM + c_lt]
        + board[r_up * DIM + c]
        + board[r_up * DIM + c_rt]
        + board[r * DIM + c_lt]
        + board[r * DIM + c_rt]
        + board[r_dn * DIM + c_lt]
        + board[r_dn * DIM + c]
        + board[r_dn * DIM + c_rt]
}

fn life_step(board: &mut [u64; DIM * DIM], next_b: &mut [u64; DIM * DIM]) {
    for r in 0..DIM {
        for c in 0..DIM {
            let nb = count_neighbors(board, r, c);
            let alive = board[r * DIM + c];
            next_b[r * DIM + c] = if alive == 1 {
                u64::from(nb == 2 || nb == 3)
            } else {
                u64::from(nb == 3)
            };
        }
    }
    *board = *next_b;
}

fn main() {
    let mut board = [0u64; DIM * DIM];
    let mut next_b = [0u64; DIM * DIM];
    for r in 0..DIM {
        for c in 0..DIM {
            let seed = (r * 13 + c * 7 + r * c) % 5;
            board[r * DIM + c] = u64::from(seed < 2);
        }
    }
    for _ in 0..25 {
        life_step(&mut board, &mut next_b);
    }
    let mut cell_hash = 0u64;
    let mut live_total = 0u64;
    for (idx, &cell) in board.iter().enumerate() {
        if cell == 1 {
            live_total += 1;
            cell_hash += (idx as u64 + 1) * 17;
        }
    }
    println!("{}", live_total * 1000000 + cell_hash);
}
