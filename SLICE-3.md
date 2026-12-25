# Portable Memory — clean-room Rust build, slice 3 (the deeper claim)

Build record, 2026-12-25. Continues SLICE-2.md (2026-12-22).
Same discipline: specification text, published schemas, and
published conformance data only; the lane's own fixtures for
the shape no published fixture exercises.

## A changed read, with its cause

SLICE-2.md closed by naming L2 as "the level's two-writer
merge with provenance preserved" and not claiming it. Read
firsthand today, the spec's own level table (§8) and the
project's IMPLEMENTATIONS.md header both name **L2 as
deletion propagation**: honor tombstones across all derived
artifacts; pass the §5 probe. The table governs the claim's
wording. Both shapes are now proven anyway — the §5 probe
(slice 2) and the two-writer merge (this slice) — so the
claim below rests on the two together.

## What slice 3 proves

`src/bin/slice3.rs` (raw output
`slice-3-harness-2026-12-25.txt`): **10 checks, all green**,
run the same day the slice-2 harness was re-run fresh on
the current tree (76/76, no regression).

Two writers diverge from the same published base (the 1.2
sample bundle):

- Writer A imports the base, applies a delete tombstone for
  a real base episode, and exports.
- Writer B imports the base, adds one new episode (a real
  base record under a new identity), and exports — its
  export still carries the deleted episode.
- The divergence itself is checked first: A's export lacks
  the episode; B's carries it and the addition.

Two fresh stores then merge the exports in opposite orders:

- the deleted episode never lands in either order (lookup);
- writer B's addition survives in both;
- the tombstone travels in both merged exports;
- **both orders converge to the same export, byte for
  byte**;
- a further stale re-import after convergence changes
  nothing;
- per-kind counts in the converged store match the base
  (one episode out, one episode in).

## The claim this proof supports

**L2** (§8: deletion propagation) — with the §5 probe of
slice 2 (tombstone-first inside one bundle, no resurrection
on stale re-import for every kind the 1.2 bundle carries,
the parent rule, the `derived`-list removal, redact purging
content while the tombstone is retained) and this slice's
two-writer convergence behind it.

The limit, named as before: this store keeps no derived
artifacts of its own — no full-text index, no embeddings,
no replicas — so the probe is proven at every route this
host supports (lookup, merge, export), which is the
probe's own wording. `derived.embeddingCacheKeys` names
host-side caches this store does not hold. L3 (governance,
the audit log, signed tombstones) is not claimed.

## Files

- `src/bin/slice3.rs` — the two-writer harness (10 checks).
- `slice-3-harness-2026-12-25.txt` — raw harness output.
- The store itself is unchanged from slice 2; the proof
  found no fault in it.
