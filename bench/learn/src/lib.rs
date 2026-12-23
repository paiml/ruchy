//! Plain programs to make faster: kernels of the kinds a numeric library
//! has, each with a `main` that fills its inputs and calls it many times.
//! Every program follows from a seed and its number.

const KERNELS: &str = include_str!("kernels.txt");

/// A term of one element, `p`, and one of two, `p` and `q`.
const ONE: [&str; 5] = [
    "p",
    "p * p",
    "{abs} (p - $0.5)",
    "p * $0.5 + $1.0",
    "p * p * p",
];
const PAIR: [&str; 5] = [
    "p * q",
    "(p - q) * (p - q)",
    "{abs} (p - q)",
    "p * q * q",
    "{max} p q",
];

/// Operations of the kernel in one run of a program, about.
const WORK: u64 = 40_000_000;

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn pick<'a, T: ?Sized>(&mut self, of: &[&'a T]) -> &'a T {
        of[(self.next() % of.len() as u64) as usize]
    }
}

struct Kernel {
    name: &'static str,
    work: &'static str,
    class: &'static str,
    args: &'static str,
    whole: bool,
    text: &'static str,
}

fn kernels() -> Vec<Kernel> {
    KERNELS
        .split("\n# ")
        .skip(1)
        .map(|part| {
            let (head, text) = part.split_once('\n').expect("a kernel");
            let head: Vec<&str> = head.split(" | ").collect();
            Kernel {
                name: head[0],
                work: head[1],
                class: head[2],
                args: head[3],
                whole: head.len() > 4,
                text,
            }
        })
        .collect()
}

/// The sizes a kernel works on: rows, columns, a short one and a small one.
struct Sizes {
    r: u64,
    c: u64,
    w: u64,
    q: u64,
}

fn sizes(class: &str, random: &mut Random) -> Sizes {
    let mut one = |of: &[u64]| of[(random.next() % of.len() as u64) as usize];
    let some = [8, 16, 24, 32, 50, 64, 100, 128, 200, 256, 512, 1000, 2048];
    let (r, c, w, q) = match class {
        "any" => {
            let c = one(&some);
            (one(&[1 << 14, 1 << 16, 1 << 18, 300_000]) / c, c, 0, 0)
        }
        "wide" => {
            let c = one(&some[4..]);
            (one(&[1 << 16, 1 << 18, 300_000]) / c, c, 0, 0)
        }
        "square" => {
            let n = one(&[32, 40, 48, 64, 96, 100, 128, 160, 200]);
            (n, n, 0, 0)
        }
        "flat" => (
            one(&[500, 1024, 2048, 5000]),
            one(&some[..6]),
            0,
            one(&[8, 10, 16, 64]),
        ),
        "long" => (one(&[1000, 4096, 10_000, 20_000]), 0, one(&some[..8]), 0),
        "pairs" => {
            let n = one(&[500, 1000, 1500, 2000, 3000]);
            (n, 0, n, 0)
        }
        "flat-long" => (
            one(&[1000, 4096, 20_000, 65_536, 200_000, 400_000]),
            0,
            one(&some[..10]),
            0,
        ),
        other => panic!("no class {other}"),
    };
    Sizes { r, c, w, q }
}

/// A program and the kernel it has.
pub struct Task {
    pub kernel: &'static str,
    pub text: String,
}

/// The task with this number. `quick` calls the kernel once.
pub fn task(seed: u64, number: u64, quick: bool) -> Task {
    let all = kernels();
    let kernel = &all[(number % all.len() as u64) as usize];
    let random = &mut Random(seed ^ number.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let ty = match kernel.whole {
        true => "Nat",
        false => random.pick(&["f64", "f32"]),
    };
    let size = sizes(kernel.class, random);
    let text = written(kernel.text, ty, random.pick(&ONE), random.pick(&PAIR));
    let text = format!("{}{text}{}", filled(ty), main(kernel, ty, &size, quick));
    Task {
        kernel: kernel.name,
        text,
    }
}

/// The kernel with its type, its constants and its terms.
fn written(text: &str, ty: &str, one: &str, pair: &str) -> String {
    let mut out = text.trim_end().to_string();
    for (name, term) in [("PAIR(", pair), ("ONE(", one)] {
        while let Some(at) = out.find(name) {
            let from = at + name.len();
            let (mut depth, mut comma, mut end) = (0, None, out.len());
            for (k, c) in out[from..].char_indices() {
                match c {
                    '(' | '[' => depth += 1,
                    ')' if depth == 0 => {
                        end = from + k;
                        break;
                    }
                    ')' | ']' => depth -= 1,
                    ',' if depth == 0 => comma = Some(from + k),
                    _ => {}
                }
            }
            let p = out[from..comma.unwrap_or(end)].trim().to_string();
            let q = comma.map_or(String::new(), |c| out[c + 1..end].trim().to_string());
            let mut term: String = term
                .split(' ')
                .map(|w| with(w, &p, &q))
                .collect::<Vec<_>>()
                .join(" ");
            let alone = out[..at].ends_with(":= ") && out[end + 1..].starts_with('\n');
            if !alone && term.contains(' ') {
                term = format!("({term})");
            }
            out.replace_range(at..=end, &term);
        }
    }
    let mut made = String::new();
    let mut rest = out.as_str();
    while let Some(at) = rest.find('$') {
        made += &rest[..at];
        rest = &rest[at + 1..];
        let end = rest.find(|c: char| c != '.' && !c.is_ascii_digit());
        let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
        made += &constant(ty, number);
        rest = after;
    }
    made += rest;
    for name in ["abs", "max", "min", "sqrt"] {
        made = made.replace(&format!("{{{name}}}"), &format!("{name}_{ty}"));
    }
    made.replace("Vec T ", &format!("Vec {ty} "))
        .replace(": T :=", &format!(": {ty} :="))
        .replace(": T requires ", &format!(": {ty} requires "))
        .replace(": T)", &format!(": {ty})"))
        + "\n"
}

/// A word of a term, with `p` and `q` put in.
fn with(word: &str, p: &str, q: &str) -> String {
    let core = word.trim_matches(|c| c == '(' || c == ')');
    match core {
        "p" => word.replacen('p', p, 1),
        "q" => word.replacen('q', q, 1),
        _ => word.to_string(),
    }
}

fn constant(ty: &str, number: &str) -> String {
    match ty {
        "f32" => format!("(f64_to_f32 {number})"),
        _ => number.to_string(),
    }
}

/// A function that fills a vector from a seed.
fn filled(ty: &str) -> String {
    let value = match ty {
        "f64" => "nat_to_f64 (s % 1000) * 0.001",
        "f32" => "f64_to_f32 (nat_to_f64 (s % 1000) * 0.001)",
        _ => "s / 65536 % 256",
    };
    format!(
        "def filled (z : Vec {ty} n) (seed : Nat) : Vec {ty} n :=
  let mut a := z
  let mut s := seed
  for i in 0..a.len do
    s := (s * 1103515245 + 12345) % 2147483648
    a[i] := {value}
  a
"
    )
}

fn main(kernel: &Kernel, ty: &str, size: &Sizes, quick: bool) -> String {
    let Sizes { r, c, w, q } = *size;
    let work: u64 = kernel
        .work
        .split(' ')
        .map(|d| match d {
            "r" => r,
            "c" => c,
            "n" => r,
            "w" => w,
            _ => q,
        })
        .product();
    let turns = if quick {
        1
    } else {
        (WORK / work).clamp(1, 100_000)
    };
    let mut out = String::from("def main : f64 :=\n");
    // Vectors of one length share its name, so that they have one type.
    let mut lengths: Vec<u64> = Vec::new();
    let mut given = Vec::new();
    let mut first = None;
    for arg in kernel.args.split(' ') {
        let length = match arg {
            "a" | "b" | "oa" => r * c,
            "x" | "oc" => c,
            "u" | "v" | "or" => r,
            "c" => q * c,
            "w" | "ow" => w,
            "l" => r + 1100,
            number => {
                given.push(
                    match number {
                        "rows" | "n" => r,
                        "cols" => c,
                        "few" => q,
                        _ => w,
                    }
                    .to_string(),
                );
                continue;
            }
        };
        let at = lengths
            .iter()
            .position(|l| *l == length)
            .unwrap_or_else(|| {
                let at = lengths.len();
                let zero = match ty {
                    "f64" => format!("zeros {length}"),
                    "Nat" => format!("fill {length} 0"),
                    _ => format!("fill {length} (f64_to_f32 0.0)"),
                };
                out += &format!("  let ⟨k{at}, z{at}⟩ := {zero}\n");
                lengths.push(length);
                at
            });
        if arg.starts_with('o') {
            given.push(format!("z{at}"));
            continue;
        }
        let name = format!("in{}", given.len());
        out += &format!("  let mut {name} := filled z{at} {}\n", given.len() + 1);
        first = first.or(Some((name.clone(), length)));
        given.push(name);
    }
    let (first, length) = first.expect("a vector");
    let last = kernel.args.split(' ').next_back().unwrap_or("");
    let result = match last {
        "or" => format!("y[t % {r}]"),
        "oc" => format!("y[t % {c}]"),
        "oa" => format!("y[t % {}]", r * c),
        "ow" => format!("y[t % {w}]"),
        _ => "y".to_string(),
    };
    let (back, sum) = match ty {
        "f64" => (format!("{result} * 0.001"), result.clone()),
        "f32" => (
            format!("{result} * f64_to_f32 0.001"),
            format!("f32_to_f64 {result}"),
        ),
        _ => (format!("{result} % 256"), format!("nat_to_f64 {result}")),
    };
    out + &format!(
        "  let mut all := 0.0
  for t in 0..{turns} do
    let y := f {}
    {first}[t % {length}] := {back}
    all := all * 0.5 + {sum}
  all
",
        given.join(" ")
    )
}
