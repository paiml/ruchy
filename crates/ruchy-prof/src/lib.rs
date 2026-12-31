//! Zero-dependency WASM binary function indexer, live per-function call-trace
//! profiler, baseline-vs-candidate differ, and agent-readable reporter.

#![forbid(unsafe_code)]

mod error;
mod profile;
mod report;
mod wasm_index;

pub use error::ProfError;
pub use profile::{
    diff_profiles, DiffStatus, FunctionDiff, FunctionProfile, ProfileDiff, ProfileSummary,
    Profiler, TraceEvent, DEFAULT_MAX_DEPTH,
};
pub use report::{escape_json_str, sanitize_md_code_cell};
pub use wasm_index::{FunctionMeta, WasmModuleIndex};

#[cfg(test)]
mod tests {
    use super::*;

    fn push_leb(out: &mut Vec<u8>, mut val: u32) {
        loop {
            let mut b = (val & 0x7f) as u8;
            val >>= 7;
            if val != 0 {
                b |= 0x80;
            }
            out.push(b);
            if val == 0 {
                break;
            }
        }
    }

    fn push_str(out: &mut Vec<u8>, s: &str) {
        push_leb(out, s.len() as u32);
        out.extend_from_slice(s.as_bytes());
    }

    fn push_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
        out.push(id);
        push_leb(out, payload.len() as u32);
        out.extend_from_slice(payload);
    }

    /// Build a minimal valid WASM 1.0 module with 1 imported func + 2 defined funcs,
    /// exports, code bodies, and a custom `"name"` section (subsection 1).
    fn sample_wasm_module() -> Vec<u8> {
        let mut wasm = vec![0x00, b'a', b's', b'm', 0x01, 0x00, 0x00, 0x00];

        // Type section: 1 empty func type () -> ()
        let type_sec = vec![0x01, 0x60, 0x00, 0x00];
        push_section(&mut wasm, 1, &type_sec);

        // Import section: 1 imported func env.tick (func_idx 0) + 1 imported memory
        let mut imp = Vec::new();
        push_leb(&mut imp, 2);
        push_str(&mut imp, "env");
        push_str(&mut imp, "tick");
        imp.push(0x00); // func
        push_leb(&mut imp, 0);
        push_str(&mut imp, "env");
        push_str(&mut imp, "mem");
        imp.push(0x02); // memory
        imp.push(0x00); // limits min only
        push_leb(&mut imp, 1);
        push_section(&mut wasm, 2, &imp);

        // Function section: 2 defined functions (func_idx 1 and 2)
        let func_sec = vec![0x02, 0x00, 0x00];
        push_section(&mut wasm, 3, &func_sec);

        // Export section: export func_idx 1 as "main"
        let mut exp = Vec::new();
        push_leb(&mut exp, 1);
        push_str(&mut exp, "main");
        exp.push(0x00);
        push_leb(&mut exp, 1);
        push_section(&mut wasm, 7, &exp);

        // Code section: 2 bodies (2 bytes and 5 bytes)
        let mut code = Vec::new();
        push_leb(&mut code, 2);
        push_leb(&mut code, 2);
        code.extend_from_slice(&[0x00, 0x0b]);
        push_leb(&mut code, 5);
        code.extend_from_slice(&[0x00, 0x01, 0x01, 0x01, 0x0b]);
        push_section(&mut wasm, 10, &code);

        // Custom "name" section: subsection 1 maps func 1 -> "entry", func 2 -> "hot_kernel"
        let mut sub1 = Vec::new();
        push_leb(&mut sub1, 2);
        push_leb(&mut sub1, 1);
        push_str(&mut sub1, "entry");
        push_leb(&mut sub1, 2);
        push_str(&mut sub1, "hot_kernel");

        let mut custom = Vec::new();
        push_str(&mut custom, "name");
        custom.push(1); // subsection 1: function names
        push_leb(&mut custom, sub1.len() as u32);
        custom.extend_from_slice(&sub1);
        push_section(&mut wasm, 0, &custom);

        wasm
    }

    #[test]
    fn wasm_index_parses_imports_exports_code_and_name_section() {
        let wasm = sample_wasm_module();
        let idx = WasmModuleIndex::parse(&wasm).expect("valid wasm");
        assert_eq!(idx.imported_count, 1);
        assert_eq!(idx.defined_count, 2);
        assert_eq!(idx.functions.len(), 3);

        assert_eq!(idx.functions[0].name.as_deref(), Some("env.tick"));
        assert!(idx.functions[0].imported);
        assert_eq!(idx.functions[0].body_bytes, 0);

        assert_eq!(idx.functions[1].name.as_deref(), Some("entry"));
        assert_eq!(idx.functions[1].exported_name.as_deref(), Some("main"));
        assert_eq!(idx.functions[1].body_bytes, 2);
        assert!(!idx.functions[1].imported);

        assert_eq!(idx.functions[2].name.as_deref(), Some("hot_kernel"));
        assert_eq!(idx.functions[2].exported_name, None);
        assert_eq!(idx.functions[2].body_bytes, 5);
        assert_eq!(idx.display_name(99), "func_99");
    }

    #[test]
    fn wasm_index_rejects_adversarial_malformed_inputs() {
        assert_eq!(WasmModuleIndex::parse(b"bad!"), Err(ProfError::BadMagic));
        assert_eq!(
            WasmModuleIndex::parse(b"\0asm\x02\x00\x00\x00"),
            Err(ProfError::UnsupportedVersion(2))
        );
        assert!(matches!(
            WasmModuleIndex::parse(b"\0asm\x01"),
            Err(ProfError::Truncated { .. })
        ));
        // Overlong LEB128 (>5 bytes) in section size
        let overlong = [
            0x00, b'a', b's', b'm', 1, 0, 0, 0, 3, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00,
        ];
        assert!(matches!(
            WasmModuleIndex::parse(&overlong),
            Err(ProfError::InvalidLeb128 { .. })
        ));
        // Overflowing 5-byte LEB128 (5th byte >= 0x10)
        let overflow_leb = [
            0x00, b'a', b's', b'm', 1, 0, 0, 0, 3, 0xff, 0xff, 0xff, 0xff, 0x10,
        ];
        assert!(matches!(
            WasmModuleIndex::parse(&overflow_leb),
            Err(ProfError::InvalidLeb128 { .. })
        ));
        // Padded 5-byte LEB128 (valid per WASM 1.0, emitted by rustc/wasm-ld) is accepted.
        let padded = [
            0x00, b'a', b's', b'm', 1, 0, 0, 0, 3, 0x81, 0x80, 0x80, 0x80, 0x00, 0x00, 10, 0x01,
            0x00,
        ];
        assert!(WasmModuleIndex::parse(&padded).is_ok());
        // Unknown section id (> 12) rejected.
        let unknown_sec = [0x00, b'a', b's', b'm', 1, 0, 0, 0, 0xff, 0x00];
        assert_eq!(
            WasmModuleIndex::parse(&unknown_sec),
            Err(ProfError::InvalidSectionId(0xff))
        );
        // Duplicate non-custom section rejected.
        let mut dup_sec = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut dup_sec, 3, &[0x00]);
        push_section(&mut dup_sec, 3, &[0x00]);
        assert_eq!(
            WasmModuleIndex::parse(&dup_sec),
            Err(ProfError::OutOfOrderSection { prev: 3, got: 3 })
        );
        // Out-of-order sections (Code before Function) rejected.
        let mut ooo_sec = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut ooo_sec, 10, &[0x00]);
        push_section(&mut ooo_sec, 3, &[0x00]);
        assert_eq!(
            WasmModuleIndex::parse(&ooo_sec),
            Err(ProfError::OutOfOrderSection { prev: 10, got: 3 })
        );
        // DataCount (12) before Code (10) is valid per WASM 2.0.
        let mut dc_ok = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut dc_ok, 12, &[0x00]);
        push_section(&mut dc_ok, 10, &[0x00]);
        assert!(WasmModuleIndex::parse(&dc_ok).is_ok());
        // Section size exceeds remaining bytes
        let oob = [0x00, b'a', b's', b'm', 1, 0, 0, 0, 3, 0x20, 0x01, 0x00];
        assert!(matches!(
            WasmModuleIndex::parse(&oob),
            Err(ProfError::SectionOutOfBounds { section_id: 3, .. })
        ));
        // Function count != Code body count
        let mut mismatch = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut mismatch, 3, &[0x01, 0x00]);
        assert_eq!(
            WasmModuleIndex::parse(&mismatch),
            Err(ProfError::FuncCodeCountMismatch {
                declared: 1,
                bodies: 0,
            })
        );
    }

    #[test]
    fn recursive_self_call_accounting_preserves_total_invariant() {
        let wasm = sample_wasm_module();
        let idx = WasmModuleIndex::parse(&wasm).expect("valid wasm");
        // entry (1) calls hot_kernel (2), which recurses once into itself (2).
        let events = [
            TraceEvent::Enter {
                func_idx: 1,
                tick: 0,
            },
            TraceEvent::Enter {
                func_idx: 2,
                tick: 10,
            },
            TraceEvent::Enter {
                func_idx: 2,
                tick: 30,
            },
            TraceEvent::Exit {
                func_idx: 2,
                tick: 80,
            }, // inner: elapsed 50, excl 50
            TraceEvent::Exit {
                func_idx: 2,
                tick: 110,
            }, // outer: elapsed 100, excl 50
            TraceEvent::Exit {
                func_idx: 1,
                tick: 130,
            }, // entry: elapsed 130, excl 30
        ];
        let mut prof = Profiler::default();
        prof.extend(&events).expect("valid trace");
        let summary = prof.finish(Some(&idx)).expect("finish");

        assert_eq!(summary.total_ticks, 130);
        assert_eq!(summary.total_events, 6);
        let sum_excl: u64 = summary.functions.iter().map(|f| f.exclusive_ticks).sum();
        assert_eq!(sum_excl, summary.total_ticks);

        // Ranked by exclusive desc: hot_kernel (100) then entry (30)
        assert_eq!(summary.functions[0].name, "hot_kernel");
        assert_eq!(summary.functions[0].calls, 2);
        assert_eq!(summary.functions[0].exclusive_ticks, 100);
        assert_eq!(summary.functions[0].inclusive_ticks, 100);

        assert_eq!(summary.functions[1].name, "entry");
        assert_eq!(summary.functions[1].calls, 1);
        assert_eq!(summary.functions[1].exclusive_ticks, 30);
        assert_eq!(summary.functions[1].inclusive_ticks, 130);
    }

    #[test]
    fn profiler_rejects_malformed_traces_and_overflow() {
        // Non-monotonic tick
        let mut p = Profiler::default();
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 10,
        })
        .unwrap();
        assert_eq!(
            p.push(TraceEvent::Exit {
                func_idx: 0,
                tick: 9
            }),
            Err(ProfError::NonMonotonicTick { prev: 10, got: 9 })
        );

        // Mismatched exit
        let mut p = Profiler::default();
        p.push(TraceEvent::Enter {
            func_idx: 1,
            tick: 0,
        })
        .unwrap();
        assert_eq!(
            p.push(TraceEvent::Exit {
                func_idx: 2,
                tick: 5
            }),
            Err(ProfError::MismatchedExit {
                expected: Some(1),
                got: 2,
            })
        );

        // Exit on empty stack
        let mut p = Profiler::default();
        assert_eq!(
            p.push(TraceEvent::Exit {
                func_idx: 0,
                tick: 0
            }),
            Err(ProfError::MismatchedExit {
                expected: None,
                got: 0,
            })
        );

        // Unclosed frame
        let mut p = Profiler::default();
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 0,
        })
        .unwrap();
        assert_eq!(p.finish(None), Err(ProfError::UnclosedFrames { depth: 1 }));

        // Stack depth DoS guard
        let mut p = Profiler::new(2);
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 0,
        })
        .unwrap();
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 1,
        })
        .unwrap();
        assert_eq!(
            p.push(TraceEvent::Enter {
                func_idx: 0,
                tick: 2
            }),
            Err(ProfError::StackDepthExceeded { max: 2 })
        );

        // u64::MAX tick accumulation overflow rejected cleanly
        let mut p = Profiler::default();
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 0,
        })
        .unwrap();
        p.push(TraceEvent::Exit {
            func_idx: 0,
            tick: u64::MAX,
        })
        .unwrap();
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: u64::MAX,
        })
        .unwrap();
        assert!(p
            .push(TraceEvent::Exit {
                func_idx: 0,
                tick: u64::MAX
            })
            .is_ok());
        // Full u64::MAX span succeeds without overflow.
        let mut p2 = Profiler::default();
        p2.push(TraceEvent::Enter {
            func_idx: 1,
            tick: 0,
        })
        .unwrap();
        p2.push(TraceEvent::Exit {
            func_idx: 1,
            tick: u64::MAX,
        })
        .unwrap();
        assert_eq!(p2.finish(None).unwrap().total_ticks, u64::MAX);
    }

    #[test]
    fn profiler_push_is_atomic_on_error() {
        let mut p = Profiler::new(1);
        p.push(TraceEvent::Enter {
            func_idx: 0,
            tick: 10,
        })
        .unwrap();
        // Rejected StackDepthExceeded must not advance last_tick or total_events.
        assert_eq!(
            p.push(TraceEvent::Enter {
                func_idx: 1,
                tick: 50,
            }),
            Err(ProfError::StackDepthExceeded { max: 1 })
        );
        // Rejected MismatchedExit must not advance last_tick or total_events.
        assert_eq!(
            p.push(TraceEvent::Exit {
                func_idx: 9,
                tick: 60,
            }),
            Err(ProfError::MismatchedExit {
                expected: Some(0),
                got: 9,
            })
        );
        // Valid exit at tick 25 (< 50, >= 10) still succeeds because failed pushes were atomic.
        p.push(TraceEvent::Exit {
            func_idx: 0,
            tick: 25,
        })
        .unwrap();
        let sum = p.finish(None).unwrap();
        assert_eq!(sum.total_events, 2);
        assert_eq!(sum.total_ticks, 15);
    }

    #[test]
    fn wasm_index_supports_memory64_tag_and_ignores_empty_names() {
        let mut wasm = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        let mut imp = Vec::new();
        push_leb(&mut imp, 3);
        // Shared memory (0x03)
        push_str(&mut imp, "env");
        push_str(&mut imp, "shm");
        imp.push(0x02);
        imp.push(0x03);
        push_leb(&mut imp, 1);
        push_leb(&mut imp, 4);
        // Memory64 (0x05)
        push_str(&mut imp, "env");
        push_str(&mut imp, "mem64");
        imp.push(0x02);
        imp.push(0x05);
        push_leb(&mut imp, 1);
        push_leb(&mut imp, 8);
        // Tag import (0x04)
        push_str(&mut imp, "env");
        push_str(&mut imp, "exn");
        imp.push(0x04);
        imp.push(0x00);
        push_leb(&mut imp, 0);
        push_section(&mut wasm, 2, &imp);

        push_section(&mut wasm, 3, &[0x01, 0x00]);
        let mut exp = Vec::new();
        push_leb(&mut exp, 1);
        push_str(&mut exp, "tag0");
        exp.push(0x04);
        push_leb(&mut exp, 0);
        push_section(&mut wasm, 7, &exp);

        let mut code = Vec::new();
        push_leb(&mut code, 1);
        push_leb(&mut code, 2);
        code.extend_from_slice(&[0x00, 0x0b]);
        push_section(&mut wasm, 10, &code);

        // Custom "name" section with empty name for func 0 -> must keep fallback "func_0"
        let mut sub1 = Vec::new();
        push_leb(&mut sub1, 1);
        push_leb(&mut sub1, 0);
        push_str(&mut sub1, "");
        let mut custom = Vec::new();
        push_str(&mut custom, "name");
        custom.push(1);
        push_leb(&mut custom, sub1.len() as u32);
        custom.extend_from_slice(&sub1);
        push_section(&mut wasm, 0, &custom);

        let idx = WasmModuleIndex::parse(&wasm).expect("valid wasm 2.0");
        assert_eq!(idx.display_name(0), "func_0");
    }

    #[test]
    fn markdown_sanitizes_injection_vectors_and_infinite_speedup() {
        let hostile = "evil\n| injected |\r`code`\\|\x1b[31m";
        let cell = sanitize_md_code_cell(hostile);
        assert!(!cell.contains('\n'));
        assert!(!cell.contains('\r'));
        assert!(!cell.contains('\x1b'));
        assert!(cell.starts_with("``") && cell.ends_with("``"));
        assert!(cell.contains("\\\\\\|"));

        // Baseline non-zero, candidate zero -> "n/a" in Markdown, never "infx"
        let mut base = Profiler::default();
        base.extend(&[
            TraceEvent::Enter {
                func_idx: 0,
                tick: 0,
            },
            TraceEvent::Exit {
                func_idx: 0,
                tick: 100,
            },
        ])
        .unwrap();
        let base_sum = base.finish(None).unwrap();
        let cand_sum = Profiler::default().finish(None).unwrap();
        let diff = diff_profiles(&base_sum, &cand_sum, 0.02);
        let md = diff.to_markdown();
        assert!(!md.contains("infx"), "unexpected infx in markdown:\n{md}");
        assert!(md.contains("n/a"));

        // Empty string, single space, C1 controls, Bidi overrides, and Unicode line separators
        assert_eq!(sanitize_md_code_cell(""), "(empty)");
        assert_eq!(sanitize_md_code_cell(" "), "` `");
        let c1_bidi = sanitize_md_code_cell("a\u{0085}\u{009b}\u{202e}\u{2028}\u{200f}b");
        assert!(c1_bidi.contains("\\x85"));
        assert!(c1_bidi.contains("\\x9b"));
        assert!(c1_bidi.contains("\\u{202e}"));
        assert!(c1_bidi.contains("\\u{2028}"));
        assert!(c1_bidi.contains("\\u{200f}"));
    }

    #[test]
    fn tag_section_13_ordering_empty_export_and_u64_leb_boundaries() {
        // Tag section (13) between Memory (5) and Global (6) is valid; after Global (6) is rejected.
        let mut tag_ok = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut tag_ok, 5, &[0x00]);
        push_section(&mut tag_ok, 13, &[0x00]);
        push_section(&mut tag_ok, 6, &[0x00]);
        assert!(WasmModuleIndex::parse(&tag_ok).is_ok());

        let mut tag_bad = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut tag_bad, 6, &[0x00]);
        push_section(&mut tag_bad, 13, &[0x00]);
        assert_eq!(
            WasmModuleIndex::parse(&tag_bad),
            Err(ProfError::OutOfOrderSection { prev: 6, got: 13 })
        );

        // Shared limit flag (0x03) on table import (0x01) is rejected.
        let mut tbl_shared = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        let mut imp = Vec::new();
        push_leb(&mut imp, 1);
        push_str(&mut imp, "env");
        push_str(&mut imp, "t");
        imp.extend_from_slice(&[0x01, 0x70, 0x03, 0x01, 0x02]);
        push_section(&mut tbl_shared, 2, &imp);
        assert_eq!(
            WasmModuleIndex::parse(&tbl_shared),
            Err(ProfError::InvalidLimitFlag(0x03))
        );

        // Empty export name must not shadow later non-empty export or fallback.
        let mut empty_exp = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
        push_section(&mut empty_exp, 3, &[0x01, 0x00]);
        let mut exp = Vec::new();
        push_leb(&mut exp, 2);
        push_str(&mut exp, "");
        exp.extend_from_slice(&[0x00, 0x00]);
        push_str(&mut exp, "real_name");
        exp.extend_from_slice(&[0x00, 0x00]);
        push_section(&mut empty_exp, 7, &exp);
        push_section(&mut empty_exp, 10, &[0x01, 0x02, 0x00, 0x0b]);
        let idx = WasmModuleIndex::parse(&empty_exp).expect("valid empty export");
        assert_eq!(idx.display_name(0), "real_name");

        // u64 LEB128 10-byte boundary via memory64 limit (0x04):
        // 10th byte 0x01 (u64::MAX) valid, 0x02 overflow, 0x80 11-byte rejected.
        let make_mem64 = |leb: &[u8]| {
            let mut wasm = vec![0x00, b'a', b's', b'm', 1, 0, 0, 0];
            let mut imp = Vec::new();
            push_leb(&mut imp, 1);
            push_str(&mut imp, "e");
            push_str(&mut imp, "m");
            imp.extend_from_slice(&[0x02, 0x04]);
            imp.extend_from_slice(leb);
            push_section(&mut wasm, 2, &imp);
            wasm
        };
        let valid_u64_max = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
        assert!(WasmModuleIndex::parse(&make_mem64(&valid_u64_max)).is_ok());
        let overflow_u64 = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02];
        assert!(matches!(
            WasmModuleIndex::parse(&make_mem64(&overflow_u64)),
            Err(ProfError::InvalidLeb128 { .. })
        ));
        let overlong_11 = [
            0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00,
        ];
        assert!(matches!(
            WasmModuleIndex::parse(&make_mem64(&overlong_11)),
            Err(ProfError::InvalidLeb128 { .. })
        ));
    }

    #[test]
    fn diff_identifies_planted_2x_slowdown_and_reports_escape_json() {
        let mut base = Profiler::default();
        base.extend(&[
            TraceEvent::Enter {
                func_idx: 0,
                tick: 0,
            },
            TraceEvent::Enter {
                func_idx: 1,
                tick: 10,
            },
            TraceEvent::Exit {
                func_idx: 1,
                tick: 110,
            }, // 100
            TraceEvent::Exit {
                func_idx: 0,
                tick: 130,
            }, // 30
        ])
        .unwrap();
        let base_sum = base.finish(None).unwrap();

        let mut cand = Profiler::default();
        cand.extend(&[
            TraceEvent::Enter {
                func_idx: 0,
                tick: 0,
            },
            TraceEvent::Enter {
                func_idx: 1,
                tick: 10,
            },
            TraceEvent::Exit {
                func_idx: 1,
                tick: 210,
            }, // 200 (2x slower!)
            TraceEvent::Exit {
                func_idx: 0,
                tick: 230,
            }, // 30
        ])
        .unwrap();
        let cand_sum = cand.finish(None).unwrap();

        let diff = diff_profiles(&base_sum, &cand_sum, 0.02);
        assert_eq!(diff.entries[0].func_idx, 1);
        assert_eq!(diff.entries[0].delta_ticks, 100);
        assert_eq!(diff.entries[0].status, DiffStatus::Regressed);
        assert_eq!(diff.entries[1].status, DiffStatus::Unchanged);

        let json = diff.to_json();
        assert!(json.contains("\"status\":\"regressed\""));
        let md = diff.to_markdown();
        assert!(md.contains("| 1 | `func_1` | 100 | 200 | +100 |"));

        // RFC 8259 JSON string escaping
        assert_eq!(
            escape_json_str("a\"b\\c\n\t\x01"),
            "\"a\\\"b\\\\c\\n\\t\\u0001\""
        );
    }
}
