//! Runs the kernels on a GPU and compares every bit: the cases with the
//! simulator (which the tests of `ruchy replace` compare with the
//! interpreter), and the dot product with the CPU version of it.

use std::alloc::Layout;
use std::ffi::c_void;
use std::time::Instant;

use ruchy_gpu_bench::fold;
use trueno_gpu::driver::{
    CublasHandle, CudaContext, CudaModule, CudaStream, GpuBuffer, LaunchConfig,
};
use trueno_gpu::GpuError;

use crate::simulate::{self, Arg};

#[path = "../../kernels/dot.rs"]
mod cpu;

/// What an output holds before a kernel is run: a NaN no kernel makes.
const EMPTY: f32 = f32::from_bits(0x7fc0_dead);
const GROUP: u32 = 256;
/// Up to this many blocks the CPU adds the sums of kernel 1.
const FEW: usize = 65;

type Done<T> = Result<T, GpuError>;

/// An argument of a kernel, on the GPU.
enum On<'a> {
    Floats(&'a GpuBuffer<f32>, usize),
    Whole(u32),
    Float(f32),
}

struct Gpu {
    module: CudaModule,
    stream: CudaStream,
    /// Set by a thread that finds a fault.
    flag: Shared,
    ctx: CudaContext,
}

impl Gpu {
    fn new(ptx: &str) -> Done<Gpu> {
        let ctx = CudaContext::new(0)?;
        Ok(Gpu {
            module: CudaModule::from_ptx(&ctx, ptx)?,
            stream: CudaStream::new(&ctx)?,
            flag: Shared::new(1)?,
            ctx,
        })
    }

    /// Starts one thread for each of the first `threads` elements of `out`.
    fn start(&mut self, name: &str, args: &[On], out: &GpuBuffer<f32>, threads: u32) -> Done<()> {
        // Each parameter in a word of its own: a GPU reads the low bytes.
        let mut words: Vec<u64> = Vec::new();
        for arg in args {
            match arg {
                On::Floats(all, len) => words.extend([all.as_ptr(), *len as u64]),
                On::Whole(n) => words.push(u64::from(*n)),
                On::Float(x) => words.push(u64::from(x.to_bits())),
            }
        }
        words.extend([out.as_ptr(), u64::from(threads), self.flag.gpu.as_ptr()]);
        let mut places: Vec<*mut c_void> = words
            .iter_mut()
            .map(|word| std::ptr::from_mut(word).cast())
            .collect();
        let size = LaunchConfig::linear(threads, GROUP);
        // SAFETY: `places` points at one word for each parameter, in the
        // order `ruchy replace --ptx` declares them, and the driver copies
        // them before it returns. A kernel reads a slice only below its
        // length, writes `out` only below `threads`, and `flag` has one
        // element; the caller keeps all of them until the stream is done.
        unsafe {
            self.stream
                .launch_kernel(&mut self.module, name, &size, &mut places)
        }
    }

    /// Waits for the kernels, and says whether a thread found a fault.
    fn fault(&mut self) -> Done<bool> {
        self.stream.synchronize()?;
        // SAFETY: the stream is done, so nothing writes the flag now; it is
        // the first element of pages that `self.flag` keeps.
        let set = unsafe { self.flag.read(1) }[0].to_bits() != 0;
        if set {
            // SAFETY: as above.
            unsafe { self.flag.pages.write_volatile(0.0) };
        }
        Ok(set)
    }
}

/// Memory of the CPU that a GPU writes: no copy after a kernel.
struct Shared {
    /// Dropped by hand, before the pages.
    gpu: std::mem::ManuallyDrop<GpuBuffer<f32>>,
    pages: *mut f32,
    layout: Layout,
}

impl Shared {
    fn new(len: usize) -> Done<Shared> {
        let size = (len.max(1) * 4).next_multiple_of(4096);
        let layout = Layout::from_size_align(size, 4096).expect("a layout");
        // SAFETY: `layout` has a size over zero.
        let pages = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<f32>();
        assert!(!pages.is_null(), "no memory");
        // SAFETY: whole pages, all set, freed only after the buffer.
        match unsafe { GpuBuffer::from_host_registered(pages, size / 4) } {
            Ok(gpu) => {
                let gpu = std::mem::ManuallyDrop::new(gpu);
                Ok(Shared { gpu, pages, layout })
            }
            Err(e) => {
                // SAFETY: made above with this layout, and nothing has it.
                unsafe { std::alloc::dealloc(pages.cast(), layout) };
                Err(e)
            }
        }
    }

    /// A copy of the first `len` elements.
    ///
    /// # Safety
    ///
    /// No kernel that writes them is still running.
    unsafe fn read(&self, len: usize) -> Vec<f32> {
        assert!(len * 4 <= self.layout.size());
        // SAFETY: `len` elements are inside the pages, and set; volatile,
        // because the GPU writes them.
        (0..len)
            .map(|i| unsafe { self.pages.add(i).read_volatile() })
            .collect()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the buffer goes once and first, then the pages it used,
        // which `new` made with this layout.
        unsafe {
            std::mem::ManuallyDrop::drop(&mut self.gpu);
            std::alloc::dealloc(self.pages.cast(), self.layout);
        }
    }
}

/// The dot product of two lists on the GPU, and room for its sums.
struct Dot {
    a: GpuBuffer<f32>,
    b: GpuBuffer<f32>,
    sums: GpuBuffer<f32>,
    /// What the CPU reads: the sums of up to `FEW` blocks, or the groups.
    last: Shared,
}

impl Dot {
    fn new(gpu: &Gpu, a: &[f32], b: &[f32]) -> Done<Dot> {
        let (blocks, groups) = fold::parts(a.len());
        let on = |all: &[f32]| match all {
            [] => GpuBuffer::new(&gpu.ctx, 1),
            all => GpuBuffer::from_host(&gpu.ctx, all),
        };
        Ok(Dot {
            a: on(a)?,
            b: on(b)?,
            sums: GpuBuffer::new(&gpu.ctx, blocks.max(1) * 32)?,
            last: Shared::new(groups.max(blocks.min(FEW)) * 32)?,
        })
    }

    fn run(&self, gpu: &mut Gpu, a: &[f32], b: &[f32]) -> Done<f32> {
        let len = a.len();
        let (blocks, groups) = fold::parts(len);
        if groups == 0 {
            return Ok(fold::finish(a, b, &[]));
        }
        let whole = On::Whole((len / 32 * 32) as u32);
        let args = [On::Floats(&self.a, len), On::Floats(&self.b, len), whole];
        if blocks <= FEW {
            gpu.start("dot_lane", &args, &self.last.gpu, blocks as u32 * 32)?;
            assert!(!gpu.fault()?, "a dot product set the flag");
            // SAFETY: the stream is done, and `gpu` starts nothing else.
            let sums = unsafe { self.last.read(blocks * 32) };
            return Ok(fold::finish(a, b, &fold::groups(&sums)));
        }
        gpu.start("dot_lane", &args, &self.sums, blocks as u32 * 32)?;
        let args = [
            On::Floats(&self.sums, blocks * 32),
            On::Whole(blocks as u32),
        ];
        gpu.start("dot_group", &args, &self.last.gpu, groups as u32 * 32)?;
        assert!(!gpu.fault()?, "a dot product set the flag");
        // SAFETY: as above.
        let groups = unsafe { self.last.read(groups * 32) };
        Ok(fold::finish(a, b, &groups))
    }
}

/// xorshift64*
fn next(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
}

fn floats(state: &mut u64, len: usize, powers: u64) -> Vec<f32> {
    let one = |_| {
        let (x, power) = (next(state) as i32 as f32, next(state) % powers);
        x * 2f32.powi(power as i32 - if powers == 1 { 31 } else { 110 })
    };
    (0..len).map(one).collect()
}

fn odd(state: &mut u64) -> f32 {
    let odd = [0.0, -0.0, 1.0e-45, -1.0e-40, f32::MAX, f32::INFINITY];
    match next(state) % 40 {
        k @ 0..6 => odd[k as usize],
        6 => f32::NAN,
        _ => (next(state) % 2001) as f32 / 64.0 - 15.0,
    }
}

/// Every case and what its parameters before the last are: lists (`v`),
/// floats (`f`) and whole numbers (`n`).
const CASES: [(&str, &str); 9] = [
    ("whole", "nn"),
    ("divide", "nn"),
    ("floats", "vvf"),
    ("largest", "vf"),
    ("summed", "vf"),
    ("matched", "vn"),
    ("needs", "vn"),
    ("rows", "vvnn"),
    ("nested", "vnn"),
];

/// Each case with `turns` sets of arguments, 256 threads each: every
/// thread stores the bits the simulator gives, or nothing when it faults.
fn cases(turns: usize) -> Done<()> {
    let text = ruchy_gpu_bench::all_cases();
    let mut gpu = Gpu::new(&text)?;
    let mut state = 0x9e37;
    let mut out = GpuBuffer::new(&gpu.ctx, GROUP as usize)?;
    for (name, kinds) in CASES {
        let kernel = simulate::kernel(&text, name);
        let (mut good, mut faults) = (0, 0);
        for turn in 0..turns {
            let mut lists = Vec::new();
            for _ in kinds.matches('v') {
                let len = 1 + next(&mut state) as usize % 300;
                lists.push((0..len).map(|_| odd(&mut state)).collect::<Vec<f32>>());
            }
            let on: Vec<GpuBuffer<f32>> = lists
                .iter()
                .map(|list| GpuBuffer::from_host(&gpu.ctx, list))
                .collect::<Done<_>>()?;
            let (mut args, mut there, mut list) = (Vec::new(), Vec::new(), 0);
            for kind in kinds.chars() {
                match kind {
                    'v' => {
                        args.push(Arg::Floats(&lists[list]));
                        there.push(On::Floats(&on[list], lists[list].len()));
                        list += 1;
                    }
                    'f' => {
                        let x = odd(&mut state);
                        args.push(Arg::Float(x));
                        there.push(On::Float(x));
                    }
                    _ => {
                        let n = match (next(&mut state) % 3, turn % 3) {
                            (0, 0) => u32::MAX - next(&mut state) as u32 % 4,
                            (1, 0) => 1 << (next(&mut state) % 32),
                            _ => next(&mut state) as u32 % 13,
                        };
                        // Billions of rows without an element end no test.
                        let many = matches!(args.last(), Some(Arg::Whole(rows)) if *rows > 13);
                        let n = n.max(u32::from(name == "nested" && many));
                        args.push(Arg::Whole(n));
                        there.push(On::Whole(n));
                    }
                }
            }
            let want = kernel.run(&args, 0..GROUP);
            out.copy_from_host(&[EMPTY; GROUP as usize])?;
            gpu.start(name, &there, &out, GROUP)?;
            assert_eq!(gpu.fault()?, want.contains(&None), "{name}: the flag");
            let mut ours = [0.0; GROUP as usize];
            out.copy_to_host(&mut ours)?;
            for (i, (ours, want)) in ours.iter().zip(&want).enumerate() {
                let same = match want {
                    Some(x) if x.is_nan() => ours.is_nan() && ours.to_bits() != EMPTY.to_bits(),
                    Some(x) => ours.to_bits() == x.to_bits(),
                    None => ours.to_bits() == EMPTY.to_bits(),
                };
                assert!(same, "{name}, thread {i}: {ours:e}, not {want:?}");
                good += usize::from(want.is_some());
                faults += usize::from(want.is_none());
            }
        }
        println!("{name:8} {good:6} results and {faults:6} faults as in the simulator");
    }
    Ok(())
}

/// The dot product at lengths around each limit of the kernels.
fn dots(gpu: &mut Gpu) -> Done<()> {
    let mut state = 77;
    let mut count = 0;
    let near = |n: usize| [n.saturating_sub(1), n, n + 1, n + 45];
    let around = [0, 32, 64, 4096, 8192, 266_240, 270_336, 1 << 20, 5_000_000];
    for len in around.into_iter().flat_map(near) {
        for powers in [1, 60] {
            let a = floats(&mut state, len, powers);
            let b = floats(&mut state, len, powers);
            let ours = Dot::new(gpu, &a, &b)?.run(gpu, &a, &b)?;
            let want = cpu::dot(&a, &b);
            assert_eq!(ours.to_bits(), want.to_bits(), "{len}: {ours:e} {want:e}");
            count += 1;
        }
    }
    println!("dot      {count:6} results with the bits of the CPU version");
    Ok(())
}

type Sdot =
    unsafe extern "C" fn(*mut c_void, i32, *const f32, i32, *const f32, i32, *mut f32) -> i32;

/// The time of one call, in microseconds, that three of four calls beat
/// or a quarter do: `(quarter, middle, three quarters)`.
fn spread(mut all: Vec<f64>) -> (f64, f64, f64) {
    all.sort_by(f64::total_cmp);
    let at = |k: usize| all[all.len() * k / 4];
    (at(1), at(2), at(3))
}

/// Our dot product and cuBLAS's in turns, on the same data.
fn times(gpu: &mut Gpu) -> Result<(), Box<dyn std::error::Error>> {
    // The names `CublasHandle` tries, in its order: a handle is of use only
    // to the library that made it.
    // SAFETY: cuBLAS is opened by its name and runs only its own set-up.
    let library = ["libcublas.so.12", "libcublas.so"]
        .iter()
        .find_map(|name| unsafe { libloading::Library::new(name) }.ok())
        .ok_or("no cuBLAS on this machine")?;
    // SAFETY: the type is that of `cublasSdot_v2` in `cublas_v2.h`.
    let sdot = unsafe { library.get::<Sdot>(b"cublasSdot_v2") }?;
    let blas = CublasHandle::new(&gpu.ctx)?;
    blas.set_stream(&gpu.stream)?;
    println!("us, a quarter / half / three quarters of the calls below it");
    println!("{:>9}  {:>24}  {:>24}  ratio", "length", "ours", "cuBLAS");
    let mut state = 5;
    for power in [12, 14, 16, 18, 20, 22, 24, 26] {
        let len = 1usize << power;
        let a = floats(&mut state, len, 1);
        let b = floats(&mut state, len, 1);
        let dot = Dot::new(gpu, &a, &b)?;
        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
        let turns = if power > 22 { 200 } else { 1000 };
        for turn in 0..turns + 20 {
            // Each goes first half of the time.
            for ours_now in [turn % 2 == 0, turn % 2 == 1] {
                let start = Instant::now();
                if ours_now {
                    std::hint::black_box(dot.run(gpu, &a, &b)?);
                } else {
                    let (x, y) = (dot.a.as_ptr() as *const f32, dot.b.as_ptr() as *const f32);
                    let mut sum = 0.0;
                    // SAFETY: both lists have `len` elements on the GPU, and
                    // the call returns after it wrote `sum`.
                    let code = unsafe { sdot(blas.raw(), len as i32, x, 1, y, 1, &mut sum) };
                    assert_eq!(code, 0, "cublasSdot_v2");
                    std::hint::black_box(sum);
                }
                let time = start.elapsed().as_secs_f64() * 1e6;
                match (turn < 20, ours_now) {
                    (true, _) => {}
                    (_, true) => ours.push(time),
                    _ => theirs.push(time),
                }
            }
        }
        let (o, t) = (spread(ours), spread(theirs));
        let show = |x: (f64, f64, f64)| format!("{:.1} / {:.1} / {:.1}", x.0, x.1, x.2);
        println!(
            "{len:9}  {:>24}  {:>24}  {:.2}",
            show(o),
            show(t),
            t.1 / o.1
        );
    }
    Ok(())
}

/// `time`: also compare the speed with cuBLAS.
pub fn run(time: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut gpu = Gpu::new(&ruchy_gpu_bench::dot())?;
    println!(
        "{}, {:?}",
        gpu.ctx.device_name()?,
        gpu.ctx.compute_capability()?
    );
    cases(60)?;
    dots(&mut gpu)?;
    if time {
        times(&mut gpu)?;
    }
    Ok(())
}
