// What several kernels use.

/// Room for `n` elements.
fn room<T>(n: usize) -> Result<Vec<T>, Fault> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    Ok(v)
}

/// `n` times `x`.
fn blank<T: Clone>(n: usize, x: T) -> Result<Vec<T>, Fault> {
    let mut v = room(n)?;
    v.resize(n, x);
    Ok(v)
}

/// A vector of its own with the elements of `x`.
fn own<T: Clone>(x: &[T]) -> Result<Vec<T>, Fault> {
    let mut v = room(x.len())?;
    v.extend_from_slice(x);
    Ok(v)
}

/// What a kernel gives: a result, or the number of an error and its field.
type Given<T> = Result<Result<T, (u32, u64)>, Fault>;

/// A vector of `f32` as a program holds it.
type Floats = Rc<Vec<f32>>;
