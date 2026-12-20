fn cholesky_3x3_unchecked(a: &[f64; 9]) -> [f64; 9] {
    let mut l = [0.0f64; 9];
    unsafe {
        let l00 = (*a.get_unchecked(0)).sqrt();
        *l.get_unchecked_mut(0) = l00;
        let l10 = *a.get_unchecked(3) / l00;
        *l.get_unchecked_mut(3) = l10;
        let l11 = (*a.get_unchecked(4) - l10 * l10).sqrt();
        *l.get_unchecked_mut(4) = l11;
        let l20 = *a.get_unchecked(6) / l00;
        *l.get_unchecked_mut(6) = l20;
        let l21 = (*a.get_unchecked(7) - l20 * l10) / l11;
        *l.get_unchecked_mut(7) = l21;
        *l.get_unchecked_mut(8) = (*a.get_unchecked(8) - l20 * l20 - l21 * l21).sqrt();
    }
    l
}
fn main() {
    let mat = [4.0, 2.0, 0.0, 2.0, 5.0, 1.0, 0.0, 1.0, 6.0];
    let l = cholesky_3x3_unchecked(&mat);
    println!("{:.6}", l[0] + l[4] + l[8] + l[3]);
}
