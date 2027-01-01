//! Time and FIPS 180-4 SHA-256 built-ins for Ruchy scripting.

use crate::aprender::{bad, err, variant, OK};
use crate::code::Prim;
use crate::io::{refused, text, DENIED, IO_FAILED};
use crate::value::Value;
use crate::vm::Fault;
use std::io::Read;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_SLEEP_MS: u64 = 86_400_000;

static MONO_START: OnceLock<Instant> = OnceLock::new();

pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Result<Value, Fault>> {
    Some(match prim {
        Prim::NowEpochMs => now_epoch_ms(&args[0]),
        Prim::NowUtcIso => now_utc_iso(&args[0]),
        Prim::NowMonotonicMs => now_monotonic_ms(&args[0]),
        Prim::SleepMs => sleep_ms(&args[0]),
        Prim::Sha256Str => sha256_str(&args[0]),
        Prim::Sha256File => sha256_file(&args[0]),
        _ => return None,
    })
}

fn valid_path(p: &str) -> bool {
    !p.is_empty() && !p.as_bytes().contains(&0)
}

fn unit_arg(v: &Value, msg: &'static str) -> Result<(), Fault> {
    match v {
        Value::Agg(xs) if xs.is_empty() => Ok(()),
        _ => Err(bad(msg)),
    }
}

fn now_epoch_ms(v: &Value) -> Result<Value, Fault> {
    unit_arg(v, "`now_epoch_ms` given a value that is not ()")?;
    let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return Ok(err(IO_FAILED, Vec::new()));
    };
    let Ok(ms) = u64::try_from(dur.as_millis()) else {
        return Ok(err(IO_FAILED, Vec::new()));
    };
    Ok(variant(OK, vec![Value::Nat(ms)]))
}

/// Howard Hinnant's civil-from-days algorithm: formats Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn format_utc_iso(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3600) as u8;
    let min = ((rem % 3600) / 60) as u8;
    let sec = (rem % 60) as u8;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
    let year = if m <= 2 { y + 1 } else { y };
    let mut out = String::with_capacity(20);
    if (0..10_000).contains(&year) {
        let y = year as u32;
        out.push((b'0' + (y / 1000) as u8) as char);
        out.push((b'0' + ((y / 100) % 10) as u8) as char);
        out.push((b'0' + ((y / 10) % 10) as u8) as char);
        out.push((b'0' + (y % 10) as u8) as char);
    } else {
        out.push_str(&year.to_string());
    }
    let tail = [
        b'-',
        b'0' + m / 10,
        b'0' + m % 10,
        b'-',
        b'0' + d / 10,
        b'0' + d % 10,
        b'T',
        b'0' + hour / 10,
        b'0' + hour % 10,
        b':',
        b'0' + min / 10,
        b'0' + min % 10,
        b':',
        b'0' + sec / 10,
        b'0' + sec % 10,
        b'Z',
    ];
    for b in tail {
        out.push(b as char);
    }
    out
}

fn now_utc_iso(v: &Value) -> Result<Value, Fault> {
    unit_arg(v, "`now_utc_iso` given a value that is not ()")?;
    let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return Ok(err(IO_FAILED, Vec::new()));
    };
    Ok(variant(
        OK,
        vec![Value::Str(Rc::from(format_utc_iso(dur.as_secs())))],
    ))
}

fn now_monotonic_ms(v: &Value) -> Result<Value, Fault> {
    unit_arg(v, "`now_monotonic_ms` given a value that is not ()")?;
    let start = MONO_START.get_or_init(Instant::now);
    let Ok(ms) = u64::try_from(start.elapsed().as_millis()) else {
        return Ok(err(IO_FAILED, Vec::new()));
    };
    Ok(variant(OK, vec![Value::Nat(ms)]))
}

fn sleep_ms(v: &Value) -> Result<Value, Fault> {
    let ms = match v {
        Value::Nat(n) => *n,
        _ => return Err(bad("`sleep_ms` given a value that is not a Nat")),
    };
    if ms > MAX_SLEEP_MS {
        return Ok(err(DENIED, Vec::new()));
    }
    std::thread::sleep(Duration::from_millis(ms));
    Ok(variant(OK, vec![Value::agg(Vec::new())]))
}

fn hex_digest(bytes: [u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn sha256_bytes(msg: &[u8]) -> [u8; 32] {
    let mut hasher = StreamSha256::new();
    hasher.update(msg);
    hasher.finish()
}

fn sha256_str(v: &Value) -> Result<Value, Fault> {
    let Value::Str(s) = v else {
        return Err(bad("`sha256_str` given a value that is not a Str"));
    };
    Ok(Value::Str(Rc::from(hex_digest(sha256_bytes(s.as_bytes())))))
}

/// Streaming FIPS 180-4 SHA-256 hasher (constant memory for arbitrary file sizes).
struct StreamSha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl StreamSha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let delta = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(delta[i]);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);
        let mut out = [0u8; 32];
        for (i, word) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

fn open_regular_file(path: &str) -> std::io::Result<Option<std::fs::File>> {
    if !std::fs::metadata(path)?.file_type().is_file() {
        return Ok(None);
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0o4000);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x0004);
    }
    let file = opts.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Ok(None);
    }
    Ok(Some(file))
}

fn sha256_file(path: &Value) -> Result<Value, Fault> {
    let path = text(path)?;
    if !valid_path(path) {
        return Ok(err(DENIED, Vec::new()));
    }
    let mut file = match open_regular_file(path) {
        Ok(Some(f)) => f,
        Ok(None) => return Ok(err(DENIED, Vec::new())),
        Err(e) => return refused(&e),
    };
    let mut hasher = StreamSha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return refused(&e),
        }
    }
    Ok(variant(
        OK,
        vec![Value::Str(Rc::from(hex_digest(hasher.finish())))],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;

    fn s(t: &str) -> Value {
        Value::Str(Rc::from(t))
    }

    #[test]
    fn sha256_vectors_and_streaming_file_match() {
        // Independent FIPS 180-4 / NIST / sha256sum vectors covering empty, short,
        // 55/56/63/64-byte padding boundaries, and 112-byte multi-block input.
        let a55 = "a".repeat(55);
        let a63 = "a".repeat(63);
        let a64 = "a".repeat(64);
        let vectors = [
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                a55.as_str(),
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                a63.as_str(),
                "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34",
            ),
            (
                a64.as_str(),
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
            (
                "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu",
                "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1",
            ),
        ];
        for (input, want) in vectors {
            let got = sha256_str(&s(input)).unwrap();
            assert_eq!(equal(&got, &s(want)), Some(true), "len={}", input.len());
        }
        // Independent sha256sum of 80 KiB ("0123456789abcdef" * 5000, > 64 KiB chunk).
        let big = "0123456789abcdef".repeat(5000);
        let want_big = "0da54bf6e60724fd918bd2118c3f92437bbc1d41e7244024d8a0c436ad09e84b";
        let dir = std::env::temp_dir();
        let p = dir.join(format!("ruchy-sha256-test-{}.bin", std::process::id()));
        std::fs::write(&p, &big).unwrap();
        let got = sha256_file(&s(&p.to_string_lossy())).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(equal(&got, &variant(OK, vec![s(want_big)])), Some(true));
        assert_eq!(
            equal(&sha256_file(&s("")).unwrap(), &err(DENIED, Vec::new())),
            Some(true)
        );
        // Reject directories on all platforms.
        assert_eq!(
            equal(
                &sha256_file(&s(&dir.to_string_lossy())).unwrap(),
                &err(DENIED, Vec::new())
            ),
            Some(true)
        );
        // Reject non-regular files (/dev/zero and FIFOs) without hanging on Unix.
        #[cfg(unix)]
        {
            assert_eq!(
                equal(
                    &sha256_file(&s("/dev/zero")).unwrap(),
                    &err(DENIED, Vec::new())
                ),
                Some(true)
            );
            let fifo = dir.join(format!("ruchy-sha256-fifo-{}", std::process::id()));
            let _ = std::fs::remove_file(&fifo);
            let st = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo");
            assert!(st.success(), "mkfifo failed");
            let res = sha256_file(&s(&fifo.to_string_lossy())).unwrap();
            let _ = std::fs::remove_file(&fifo);
            assert_eq!(equal(&res, &err(DENIED, Vec::new())), Some(true));
        }
    }

    #[test]
    fn utc_iso_leap_years_and_sleep_bounds() {
        assert_eq!(format_utc_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_iso(951_868_799), "2000-02-29T23:59:59Z");
        assert_eq!(format_utc_iso(1_709_210_096), "2024-02-29T12:34:56Z");
        assert_eq!(
            equal(
                &sleep_ms(&Value::Nat(MAX_SLEEP_MS + 1)).unwrap(),
                &err(DENIED, Vec::new())
            ),
            Some(true)
        );
        let Value::Variant(OK, _) = sleep_ms(&Value::Nat(0)).unwrap() else {
            panic!("sleep_ms(0) failed");
        };
        let Value::Variant(OK, f1) = now_monotonic_ms(&Value::agg(Vec::new())).unwrap() else {
            panic!("now_monotonic_ms failed");
        };
        let Value::Variant(OK, f2) = now_monotonic_ms(&Value::agg(Vec::new())).unwrap() else {
            panic!("now_monotonic_ms failed");
        };
        let (Value::Nat(t1), Value::Nat(t2)) = (&f1[0], &f2[0]) else {
            panic!("expected Nat");
        };
        assert!(t2 >= t1);
    }
}
