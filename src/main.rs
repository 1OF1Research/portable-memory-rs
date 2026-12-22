//! Slice-1 conformance harness for the clean-room Portable Memory build.
//!
//! Runs, against the published data in `conformance/`:
//! 1. Every canonical-JSON golden vector (input -> canonical bytes -> sha256).
//! 2. Every fixture bundle: CHECKSUMS integrity + sorted/format shape,
//!    manifest `files[]` agreement, `bundleDigest` recomputation, manifest
//!    canonical byte-identity, per-line canonical round-trip of every native
//!    record stream (foreign kinds are verbatim passthrough by spec §1.2 and
//!    are checked for framing only), and manifest counts vs actual lines.
//! 3. The signed fixture: Ed25519 verify of `manifest.sig` over
//!    `manifest.json` with the published test key, a one-byte tamper that
//!    must fail, and a sign+verify round-trip with the test seed.
//!
//! Exit code 0 only when every check passes. Every failure is printed.

use portable_memory::{canonicalize, sha256_hex};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NATIVE_KINDS: &[&str] = &[
    "episode",
    "entity",
    "edge",
    "fact",
    "factLink",
    "episodeLink",
    "resource",
    "chunk",
    "core",
    "procedure",
    "context",
    "community",
    "category",
    "preference",
    "secretRef",
];

struct Tally {
    passed: usize,
    failed: usize,
}

impl Tally {
    fn check(&mut self, ok: bool, label: String, detail: &str) {
        if ok {
            self.passed += 1;
            println!("PASS  {label}");
        } else {
            self.failed += 1;
            println!("FAIL  {label}  -- {detail}");
        }
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn parse_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("JSON parse: {e}"))
}

fn hex_decode(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

fn run_vectors(root: &Path, t: &mut Tally) {
    let path = root.join("vectors/canonical-json.json");
    let doc = parse_json(&read(&path));
    let vectors = doc["vectors"].as_array().expect("vectors array");
    println!("== canonical-json vectors: {} cases ==", vectors.len());
    for v in vectors {
        let name = v["name"].as_str().unwrap_or("?");
        let produced = canonicalize(&v["input"]);
        let want = v["canonical"].as_str().expect("canonical string");
        let digest = sha256_hex(produced.as_bytes());
        let ok_bytes = produced == want;
        let ok_hash = digest == v["sha256"].as_str().expect("sha256 string");
        t.check(
            ok_bytes && ok_hash,
            format!("vector {name}"),
            &format!("produced {produced} sha256 {digest}; want {want}"),
        );
    }
}

fn strip_one_trailing_lf(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

fn check_bundle(root: &Path, rel: &str, t: &mut Tally) {
    let dir = root.join(rel);
    println!("== bundle {rel} ==");
    let manifest_bytes = read(&dir.join("manifest.json"));
    let manifest = parse_json(&manifest_bytes);

    // The manifest itself is Canonical JSON (spec §1.1); tolerate one
    // trailing LF of file framing.
    let manifest_canon = canonicalize(&manifest);
    t.check(
        manifest_canon.as_bytes() == strip_one_trailing_lf(&manifest_bytes),
        format!("{rel}: manifest.json is canonical bytes"),
        "re-canonicalized manifest differs from file bytes",
    );

    // CHECKSUMS: sha256sum format, sorted by path, hashes true.
    let checksums_bytes = read(&dir.join("CHECKSUMS"));
    let checksums_text = String::from_utf8(checksums_bytes.clone()).expect("CHECKSUMS utf8");
    let mut listed: BTreeMap<String, String> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut format_ok = checksums_text.ends_with('\n');
    for line in checksums_text.trim_end_matches('\n').split('\n') {
        let parts: Vec<&str> = line.splitn(2, "  ").collect();
        if parts.len() != 2 || parts[0].len() != 64 {
            format_ok = false;
            continue;
        }
        listed.insert(parts[1].to_string(), parts[0].to_string());
        order.push(parts[1].to_string());
    }
    let mut sorted = order.clone();
    sorted.sort();
    t.check(
        format_ok && order == sorted,
        format!("{rel}: CHECKSUMS format + path sort"),
        "line shape or ordering diverges from spec §1.2",
    );
    for (path, want_hex) in &listed {
        let bytes = read(&dir.join(path));
        t.check(
            sha256_hex(&bytes) == *want_hex,
            format!("{rel}: sha256 {path}"),
            "file bytes hash differently than CHECKSUMS states",
        );
    }

    // manifest files[] must agree with CHECKSUMS, byte counts, and hashes.
    let files = manifest["files"].as_array().expect("manifest files array");
    let mut files_ok = files.len() == listed.len();
    for f in files {
        let p = f["path"].as_str().expect("files[].path");
        let bytes = read(&dir.join(p));
        if listed.get(p).map(String::as_str) != Some(f["sha256"].as_str().unwrap_or(""))
            || f["bytes"].as_u64() != Some(bytes.len() as u64)
            || sha256_hex(&bytes) != f["sha256"].as_str().unwrap_or("")
        {
            files_ok = false;
        }
    }
    t.check(
        files_ok,
        format!("{rel}: manifest files[] == CHECKSUMS == disk"),
        "a files[] entry disagrees with CHECKSUMS or the file bytes",
    );

    // bundleDigest (format 1.1+) is the sha256 of the CHECKSUMS bytes.
    if let Some(want) = manifest["bundleDigest"].as_str() {
        t.check(
            sha256_hex(&checksums_bytes) == want,
            format!("{rel}: bundleDigest recomputes"),
            "sha256(CHECKSUMS) differs from manifest bundleDigest",
        );
    }

    // Per-line canonical round-trip of record streams.
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (path, _) in &listed {
        if !(path.ends_with(".jsonl")) {
            continue;
        }
        let bytes = read(&dir.join(path));
        let text = String::from_utf8(bytes).expect("jsonl utf8");
        let stem = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let is_audit = path.starts_with("audit/");
        let native = NATIVE_KINDS.contains(&stem.as_str())
            || (is_audit && (stem == "tombstones" || stem == "log"));
        let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
        let framing_ok = text.ends_with('\n') && !text.ends_with("\n\n");
        if native {
            let mut all_ok = framing_ok;
            let mut first_bad = String::new();
            for line in &lines {
                let value = parse_json(line.as_bytes());
                if canonicalize(&value) != *line {
                    all_ok = false;
                    first_bad = format!("line does not round-trip: {line}");
                    break;
                }
            }
            t.check(
                all_ok,
                format!("{rel}: canonical round-trip {path} ({} lines)", lines.len()),
                &first_bad,
            );
        } else {
            // Foreign kind: bytes preserved verbatim (§1.2); framing only.
            t.check(
                framing_ok,
                format!("{rel}: foreign passthrough framing {path} ({} lines)", lines.len()),
                "foreign file framing is not a single trailing LF",
            );
        }
        let kind_key = if stem == "tombstones" {
            "tombstone".to_string()
        } else {
            stem
        };
        counts.insert(kind_key, lines.len());
    }

    // Manifest counts vs the actual streams.
    if let Some(want_counts) = manifest["counts"].as_object() {
        for (kind, want) in want_counts {
            let got = counts.get(kind).copied().unwrap_or(0);
            t.check(
                Some(got as u64) == want.as_u64(),
                format!("{rel}: count {kind} = {got}"),
                &format!("manifest counts states {want}"),
            );
        }
    }
}

fn run_signature(root: &Path, t: &mut Tally) {
    use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
    println!("== signed fixture ==");
    let dir = root.join("vectors/signed.mem");
    let key_doc = parse_json(&read(&root.join("vectors/signing-test-key.json")));
    let pub_hex = key_doc["publicKeyHex"].as_str().expect("publicKeyHex");
    let priv_hex = key_doc["privateKeyHex"].as_str().expect("privateKeyHex");
    let manifest_bytes = read(&dir.join("manifest.json"));
    let sig_text = String::from_utf8(read(&dir.join("manifest.sig"))).expect("sig utf8");
    let token = sig_text.trim();
    let parts: Vec<&str> = token.split(':').collect();
    t.check(
        parts.len() == 3 && parts[0] == "ed25519" && parts[1] == pub_hex,
        "signature: token shape ed25519:<pubHex>:<sigHex> with the test key".to_string(),
        &format!("token was {token}"),
    );
    if parts.len() != 3 {
        return;
    }
    let pub_bytes: [u8; 32] = hex_decode(parts[1]).try_into().expect("32-byte pubkey");
    let sig_bytes: [u8; 64] = hex_decode(parts[2]).try_into().expect("64-byte sig");
    let vk = VerifyingKey::from_bytes(&pub_bytes).expect("verifying key");
    let sig = Signature::from_bytes(&sig_bytes);
    t.check(
        vk.verify(&manifest_bytes, &sig).is_ok(),
        "signature: manifest.sig verifies over manifest.json".to_string(),
        "ed25519-dalek rejected the published signature",
    );
    let mut tampered = manifest_bytes.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0x01;
    t.check(
        vk.verify(&tampered, &sig).is_err(),
        "signature: one flipped byte must fail".to_string(),
        "tampered manifest verified — signature check is not binding",
    );
    // Sign + verify with the test seed.
    let seed: [u8; 32] = hex_decode(priv_hex)[..32].try_into().expect("32-byte seed");
    let sk = SigningKey::from_bytes(&seed);
    t.check(
        sk.verifying_key() == vk,
        "signature: test seed derives the published public key".to_string(),
        "seed/public mismatch in the published test keypair",
    );
    let own = sk.sign(&manifest_bytes);
    t.check(
        vk.verify(&manifest_bytes, &own).is_ok(),
        "signature: own signature over manifest verifies".to_string(),
        "sign+verify round-trip failed",
    );
    println!(
        "NOTE  signature: own deterministic signature equals published bytes: {}",
        own.to_bytes() == sig_bytes
    );
}

fn main() -> ExitCode {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance"));
    let mut t = Tally { passed: 0, failed: 0 };
    run_vectors(&root, &mut t);
    for rel in [
        "fixtures/sample.mem",
        "fixtures/sample-1.1.mem",
        "fixtures/sample-1.2.mem",
        "fixtures/minimal-1.2.mem",
        "vectors/signed.mem",
    ] {
        check_bundle(&root, rel, &mut t);
    }
    run_signature(&root, &mut t);
    println!("== TOTAL: {} passed, {} failed ==", t.passed, t.failed);
    if t.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
