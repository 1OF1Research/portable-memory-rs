//! Store-level behaviour — slice 2.
//!
//! An in-memory store implementing the operations the specification
//! pins in §4 / §4.1 / §5 and the `ext` carriage of §3.2 (RFC-0002):
//!
//! - **Import order (§4).** Verify the bundle first (CHECKSUMS and
//!   manifest `files[]` agreement, `bundleDigest` recomputation);
//!   abort on any failure. Apply tombstones FIRST, then merge items
//!   by key.
//! - **Merge (§4.1).** Records with an `id` merge by `id`; the
//!   id-less kinds merge by their natural composite key (`factLink`
//!   by (`srcFactID`, `dstFactID`, `linkType`), `episodeLink` by
//!   (`srcEpisodeID`, `dstEpisodeID`, `linkType`), `category` by
//!   `name`, `preference` by `key`). Equal content is a no-op, so
//!   re-importing a bundle converges to an identical store. For the
//!   bi-temporal kinds (`edge`, `fact`) a differing record under an
//!   existing key supersedes rather than overwrites: the displaced
//!   row is retained, marked with `tValidTo` / `supersededBy` from
//!   the incoming row where it does not already carry them. Other
//!   kinds follow the format's record-level last-writer-wins
//!   posture. (No published fixture exercises a merge conflict; the
//!   policy is the store's named reading where the spec pins the
//!   posture but not the same-key mechanics.)
//! - **`ext` split / merge (§3.2).** On import every native record
//!   is split into the fields its kind's published schema declares
//!   (the native part) and the foreign remainder, held in a sidecar
//!   keyed by record identity: the record `id`, or — for the
//!   id-less kinds — the lowercase-hex SHA-256 of the record's
//!   canonical native line. On export the remainder is merged back
//!   onto the native JSON before canonicalization; a foreign key
//!   never overrides a native key (the two sets are disjoint by
//!   construction). Unknown kinds are foreign kinds: their lines
//!   are stored raw and re-emitted verbatim (§1.2, §10).
//! - **Tombstones (§5, §4 order step 2, §4.1 no-resurrection).**
//!   Tombstones are applied before additions. A record whose own
//!   identity is tombstoned is never merged, and neither is a
//!   record whose parent is tombstoned (a `chunk`'s resource, an
//!   `edge`'s endpoint entities, a `fact`'s episode, a link's
//!   endpoint records). A tombstone's `derived` lists remove the
//!   named artifacts and bar their return. On `redact` the target's
//!   content is purged the same way and the tombstone itself is
//!   retained as the provable skeleton (§5); this store has no
//!   derived-artifact engines (no FTS, embeddings, or replicas),
//!   so the §5 probe is proven at the store's own routes: direct
//!   lookup, merge, and export.
//!
//! Export is deterministic: native streams are ordered by merge
//! key, tombstones by id, foreign-kind lines in arrival order, and
//! `CHECKSUMS` is recomputed over the emitted files. The store does
//! not emit an `audit/log.jsonl` stream: the log is a host-side
//! governance artifact (§6, L3), and no published fixture carries
//! one.

use crate::{canonicalize, sha256_hex};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// The fifteen native record kinds (§2), plus `log` (§6).
pub const NATIVE_KINDS: &[&str] = &[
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
    "log",
];

/// The kinds with no `id` of their own (§3.2, §4.1).
pub fn is_idless(kind: &str) -> bool {
    matches!(kind, "factLink" | "episodeLink" | "preference" | "category")
}

/// The fields a kind's published schema declares — the native part
/// of a record under the §3.2 split. Read firsthand from
/// `Schemas/<kind>.schema.json` at the pinned commit.
pub fn native_fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "episode" => &[
            "accessCount", "actors", "assertedBy", "categories", "claimClass", "confidence",
            "contextID", "deletedAt", "details", "eventTime", "expirationDate", "extractionState",
            "id", "importance", "ingestionTime", "lastAccessed", "lifecycleState", "mentionTime",
            "mergedFrom", "metadata", "pinned", "sensitivity", "sourceID", "sourceType", "speaker",
            "summary", "vaultRefs",
        ],
        "entity" => &[
            "aliases", "assertedBy", "canonicalName", "claimClass", "id", "mergedFrom",
            "sensitivity", "summary", "type", "updatedAt",
        ],
        "edge" => &[
            "assertedBy", "claimClass", "confidence", "dstEntityID", "edgeType",
            "evidenceEpisodeIDs", "id", "ingestionTime", "mergedFrom", "srcEntityID",
            "supersededBy", "tValidFrom", "tValidTo",
        ],
        "fact" => &[
            "assertedBy", "claimClass", "confidence", "createdAt", "episodeID", "eventTime", "id",
            "importance", "lastReinforcedAt", "mergedFrom", "object", "predicate", "prunedAt",
            "reconciledAt", "speaker", "subject", "supersededBy", "tValidFrom", "tValidTo", "text",
        ],
        "factLink" => &["createdAt", "dstFactID", "linkType", "srcFactID"],
        "episodeLink" => &["dstEpisodeID", "linkType", "srcEpisodeID", "weight"],
        "resource" => &[
            "contentHash", "created", "id", "mimeType", "modified", "summary", "title", "uri",
        ],
        "chunk" => &["contextPrefix", "id", "position", "resourceID", "sensitivity", "text"],
        "core" => &["charBudget", "content", "id", "version"],
        "procedure" => &[
            "enabled", "failureCount", "id", "lastUsed", "name", "steps", "successCount",
            "triggerPattern",
        ],
        "context" => &["archived", "createdAt", "id", "label", "parentID"],
        "community" => &["id", "label", "memberEntityIDs", "summary"],
        "category" => &["description", "name"],
        "preference" => &["key", "value"],
        "secretRef" => &[
            "category", "createdAt", "encryptionMetadata", "id", "label", "lastAccessed",
            "preview", "sensitivity",
        ],
        "log" => &["actor", "op", "reason", "targetID", "ts"],
        "tombstone" => &[
            "actor", "deletedAt", "derived", "id", "op", "reason", "signature", "targetID",
            "targetKind",
        ],
        _ => return None,
    })
}

/// Split a record into (native, foreign remainder) per §3.2. The
/// native part keeps exactly the fields the kind's schema declares;
/// every other top-level key is foreign.
pub fn split_record(kind: &str, record: &Value) -> (Value, Map<String, Value>) {
    let fields = native_fields(kind).unwrap_or(&[]);
    let mut native = Map::new();
    let mut foreign = Map::new();
    if let Value::Object(obj) = record {
        for (k, v) in obj {
            if fields.contains(&k.as_str()) {
                native.insert(k.clone(), v.clone());
            } else {
                foreign.insert(k.clone(), v.clone());
            }
        }
    }
    (Value::Object(native), foreign)
}

/// Merge a foreign remainder back onto a native record (§3.2). A
/// foreign key never overrides a native key.
pub fn merge_ext(native: &Value, ext: &Map<String, Value>) -> Value {
    let mut obj = match native {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    for (k, v) in ext {
        obj.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(obj)
}

/// The record `id`, when the record carries one.
pub fn record_id(native: &Value) -> Option<String> {
    native.get("id").and_then(Value::as_str).map(str::to_string)
}

/// Record identity for the `ext` sidecar and for tombstone
/// targeting (§3.2): the record `id`, or — for the id-less kinds —
/// the lowercase-hex SHA-256 of the canonical native line.
pub fn record_identity(kind: &str, native: &Value) -> String {
    if is_idless(kind) {
        sha256_hex(canonicalize(native).as_bytes())
    } else {
        record_id(native).unwrap_or_else(|| sha256_hex(canonicalize(native).as_bytes()))
    }
}

/// The §4.1 merge key for a record, as a sortable string.
pub fn merge_key(kind: &str, native: &Value) -> String {
    let field = |name: &str| {
        native
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    match kind {
        "factLink" => format!(
            "{}\u{1}{}\u{1}{}",
            field("srcFactID"),
            field("dstFactID"),
            field("linkType")
        ),
        "episodeLink" => format!(
            "{}\u{1}{}\u{1}{}",
            field("srcEpisodeID"),
            field("dstEpisodeID"),
            field("linkType")
        ),
        "category" => field("name"),
        "preference" => field("key"),
        _ => record_id(native).unwrap_or_else(|| record_identity(kind, native)),
    }
}

/// A bundle read from disk and verified (§4 order step 1).
pub struct BundleData {
    pub manifest: Value,
    /// `(path, sha256 hex)` pairs in CHECKSUMS file order.
    pub checksums: Vec<(String, String)>,
    /// The exact CHECKSUMS bytes.
    pub checksums_bytes: Vec<u8>,
    /// Every file listed in the manifest, by bundle-relative path.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Read and verify a bundle directory: CHECKSUMS shape and sort,
/// every file's SHA-256 against CHECKSUMS and against the manifest
/// `files[]` (hash and byte count), and `bundleDigest`
/// recomputation where present. Any failure aborts the import —
/// a corrupt bundle MUST NOT half-apply (§4).
pub fn load_bundle(dir: &Path) -> Result<BundleData, String> {
    let read = |rel: &str| {
        std::fs::read(dir.join(rel)).map_err(|e| format!("read {rel}: {e}"))
    };
    let manifest_bytes = read("manifest.json")?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|e| format!("manifest parse: {e}"))?;
    let checksums_bytes = read("CHECKSUMS")?;
    let checksums_text =
        String::from_utf8(checksums_bytes.clone()).map_err(|_| "CHECKSUMS not UTF-8")?;
    if !checksums_text.ends_with('\n') {
        return Err("CHECKSUMS lacks trailing LF".into());
    }
    let mut checksums: Vec<(String, String)> = Vec::new();
    for line in checksums_text.trim_end_matches('\n').split('\n') {
        let parts: Vec<&str> = line.splitn(2, "  ").collect();
        if parts.len() != 2 || parts[0].len() != 64 {
            return Err(format!("CHECKSUMS line shape: {line}"));
        }
        checksums.push((parts[1].to_string(), parts[0].to_string()));
    }
    let mut paths: Vec<&str> = checksums.iter().map(|(p, _)| p.as_str()).collect();
    let sorted = {
        let mut s = paths.clone();
        s.sort();
        s
    };
    if paths != sorted {
        return Err("CHECKSUMS not sorted by path".into());
    }
    paths.clear();

    let mut files = BTreeMap::new();
    for (path, want_hex) in &checksums {
        let bytes = read(path)?;
        if sha256_hex(&bytes) != *want_hex {
            return Err(format!("sha256 mismatch for {path}"));
        }
        files.insert(path.clone(), bytes);
    }
    // The manifest files[] must agree with CHECKSUMS and the bytes.
    let mfiles = manifest
        .get("files")
        .and_then(Value::as_array)
        .ok_or("manifest files[] missing")?;
    if mfiles.len() != checksums.len() {
        return Err("manifest files[] count differs from CHECKSUMS".into());
    }
    for f in mfiles {
        let p = f
            .get("path")
            .and_then(Value::as_str)
            .ok_or("files[] entry without path")?;
        let bytes = files.get(p).ok_or_else(|| format!("files[] path not in CHECKSUMS: {p}"))?;
        if f.get("sha256").and_then(Value::as_str) != Some(sha256_hex(bytes).as_str())
            || f.get("bytes").and_then(Value::as_u64) != Some(bytes.len() as u64)
        {
            return Err(format!("manifest files[] disagrees for {p}"));
        }
    }
    if let Some(want) = manifest.get("bundleDigest").and_then(Value::as_str) {
        if sha256_hex(&checksums_bytes) != want {
            return Err("bundleDigest mismatch".into());
        }
    }
    Ok(BundleData {
        manifest,
        checksums,
        checksums_bytes,
        files,
    })
}

/// One stored record: the native part plus its `ext` sidecar entry.
#[derive(Clone)]
pub struct StoredRecord {
    pub native: Value,
    pub ext: Map<String, Value>,
}

impl StoredRecord {
    /// The full record as it appears on the wire (native + `ext`).
    pub fn merged(&self) -> Value {
        merge_ext(&self.native, &self.ext)
    }
    /// The record's canonical line, without framing.
    pub fn canonical_line(&self) -> String {
        canonicalize(&self.merged())
    }
}

/// The in-memory store.
#[derive(Default)]
pub struct Store {
    /// Live records by (kind, merge key).
    records: BTreeMap<(String, String), StoredRecord>,
    /// Rows displaced by bi-temporal supersession, retained.
    superseded: Vec<(String, StoredRecord)>,
    /// Foreign-kind lines, verbatim, in arrival order.
    foreign: BTreeMap<String, Vec<String>>,
    /// Tombstone records by tombstone `id`.
    tombstones: BTreeMap<String, StoredRecord>,
    /// Applied deletion targets: (kind, target identity). Covers
    /// direct targets and the artifacts their `derived` lists name.
    deleted: HashSet<(String, String)>,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of live records of a kind.
    pub fn count(&self, kind: &str) -> usize {
        self.records.keys().filter(|(k, _)| k == kind).count()
    }

    /// Find a live record by its §3.2 identity (id or identity hash).
    pub fn find_by_identity(&self, kind: &str, identity: &str) -> Option<&StoredRecord> {
        self.records
            .iter()
            .filter(|((k, _), _)| k == kind)
            .map(|(_, r)| r)
            .find(|r| record_identity(kind, &r.native) == identity)
    }

    /// The `ext` sidecar entry for a record, by identity.
    pub fn ext_of(&self, kind: &str, identity: &str) -> Option<&Map<String, Value>> {
        self.find_by_identity(kind, identity).map(|r| &r.ext)
    }

    /// Whether a record identity is barred by an applied tombstone.
    fn is_deleted(&self, kind: &str, identity: &str) -> bool {
        self.deleted.contains(&(kind.to_string(), identity.to_string()))
    }

    /// §4.1's parent rule: a record whose parent is tombstoned must
    /// not merge — a `chunk`'s resource, an `edge`'s endpoint
    /// entities, a `fact`'s episode, a link's endpoint records.
    fn parent_deleted(&self, kind: &str, native: &Value) -> bool {
        let parent = |pk: &str, field: &str| {
            native
                .get(field)
                .and_then(Value::as_str)
                .map(|id| self.is_deleted(pk, id))
                .unwrap_or(false)
        };
        match kind {
            "chunk" => parent("resource", "resourceID"),
            "edge" => parent("entity", "srcEntityID") || parent("entity", "dstEntityID"),
            "fact" => parent("episode", "episodeID"),
            "factLink" => parent("fact", "srcFactID") || parent("fact", "dstFactID"),
            "episodeLink" => {
                parent("episode", "srcEpisodeID") || parent("episode", "dstEpisodeID")
            }
            _ => false,
        }
    }

    /// Remove a live record by identity, if present.
    fn remove_by_identity(&mut self, kind: &str, identity: &str) {
        let found = self
            .records
            .iter()
            .filter(|((k, _), _)| k == kind)
            .find(|(_, r)| record_identity(kind, &r.native) == identity)
            .map(|((k, mk), _)| (k.clone(), mk.clone()));
        if let Some(map_key) = found {
            self.records.remove(&map_key);
        }
    }

    /// Apply one tombstone record (§5): retain the tombstone, bar
    /// and remove its target, and remove the artifacts its
    /// `derived` lists name. Idempotent — re-applying the same
    /// tombstone changes nothing.
    pub fn apply_tombstone(&mut self, record: &Value) {
        let (native, ext) = split_record("tombstone", record);
        let Some(tid) = record_id(&native) else {
            return;
        };
        let target_kind = native
            .get("targetKind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let target_id = native
            .get("targetID")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.tombstones
            .entry(tid)
            .or_insert(StoredRecord { native: native.clone(), ext });
        if !target_kind.is_empty() && !target_id.is_empty() {
            self.deleted.insert((target_kind.clone(), target_id.clone()));
            self.remove_by_identity(&target_kind, &target_id);
        }
        if let Some(derived) = native.get("derived") {
            for (field, kind) in [
                ("factIDs", "fact"),
                ("edgeIDs", "edge"),
                ("entityIDs", "entity"),
                ("chunkIDs", "chunk"),
            ] {
                if let Some(ids) = derived.get(field).and_then(Value::as_array) {
                    for id in ids.iter().filter_map(Value::as_str) {
                        self.deleted.insert((kind.to_string(), id.to_string()));
                        self.remove_by_identity(kind, id);
                    }
                }
            }
        }
    }
}

impl Store {
    /// Merge one native record (§4.1), honouring the `ext` split
    /// (§3.2) and the no-resurrection rules (§4.1, §5). Returns
    /// true when the record is live in the store afterwards.
    pub fn merge_record(&mut self, kind: &str, record: &Value) -> bool {
        let (native, ext) = split_record(kind, record);
        let identity = record_identity(kind, &native);
        if self.is_deleted(kind, &identity) || self.parent_deleted(kind, &native) {
            return false;
        }
        let key = (kind.to_string(), merge_key(kind, &native));
        let incoming = StoredRecord { native, ext };
        match self.records.get(&key) {
            None => {
                self.records.insert(key, incoming);
                true
            }
            Some(existing) => {
                if existing.canonical_line() == incoming.canonical_line() {
                    return true; // equal content: a no-op (§4.1)
                }
                if kind == "edge" || kind == "fact" {
                    // Supersession, not overwrite (§4.1): retain the
                    // displaced row, marked from the incoming row.
                    let mut displaced = existing.clone();
                    let new_id = record_id(&incoming.native);
                    let old_id = record_id(&displaced.native);
                    if let Value::Object(ref mut m) = displaced.native {
                        if !m.contains_key("tValidTo") {
                            if let Some(f) = incoming.native.get("tValidFrom").cloned() {
                                m.insert("tValidTo".into(), f);
                            }
                        }
                        if new_id.is_some() && new_id != old_id && !m.contains_key("supersededBy")
                        {
                            m.insert("supersededBy".into(), Value::String(new_id.unwrap()));
                        }
                    }
                    self.superseded.push((kind.to_string(), displaced));
                }
                self.records.insert(key, incoming);
                true
            }
        }
    }

    /// Import a verified bundle in the §4 order: tombstones first,
    /// then items merged by key; foreign kinds stored verbatim.
    pub fn import_bundle(&mut self, bundle: &BundleData) {
        if let Some(bytes) = bundle.files.get("audit/tombstones.jsonl") {
            for line in stream_lines(bytes) {
                let value: Value =
                    serde_json::from_str(line).expect("tombstone line parses");
                self.apply_tombstone(&value);
            }
        }
        for (path, _) in &bundle.checksums {
            if path == "audit/tombstones.jsonl" {
                continue;
            }
            let Some(bytes) = bundle.files.get(path) else {
                continue;
            };
            let stem = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if native_fields(&stem).is_some() && stem != "tombstone" {
                for line in stream_lines(bytes) {
                    let value: Value =
                        serde_json::from_str(line).expect("record line parses");
                    self.merge_record(&stem, &value);
                }
            } else {
                // Foreign kind: verbatim passthrough (§1.2, §10).
                let entry = self.foreign.entry(stem).or_default();
                for line in stream_lines(bytes) {
                    if !entry.iter().any(|l| l == line) {
                        entry.push(line.to_string());
                    }
                }
            }
        }
    }

    /// Export the store as bundle files: every data file's exact
    /// bytes by path, plus the recomputed `CHECKSUMS`.
    pub fn export_bundle(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut by_kind: BTreeMap<String, Vec<&StoredRecord>> = BTreeMap::new();
        for ((kind, _), rec) in &self.records {
            by_kind.entry(kind.clone()).or_default().push(rec);
        }
        for (kind, _) in &self.superseded {
            by_kind.entry(kind.clone()).or_default();
        }
        for (kind, records) in &by_kind {
            let mut rows: Vec<(String, String)> = records
                .iter()
                .map(|r| (merge_key(kind, &r.native), r.canonical_line()))
                .collect();
            let mut shadow: Vec<(String, String)> = self
                .superseded
                .iter()
                .filter(|(k, _)| k == kind)
                .map(|(_, r)| (merge_key(kind, &r.native), r.canonical_line()))
                .collect();
            rows.sort();
            shadow.sort();
            rows.extend(shadow);
            if rows.is_empty() {
                continue;
            }
            let prefix = if kind == "log" { "audit" } else { "items" };
            let mut text = String::new();
            for (_, line) in rows {
                text.push_str(&line);
                text.push('\n');
            }
            out.insert(format!("{prefix}/{kind}.jsonl"), text.into_bytes());
        }
        if !self.tombstones.is_empty() {
            let mut text = String::new();
            for (_, rec) in &self.tombstones {
                text.push_str(&rec.canonical_line());
                text.push('\n');
            }
            out.insert("audit/tombstones.jsonl".into(), text.into_bytes());
        }
        for (kind, lines) in &self.foreign {
            if lines.is_empty() {
                continue;
            }
            let mut text = String::new();
            for line in lines {
                text.push_str(line);
                text.push('\n');
            }
            out.insert(format!("items/{kind}.jsonl"), text.into_bytes());
        }
        let mut sums = String::new();
        for (path, bytes) in &out {
            sums.push_str(&format!("{}  {}\n", sha256_hex(bytes), path));
        }
        out.insert("CHECKSUMS".into(), sums.into_bytes());
        out
    }

    /// The manifest fields that are pure functions of the exported
    /// streams, for agreement checks against a source manifest:
    /// `counts`, `files`, `bundleDigest`, and — where episodes or
    /// contexts are present — `coverage` and `scopes` (§3.1).
    pub fn derived_manifest_fields(
        &self,
        exported: &BTreeMap<String, Vec<u8>>,
    ) -> BTreeMap<String, Value> {
        let mut out = BTreeMap::new();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut files: Vec<Value> = Vec::new();
        for (path, bytes) in exported {
            if path == "CHECKSUMS" {
                continue;
            }
            let stem = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let kind_key = if stem == "tombstones" {
                "tombstone".to_string()
            } else {
                stem
            };
            let n = stream_lines(bytes).len();
            *counts.entry(kind_key).or_default() += n;
            files.push(serde_json::json!({
                "bytes": bytes.len(),
                "path": path,
                "sha256": sha256_hex(bytes),
            }));
        }
        let counts_obj: Map<String, Value> = counts
            .into_iter()
            .map(|(k, v)| (k, Value::from(v)))
            .collect();
        out.insert("counts".into(), Value::Object(counts_obj));
        out.insert("files".into(), Value::Array(files));
        if let Some(sums) = exported.get("CHECKSUMS") {
            out.insert(
                "bundleDigest".into(),
                Value::String(sha256_hex(sums)),
            );
        }
        // coverage + scopes from live records (§3.1).
        let mut from: Option<String> = None;
        let mut to: Option<String> = None;
        let mut scopes: BTreeSet<String> = BTreeSet::new();
        for ((kind, _), rec) in &self.records {
            if kind == "episode" {
                if let Some(t) = rec.native.get("eventTime").and_then(Value::as_str) {
                    if from.as_deref().map(|f| t < f).unwrap_or(true) {
                        from = Some(t.to_string());
                    }
                    if to.as_deref().map(|x| t > x).unwrap_or(true) {
                        to = Some(t.to_string());
                    }
                }
                if let Some(c) = rec.native.get("contextID").and_then(Value::as_str) {
                    scopes.insert(c.to_string());
                }
            }
            if kind == "context" {
                if let Some(id) = record_id(&rec.native) {
                    scopes.insert(id);
                }
            }
        }
        if let (Some(f), Some(t)) = (from, to) {
            out.insert(
                "coverage".into(),
                serde_json::json!({"from": f, "to": t}),
            );
        }
        if !scopes.is_empty() {
            out.insert(
                "scopes".into(),
                Value::Array(scopes.into_iter().map(Value::String).collect()),
            );
        }
        out
    }
}

/// The lines of a JSONL stream's bytes, without framing.
pub fn stream_lines(bytes: &[u8]) -> Vec<&str> {
    let text = std::str::from_utf8(bytes).expect("stream is UTF-8");
    text.trim_end_matches('\n')
        .split('\n')
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn split_puts_unknown_keys_in_ext() {
        let rec = json!({"id": "ent_1", "type": "person", "x-crm": {"tier": "gold"}});
        let (native, ext) = split_record("entity", &rec);
        assert!(native.get("x-crm").is_none());
        assert_eq!(ext.get("x-crm"), Some(&json!({"tier": "gold"})));
        assert_eq!(merge_ext(&native, &ext), rec);
    }

    #[test]
    fn idless_identity_is_native_line_hash() {
        let rec = json!({"key": "theme", "value": "dark", "x-updated": "2026-01-01"});
        let (native, _) = split_record("preference", &rec);
        let id = record_identity("preference", &native);
        assert_eq!(id.len(), 64);
        assert_eq!(id, sha256_hex(canonicalize(&native).as_bytes()));
    }

    #[test]
    fn merge_keys_follow_4_1() {
        let fl = json!({"srcFactID": "f1", "dstFactID": "f2", "linkType": "refines", "createdAt": "2026-01-01T00:00:00Z"});
        assert_eq!(merge_key("factLink", &fl), "f1\u{1}f2\u{1}refines");
        let cat = json!({"name": "work", "description": "Work life"});
        assert_eq!(merge_key("category", &cat), "work");
    }
}
