//! Strict, zero-dependency JSON manifest serialization and parsing for staged bundles.

use crate::error::BundleError;
use std::collections::BTreeMap;

pub const MANIFEST_SCHEMA_VERSION: u64 = 1;
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_OBJECT_KEYS: usize = 32;

/// Per-file integrity entry stored in `<kernel_id>.manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub filename: String,
    pub sha256: String,
    pub bytes: u64,
}

/// Parsed representation of `<kernel_id>.manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleManifest {
    pub schema_version: u64,
    pub kernel_id: String,
    pub theorem_name: String,
    pub ir_sha256: String,
    pub allow_arch_intrinsics: bool,
    pub bundle_sha256: String,
    pub rust: FileEntry,
    pub contract_yaml: FileEntry,
    pub lean_proof: FileEntry,
}

impl BundleManifest {
    /// Serialize the manifest as deterministic, pretty-printed JSON with trailing newline.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("{\n");
        out.push_str(&format!("  \"schema_version\": {},\n", self.schema_version));
        out.push_str("  \"kernel_id\": ");
        push_json_string(&mut out, &self.kernel_id);
        out.push_str(",\n");
        out.push_str("  \"theorem_name\": ");
        push_json_string(&mut out, &self.theorem_name);
        out.push_str(",\n");
        out.push_str("  \"ir_sha256\": ");
        push_json_string(&mut out, &self.ir_sha256);
        out.push_str(",\n");
        out.push_str(&format!(
            "  \"allow_arch_intrinsics\": {},\n",
            self.allow_arch_intrinsics
        ));
        out.push_str("  \"bundle_sha256\": ");
        push_json_string(&mut out, &self.bundle_sha256);
        out.push_str(",\n");
        out.push_str("  \"files\": {\n");
        push_file_entry(&mut out, "rust", &self.rust, true);
        push_file_entry(&mut out, "contract_yaml", &self.contract_yaml, true);
        push_file_entry(&mut out, "lean_proof", &self.lean_proof, false);
        out.push_str("  }\n");
        out.push_str("}\n");
        out
    }

    /// Strictly parse a manifest JSON document, rejecting oversized inputs, unknown/missing/
    /// duplicate fields, and non-conforming JSON escapes.
    pub fn from_json_str(input: &str) -> Result<Self, BundleError> {
        if input.len() > MAX_MANIFEST_BYTES {
            return Err(BundleError::InvalidManifest {
                reason: format!(
                    "manifest exceeds maximum size ({} > {MAX_MANIFEST_BYTES} bytes)",
                    input.len()
                ),
            });
        }
        let value = parse_json(input)?;
        let mut root = expect_object(value, "manifest root")?;

        let schema_version = take_u64(&mut root, "schema_version")?;
        if schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(BundleError::InvalidManifest {
                reason: format!(
                    "unsupported schema_version {schema_version} (expected {MANIFEST_SCHEMA_VERSION})"
                ),
            });
        }

        let kernel_id = take_string(&mut root, "kernel_id")?;
        let theorem_name = take_string(&mut root, "theorem_name")?;
        let ir_sha256 = take_string(&mut root, "ir_sha256")?;
        let allow_arch_intrinsics = take_bool(&mut root, "allow_arch_intrinsics")?;
        let bundle_sha256 = take_string(&mut root, "bundle_sha256")?;
        let files_val = root
            .remove("files")
            .ok_or_else(|| BundleError::InvalidManifest {
                reason: "missing required field `files`".to_owned(),
            })?;

        if let Some((extra, _)) = root.into_iter().next() {
            return Err(BundleError::InvalidManifest {
                reason: format!("unexpected top-level field `{extra}`"),
            });
        }

        let mut files = expect_object(files_val, "files")?;
        let rust = parse_file_entry(&mut files, "rust")?;
        let contract_yaml = parse_file_entry(&mut files, "contract_yaml")?;
        let lean_proof = parse_file_entry(&mut files, "lean_proof")?;
        if let Some((extra, _)) = files.into_iter().next() {
            return Err(BundleError::InvalidManifest {
                reason: format!("unexpected field `files.{extra}`"),
            });
        }

        Ok(Self {
            schema_version,
            kernel_id,
            theorem_name,
            ir_sha256,
            allow_arch_intrinsics,
            bundle_sha256,
            rust,
            contract_yaml,
            lean_proof,
        })
    }
}

fn push_file_entry(out: &mut String, key: &str, entry: &FileEntry, trailing_comma: bool) {
    out.push_str(&format!("    \"{key}\": {{\n"));
    out.push_str("      \"filename\": ");
    push_json_string(out, &entry.filename);
    out.push_str(",\n");
    out.push_str("      \"sha256\": ");
    push_json_string(out, &entry.sha256);
    out.push_str(",\n");
    out.push_str(&format!("      \"bytes\": {}\n", entry.bytes));
    if trailing_comma {
        out.push_str("    },\n");
    } else {
        out.push_str("    }\n");
    }
}

fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn parse_file_entry(
    files: &mut BTreeMap<String, JsonVal>,
    key: &'static str,
) -> Result<FileEntry, BundleError> {
    let val = files
        .remove(key)
        .ok_or_else(|| BundleError::InvalidManifest {
            reason: format!("missing required field `files.{key}`"),
        })?;
    let mut obj = expect_object(val, key)?;
    let filename = take_string(&mut obj, "filename")?;
    let sha256 = take_string(&mut obj, "sha256")?;
    let bytes = take_u64(&mut obj, "bytes")?;
    if let Some((extra, _)) = obj.into_iter().next() {
        return Err(BundleError::InvalidManifest {
            reason: format!("unexpected field `files.{key}.{extra}`"),
        });
    }
    Ok(FileEntry {
        filename,
        sha256,
        bytes,
    })
}

fn expect_object(val: JsonVal, ctx: &str) -> Result<BTreeMap<String, JsonVal>, BundleError> {
    match val {
        JsonVal::Object(map) => Ok(map),
        _ => Err(BundleError::InvalidManifest {
            reason: format!("expected JSON object for `{ctx}`"),
        }),
    }
}

fn take_string(map: &mut BTreeMap<String, JsonVal>, key: &str) -> Result<String, BundleError> {
    match map.remove(key) {
        Some(JsonVal::Str(s)) => Ok(s),
        Some(_) => Err(BundleError::InvalidManifest {
            reason: format!("field `{key}` must be a string"),
        }),
        None => Err(BundleError::InvalidManifest {
            reason: format!("missing required field `{key}`"),
        }),
    }
}

fn take_u64(map: &mut BTreeMap<String, JsonVal>, key: &str) -> Result<u64, BundleError> {
    match map.remove(key) {
        Some(JsonVal::U64(n)) => Ok(n),
        Some(_) => Err(BundleError::InvalidManifest {
            reason: format!("field `{key}` must be an unsigned integer"),
        }),
        None => Err(BundleError::InvalidManifest {
            reason: format!("missing required field `{key}`"),
        }),
    }
}

fn take_bool(map: &mut BTreeMap<String, JsonVal>, key: &str) -> Result<bool, BundleError> {
    match map.remove(key) {
        Some(JsonVal::Bool(b)) => Ok(b),
        Some(_) => Err(BundleError::InvalidManifest {
            reason: format!("field `{key}` must be a boolean"),
        }),
        None => Err(BundleError::InvalidManifest {
            reason: format!("missing required field `{key}`"),
        }),
    }
}

#[derive(Debug)]
enum JsonVal {
    Object(BTreeMap<String, JsonVal>),
    Str(String),
    U64(u64),
    Bool(bool),
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

fn parse_json(input: &str) -> Result<JsonVal, BundleError> {
    let mut p = Parser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(BundleError::InvalidManifest {
            reason: format!("trailing data at byte {}", p.pos),
        });
    }
    Ok(val)
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, BundleError> {
        if depth > 8 {
            return Err(BundleError::InvalidManifest {
                reason: "manifest JSON nesting depth exceeded".to_owned(),
            });
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.parse_literal(b"true").map(|()| JsonVal::Bool(true)),
            Some(b'f') => self.parse_literal(b"false").map(|()| JsonVal::Bool(false)),
            Some(b'0'..=b'9') => self.parse_u64().map(JsonVal::U64),
            Some(ch) => Err(BundleError::InvalidManifest {
                reason: format!("unexpected byte 0x{ch:02x} at position {}", self.pos),
            }),
            None => Err(BundleError::InvalidManifest {
                reason: "unexpected end of manifest JSON".to_owned(),
            }),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, BundleError> {
        self.pos += 1; // consume '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(map));
        }
        loop {
            if map.len() >= MAX_OBJECT_KEYS {
                return Err(BundleError::InvalidManifest {
                    reason: format!("JSON object exceeds max key count ({MAX_OBJECT_KEYS})"),
                });
            }
            let (key, val) = self.parse_object_entry(depth)?;
            if map.insert(key.clone(), val).is_some() {
                return Err(BundleError::InvalidManifest {
                    reason: format!("duplicate JSON key `{key}`"),
                });
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Object(map));
                }
                _ => {
                    return Err(BundleError::InvalidManifest {
                        reason: format!("expected `,` or `}}` at position {}", self.pos),
                    });
                }
            }
        }
    }

    fn parse_object_entry(&mut self, depth: usize) -> Result<(String, JsonVal), BundleError> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return Err(BundleError::InvalidManifest {
                reason: format!("expected string key at position {}", self.pos),
            });
        }
        let key = self.parse_string()?;
        self.skip_ws();
        if self.peek() != Some(b':') {
            return Err(BundleError::InvalidManifest {
                reason: format!("expected `:` after key `{key}` at position {}", self.pos),
            });
        }
        self.pos += 1;
        let val = self.parse_value(depth)?;
        Ok((key, val))
    }

    fn parse_string(&mut self) -> Result<String, BundleError> {
        self.pos += 1; // consume '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    let ch = self.parse_escape()?;
                    out.push(ch);
                }
                c if c < 0x20 => {
                    return Err(BundleError::InvalidManifest {
                        reason: format!("unescaped control byte 0x{c:02x} in JSON string"),
                    });
                }
                _ => {
                    let ch = self.input[self.pos..].chars().next().ok_or_else(|| {
                        BundleError::InvalidManifest {
                            reason: "unexpected end of string".to_owned(),
                        }
                    })?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err(BundleError::InvalidManifest {
            reason: "unterminated JSON string".to_owned(),
        })
    }

    fn parse_escape(&mut self) -> Result<char, BundleError> {
        self.pos += 1; // consume '\'
        let esc = self.peek().ok_or_else(|| BundleError::InvalidManifest {
            reason: "unterminated escape sequence".to_owned(),
        })?;
        self.pos += 1;
        match esc {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => {
                let code = self.parse_hex4()?;
                char::from_u32(u32::from(code)).ok_or_else(|| BundleError::InvalidManifest {
                    reason: format!("invalid unicode scalar \\u{code:04x}"),
                })
            }
            other => Err(BundleError::InvalidManifest {
                reason: format!("unsupported escape \\x{other:02x}"),
            }),
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, BundleError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(BundleError::InvalidManifest {
                reason: "truncated \\uXXXX escape".to_owned(),
            });
        }
        let slice = &self.bytes[self.pos..self.pos + 4];
        if !slice.iter().all(u8::is_ascii_hexdigit) {
            return Err(BundleError::InvalidManifest {
                reason: "invalid hex digit in \\uXXXX escape".to_owned(),
            });
        }
        let hex = &self.input[self.pos..self.pos + 4];
        self.pos += 4;
        u16::from_str_radix(hex, 16).map_err(|_| BundleError::InvalidManifest {
            reason: format!("invalid hex in \\u{hex}"),
        })
    }

    fn parse_literal(&mut self, lit: &[u8]) -> Result<(), BundleError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(BundleError::InvalidManifest {
                reason: format!("invalid literal at position {}", self.pos),
            })
        }
    }

    fn parse_u64(&mut self) -> Result<u64, BundleError> {
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let slice = &self.bytes[start..self.pos];
        if slice.len() > 1 && slice[0] == b'0' {
            return Err(BundleError::InvalidManifest {
                reason: "leading zeros are forbidden in JSON numbers".to_owned(),
            });
        }
        let s = &self.input[start..self.pos];
        s.parse::<u64>().map_err(|_| BundleError::InvalidManifest {
            reason: format!("invalid u64 integer `{s}`"),
        })
    }
}
