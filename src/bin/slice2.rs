//! Slice-2 conformance harness for the clean-room Portable Memory
//! build. Proves, against the published data in `conformance/`:
//!
//! 1. **Import → export round-trip (the L1 shape).** Each published
//!    bundle is imported into an in-memory store (§4 order,
//!    merge-by-key §4.1, `ext` split §3.2) and re-exported: every
//!    record stream and the CHECKSUMS file must come out
//!    byte-identical, the derivable manifest fields must agree,
//!    and a second import must converge (idempotency).
//! 2. **The §5 tombstone probe.** Tombstone-first ordering inside
//!    one bundle, no-resurrection on stale re-import for every kind
//!    the 1.2 bundle carries, the §4.1 parent rule, `derived`-list
//!    removal, and redact purging content while the tombstone is
//!    retained.
//! 3. **Transfer adapter parity.** `sample-export.txt` parsed with
//!    source "chatgpt" at the fixture's pinned instant must
//!    reproduce `expected-episode.jsonl` byte-for-byte through the
//!    store.
//!
//! Every check is named; every failure is printed. Exit code 0
//! only when every check passes.

use portable_memory::adapter::parse_transfer_episodes;
use portable_memory::store::{
    load_bundle, record_identity, split_record, stream_lines, BundleData, Store,
};
use portable_memory::{canonicalize, sha256_hex};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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

const BUNDLES: &[&str] = &[
    "fixtures/sample.mem",
    "fixtures/sample-1.1.mem",
    "fixtures/sample-1.2.mem",
    "fixtures/minimal-1.2.mem",
    "vectors/signed.mem",
];

fn part1_roundtrip(root: &Path, t: &mut Tally) {
    println!("== slice 2 part 1: import -> export round-trip ==");
    for rel in BUNDLES {
        let dir = root.join(rel);
        let bundle = match load_bundle(&dir) {
            Ok(b) => {
                t.check(true, format!("{rel}: bundle verifies (§4 step 1)"), "");
                b
            }
            Err(e) => {
                t.check(false, format!("{rel}: bundle verifies (§4 step 1)"), &e);
                continue;
            }
        };
        let mut store = Store::new();
        store.import_bundle(&bundle);
        let exported = store.export_bundle();

        // Every source data file byte-identical, and no extras.
        let mut files_ok = exported.len() == bundle.files.len() + 1; // + CHECKSUMS
        let mut first_diff = String::new();
        for (path, want) in &bundle.files {
            match exported.get(path) {
                Some(got) if got == want => {}
                Some(got) => {
                    files_ok = false;
                    first_diff = format!(
                        "{path}: {} bytes out vs {} in",
                        got.len(),
                        want.len()
                    );
                }
                None => {
                    files_ok = false;
                    first_diff = format!("{path}: missing on export");
                }
            }
        }
        t.check(
            files_ok,
            format!("{rel}: all {} streams byte-identical", bundle.files.len()),
            &first_diff,
        );
        t.check(
            exported.get("CHECKSUMS").map(|b| b.as_slice())
                == Some(bundle.checksums_bytes.as_slice()),
            format!("{rel}: CHECKSUMS byte-identical"),
            "recomputed CHECKSUMS differ",
        );

        // Derivable manifest fields agree with the source manifest.
        let derived = store.derived_manifest_fields(&exported);
        for field in ["counts", "files", "bundleDigest", "coverage", "scopes"] {
            if let Some(want) = bundle.manifest.get(field) {
                let got = derived.get(field);
                t.check(
                    got.map(|g| canonicalize(g)) == Some(canonicalize(want)),
                    format!("{rel}: manifest {field} agrees"),
                    &format!("derived {got:?}"),
                );
            }
        }

        // Idempotency: importing the same bundle again converges.
        store.import_bundle(&bundle);
        let exported2 = store.export_bundle();
        t.check(
            exported2 == exported,
            format!("{rel}: re-import converges (export unchanged)"),
            "second import changed the export",
        );
    }
}

/// The §3.2 identity of the record in `stream` whose line contains
/// `marker`, computed from the published bytes via the library.
fn identity_of(bundle: &BundleData, path: &str, kind: &str, marker: &str) -> String {
    let bytes = bundle.files.get(path).expect("stream present");
    for line in stream_lines(bytes) {
        if line.contains(marker) {
            let value: Value = serde_json::from_str(line).expect("line parses");
            let (native, _) = split_record(kind, &value);
            return record_identity(kind, &native);
        }
    }
    panic!("no line in {path} contains {marker}");
}

fn ext_census(root: &Path, t: &mut Tally) {
    println!("== slice 2 part 1b: ext sidecar census (§3.2) ==");
    let bundle = load_bundle(&root.join("fixtures/sample-1.2.mem")).expect("1.2 loads");
    let mut store = Store::new();
    store.import_bundle(&bundle);
    // (kind, identity, field, expected value) — the foreign-field
    // carriers the 1.2 fixture is published to prove (RFC-0002 §3.4).
    let by_id: Vec<(&str, &str, &str, Value)> = vec![
        ("episode", "tx_34ae29f0cbd63418a690fea2", "x-vendor", json!({"score": 0.7, "tags": ["b", "a"]})),
        ("entity", "ent_alice", "x-crm", json!({"id": 4711, "tier": "gold"})),
        ("edge", "edge_alice_macpaw", "x-weight", json!(0.25)),
        ("fact", "fact_1", "x-rank", json!(3)),
        ("fact", "fact_1", "x-source", json!("crm")),
        ("context", "ctx_comms", "visibility", json!("team")),
    ];
    for (kind, id, field, want) in by_id {
        let got = store
            .ext_of(kind, id)
            .and_then(|ext| ext.get(field))
            .map(|v| canonicalize(v));
        t.check(
            got.as_deref() == Some(canonicalize(&want).as_str()),
            format!("ext {kind} {id}: {field} held in sidecar"),
            &format!("sidecar holds {got:?}"),
        );
    }
    let by_line: Vec<(&str, &str, &str, &str, Value)> = vec![
        ("category", "items/category.jsonl", "\"name\":\"work\"", "x-color", json!("#ff0")),
        ("preference", "items/preference.jsonl", "\"key\":\"theme\"", "x-updated", json!("2026-01-01")),
        ("episodeLink", "items/episodeLink.jsonl", "x-origin", "x-origin", json!("manual")),
        ("factLink", "items/factLink.jsonl", "x-note", "x-note", json!("derived")),
    ];
    for (kind, path, marker, field, want) in by_line {
        let identity = identity_of(&bundle, path, kind, marker);
        let got = store
            .ext_of(kind, &identity)
            .and_then(|ext| ext.get(field))
            .map(|v| canonicalize(v));
        t.check(
            got.as_deref() == Some(canonicalize(&want).as_str()),
            format!("ext {kind} (id-less, identity-keyed): {field} held in sidecar"),
            &format!("sidecar holds {got:?}"),
        );
    }
    // The 1.0 bundle's episode foreign field (episode-only ext was
    // already the 1.0 behaviour).
    let bundle10 = load_bundle(&root.join("fixtures/sample.mem")).expect("1.0 loads");
    let mut store10 = Store::new();
    store10.import_bundle(&bundle10);
    let got = store10
        .ext_of("episode", "ep_0002")
        .and_then(|ext| ext.get("vendorScore"))
        .map(|v| canonicalize(v));
    t.check(
        got.as_deref() == Some("0.92"),
        "ext episode ep_0002 (format 1.0 bundle): vendorScore held in sidecar".into(),
        &format!("sidecar holds {got:?}"),
    );
    // The signed fixture's bigint foreign field survives exactly.
    let signed = load_bundle(&root.join("vectors/signed.mem")).expect("signed loads");
    let mut store_s = Store::new();
    store_s.import_bundle(&signed);
    let got = store_s
        .ext_of("episode", "ep_0001")
        .and_then(|ext| ext.get("vendorId"))
        .map(|v| canonicalize(v));
    t.check(
        got.as_deref() == Some("18446744073709551615"),
        "ext episode ep_0001 (signed fixture): vendorId UInt64.max held exactly".into(),
        &format!("sidecar holds {got:?}"),
    );
}

/// Write a small synthetic bundle to `dir` (computing CHECKSUMS,
/// manifest counts/files/bundleDigest from the given streams) and
/// load it back through the verifying loader.
fn write_bundle(dir: &Path, files: &[(&str, String)]) -> BundleData {
    std::fs::create_dir_all(dir).unwrap();
    let mut sorted: Vec<(&str, String)> = files.to_vec();
    sorted.sort();
    let mut sums = String::new();
    let mut entries: Vec<Value> = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (path, content) in &sorted {
        let bytes = content.as_bytes();
        sums.push_str(&format!("{}  {}\n", sha256_hex(bytes), path));
        entries.push(json!({
            "bytes": bytes.len(),
            "path": path,
            "sha256": sha256_hex(bytes),
        }));
        let stem = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let key = if stem == "tombstones" {
            "tombstone".to_string()
        } else {
            stem
        };
        *counts.entry(key).or_default() += stream_lines(bytes).len();
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, bytes).unwrap();
    }
    std::fs::write(dir.join("CHECKSUMS"), sums.as_bytes()).unwrap();
    let counts_obj: serde_json::Map<String, Value> = counts
        .into_iter()
        .map(|(k, v)| (k, Value::from(v)))
        .collect();
    let manifest = json!({
        "bundleDigest": sha256_hex(sums.as_bytes()),
        "capabilities": ["tombstones", "ext", "ext:all-kinds"],
        "conformanceLevel": "L2",
        "counts": counts_obj,
        "createdAt": "2026-12-22T00:00:00Z",
        "embeddingDim": 0,
        "embeddingModel": "",
        "embeddingsIncluded": false,
        "exportMode": "full",
        "files": entries,
        "format": "1.2.0",
        "generator": "slice2-probe/1.0",
        "schemaVersion": 0,
    });
    std::fs::write(
        dir.join("manifest.json"),
        format!("{}\n", canonicalize(&manifest)),
    )
    .unwrap();
    load_bundle(dir).unwrap_or_else(|e| panic!("synthetic bundle verifies: {e}"))
}

/// A tombstone line in the published shape (tombstone schema).
fn tombstone_line(id: &str, op: &str, kind: &str, target: &str) -> String {
    canonicalize(&json!({
        "actor": "user",
        "deletedAt": "2026-12-22T00:00:00Z",
        "derived": {
            "chunkIDs": [], "edgeIDs": [], "embeddingCacheKeys": [],
            "entityIDs": [], "episodeLinkCount": 0, "factIDs": [],
            "sentenceIDs": [],
        },
        "id": id,
        "op": op,
        "reason": "slice-2 probe",
        "targetID": target,
        "targetKind": kind,
    }))
}

fn probe_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pm-slice2-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn part2_probes(root: &Path, t: &mut Tally) {
    println!("== slice 2 part 2: tombstone probe (§5) ==");
    let b12 = load_bundle(&root.join("fixtures/sample-1.2.mem")).expect("1.2 loads");
    let b10 = load_bundle(&root.join("fixtures/sample.mem")).expect("1.0 loads");
    let bmin = load_bundle(&root.join("fixtures/minimal-1.2.mem")).expect("minimal loads");

    // Probe A: tombstone first, then the stale bundle — for every
    // kind the 1.2 bundle carries. The target never lands, and a
    // second import of the stale bundle changes nothing.
    let id_targets: Vec<(&str, &str)> = vec![
        ("episode", "tx_b90facebe577cefe83f1728f"),
        ("entity", "ent_macpaw"),
        ("edge", "edge_alice_macpaw"),
        ("fact", "fact_2"),
        ("context", "ctx_instructions"),
    ];
    for (i, (kind, target)) in id_targets.iter().enumerate() {
        let dir = probe_dir(&format!("a{i}"));
        let tb = write_bundle(
            &dir,
            &[(
                "audit/tombstones.jsonl",
                format!(
                    "{}\n",
                    tombstone_line(&format!("tomb_probe_a{i}"), "delete", kind, target)
                ),
            )],
        );
        let mut store = Store::new();
        store.import_bundle(&tb);
        store.import_bundle(&b12);
        let absent1 = store.find_by_identity(kind, target).is_none();
        store.import_bundle(&b12);
        let absent2 = store.find_by_identity(kind, target).is_none();
        t.check(
            absent1 && absent2,
            format!("probe A {kind} {target}: tombstoned before import, stale bundle never resurrects"),
            "target present after import",
        );
    }
    // Probe A, id-less kinds: the tombstone names the §3.2 record
    // identity (SHA-256 of the canonical native line).
    let line_targets: Vec<(&str, &str, &str)> = vec![
        ("category", "items/category.jsonl", "\"name\":\"work\""),
        ("preference", "items/preference.jsonl", "\"key\":\"theme\""),
        ("episodeLink", "items/episodeLink.jsonl", "x-origin"),
        ("factLink", "items/factLink.jsonl", "x-note"),
    ];
    for (i, (kind, path, marker)) in line_targets.iter().enumerate() {
        let target = identity_of(&b12, path, kind, marker);
        let dir = probe_dir(&format!("al{i}"));
        let tb = write_bundle(
            &dir,
            &[(
                "audit/tombstones.jsonl",
                format!(
                    "{}\n",
                    tombstone_line(&format!("tomb_probe_al{i}"), "delete", kind, &target)
                ),
            )],
        );
        let mut store = Store::new();
        store.import_bundle(&tb);
        store.import_bundle(&b12);
        let absent = store.find_by_identity(kind, &target).is_none();
        store.import_bundle(&b12);
        let absent2 = store.find_by_identity(kind, &target).is_none();
        t.check(
            absent && absent2,
            format!("probe A {kind} (identity-addressed): tombstoned before import, stale bundle never resurrects"),
            "target present after import",
        );
    }
    // Probe A+: the parent rule — with ent_macpaw tombstoned first,
    // the edge that ends at it cannot merge either (§4.1).
    {
        let dir = probe_dir("aplus");
        let tb = write_bundle(
            &dir,
            &[(
                "audit/tombstones.jsonl",
                format!(
                    "{}\n",
                    tombstone_line("tomb_probe_aplus", "delete", "entity", "ent_macpaw")
                ),
            )],
        );
        let mut store = Store::new();
        store.import_bundle(&tb);
        store.import_bundle(&b12);
        t.check(
            store.find_by_identity("edge", "edge_alice_macpaw").is_none()
                && store.find_by_identity("entity", "ent_alice").is_some(),
            "probe A+ parent rule: edge to a tombstoned entity never merges".into(),
            "edge present, or control entity missing",
        );
    }
    // Probe B: one bundle shipping both the tombstone and the stale
    // row — tombstones apply first inside the import (§4 step 2).
    {
        let mut tombs = String::from_utf8(
            b10.files.get("audit/tombstones.jsonl").unwrap().clone(),
        )
        .unwrap();
        tombs.push_str(&tombstone_line("tomb_probe_b", "delete", "episode", "ep_0001"));
        tombs.push('\n');
        let mut files: Vec<(&str, String)> = vec![("audit/tombstones.jsonl", tombs)];
        for (path, bytes) in &b10.files {
            if path != "audit/tombstones.jsonl" {
                files.push((
                    path.as_str(),
                    String::from_utf8(bytes.clone()).unwrap(),
                ));
            }
        }
        let dir = probe_dir("b");
        let derived = write_bundle(&dir, &files);
        let mut store = Store::new();
        store.import_bundle(&derived);
        let ep_stream = store
            .export_bundle()
            .get("items/episode.jsonl")
            .cloned()
            .unwrap_or_default();
        let want_line = stream_lines(b10.files.get("items/episode.jsonl").unwrap())[1];
        t.check(
            store.find_by_identity("episode", "ep_0001").is_none()
                && store.find_by_identity("episode", "ep_0002").is_some()
                && ep_stream == format!("{want_line}\n").into_bytes(),
            "probe B same-bundle: tombstone in the bundle beats its stale row".into(),
            "ep_0001 present, ep_0002 missing, or export differs",
        );
    }
    // Probe C: delete after import, then the stale bundle again.
    {
        let dir = probe_dir("c");
        let tb = write_bundle(
            &dir,
            &[(
                "audit/tombstones.jsonl",
                format!(
                    "{}\n",
                    tombstone_line(
                        "tomb_probe_c",
                        "delete",
                        "episode",
                        "tx_b90facebe577cefe83f1728f"
                    )
                ),
            )],
        );
        let mut store = Store::new();
        store.import_bundle(&b12);
        let landed = store
            .find_by_identity("episode", "tx_b90facebe577cefe83f1728f")
            .is_some();
        store.import_bundle(&tb);
        let gone = store
            .find_by_identity("episode", "tx_b90facebe577cefe83f1728f")
            .is_none();
        store.import_bundle(&b12);
        let still_gone = store
            .find_by_identity("episode", "tx_b90facebe577cefe83f1728f")
            .is_none();
        let exported = store.export_bundle();
        let ep_bytes = exported.get("items/episode.jsonl").cloned().unwrap_or_default();
        t.check(
            landed && gone && still_gone
                && !String::from_utf8_lossy(&ep_bytes).contains("Has a dog named Bit."),
            "probe C delete-then-stale-reimport: deleted episode never resurrects".into(),
            "episode present at some stage, or export still carries it",
        );
    }
    // Probe D: a tombstone's `derived` list removes the named
    // artifact and bars its return (sample.mem's tombstone names
    // fact_x, which a second bundle then tries to ship).
    {
        let fact_line = canonicalize(&json!({
            "confidence": 0.5,
            "createdAt": "2023-11-14T22:13:20Z",
            "episodeID": "ep_0001",
            "id": "fact_x",
            "importance": 0.5,
            "object": "B",
            "predicate": "p",
            "subject": "A",
            "text": "A p B.",
            "tValidFrom": "2023-11-14T22:13:20Z",
        }));
        let dir = probe_dir("d");
        let fb = write_bundle(&dir, &[("items/fact.jsonl", format!("{fact_line}\n"))]);
        let mut store = Store::new();
        store.import_bundle(&fb);
        let landed = store.find_by_identity("fact", "fact_x").is_some();
        store.import_bundle(&b10);
        let removed = store.find_by_identity("fact", "fact_x").is_none();
        store.import_bundle(&fb);
        let barred = store.find_by_identity("fact", "fact_x").is_none();
        t.check(
            landed && removed && barred,
            "probe D derived list: named artifact removed and barred from return".into(),
            "fact_x state wrong at some stage",
        );
    }
    // Probe R: redact purges the content; the tombstone is
    // retained; the stale bundle cannot bring the content back.
    {
        let dir = probe_dir("r");
        let tb = write_bundle(
            &dir,
            &[(
                "audit/tombstones.jsonl",
                format!(
                    "{}\n",
                    tombstone_line("tomb_probe_r", "redact", "episode", "ep_tea")
                ),
            )],
        );
        let mut store = Store::new();
        store.import_bundle(&bmin);
        store.import_bundle(&tb);
        let exported = store.export_bundle();
        let any_content = exported
            .values()
            .any(|b| String::from_utf8_lossy(b).contains("Prefers tea"));
        let tomb_kept = exported
            .get("audit/tombstones.jsonl")
            .map(|b| String::from_utf8_lossy(b).contains("tomb_probe_r"))
            .unwrap_or(false);
        store.import_bundle(&bmin);
        let still_gone = store.find_by_identity("episode", "ep_tea").is_none();
        t.check(
            !any_content && tomb_kept && still_gone,
            "probe R redact: content purged, tombstone retained, no resurrection".into(),
            "content reachable, tombstone lost, or record returned",
        );
    }
}

fn part3_adapter(root: &Path, t: &mut Tally) {
    println!("== slice 2 part 3: transfer adapter parity ==");
    let text = read(&root.join("fixtures/transfer/sample-export.txt"));
    let want = read(&root.join("fixtures/transfer/expected-episode.jsonl"));
    let episodes = parse_transfer_episodes(
        std::str::from_utf8(&text).expect("sample export is UTF-8"),
        "chatgpt",
        1_700_000_000,
    );
    t.check(
        episodes.len() == 11,
        format!(
            "adapter: 11 episodes from the sample export (duplicate collapsed), got {}",
            episodes.len()
        ),
        "episode count differs",
    );
    let mut store = Store::new();
    for ep in &episodes {
        store.merge_record("episode", ep);
    }
    let exported = store.export_bundle();
    let got = exported
        .get("items/episode.jsonl")
        .cloned()
        .unwrap_or_default();
    let got_lines = stream_lines(&got);
    let want_lines = stream_lines(&want);
    for (i, (g, w)) in got_lines.iter().zip(want_lines.iter()).enumerate() {
        t.check(
            g == w,
            format!("adapter: episode line {} byte-identical", i + 1),
            &format!("got {g}\nwant {w}"),
        );
    }
    t.check(
        got == want,
        "adapter: exported episode stream byte-identical to expected-episode.jsonl".into(),
        "whole-stream bytes differ",
    );
}

fn main() -> ExitCode {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance"));
    let mut t = Tally {
        passed: 0,
        failed: 0,
    };
    part1_roundtrip(&root, &mut t);
    ext_census(&root, &mut t);
    part2_probes(&root, &mut t);
    part3_adapter(&root, &mut t);
    println!("== TOTAL: {} passed, {} failed ==", t.passed, t.failed);
    if t.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
