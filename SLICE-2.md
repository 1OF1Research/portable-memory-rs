# Portable Memory — clean-room Rust build, slice 2 (store level)

Build record, 2026-12-22. Continues SLICE-1.md (2026-12-20). Same
discipline: written from the specification text, the published
JSON Schemas, and the published conformance data only. The
reference SDK sources (`portable_memory/`, `tests/`) and the
generator scripts were never read or fetched.

## Pins (unchanged from slice 1)

- Repository: github.com/MacPaw/portable-memory
- Commit: `3ab2b418b5dedb5b00f21fac598df7b2a01f5788` (local clone HEAD)
- Spec version: format 1.2.0 (spec text "v1.2")
- Conformance tree: `conformance/` inside this folder.

## What slice 2 adds

A store (`src/store.rs`) and the memory-transfer text adapter
(`src/adapter.rs`), proven by a second harness (`src/bin/slice2.rs`,
raw output `slice-2-harness-2026-12-22.txt`):

1. **Import → export round-trip (the §11 L1 shape).** Each of the
   five published bundles is verified (§4 step 1: CHECKSUMS shape,
   sort and hashes; manifest `files[]` agreement; `bundleDigest`
   recomputation), imported in the §4 order, and re-exported.
   Every record stream and the CHECKSUMS file come out
   byte-identical for all five bundles, the derivable manifest
   fields (`counts`, `files`, `bundleDigest`, and `coverage` /
   `scopes` where the source manifest carries them) agree, and a
   second import of the same bundle converges to the same export.
2. **The §3.2 `ext` split/merge on every kind.** On import each
   native record is split into the fields its kind's published
   schema declares and the foreign remainder, held in a sidecar
   keyed by record identity — the record `id`, or, for the
   id-less kinds (`factLink`, `episodeLink`, `preference`,
   `category`), the lowercase-hex SHA-256 of the canonical native
   line. On export the remainder is merged back before
   canonicalization. The census names every foreign-field carrier
   the 1.2 bundle is published to prove (RFC-0002 §3.4): episode
   `x-vendor`, entity `x-crm`, edge `x-weight`, fact `x-rank` and
   `x-source`, context `visibility`, category `x-color`,
   episodeLink `x-origin`, factLink `x-note`, preference
   `x-updated` — plus the 1.0 bundle's episode `vendorScore` and
   the signed fixture's `vendorId` at UInt64.max, held exactly.
   Unknown kinds (`vendorThing`, `example.note`) pass through
   verbatim (§1.2, §10).
3. **The §5 tombstone probe.** Tombstones apply before additions
   (§4 step 2), and a stale bundle re-imported after a deletion
   never resurrects a deleted record: proven per kind for all
   nine kinds the 1.2 bundle carries (five by `id`, four by their
   §3.2 identity), plus the §4.1 parent rule (an edge whose
   endpoint entity is tombstoned never merges), the same-bundle
   ordering (a tombstone shipped inside the bundle beats its
   stale row), delete-then-stale-reimport, `derived`-list removal
   with return barred, and redact (content purged from every
   export route, tombstone retained, no resurrection).
4. **Transfer adapter parity.** `sample-export.txt`, parsed with
   source `chatgpt` at the fixture's pinned instant
   (1700000000 = 2023-11-14T22:13:20Z) and passed through the
   store, reproduces `expected-episode.jsonl` byte-for-byte:
   11 episodes, the repeated entry collapsed by its derived id.

Merge (§4.1): records merge by `id`; the id-less kinds by their
natural keys (`factLink` / `episodeLink` triples, `category` by
`name`, `preference` by `key`). Equal content is a no-op. Export
order is by merge key — the order every published fixture stream
already carries. Native streams, tombstones (by id) and
CHECKSUMS are all recomputed deterministically.

## Results (2026-12-22, this machine)

- Slice-2 harness: **76 passed, 0 failed** — part 1 round-trip
  37 checks, part 1b `ext` census 12, part 2 tombstone probes 14,
  part 3 adapter parity 13.
- Unit tests: **12 passed, 0 failed** (6 from slice 1, 6 new).
- Slice-1 regression: the slice-1 harness output is
  byte-identical to the recorded `slice-1-harness-2026-12-20.txt`
  (112 checks, exit 0). No regression.

## Named readings (where the texts do not pin the mechanics)

- A tombstone for an id-less kind names the §3.2 record identity
  (SHA-256 of the canonical native line) as `targetID`. No
  published fixture tombstones an id-less record; the probes
  exercise this reading and it holds.
- Same-key conflict: for the bi-temporal kinds (`edge`, `fact`)
  the displaced row is retained and marked (`tValidTo` from the
  incoming `tValidFrom`, `supersededBy` where the ids differ);
  other kinds replace (record-level last-writer-wins). No
  published fixture exercises a conflict; `mergedFrom` provenance
  union on conflict is not implemented, and no claim rests on it.
- Redact: the target's content is removed and the tombstone
  retained as the provable skeleton (§5). This store keeps no
  derived artifacts (no FTS index, embeddings, or replicas), so
  the §5 probe is proven at the store's own routes — lookup,
  merge, export. `derived.embeddingCacheKeys` names host-side
  caches this store does not hold.
- The store does not emit an `audit/log.jsonl`: the log is a
  host-side governance artifact (§6, L3), and no published
  fixture carries one.

## The claim this proof supports

**L1** (§11: import + export a bundle; `ext` preserved per
§3.2 / RFC-0002) — with the §5 no-resurrection probe and the
transfer-adapter fixture parity named as additional proven
behaviour. **L2 is not claimed**: the level's two-writer merge
with provenance preserved is not exercised by any published
fixture and is not proven here.

## Files

- `src/store.rs` — bundle load/verify, the store, import in the
  §4 order, merge (§4.1), tombstones (§5), deterministic export,
  derivable manifest fields.
- `src/adapter.rs` — the transfer text adapter and its rules.
- `src/bin/slice2.rs` — the slice-2 harness (76 named checks).
- `src/lib.rs` — slice-1 core, unchanged behaviour; gains the two
  module declarations.
- `slice-2-harness-2026-12-22.txt` — raw harness output.
