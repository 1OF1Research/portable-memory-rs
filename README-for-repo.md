# portable-memory-rs

An independent Rust implementation of the Portable Memory format,
written clean-room from the specification text, schemas and published
conformance data of the Portable Memory proposal (MacPaw Research,
"Memory Belongs to the User"). The reference SDK sources were never
read.

## What it does today (slice 1)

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

Not implemented yet: store-level import/merge (§3.2 `ext` split/merge,
§4.1 merge-by-key and supersession) and deletion propagation (§5
tombstone-first rule). No L1 or L2 conformance is claimed.

## Proof

Against the proposal's published conformance data at commit
`3ab2b418b5dedb5b00f21fac598df7b2a01f5788` (run 2026-12-20):

- 26/26 canonical-JSON golden vectors matched (canonical bytes and
  SHA-256).
- 5/5 fixture bundles fully green — 112 harness checks passed,
  0 failed.
- Signed fixture: verified; tamper refused; 6/6 unit tests pass.

Full record: `SLICE-1.md`. Raw harness output:
`slice-1-harness-2026-12-20.txt`.

## Run it

The harness reads the proposal's conformance tree (specification,
vectors, fixture bundles) from a sibling checkout of
MacPaw/portable-memory at the pinned commit; see `src/main.rs` for
the expected layout.

MIT. 1OF1 Research.
