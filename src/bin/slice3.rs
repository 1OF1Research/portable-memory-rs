//! Slice-3 harness for the clean-room Portable Memory build: the
//! two-writer convergence proof behind the deeper claim.
//!
//! Two writers diverge from the same published base bundle
//! (the 1.2 sample). Writer A deletes one episode and exports;
//! writer B, never having seen the deletion, adds one new
//! episode and exports — B's export still carries the deleted
//! episode. Two fresh stores merge the exports in opposite
//! orders. The proof: both orders converge to the same export,
//! byte for byte; the deletion holds in both (lookup, export,
//! and a further stale re-import); the addition survives in
//! both; the tombstone travels in both exports; every other
//! base record survives.
//!
//! Every check is named; every failure is printed. Exit code 0
//! only when every check passes.

use portable_memory::store::{load_bundle, stream_lines, BundleData, Store};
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
            println!("FAIL  {label} — {detail}");
        }
    }
}

fn probe_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pm-slice3-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A tombstone line in the published shape (tombstone schema).
fn tombstone_line(id: &str, op: &str, kind: &str, target: &str) -> String {
    canonicalize(&json!({
        "actor": "user",
        "deletedAt": "2026-12-25T00:00:00Z",
        "derived": {
            "chunkIDs": [], "edgeIDs": [], "embeddingCacheKeys": [],
            "entityIDs": [], "episodeLinkCount": 0, "factIDs": [],
            "sentenceIDs": [],
        },
        "id": id,
        "op": op,
        "reason": "slice-3 two-writer proof",
        "targetID": target,
        "targetKind": kind,
    }))
}

/// Write a bundle directory from raw files and load it back
/// through the verifying loader (manifest and CHECKSUMS built
/// the way slice 2's probe builder builds them).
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
        "createdAt": "2026-12-25T00:00:00Z",
        "embeddingDim": 0,
        "embeddingModel": "",
        "embeddingsIncluded": false,
        "exportMode": "full",
        "files": entries,
        "format": "1.2.0",
        "generator": "slice3-proof/1.0",
        "schemaVersion": 0,
    });
    std::fs::write(
        dir.join("manifest.json"),
        format!("{}\n", canonicalize(&manifest)),
    )
    .unwrap();
    load_bundle(dir).unwrap_or_else(|e| panic!("synthetic bundle verifies: {e}"))
}

/// Write a store export to a directory and load it back as a
/// bundle, the way a second writer's replica would receive it.
/// The export carries the streams and CHECKSUMS; the manifest
/// is completed from the store's own derived fields.
fn export_as_bundle(dir: &Path, store: &Store) -> BundleData {
    let files = store.export_bundle();
    std::fs::create_dir_all(dir).unwrap();
    for (path, bytes) in &files {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, bytes).unwrap();
    }
    let mut manifest = json!({
        "capabilities": ["tombstones", "ext", "ext:all-kinds"],
        "conformanceLevel": "L2",
        "createdAt": "2026-12-25T00:00:00Z",
        "embeddingDim": 0,
        "embeddingModel": "",
        "embeddingsIncluded": false,
        "exportMode": "full",
        "format": "1.2.0",
        "generator": "slice3-proof/1.0",
        "schemaVersion": 0,
    });
    for (k, v) in store.derived_manifest_fields(&files) {
        manifest[k] = v;
    }
    std::fs::write(
        dir.join("manifest.json"),
        format!("{}\n", canonicalize(&manifest)),
    )
    .unwrap();
    load_bundle(dir).unwrap_or_else(|e| panic!("export reloads as a bundle: {e}"))
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    let base = load_bundle(&root.join("fixtures/sample-1.2.mem")).expect("1.2 base loads");
    let mut t = Tally { passed: 0, failed: 0 };
    println!("== slice 3: two-writer convergence ==");

    // The episode writer A deletes (a real episode of the base).
    let doomed = "tx_b90facebe577cefe83f1728f";
    // Writer B's new episode: a real base episode line with a new
    // identity, so the record shape is the published one.
    let ep_bytes = base.files.get("items/episode.jsonl").unwrap();
    let first_line = stream_lines(ep_bytes)[0];
    let mut new_ep: Value = serde_json::from_str(first_line).unwrap();
    new_ep["id"] = json!("ep_slice3_new");
    let new_line = canonicalize(&new_ep);

    // Writer A: base + the deletion, then export.
    let tomb_bundle = write_bundle(
        &probe_dir("tomb"),
        &[(
            "audit/tombstones.jsonl",
            format!(
                "{}\n",
                tombstone_line("tomb_slice3", "delete", "episode", doomed)
            ),
        )],
    );
    let mut writer_a = Store::new();
    writer_a.import_bundle(&base);
    writer_a.import_bundle(&tomb_bundle);
    let bundle_a = export_as_bundle(&probe_dir("a"), &writer_a);

    // Writer B: base + the addition, never saw the deletion.
    let add_bundle = write_bundle(
        &probe_dir("add"),
        &[("items/episode.jsonl", format!("{new_line}\n"))],
    );
    let mut writer_b = Store::new();
    writer_b.import_bundle(&base);
    writer_b.import_bundle(&add_bundle);
    let bundle_b = export_as_bundle(&probe_dir("b"), &writer_b);

    // The divergence is real: A's export lacks the episode,
    // B's still carries it, and only B carries the addition.
    let a_eps = bundle_a
        .files
        .get("items/episode.jsonl")
        .map(|b| String::from_utf8(b.clone()).unwrap())
        .unwrap_or_default();
    let b_eps = bundle_b
        .files
        .get("items/episode.jsonl")
        .map(|b| String::from_utf8(b.clone()).unwrap())
        .unwrap_or_default();
    t.check(
        !a_eps.contains(doomed) && b_eps.contains(doomed) && b_eps.contains("ep_slice3_new"),
        "writers diverged: A's export drops the deleted episode, B's carries it and the addition".into(),
        "exports do not show the intended divergence",
    );

    // Merge in both orders.
    let mut x = Store::new();
    x.import_bundle(&bundle_a);
    x.import_bundle(&bundle_b);
    let mut y = Store::new();
    y.import_bundle(&bundle_b);
    y.import_bundle(&bundle_a);

    for (name, store) in [("A-then-B", &x), ("B-then-A", &y)] {
        t.check(
            store.find_by_identity("episode", doomed).is_none(),
            format!("{name}: the deleted episode never lands"),
            "deleted episode present after merge",
        );
        t.check(
            store.find_by_identity("episode", "ep_slice3_new").is_some(),
            format!("{name}: writer B's addition survives"),
            "addition missing after merge",
        );
        let tombs = store
            .export_bundle()
            .get("audit/tombstones.jsonl")
            .map(|b| String::from_utf8(b.clone()).unwrap())
            .unwrap_or_default();
        t.check(
            tombs.contains("tomb_slice3"),
            format!("{name}: the tombstone travels in the merged export"),
            "tombstone missing from export",
        );
    }

    // Convergence in the strong sense: identical exports.
    let ex = x.export_bundle();
    let ey = y.export_bundle();
    t.check(
        ex == ey,
        "both merge orders converge to the same export, byte for byte".into(),
        "exports differ between merge orders",
    );

    // A further stale re-import changes nothing.
    x.import_bundle(&bundle_b);
    t.check(
        x.export_bundle() == ex && x.find_by_identity("episode", doomed).is_none(),
        "a further stale re-import after convergence changes nothing".into(),
        "converged store moved on stale re-import",
    );

    // Every other base record survives: per-kind counts in the
    // converged store equal the base counts, with the episode
    // count down the deleted one and up the added one (net same).
    let mut base_store = Store::new();
    base_store.import_bundle(&base);
    let kinds = [
        "episode", "entity", "edge", "fact", "context", "category", "preference",
        "episodeLink", "factLink",
    ];
    let mut counts_ok = true;
    for kind in kinds {
        if x.count(kind) != base_store.count(kind) {
            counts_ok = false;
            println!(
                "  count drift on {kind}: base {}, converged {}",
                base_store.count(kind),
                x.count(kind)
            );
        }
    }
    t.check(
        counts_ok,
        "per-kind counts in the converged store match the base (one episode out, one in)".into(),
        "per-kind counts drifted",
    );

    println!("== TOTAL: {} passed, {} failed ==", t.passed, t.failed);
    if t.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
