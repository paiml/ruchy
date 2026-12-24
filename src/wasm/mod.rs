//! `ruchy wasm`: a WebAssembly module that runs one program.
//!
//! The module is the ruchy runtime, built for `wasm32-wasip1`, with the
//! text of the program written into it. The runtime keeps a block of
//! memory for a program, `SLOT` bytes that start out zero, and exports
//! the address of the block as the global `EXPORT`. `emit` adds one data
//! segment that fills the block: the length of the text in three bytes,
//! low byte first, one byte that says which form the text is in (`TERSE`,
//! `YAML` or `ENGLISH`), then the text. A runtime that finds a length
//! there runs that program and nothing else (`main.rs`). A runtime from
//! before the forms reads the four bytes as a length: for any text not
//! in the terse form, however short, that is more than the block holds,
//! and it runs nothing.
//!
//! The program is checked before it is packed, so the module holds only
//! a program that compiles, and one whose `main` is `pure`.
//!
//! Only as much of the WebAssembly binary format is read here as that
//! needs: the sections, the imports, the globals and the exports.

/// The bytes the runtime keeps for a program and its length.
pub const SLOT: usize = 1 << 20;

/// The name of the exported global that holds the address of the block.
pub const EXPORT: &str = "ruchy_program";

/// The forms a packed text is in. The terse form is zero, as the byte
/// was before there were forms.
pub const TERSE: u8 = 0;
pub const YAML: u8 = 1;
pub const ENGLISH: u8 = 2;

/// The length and the form of the text in a block that starts with
/// `head`, if a program is packed there.
pub fn packed(head: [u8; 4]) -> Option<(usize, u8)> {
    let len = u32::from_le_bytes([head[0], head[1], head[2], 0]) as usize;
    let known = head[3] <= ENGLISH;
    (len > 0 && len <= SLOT - 4 && known).then_some((len, head[3]))
}

/// What `ruchy wasm` says of a program that is not `pure`.
pub const REFUSED: &str = "only a `pure` program compiles to WASM, and `main` here is";

const HEADER: [u8; 8] = [0, b'a', b's', b'm', 1, 0, 0, 0];
const IMPORTS: u8 = 2;
const GLOBALS: u8 = 6;
const EXPORTS: u8 = 7;
const DATA: u8 = 11;
const DATA_COUNT: u8 = 12;
const GLOBAL_KIND: u8 = 3;
const I32_CONST: u8 = 0x41;
const END: u8 = 0x0b;

/// `runtime` with the program `src`, which is in `form`, in its block,
/// or why not.
pub fn emit(runtime: &[u8], src: &str, form: u8) -> Result<Vec<u8>, String> {
    let room = SLOT - 4;
    let len = u32::try_from(src.len())
        .ok()
        .filter(|n| *n as usize <= room)
        .ok_or_else(|| format!("the program is longer than {room} bytes"))?;
    let sections = sections(runtime).ok_or("the runtime is not a WebAssembly module")?;
    let at = address(&sections).ok_or(format!(
        "the runtime does not export the global `{EXPORT}` as a constant"
    ))?;
    if !sections.iter().any(|s| s.id == DATA) {
        return Err("the runtime has no data section".to_string());
    }
    let mut segment = vec![0, I32_CONST];
    sleb(&mut segment, i64::from(at));
    segment.push(END);
    leb(&mut segment, u64::from(len) + 4);
    let len = len.to_le_bytes();
    segment.extend_from_slice(&[len[0], len[1], len[2], form]);
    segment.extend_from_slice(src.as_bytes());

    let mut out = HEADER.to_vec();
    for s in &sections {
        let body = match s.id {
            DATA => one_more(s.body, &segment),
            DATA_COUNT => one_more(s.body, &[]),
            _ => Some(s.body.to_vec()),
        }
        .ok_or("the runtime has a section that cannot be read")?;
        out.push(s.id);
        leb(&mut out, body.len() as u64);
        out.extend_from_slice(&body);
    }
    Ok(out)
}

struct Section<'a> {
    id: u8,
    body: &'a [u8],
}

/// Reads a module byte by byte. Every read past the end gives `None`.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*first)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.bytes.len() {
            return None;
        }
        let (taken, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Some(taken)
    }

    /// An unsigned LEB128 number of at most 32 bits.
    fn u32(&mut self) -> Option<u32> {
        let mut n = 0u64;
        for shift in [0, 7, 14, 21, 28] {
            let b = self.byte()?;
            n |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return u32::try_from(n).ok();
            }
        }
        None
    }

    /// A signed LEB128 number of at most 32 bits.
    fn i32(&mut self) -> Option<i32> {
        let mut n = 0i64;
        for shift in [0, 7, 14, 21, 28] {
            let b = self.byte()?;
            n |= i64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                let bits = shift + 7;
                let signed = if b & 0x40 != 0 { n - (1i64 << bits) } else { n };
                return i32::try_from(signed).ok();
            }
        }
        None
    }

    fn name(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()?;
        self.take(n as usize)
    }

    /// The limits of a table or a memory.
    fn limits(&mut self) -> Option<()> {
        let flags = self.byte()?;
        if flags > 3 {
            return None;
        }
        self.u32()?;
        if flags & 1 != 0 {
            self.u32()?;
        }
        Some(())
    }
}

fn sections(module: &[u8]) -> Option<Vec<Section<'_>>> {
    let mut r = Reader { bytes: module };
    if r.take(8)? != HEADER {
        return None;
    }
    let mut found = Vec::new();
    while !r.bytes.is_empty() {
        let id = r.byte()?;
        let size = r.u32()?;
        let body = r.take(size as usize)?;
        found.push(Section { id, body });
    }
    Some(found)
}

fn body<'a>(sections: &[Section<'a>], id: u8) -> Option<Reader<'a>> {
    let s = sections.iter().find(|s| s.id == id)?;
    Some(Reader { bytes: s.body })
}

/// How many globals the module imports. They come before its own in
/// the numbering.
fn imported_globals(sections: &[Section<'_>]) -> Option<u32> {
    let Some(mut r) = body(sections, IMPORTS) else {
        return Some(0);
    };
    let mut globals = 0;
    for _ in 0..r.u32()? {
        r.name()?;
        r.name()?;
        match r.byte()? {
            0 => {
                r.u32()?;
            }
            1 => {
                r.byte()?;
                r.limits()?;
            }
            2 => r.limits()?,
            GLOBAL_KIND => {
                r.take(2)?;
                globals += 1;
            }
            _ => return None,
        }
    }
    Some(globals)
}

/// The number of the global exported as `EXPORT`.
fn exported(sections: &[Section<'_>]) -> Option<u32> {
    let mut r = body(sections, EXPORTS)?;
    for _ in 0..r.u32()? {
        let name = r.name()?;
        let kind = r.byte()?;
        let index = r.u32()?;
        if name == EXPORT.as_bytes() && kind == GLOBAL_KIND {
            return Some(index);
        }
    }
    None
}

/// The address of the block: the value of the exported global, when it
/// is the module's own and a constant.
fn address(sections: &[Section<'_>]) -> Option<i32> {
    let own = exported(sections)?.checked_sub(imported_globals(sections)?)?;
    let mut r = body(sections, GLOBALS)?;
    if own >= r.u32()? {
        return None;
    }
    for _ in 0..own {
        r.take(2)?;
        constant(&mut r)?;
    }
    r.take(2)?;
    if r.byte()? != I32_CONST {
        return None;
    }
    let at = r.i32()?;
    (r.byte()? == END && at >= 0).then_some(at)
}

/// Steps over the one-instruction expression that starts a global.
fn constant(r: &mut Reader<'_>) -> Option<()> {
    match r.byte()? {
        I32_CONST => {
            r.i32()?;
        }
        // i64.const
        0x42 => while r.byte()? & 0x80 != 0 {},
        // f32.const and f64.const
        0x43 => {
            r.take(4)?;
        }
        0x44 => {
            r.take(8)?;
        }
        // global.get, ref.null and ref.func
        0x23 | 0xd0 | 0xd2 => {
            r.u32()?;
        }
        _ => return None,
    }
    (r.byte()? == END).then_some(())
}

/// A section body that starts with a count, with the count one higher
/// and `more` after the rest.
fn one_more(body: &[u8], more: &[u8]) -> Option<Vec<u8>> {
    let mut r = Reader { bytes: body };
    let count = r.u32()?.checked_add(1)?;
    let mut out = Vec::new();
    leb(&mut out, u64::from(count));
    out.extend_from_slice(r.bytes);
    out.extend_from_slice(more);
    Some(out)
}

fn leb(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut n: i64) {
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        let done = (n == 0 && low & 0x40 == 0) || (n == -1 && low & 0x40 != 0);
        if done {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(id: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![id];
        leb(&mut out, body.len() as u64);
        out.extend_from_slice(body);
        out
    }

    /// A module with one imported global, two of its own (the second at
    /// `at`, exported as `name`), a data count and one data segment.
    fn runtime(name: &str, at: i64, data: bool) -> Vec<u8> {
        let mut m = HEADER.to_vec();
        // One function type, so the function import below has a type.
        m.extend(section(1, &[1, 0x60, 0, 0]));
        let mut imports = vec![4];
        imports.extend([1, b'e', 1, b'f', 0, 0]);
        imports.extend([1, b'e', 1, b't', 1, 0x70, 1, 1, 2]);
        imports.extend([1, b'e', 1, b'm', 2, 0, 1]);
        imports.extend([1, b'e', 1, b'g', 3, 0x7f, 0]);
        m.extend(section(IMPORTS, &imports));
        let mut globals = vec![2, 0x7e, 0, 0x42, 0xff, 0x00, END, 0x7f, 0, I32_CONST];
        sleb(&mut globals, at);
        globals.push(END);
        m.extend(section(GLOBALS, &globals));
        let mut exports = vec![2, 1, b'x', 0, 0];
        exports.push(name.len() as u8);
        exports.extend(name.as_bytes());
        exports.extend([GLOBAL_KIND, 2]);
        m.extend(section(EXPORTS, &exports));
        if data {
            m.extend(section(DATA_COUNT, &[1]));
            m.extend(section(DATA, &[1, 0, I32_CONST, 8, END, 2, 7, 7]));
        }
        m.extend(section(0, &[1, b'n', 9, 9]));
        m
    }

    #[test]
    fn the_form_of_the_text_is_the_fourth_byte_of_the_block() {
        for form in [TERSE, YAML, ENGLISH] {
            let made = emit(&runtime(EXPORT, 8, true), "hi", form).unwrap_or_default();
            let found = sections(&made).unwrap_or_default();
            let body = found[5].body;
            let head = &body[body.len() - 6..];
            assert_eq!(head, [2, 0, 0, form, b'h', b'i']);
            assert_eq!(packed([2, 0, 0, form]), Some((2, form)));
        }
        // Nothing is packed in a block of zeros, in one with a form not
        // known, or in one that says more than the block holds.
        assert_eq!(packed([0, 0, 0, 0]), None);
        assert_eq!(packed([0, 0, 0, YAML]), None);
        assert_eq!(packed([2, 0, 0, 3]), None);
        assert_eq!(packed([0xfd, 0xff, 0x0f, 0]), None);
        assert_eq!(packed([0xfc, 0xff, 0x0f, 0]), Some((SLOT - 4, TERSE)));
    }

    #[test]
    fn the_program_goes_in_one_more_data_segment_at_the_block() {
        let made = emit(&runtime(EXPORT, 70000, true), "hi", TERSE).unwrap_or_default();
        let found = sections(&made).unwrap_or_default();
        let ids: Vec<u8> = found.iter().map(|s| s.id).collect();
        assert_eq!(ids, [1, IMPORTS, GLOBALS, EXPORTS, DATA_COUNT, DATA, 0]);
        assert_eq!(found[4].body, [2]);
        let mut want = vec![2, 0, I32_CONST, 8, END, 2, 7, 7, 0, I32_CONST];
        sleb(&mut want, 70000);
        want.extend([END, 6, 2, 0, 0, 0, b'h', b'i']);
        assert_eq!(found[5].body, want);
        // Every other section is as it was.
        let before = runtime(EXPORT, 70000, true);
        let before = sections(&before).unwrap_or_default();
        for i in [0, 1, 2, 3, 6] {
            assert_eq!(found[i].body, before[i].body);
        }
    }

    #[test]
    fn a_module_that_is_not_a_runtime_is_refused() {
        let no = |m: &[u8]| emit(m, "hi", TERSE).err().unwrap_or_default();
        assert_eq!(no(b"\0asm"), "the runtime is not a WebAssembly module");
        assert_eq!(
            no(b"text, not a module"),
            "the runtime is not a WebAssembly module"
        );
        let export = "the runtime does not export the global `ruchy_program` as a constant";
        assert_eq!(no(&runtime("other", 8, true)), export);
        assert_eq!(no(&runtime(EXPORT, -8, true)), export);
        assert_eq!(no(&HEADER), export);
        assert_eq!(
            no(&runtime(EXPORT, 8, false)),
            "the runtime has no data section"
        );
        // Cut short anywhere before the end of the data, it is not a
        // module, or has not the export or the data. (The last six
        // bytes are a section a module can do without.)
        let whole = runtime(EXPORT, 8, true);
        for cut in 0..whole.len() - 6 {
            assert!(emit(&whole[..cut], "hi", TERSE).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn a_program_that_does_not_fit_the_block_is_refused() {
        let m = runtime(EXPORT, 8, true);
        assert!(emit(&m, &"a".repeat(SLOT - 4), TERSE).is_ok());
        assert_eq!(
            emit(&m, &"a".repeat(SLOT - 3), TERSE)
                .err()
                .unwrap_or_default(),
            format!("the program is longer than {} bytes", SLOT - 4)
        );
    }

    #[test]
    fn numbers_are_written_and_read_the_same() {
        for n in [
            0i64,
            1,
            63,
            64,
            -1,
            -64,
            -65,
            8191,
            8192,
            70000,
            i64::from(i32::MAX),
            i64::from(i32::MIN),
        ] {
            let mut b = Vec::new();
            sleb(&mut b, n);
            let mut r = Reader { bytes: &b };
            assert_eq!(r.i32().map(i64::from), Some(n));
            assert!(r.bytes.is_empty());
        }
        for n in [0u64, 127, 128, 16383, 16384, u64::from(u32::MAX)] {
            let mut b = Vec::new();
            leb(&mut b, n);
            let mut r = Reader { bytes: &b };
            assert_eq!(r.u32().map(u64::from), Some(n));
        }
        // Too long, or too large for 32 bits.
        assert_eq!(
            Reader {
                bytes: &[0x80, 0x80, 0x80, 0x80, 0x80, 0]
            }
            .u32(),
            None
        );
        assert_eq!(
            Reader {
                bytes: &[0xff, 0xff, 0xff, 0xff, 0x7f]
            }
            .u32(),
            None
        );
        assert_eq!(
            Reader {
                bytes: &[0x80, 0x80, 0x80, 0x80, 0x80, 0]
            }
            .i32(),
            None
        );
    }
}

mod const_fold;
pub mod emit;
#[cfg(test)]
mod parity;
pub use emit::emit_direct;
