# portable-memory-rs

An independent Rust implementation of the Portable Memory format,
written clean-room from the specification text, schemas and published
conformance data of the Portable Memory proposal (MacPaw Research,
"Memory Belongs to the User"). The reference SDK sources were never
read.

## What it does today

Slice 1 (2026-12-20):

- Canonical JSON per spec §1.1: recursive key sorting by Unicode code
  point, RFC 8259 escaping, ECMAScript number-to-string layout with
  integer lexemes preserved exactly (integers beyond 2^53, through
  Int64.max and UInt64.max, survive a bigint-aware parse).
- Bundle integrity: CHECKSUMS shape/sort/hash verification, manifest
  `files[]` agreement, `bundleDigest` recomputation, manifest
  canonical byte-identity, per-line canonical round-trip of every
  native record stream.
- Ed25519 signature verification (§1.3): the signed fixture verifies
  under the published test key; a one-byte tamper is refused.

Slice 2 (2026-12-22) adds the store level:

- Import and export of whole bundles (the §11 L1 shape): verify
  first, tombstones applied before additions (§4), merge by key
  (§4.1) — importing each published fixture bundle and re-exporting
  it reproduces every record stream and the CHECKSUMS file
  byte-for-byte, and re-import converges.
- The §3.2 `ext` split/merge on every kind: foreign fields are held
  in a sidecar keyed by record identity (the record `id`, or the
  SHA-256 of the canonical native line for the id-less kinds) and
  merged back on export — proven on every kind the 1.2 fixture
  bundle carries foreign fields on.
- Deletion propagation (§5): a stale bundle re-imported after a
  deletion never resurrects a deleted record — proven per kind,
  with the parent rule, `derived`-list removal, and redact.
- The memory-transfer text adapter: the published transfer fixture
  (`sample-export.txt`) parses to its expected episode stream
  byte-for-byte.

Not claimed: L2. The two-writer merge with provenance preserved is
not exercised by any published fixture and is not proven here; the
store also emits no `audit/log.jsonl` (a host-side governance
artifact, §6).

## Proof

Against the proposal's published conformance data at commit
`3ab2b418b5dedb5b00f21fac598df7b2a01f5788`:

- Slice 1 (run 2026-12-20): 26/26 canonical-JSON golden vectors
  matched (canonical bytes and SHA-256); 5/5 fixture bundles fully
  green — 112 harness checks passed, 0 failed; signed fixture
  verified, tamper refused.
- Slice 2 (run 2026-12-22): 76 harness checks passed, 0 failed —
  round-trip byte-identity for all 5 bundles, the `ext` census,
  the tombstone probes, and transfer-adapter parity. The slice-1
  harness output is unchanged (no regression); 12/12 unit tests
  pass.

Full records: `SLICE-1.md`, `SLICE-2.md`. Raw harness output:
`slice-1-harness-2026-12-20.txt`, `slice-2-harness-2026-12-22.txt`.

## Run it

The harnesses read the proposal's conformance tree (specification,
vectors, fixture bundles) from a checkout of MacPaw/portable-memory
at the pinned commit; see `src/main.rs` and `src/bin/slice2.rs` for
the expected layout (a `conformance/` directory, or a path passed
as the first argument).

MIT. 1OF1 Research.
