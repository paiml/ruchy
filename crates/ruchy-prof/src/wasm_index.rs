//! Zero-dependency WASM 1.0 binary section parser and function metadata index.

use crate::error::ProfError;
use std::collections::BTreeMap;

const WASM_MAGIC: [u8; 4] = [0x00, b'a', b's', b'm'];
const WASM_VERSION: u32 = 1;

/// Metadata for one function in a WASM module (imported or defined).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionMeta {
    /// Zero-based function index in the WASM function index space.
    pub idx: u32,
    /// Name from the custom `"name"` section (subsection 1) or `"module.field"` for imports.
    pub name: Option<String>,
    /// Exported name if exported as a function.
    pub exported_name: Option<String>,
    /// Code body size in bytes (`0` for imported functions).
    pub body_bytes: u32,
    /// Whether this function is imported rather than defined in the module.
    pub imported: bool,
}

impl FunctionMeta {
    /// Best human-readable display name for this function.
    pub fn display_name(&self) -> String {
        if let Some(ref name) = self.name {
            if !name.is_empty() {
                return name.clone();
            }
        }
        if let Some(ref exp) = self.exported_name {
            if !exp.is_empty() {
                return exp.clone();
            }
        }
        format!("func_{}", self.idx)
    }
}

/// Indexed function table extracted from a WASM 1.0 binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmModuleIndex {
    /// All functions in index order (`0..imported_count + defined_count`).
    pub functions: Vec<FunctionMeta>,
    /// Number of imported functions (occupy indices `0..imported_count`).
    pub imported_count: u32,
    /// Number of locally defined functions (occupy `imported_count..`).
    pub defined_count: u32,
}

impl WasmModuleIndex {
    /// Parse a WASM 1.0 binary and build its function metadata index.
    pub fn parse(bytes: &[u8]) -> Result<Self, ProfError> {
        let mut cur = Cursor::new(bytes);
        let magic = cur.read_bytes(4, "magic")?;
        if magic != WASM_MAGIC {
            return Err(ProfError::BadMagic);
        }
        let version = cur.read_u32_le("version")?;
        if version != WASM_VERSION {
            return Err(ProfError::UnsupportedVersion(version));
        }

        let mut imported: Vec<FunctionMeta> = Vec::new();
        let mut defined_count: usize = 0;
        let mut body_sizes: Option<Vec<u32>> = None;
        let mut exports: BTreeMap<u32, String> = BTreeMap::new();
        let mut custom_names: BTreeMap<u32, String> = BTreeMap::new();
        let mut last_section: Option<(u8, u8)> = None;

        while !cur.is_empty() {
            let section_id = cur.read_u8("section id")?;
            check_section_order(section_id, &mut last_section)?;
            let declared = cur.read_u32_leb("section size")? as usize;
            let remaining = cur.remaining();
            if declared > remaining {
                return Err(ProfError::SectionOutOfBounds {
                    section_id,
                    declared,
                    remaining,
                });
            }
            let payload = cur.read_bytes(declared, "section payload")?;
            parse_section(
                section_id,
                payload,
                &mut imported,
                &mut defined_count,
                &mut body_sizes,
                &mut exports,
                &mut custom_names,
            )?;
        }

        build_module_index(
            imported,
            defined_count,
            body_sizes.unwrap_or_default(),
            exports,
            custom_names,
        )
    }

    /// Look up function metadata by index.
    pub fn get(&self, func_idx: u32) -> Option<&FunctionMeta> {
        self.functions.get(func_idx as usize)
    }

    /// Resolve a display name for `func_idx`, falling back to `func_<idx>`.
    pub fn display_name(&self, func_idx: u32) -> String {
        self.get(func_idx)
            .map_or_else(|| format!("func_{func_idx}"), FunctionMeta::display_name)
    }
}

fn check_section_order(
    section_id: u8,
    last_section: &mut Option<(u8, u8)>,
) -> Result<(), ProfError> {
    if section_id == 0 {
        return Ok(());
    }
    let rank = section_rank(section_id)?;
    if let Some((prev_id, prev_rank)) = *last_section {
        if rank <= prev_rank {
            return Err(ProfError::OutOfOrderSection {
                prev: prev_id,
                got: section_id,
            });
        }
    }
    *last_section = Some((section_id, rank));
    Ok(())
}

fn build_module_index(
    imported: Vec<FunctionMeta>,
    defined_count: usize,
    bodies: Vec<u32>,
    exports: BTreeMap<u32, String>,
    custom_names: BTreeMap<u32, String>,
) -> Result<WasmModuleIndex, ProfError> {
    if defined_count != bodies.len() {
        return Err(ProfError::FuncCodeCountMismatch {
            declared: defined_count,
            bodies: bodies.len(),
        });
    }
    let imported_count = u32::try_from(imported.len()).map_err(|_| ProfError::TickOverflow)?;
    let defined_u32 = u32::try_from(defined_count).map_err(|_| ProfError::TickOverflow)?;
    let mut functions = imported;
    for (i, body_bytes) in bodies.into_iter().enumerate() {
        let idx = imported_count
            .checked_add(i as u32)
            .ok_or(ProfError::TickOverflow)?;
        functions.push(FunctionMeta {
            idx,
            name: None,
            exported_name: None,
            body_bytes,
            imported: false,
        });
    }
    for (idx, exp_name) in exports {
        if let Some(meta) = functions.get_mut(idx as usize) {
            meta.exported_name = Some(exp_name);
        }
    }
    for (idx, name) in custom_names {
        if let Some(meta) = functions.get_mut(idx as usize) {
            meta.name = Some(name);
        }
    }
    Ok(WasmModuleIndex {
        functions,
        imported_count,
        defined_count: defined_u32,
    })
}

fn parse_section(
    section_id: u8,
    payload: &[u8],
    imported: &mut Vec<FunctionMeta>,
    defined_count: &mut usize,
    body_sizes: &mut Option<Vec<u32>>,
    exports: &mut BTreeMap<u32, String>,
    custom_names: &mut BTreeMap<u32, String>,
) -> Result<(), ProfError> {
    let mut sub = Cursor::new(payload);
    match section_id {
        0 => parse_custom_section(&mut sub, custom_names)?,
        1 => {
            let _count = sub.read_u32_leb("type section count")?;
        }
        2 => {
            parse_import_section(&mut sub, imported)?;
            ensure_consumed(section_id, &sub)?;
        }
        3 => {
            let count = sub.read_u32_leb("function section count")? as usize;
            for _ in 0..count {
                let _type_idx = sub.read_u32_leb("function type index")?;
            }
            *defined_count = count;
            ensure_consumed(section_id, &sub)?;
        }
        7 => {
            parse_export_section(&mut sub, exports)?;
            ensure_consumed(section_id, &sub)?;
        }
        10 => {
            let bodies = parse_code_section(&mut sub)?;
            *body_sizes = Some(bodies);
            ensure_consumed(section_id, &sub)?;
        }
        _ => {}
    }
    Ok(())
}

fn section_rank(section_id: u8) -> Result<u8, ProfError> {
    match section_id {
        1..=5 => Ok(section_id),
        13 => Ok(6), // Tag section sits between Memory (5) and Global (6)
        6..=9 => Ok(section_id + 1),
        12 => Ok(11), // DataCount precedes Code (10)
        10 => Ok(12),
        11 => Ok(13),
        other => Err(ProfError::InvalidSectionId(other)),
    }
}

fn ensure_consumed(section_id: u8, cur: &Cursor<'_>) -> Result<(), ProfError> {
    if !cur.is_empty() {
        return Err(ProfError::TrailingSectionBytes {
            section_id,
            remaining: cur.remaining(),
        });
    }
    Ok(())
}

fn parse_import_section(
    cur: &mut Cursor<'_>,
    imported: &mut Vec<FunctionMeta>,
) -> Result<(), ProfError> {
    let count = cur.read_u32_leb("import count")? as usize;
    for _ in 0..count {
        let module = cur.read_str("import module")?;
        let field = cur.read_str("import field")?;
        let kind = cur.read_u8("import kind")?;
        match kind {
            0x00 => {
                let _type_idx = cur.read_u32_leb("import func type")?;
                let idx = u32::try_from(imported.len()).map_err(|_| ProfError::TickOverflow)?;
                imported.push(FunctionMeta {
                    idx,
                    name: Some(format!("{module}.{field}")),
                    exported_name: None,
                    body_bytes: 0,
                    imported: true,
                });
            }
            0x01 => {
                let _elem_type = cur.read_u8("import table elem type")?;
                skip_limits(cur, false)?;
            }
            0x02 => skip_limits(cur, true)?,
            0x03 => {
                let _val_type = cur.read_u8("import global val type")?;
                let _mutability = cur.read_u8("import global mutability")?;
            }
            0x04 => {
                let _attr = cur.read_u8("import tag attribute")?;
                let _type_idx = cur.read_u32_leb("import tag type")?;
            }
            other => return Err(ProfError::InvalidImportKind(other)),
        }
    }
    Ok(())
}

fn skip_limits(cur: &mut Cursor<'_>, allow_shared: bool) -> Result<(), ProfError> {
    let flag = cur.read_u8("limits flag")?;
    match flag {
        0x00 => {
            let _min = cur.read_u32_leb("limits min")?;
            Ok(())
        }
        0x01 => {
            let _min = cur.read_u32_leb("limits min")?;
            let _max = cur.read_u32_leb("limits max")?;
            Ok(())
        }
        0x03 if allow_shared => {
            let _min = cur.read_u32_leb("limits min")?;
            let _max = cur.read_u32_leb("limits max")?;
            Ok(())
        }
        0x04 => {
            let _min = cur.read_u64_leb("limits64 min")?;
            Ok(())
        }
        0x05 => {
            let _min = cur.read_u64_leb("limits64 min")?;
            let _max = cur.read_u64_leb("limits64 max")?;
            Ok(())
        }
        0x07 if allow_shared => {
            let _min = cur.read_u64_leb("limits64 min")?;
            let _max = cur.read_u64_leb("limits64 max")?;
            Ok(())
        }
        other => Err(ProfError::InvalidLimitFlag(other)),
    }
}

fn parse_export_section(
    cur: &mut Cursor<'_>,
    exports: &mut BTreeMap<u32, String>,
) -> Result<(), ProfError> {
    let count = cur.read_u32_leb("export count")? as usize;
    for _ in 0..count {
        let name = cur.read_str("export name")?;
        let kind = cur.read_u8("export kind")?;
        let idx = cur.read_u32_leb("export index")?;
        match kind {
            0x00 => {
                if !name.is_empty() {
                    exports.entry(idx).or_insert(name);
                }
            }
            0x01..=0x04 => {}
            other => return Err(ProfError::InvalidExportKind(other)),
        }
    }
    Ok(())
}

fn parse_code_section(cur: &mut Cursor<'_>) -> Result<Vec<u32>, ProfError> {
    let count = cur.read_u32_leb("code body count")? as usize;
    let mut sizes = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let body_size = cur.read_u32_leb("code body size")?;
        let _body = cur.read_bytes(body_size as usize, "code body")?;
        sizes.push(body_size);
    }
    Ok(sizes)
}

fn parse_custom_section(
    cur: &mut Cursor<'_>,
    custom_names: &mut BTreeMap<u32, String>,
) -> Result<(), ProfError> {
    let name = cur.read_str("custom section name")?;
    if name != "name" {
        return Ok(());
    }
    while !cur.is_empty() {
        let sub_id = cur.read_u8("name subsection id")?;
        let sub_len = cur.read_u32_leb("name subsection size")? as usize;
        if sub_len > cur.remaining() {
            return Err(ProfError::SectionOutOfBounds {
                section_id: 0,
                declared: sub_len,
                remaining: cur.remaining(),
            });
        }
        let sub_bytes = cur.read_bytes(sub_len, "name subsection payload")?;
        if sub_id == 1 {
            let mut sub = Cursor::new(sub_bytes);
            let count = sub.read_u32_leb("function name count")? as usize;
            for _ in 0..count {
                let func_idx = sub.read_u32_leb("function name index")?;
                let func_name = sub.read_str("function name")?;
                if !func_name.is_empty() {
                    custom_names.insert(func_idx, func_name);
                }
            }
            ensure_consumed(0, &sub)?;
        }
    }
    Ok(())
}

/// Bounds-checked byte cursor with strict LEB128 validation.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn read_u8(&mut self, context: &'static str) -> Result<u8, ProfError> {
        let b = *self
            .bytes
            .get(self.pos)
            .ok_or(ProfError::Truncated { context })?;
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, len: usize, context: &'static str) -> Result<&'a [u8], ProfError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ProfError::Truncated { context })?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(ProfError::Truncated { context })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u32_le(&mut self, context: &'static str) -> Result<u32, ProfError> {
        let b = self.read_bytes(4, context)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Strictly bounded unsigned 32-bit LEB128 decoder.
    /// Allows valid WASM padded encodings up to 5 bytes while rejecting >5 bytes
    /// and overflowing 5th bytes (`>= 0x10`).
    fn read_u32_leb(&mut self, context: &'static str) -> Result<u32, ProfError> {
        let mut result: u32 = 0;
        let mut shift: u32 = 0;
        for step in 0..5_u8 {
            let byte = self.read_u8(context)?;
            if step == 4 && byte >= 0x10 {
                return Err(ProfError::InvalidLeb128 { context });
            }
            result |= u32::from(byte & 0x7f) << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(ProfError::InvalidLeb128 { context })
    }

    /// Strictly bounded unsigned 64-bit LEB128 decoder (memory64 limits).
    fn read_u64_leb(&mut self, context: &'static str) -> Result<u64, ProfError> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        for step in 0..10_u8 {
            let byte = self.read_u8(context)?;
            if step == 9 && byte >= 0x02 {
                return Err(ProfError::InvalidLeb128 { context });
            }
            result |= u64::from(byte & 0x7f) << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(ProfError::InvalidLeb128 { context })
    }

    fn read_str(&mut self, context: &'static str) -> Result<String, ProfError> {
        let len = self.read_u32_leb(context)? as usize;
        let raw = self.read_bytes(len, context)?;
        std::str::from_utf8(raw)
            .map(str::to_string)
            .map_err(|_| ProfError::InvalidUtf8 { context })
    }
}
