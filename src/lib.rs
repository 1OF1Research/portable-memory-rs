//! Portable Memory — clean-room Rust implementation, slice 1.
//!
//! Written from the specification text alone (Spec/portable-memory-spec.md,
//! v1.2, in `spec/` beside this crate) and the published conformance data
//! (canonical-JSON vectors, fixture bundles, signed fixture). The reference
//! SDK sources were not read.
//!
//! Slice 1 covers:
//! - Canonical JSON serialization (spec §1.1): recursive code-point key
//!   sorting, RFC 8259 escaping with `/` unescaped and non-ASCII raw UTF-8,
//!   ECMAScript Number-to-string for doubles, exact integer passthrough for
//!   bigint-range integer lexemes (a bigint-aware parse via serde_json's
//!   arbitrary-precision numbers).
//! - Bundle integrity (§1.2, §3.1): CHECKSUMS verification, manifest
//!   `files[]` sha256/bytes verification, `bundleDigest` recomputation.
//! - Ed25519 verification of a signed bundle (§1.3) via ed25519-dalek.
//!
//! Not in slice 1: the store-level import/merge protocol (§4), tombstone
//! application (§5), `ext` sidecar split/merge (§3.2) as a store operation,
//! and the manifest-diagnostics wording (which pins the reference
//! validators' words, not the format — see Conformance/vectors/README.md).
//!
//! Slice 2 (2026-12-22) adds those store operations in
//! [`store`](crate::store) — import in the §4 order with merge-by-key
//! (§4.1), the §3.2 `ext` split/merge on every kind, tombstone-first
//! no-resurrection (§5) — and the memory-transfer text adapter in
//! [`adapter`](crate::adapter). See SLICE-2.md.

pub mod adapter;
pub mod store;

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Serialize a JSON value as Canonical JSON (spec §1.1), without any
/// trailing newline (framing is the caller's job).
pub fn canonicalize(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&canonical_number(&n.to_string())),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            // Sort keys ascending by Unicode code point. UTF-8 byte order
            // is code-point order, so a plain byte-wise sort is exact.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push('{');
            for (i, (key, val)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(val, out);
            }
            out.push('}');
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{09}' => out.push_str("\\t"),
            '\u{0a}' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\u{0d}' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            // `/` is never escaped; non-ASCII is emitted as raw UTF-8.
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Canonical form of one JSON number lexeme.
///
/// Integer lexemes (no fraction/exponent) are emitted exactly as written —
/// this is what carries integers beyond 2^53 (up to and beyond UInt64.max)
/// through a bigint-aware parse without precision loss. An all-zero integer
/// (e.g. `-0`) normalizes to `0`. Anything with a fraction or exponent is a
/// double and follows the ECMAScript Number-to-string rule (RFC 8785 §3.2.2
/// style), per spec §1.1.
pub fn canonical_number(lexeme: &str) -> String {
    let is_integer_lexeme = !lexeme.contains(['.', 'e', 'E']);
    if is_integer_lexeme {
        let digits = lexeme.strip_prefix('-').unwrap_or(lexeme);
        if digits.bytes().all(|b| b == b'0') {
            return "0".to_string();
        }
        return lexeme.to_string();
    }
    let value: f64 = lexeme
        .parse()
        .unwrap_or_else(|_| panic!("number lexeme does not parse as f64: {lexeme}"));
    ecmascript_number(value)
}

/// ECMAScript `Number::toString` for a finite f64: the shortest decimal
/// string that round-trips to the same double, laid out by the spec's
/// digit/exponent rules (plain notation for 1e-6 <= |x| < 1e21, exponent
/// notation outside).
pub fn ecmascript_number(value: f64) -> String {
    assert!(value.is_finite(), "non-finite numbers are not JSON values");
    if value == 0.0 {
        return "0".to_string(); // also normalizes -0.0
    }
    let sign = if value < 0.0 { "-" } else { "" };
    // Rust's LowerExp formatting also yields the shortest round-trip digit
    // sequence; parse its mantissa/exponent and re-lay it out ECMAScript-style.
    let sci = format!("{:e}", value.abs()); // e.g. "7e-1", "1.23456e2", "8e15"
    let (mantissa, exp10) = sci.split_once('e').expect("LowerExp always has e");
    let exp10: i32 = exp10.parse().expect("exponent parses");
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let k = digits.len() as i32;
    // value = digits * 10^(n-k), where n = exp10 + 1.
    let n = exp10 + 1;
    let body = if k <= n && n <= 21 {
        // Digits followed by trailing zeros, no decimal point.
        let mut s = digits.clone();
        for _ in 0..(n - k) {
            s.push('0');
        }
        s
    } else if 0 < n && n <= 21 {
        // Decimal point inside the digit string.
        let mut s = String::new();
        s.push_str(&digits[..n as usize]);
        s.push('.');
        s.push_str(&digits[n as usize..]);
        s
    } else if -6 < n && n <= 0 {
        // 0.000ddd form.
        let mut s = String::from("0.");
        for _ in 0..(-n) {
            s.push('0');
        }
        s.push_str(&digits);
        s
    } else {
        // Exponent form: d[.ddd]e±(n-1), exponent always signed.
        let e = n - 1;
        let mut s = String::new();
        s.push_str(&digits[..1]);
        if k > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        if e >= 0 {
            s.push('+');
        }
        s.push_str(&e.to_string());
        s
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn whole_float_becomes_integer() {
        assert_eq!(canonicalize(&json!({"a": 1.0})), "{\"a\":1}");
    }

    #[test]
    fn negative_zero_normalizes() {
        assert_eq!(canonicalize(&json!({"a": -0.0})), "{\"a\":0}");
    }

    #[test]
    fn shortest_fraction() {
        assert_eq!(canonicalize(&json!({"a": 0.7})), "{\"a\":0.7}");
        assert_eq!(
            canonicalize(&json!({"a": 0.30000000000000004})),
            "{\"a\":0.30000000000000004}"
        );
    }

    #[test]
    fn keys_sorted_recursively_by_code_point() {
        assert_eq!(
            canonicalize(&json!({"z": {"y": 1, "x": 2}, "a": 3})),
            "{\"a\":3,\"z\":{\"x\":2,\"y\":1}}"
        );
        assert_eq!(
            canonicalize(&json!({"b": 1, "B": 2, "1": 3})),
            "{\"1\":3,\"B\":2,\"b\":1}"
        );
    }

    #[test]
    fn string_escapes() {
        assert_eq!(
            canonicalize(&json!({"s": "a/b café"})),
            "{\"s\":\"a/b café\"}"
        );
        assert_eq!(
            canonicalize(&json!({"s": "\u{1}\u{1f}"})),
            "{\"s\":\"\\u0001\\u001f\"}"
        );
    }

    #[test]
    fn exponent_layout_bounds() {
        assert_eq!(ecmascript_number(1e21), "1e+21");
        assert_eq!(ecmascript_number(1e-7), "1e-7");
        assert_eq!(ecmascript_number(0.000001), "0.000001");
        assert_eq!(ecmascript_number(123.456), "123.456");
    }
}
