//! Zero-dependency pure-Rust AWS Lambda Custom Runtime wire protocol ABI
//! and deterministic lifecycle state machine for Ruchy.
//!
//! This crate performs zero socket I/O and has zero external dependencies; it
//! provides strict endpoint/request-ID validation, smuggling-resistant HTTP/1.1
//! serialization and parsing, RFC 8259 error JSON escaping, and the runtime
//! lifecycle state machine.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod endpoint;
pub mod error;
pub mod http;
pub mod state;

pub use endpoint::{
    init_error_path, invocation_error_path, next_invocation_path, response_path, RequestId,
    RuntimeEndpoint, MAX_HOST_LEN, MAX_REQUEST_ID_LEN, RUNTIME_API_PREFIX,
};
pub use error::AbiError;
pub use http::{
    build_get_next_request, build_post_error_request, build_post_response_request,
    parse_http_response, parse_invocation_event, HttpResponse, InvocationEvent, MAX_BODY_BYTES,
    MAX_HEADERS, MAX_HEADER_BYTES,
};
pub use state::{RuntimeMachine, RuntimeState};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_wire_requests_and_invocation_round_trip() {
        let ep = RuntimeEndpoint::parse("127.0.0.1:9001").expect("valid IPv4 endpoint");
        assert_eq!(ep.host(), "127.0.0.1");
        assert_eq!(ep.port(), 9001);
        assert!(!ep.is_ipv6());
        assert_eq!(ep.host_header(), "127.0.0.1:9001");

        let ep6 = RuntimeEndpoint::parse("[::1]:9001").expect("valid IPv6 endpoint");
        assert_eq!(ep6.host(), "::1");
        assert_eq!(ep6.port(), 9001);
        assert!(ep6.is_ipv6());
        assert_eq!(ep6.host_header(), "[::1]:9001");

        let get_req = build_get_next_request(&ep);
        let get_str = std::str::from_utf8(&get_req).expect("utf8");
        assert!(get_str.starts_with("GET /2018-06-01/runtime/invocation/next HTTP/1.1\r\n"));
        assert!(get_str.contains("Host: 127.0.0.1:9001\r\n"));
        assert!(get_str.ends_with("\r\n\r\n"));

        let raw_resp = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/json\r\n",
            "lambda-runtime-aws-request-id: 8476a536-e9f4-11e8-9739-2dfe598c3fcd\r\n",
            "Lambda-Runtime-Deadline-Ms: 1700000000123\r\n",
            "Lambda-Runtime-Invoked-Function-Arn: arn:aws:lambda:us-east-1:123456789012:function:demo\r\n",
            "Lambda-Runtime-Trace-Id: Root=1-5759e988-bd862e3fe1be46a994272793\r\n",
            "Content-Length: 13\r\n",
            "\r\n",
            "{\"hello\":123}"
        );
        let resp = parse_http_response(raw_resp.as_bytes()).expect("valid HTTP response");
        assert_eq!(resp.status_code, 200);
        assert_eq!(resp.reason, "OK");
        assert_eq!(resp.header("CONTENT-TYPE"), Some("application/json"));

        let event = parse_invocation_event(&resp).expect("valid invocation event");
        assert_eq!(
            event.request_id.as_str(),
            "8476a536-e9f4-11e8-9739-2dfe598c3fcd"
        );
        assert_eq!(event.deadline_ms, 1_700_000_000_123);
        assert_eq!(
            event.invoked_function_arn.as_deref(),
            Some("arn:aws:lambda:us-east-1:123456789012:function:demo")
        );
        assert_eq!(
            event.trace_id.as_deref(),
            Some("Root=1-5759e988-bd862e3fe1be46a994272793")
        );
        assert_eq!(event.payload, b"{\"hello\":123}");

        let post_resp = build_post_response_request(
            &ep,
            &event.request_id,
            b"{\"ok\":true}",
            "application/json",
        )
        .expect("valid POST response");
        let post_str = std::str::from_utf8(&post_resp).expect("utf8");
        assert!(post_str.starts_with(
            "POST /2018-06-01/runtime/invocation/8476a536-e9f4-11e8-9739-2dfe598c3fcd/response HTTP/1.1\r\n"
        ));
        assert!(post_str.contains("Content-Length: 11\r\n"));
        assert!(post_str.ends_with("\r\n\r\n{\"ok\":true}"));

        let inv_err =
            build_post_error_request(&ep, Some(&event.request_id), "Runtime.UserError", "boom")
                .expect("valid invocation error");
        let inv_err_str = std::str::from_utf8(&inv_err).expect("utf8");
        assert!(inv_err_str.starts_with(
            "POST /2018-06-01/runtime/invocation/8476a536-e9f4-11e8-9739-2dfe598c3fcd/error HTTP/1.1\r\n"
        ));
        assert!(inv_err_str.contains("Lambda-Runtime-Function-Error-Type: Runtime.UserError\r\n"));
        assert!(inv_err_str
            .ends_with("\r\n\r\n{\"errorMessage\":\"boom\",\"errorType\":\"Runtime.UserError\"}"));

        let init_err = build_post_error_request(&ep, None, "Runtime.InitError", "bad config")
            .expect("valid init error");
        let init_err_str = std::str::from_utf8(&init_err).expect("utf8");
        assert!(init_err_str.starts_with("POST /2018-06-01/runtime/init/error HTTP/1.1\r\n"));
    }

    #[test]
    fn adversarial_endpoints_and_request_ids_are_rejected() {
        let long_host = format!("{}:9001", "a".repeat(MAX_HOST_LEN + 1));
        for bad in [
            "",
            "127.0.0.1:9001\r\nX-Evil: 1",
            "127.0.0.1:9001\nX-Evil: 1",
            "http://127.0.0.1:9001",
            "https://127.0.0.1:9001",
            "host:0",
            "host:65536",
            "host:99999",
            "host:-1",
            "host:+80",
            ":9001",
            "127.0.0.1",
            "127.0.0.1:9001/path",
            "127.0.0.1:9001?q=1",
            "127.0.0.1:9001#frag",
            "user@127.0.0.1:9001",
            "bad host:9001",
            "::1:9001",
            "[::1]:0",
            "[]:9001",
            "[not-ipv6]:9001",
            ".leading:9001",
            "trailing.:9001",
            "a..b:9001",
            &long_host,
        ] {
            assert!(
                matches!(
                    RuntimeEndpoint::parse(bad),
                    Err(AbiError::InvalidEndpoint(_))
                ),
                "expected InvalidEndpoint for {bad:?}"
            );
        }

        let long_id = "a".repeat(MAX_REQUEST_ID_LEN + 1);
        for bad_id in [
            "",
            "../etc/passwd",
            "a..b",
            "id/with/slash",
            "id\\backslash",
            "id with space",
            "id\r\nHeader: evil",
            "id\x00null",
            "id?query=1",
            &long_id,
        ] {
            assert!(
                matches!(RequestId::parse(bad_id), Err(AbiError::InvalidRequestId(_))),
                "expected InvalidRequestId for {bad_id:?}"
            );
        }

        // Valid boundary: exactly 128 chars.
        let max_id = "a".repeat(MAX_REQUEST_ID_LEN);
        assert!(RequestId::parse(&max_id).is_ok());
    }

    #[test]
    fn adversarial_http_responses_are_rejected() {
        // 1. Bare LF in headers.
        let bare_lf = b"HTTP/1.1 200 OK\nContent-Length: 0\r\n\r\n";
        assert!(matches!(
            parse_http_response(bare_lf),
            Err(AbiError::MalformedHttp(_))
        ));

        // 2. Bare CR in headers.
        let bare_cr = b"HTTP/1.1 200 OK\rContent-Length: 0\r\n\r\n";
        assert!(matches!(
            parse_http_response(bare_cr),
            Err(AbiError::MalformedHttp(_))
        ));

        // 3. Duplicate Content-Length.
        let dup_cl = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nhi";
        assert!(matches!(
            parse_http_response(dup_cl),
            Err(AbiError::MalformedHttp(_))
        ));

        // 4. Transfer-Encoding: chunked (smuggling guard).
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
        assert!(matches!(
            parse_http_response(chunked),
            Err(AbiError::MalformedHttp(_))
        ));

        // 5. Oversized headers (> MAX_HEADER_BYTES).
        let mut big_hdr = b"HTTP/1.1 200 OK\r\nX-Pad: ".to_vec();
        big_hdr.extend(std::iter::repeat_n(b'a', MAX_HEADER_BYTES + 32));
        big_hdr.extend_from_slice(b"\r\n\r\n");
        assert!(matches!(
            parse_http_response(&big_hdr),
            Err(AbiError::MalformedHttp(_))
        ));

        // 6. Too many headers (> MAX_HEADERS).
        let mut many = String::from("HTTP/1.1 200 OK\r\n");
        for i in 0..=MAX_HEADERS {
            many.push_str(&format!("X-H-{i}: v\r\n"));
        }
        many.push_str("\r\n");
        assert!(matches!(
            parse_http_response(many.as_bytes()),
            Err(AbiError::MalformedHttp(_))
        ));

        // 7. Body > 6 MiB (declared Content-Length = 6 MiB + 1).
        let over_cl = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY_BYTES + 1
        );
        assert!(matches!(
            parse_http_response(over_cl.as_bytes()),
            Err(AbiError::PayloadTooLarge { .. })
        ));

        // 8. Truncated body.
        let trunc = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort";
        assert!(matches!(
            parse_http_response(trunc),
            Err(AbiError::MalformedHttp(_))
        ));

        // 9. Trailing extra bytes beyond Content-Length.
        let trailing = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhiEXTRA";
        assert!(matches!(
            parse_http_response(trailing),
            Err(AbiError::MalformedHttp(_))
        ));

        // 10. Invalid status lines.
        for bad_status in [
            &b"HTTP/1.0 200 OK\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 20 OK\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 999 OK\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 200OK\r\nContent-Length: 0\r\n\r\n"[..],
        ] {
            assert!(matches!(
                parse_http_response(bad_status),
                Err(AbiError::MalformedHttp(_))
            ));
        }

        // 11. Missing Lambda-Runtime-Aws-Request-Id.
        let no_id_raw =
            b"HTTP/1.1 200 OK\r\nLambda-Runtime-Deadline-Ms: 123\r\nContent-Length: 0\r\n\r\n";
        let no_id_resp = parse_http_response(no_id_raw).expect("valid HTTP");
        assert!(matches!(
            parse_invocation_event(&no_id_resp),
            Err(AbiError::InvalidInvocation(_))
        ));

        // 12. Outgoing header injection / oversized payload rejected.
        let ep = RuntimeEndpoint::parse("127.0.0.1:9001").expect("ep");
        let id = RequestId::parse("req-1").expect("id");
        assert!(matches!(
            build_post_response_request(&ep, &id, b"ok", "text/plain\r\nX-Inject: 1"),
            Err(AbiError::InvalidHeaderValue(_))
        ));
        assert!(matches!(
            build_post_error_request(&ep, Some(&id), "Bad\r\nType", "msg"),
            Err(AbiError::InvalidHeaderValue(_))
        ));
        let too_big = vec![b'x'; MAX_BODY_BYTES + 1];
        assert!(matches!(
            build_post_response_request(&ep, &id, &too_big, "application/octet-stream"),
            Err(AbiError::PayloadTooLarge { .. })
        ));
    }

    #[test]
    fn error_json_escapes_quotes_backslashes_controls_c1_ls_ps_and_bidi() {
        let ep = RuntimeEndpoint::parse("127.0.0.1:9001").expect("ep");
        let msg = "q\"bs\\n\n\r\t\x00\x1f\x7f\u{0085}\u{2028}\u{2029}\u{202E}\u{2066}";
        let req = build_post_error_request(&ep, None, "ErrType", msg).expect("error req");
        let s = std::str::from_utf8(&req).expect("utf8");
        let (_, body) = s.split_once("\r\n\r\n").expect("split");
        assert!(body.contains("\\\""));
        assert!(body.contains("\\\\"));
        assert!(body.contains("\\n"));
        assert!(body.contains("\\r"));
        assert!(body.contains("\\t"));
        assert!(body.contains("\\u0000"));
        assert!(body.contains("\\u001f"));
        assert!(body.contains("\\u007f"));
        assert!(body.contains("\\u0085"));
        assert!(body.contains("\\u2028"));
        assert!(body.contains("\\u2029"));
        assert!(body.contains("\\u202e"));
        assert!(body.contains("\\u2066"));
        // No raw control/LS/PS/Bidi chars remain in serialized JSON body.
        assert!(!body.contains('\n'));
        assert!(!body.contains('\r'));
        assert!(!body.contains('\u{2028}'));
        assert!(!body.contains('\u{202E}'));
    }

    #[test]
    fn runtime_state_machine_enforces_valid_transitions_and_request_id_match() {
        let mut sm = RuntimeMachine::new();
        assert_eq!(sm.state(), &RuntimeState::Idle);

        let id1 = RequestId::parse("req-1").expect("id1");
        let id2 = RequestId::parse("req-2").expect("id2");
        let ev1 = InvocationEvent {
            request_id: id1.clone(),
            deadline_ms: 1000,
            invoked_function_arn: None,
            trace_id: None,
            payload: b"{}".to_vec(),
        };

        // Illegal from Idle.
        assert!(matches!(
            sm.on_invocation(&ev1),
            Err(AbiError::InvalidTransition { .. })
        ));
        assert!(matches!(
            sm.complete_response(&id1),
            Err(AbiError::InvalidTransition { .. })
        ));

        // Happy path: Idle -> WaitingNext -> Handling -> Idle (via response).
        sm.begin_next().expect("begin_next");
        assert_eq!(sm.state(), &RuntimeState::WaitingNext);
        assert!(matches!(
            sm.begin_next(),
            Err(AbiError::InvalidTransition { .. })
        ));
        assert!(matches!(
            sm.fail_init(),
            Err(AbiError::InvalidTransition { .. })
        ));

        sm.on_invocation(&ev1).expect("on_invocation");
        assert_eq!(
            sm.state(),
            &RuntimeState::Handling {
                request_id: id1.clone(),
                deadline_ms: 1000,
            }
        );

        // Mismatched request_id rejected.
        assert!(matches!(
            sm.complete_response(&id2),
            Err(AbiError::InvalidTransition { .. })
        ));
        assert!(matches!(
            sm.complete_error(&id2),
            Err(AbiError::InvalidTransition { .. })
        ));

        // Matching request_id succeeds.
        sm.complete_response(&id1).expect("complete_response");
        assert_eq!(sm.state(), &RuntimeState::Idle);

        // Error completion path: Idle -> WaitingNext -> Handling -> Idle (via error).
        sm.begin_next().expect("begin_next 2");
        sm.on_invocation(&ev1).expect("on_invocation 2");
        sm.complete_error(&id1).expect("complete_error");
        assert_eq!(sm.state(), &RuntimeState::Idle);

        // Terminal InitFailed state blocks all further transitions (only valid before begin_next).
        let mut sm_init = RuntimeMachine::new();
        assert!(!sm_init.is_initialized());
        sm_init.fail_init().expect("fail_init before begin_next");
        assert_eq!(sm_init.state(), &RuntimeState::InitFailed);
        assert!(matches!(
            sm_init.begin_next(),
            Err(AbiError::InvalidTransition { .. })
        ));
        assert!(matches!(
            sm_init.fail_init(),
            Err(AbiError::InvalidTransition { .. })
        ));

        // Once begin_next has run, fail_init is rejected even when back in Idle.
        assert!(sm.is_initialized());
        assert!(matches!(
            sm.fail_init(),
            Err(AbiError::InvalidTransition { .. })
        ));

        // abort_next recovers from WaitingNext -> Idle, and is rejected from Idle.
        sm.begin_next().expect("begin_next 3");
        sm.abort_next().expect("abort_next");
        assert_eq!(sm.state(), &RuntimeState::Idle);
        assert!(matches!(
            sm.abort_next(),
            Err(AbiError::InvalidTransition { .. })
        ));
    }

    #[test]
    fn regression_utf8_status_framing_ipv6_and_error_budget() {
        // 1. Multi-byte UTF-8 in status line must never panic.
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 \xf0\x9f\x98\x80\r\n\r\n"),
            Err(AbiError::MalformedHttp(_))
        ));
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 20\xc3\xa9\r\n\r\n"),
            Err(AbiError::MalformedHttp(_))
        ));

        // 2. Non-ASCII / C1 / Bidi in response headers and reason phrase rejected.
        assert!(matches!(
            parse_http_response("HTTP/1.1 200 OK\u{202E}\r\nContent-Length: 0\r\n\r\n".as_bytes()),
            Err(AbiError::MalformedHttp(_))
        ));
        assert!(matches!(
            parse_http_response(
                "HTTP/1.1 200 OK\r\nX-Hdr: val\u{0085}\r\nContent-Length: 0\r\n\r\n".as_bytes()
            ),
            Err(AbiError::MalformedHttp(_))
        ));

        // 3. Status-code body framing: 204/1xx forbid Content-Length & body; 304 forbids body; 200 requires Content-Length.
        assert!(parse_http_response(b"HTTP/1.1 204 No Content\r\n\r\n").is_ok());
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n"),
            Err(AbiError::MalformedHttp(_))
        ));
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 204 No Content\r\n\r\nx"),
            Err(AbiError::MalformedHttp(_))
        ));
        assert!(
            parse_http_response(b"HTTP/1.1 304 Not Modified\r\nContent-Length: 5\r\n\r\n").is_ok()
        );
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 304 Not Modified\r\nContent-Length: 5\r\n\r\nhello"),
            Err(AbiError::MalformedHttp(_))
        ));
        assert!(matches!(
            parse_http_response(b"HTTP/1.1 200 OK\r\n\r\n"),
            Err(AbiError::MalformedHttp(_))
        ));

        // 4. Content-Length edge cases (+10, -0, leading zero 00) and obs-fold.
        for bad_hdr in [
            &b"HTTP/1.1 200 OK\r\nContent-Length: +10\r\n\r\n"[..],
            &b"HTTP/1.1 200 OK\r\nContent-Length: -0\r\n\r\n"[..],
            &b"HTTP/1.1 200 OK\r\nContent-Length: 00\r\n\r\n"[..],
            &b"HTTP/1.1 200 OK\r\nX-A: 1\r\n folded\r\nContent-Length: 0\r\n\r\n"[..],
        ] {
            assert!(matches!(
                parse_http_response(bad_hdr),
                Err(AbiError::MalformedHttp(_))
            ));
        }

        // 5. Incremental JSON error escaping fails fast on 6 MiB control-char string.
        let ep = RuntimeEndpoint::parse("127.0.0.1:9001").expect("ep");
        let ctrl_msg = "\x00".repeat(MAX_BODY_BYTES / 2); // 3 MiB raw -> 18 MiB escaped
        assert!(matches!(
            build_post_error_request(&ep, None, "Err", &ctrl_msg),
            Err(AbiError::PayloadTooLarge { .. })
        ));

        // 6. Malformed IPv6, leading-zero ports, bad DNS labels, and RequestId ".".
        let long_label = format!("{}.example:9001", "a".repeat(64));
        for bad_ep in [
            "[:]:9001",
            "[:::]:9001",
            "[::1::2]:9001",
            "host:080",
            "-bad:9001",
            "bad-:9001",
            &long_label,
        ] {
            assert!(
                matches!(
                    RuntimeEndpoint::parse(bad_ep),
                    Err(AbiError::InvalidEndpoint(_))
                ),
                "expected InvalidEndpoint for {bad_ep:?}"
            );
        }
        assert!(matches!(
            RequestId::parse("."),
            Err(AbiError::InvalidRequestId(_))
        ));

        // 7. parse_invocation_event: deadline_ms == 0, +123, duplicate headers, non-200 status.
        for bad_inv in [
            &b"HTTP/1.1 200 OK\r\nLambda-Runtime-Aws-Request-Id: req-1\r\nLambda-Runtime-Deadline-Ms: 0\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 200 OK\r\nLambda-Runtime-Aws-Request-Id: req-1\r\nLambda-Runtime-Deadline-Ms: +123\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 200 OK\r\nLambda-Runtime-Aws-Request-Id: req-1\r\nLambda-Runtime-Aws-Request-Id: req-2\r\nLambda-Runtime-Deadline-Ms: 123\r\nContent-Length: 0\r\n\r\n"[..],
            &b"HTTP/1.1 500 Internal\r\nLambda-Runtime-Aws-Request-Id: req-1\r\nLambda-Runtime-Deadline-Ms: 123\r\nContent-Length: 0\r\n\r\n"[..],
        ] {
            let resp = parse_http_response(bad_inv).expect("valid HTTP");
            assert!(matches!(
                parse_invocation_event(&resp),
                Err(AbiError::InvalidInvocation(_))
            ));
        }
    }
}
