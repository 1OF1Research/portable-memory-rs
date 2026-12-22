# Portable Memory — slice 1 record, 2026-12-20

Clean-room Rust implementation, slice 1: Canonical JSON core, bundle
integrity, and Ed25519 signature verification, proven against the
proposal's own published conformance data. Local only; nothing was
published, posted, or sent.

## Pins (all read firsthand 2026-12-20)

- Paper: "Memory Belongs to the User: Portable Memory, an Open Standard
  Proposal for Cross-Vendor AI Memory" — Kryvoblotskyi, Stulova,
  Hamolia, MacPaw Research; preprint for community review, July 2026;
  published 2026-07-06. https://research.macpaw.com/publications/portable-memory
  The paper states the proposal is "not yet — independently implemented,
  neutrally governed, widely adopted" and closes with the invitation to
  "implement it, adopt it, challenge it, and help govern it."
- Repository: https://github.com/MacPaw/portable-memory (Python
  reference SDK, MIT), pinned at commit
  `3ab2b418b5dedb5b00f21fac598df7b2a01f5788` (HEAD as read today;
  tree SHA from the GitHub API read of the same commit).
- Specification: `Spec/portable-memory-spec.md`, Specification v1.2
  (format `1.2.0`), read whole before any code was written.
- Clean-room discipline: the specification text, schemas, conformance
  documents, vectors, and fixture data were read and used. The
  reference SDK sources (`portable_memory/`, `tests/`, and the
  `generate*.py` scripts) were never fetched or read; the fetch
  excluded every `.py` file.

## Census of the fetched material (data only, at the pinned commit)

69 files fetched (specification, 4 RFCs, 18 schemas, conformance
documents, vectors, fixture bundles). The golden suite is exactly
**26 canonical-JSON vectors** in `conformance/vectors/canonical-json.json`
(input → canonical bytes → sha256), as the dream-list ground stated.
The shared fixture is the bundle set: `fixtures/sample.mem` (format
1.0), `fixtures/sample-1.1.mem`, `fixtures/sample-1.2.mem`,
`fixtures/minimal-1.2.mem`, plus `vectors/signed.mem` with its test
keypair. Also present, recorded and scoped below:
`vectors/manifest-diagnostics.json` (11 cases), the `transfer/`
adapter fixture, and the `omp/` interchange fixture.

Key files (bytes, SHA-256):

| file | bytes | sha256 |
| --- | --- | --- |
| spec/portable-memory-spec.md | 35990 | b880749be89c3cd016a16dc0f697c7a12d2e54a8518ce1087baf0f3b65d61848 |
| spec/rfcs/0001-scopes-and-visibility.md | 10369 | f4d988b07be46d46bb022cbfc232231a4affa3aaaa8d67ed265169ff31cf60fe |
| spec/rfcs/0002-ext-for-all-kinds.md | 7416 | 0bcdd3e5a8e4de205f0277cff71e2f8f4a8939852fb270b3242d262bbae07d52 |
| spec/rfcs/0003-provenance-typing.md | 10985 | ab2547912069aebc62fc9a11c8403da6be5d2844106377a3c40fed7e2de75015 |
| spec/rfcs/0004-digest-addressed-tombstones.md | 19388 | 8d15df91dff0aa562fbd3a8cae98d533d1c25d1b68e7a2419b7859cf2e6f2bdd |
| conformance/README.md | 6292 | adc00005e4a8a80b3405bd55e122e462becac5e965845d615e9c982e2be53d69 |
| conformance/vectors/README.md | 3899 | 6fc9fed92655e0dc69edd3c91de7a2edfa8f961d82a985acb6a09a9ede4af059 |
| conformance/vectors/canonical-json.json | 6837 | e4b5d2ae6fcead1678c3994010c5019a57b5e560084c9ab04ceb2bf7952757d5 |
| conformance/vectors/manifest-diagnostics.json | 6702 | 436b2fe3a1e51e5b54d7b48d1798f495febfd44230bac125488865d63933870a |
| conformance/vectors/signing-test-key.json | 297 | 486414b62fee3f695ad04f30c1a619a05ac318d492a55a5992633b455b1df23a |
| conformance/vectors/signed.mem/manifest.json | 602 | 4105b9c0f4520d56e634cd9fcc627a1937176241e2ca5b8353e505540de90988 |
| conformance/vectors/signed.mem/manifest.sig | 202 | a06f634be512dd0f03b9ba7b5702a941d669f392bdc93cdb9713ef211c78c3a1 |
| conformance/vectors/signed.mem/CHECKSUMS | 171 | f0b9de853957db3c363a28b68c02dc188ef4e42153a752079560a0e0f83d703d |
| conformance/vectors/signed.mem/items/episode.jsonl | 851 | 83965f8c65e582b8bd6372f92b42c82e67c0ba52eb6b49ada7e8ca7234f048b9 |
| conformance/vectors/signed.mem/items/entity.jsonl | 137 | 02fa4aeb215972e2fdc342786c701242f7f964332224623b3f328c7f077c9668 |
| conformance/fixtures/sample.mem/manifest.json | 983 | 7fca0b2599c74925ee669bbe6b5d9b62e3ab752b3b17484b320bd6525c466bae |
| conformance/fixtures/sample.mem/CHECKSUMS | 433 | 77b01d5139f3986aee4fb34b54132a3e161c5516601d1231d4103bf94e307674 |
| conformance/fixtures/sample-1.1.mem/manifest.json | 896 | 66434f069e0650a60a341cf1c5a15591709ee2e0360a038088ddd0cfd5277cc3 |
| conformance/fixtures/sample-1.1.mem/CHECKSUMS | 172 | d9b8b8899dec2e16182a36cd377fe786cddae4b4e12b16c537b218c64340a6fd |
| conformance/fixtures/sample-1.2.mem/manifest.json | 1831 | 61307bd94b9c5f1a3a358ff495223518d42817bc74665189c34a9d0ae629f7c7 |
| conformance/fixtures/sample-1.2.mem/CHECKSUMS | 776 | aa8d8be6dd542591f8126c89b624be7dc1ee1890f3c7aff68996224fb2bdefb0 |
| conformance/fixtures/minimal-1.2.mem/manifest.json | 845 | e19000b98bc1e47ee583a81500dd234e2fbc790b2cc818fb32376b5ec6660a4c |
| conformance/fixtures/minimal-1.2.mem/CHECKSUMS | 266 | e1aa66c4cf62f3816d91dbe65d98870ba07e8257461c3255e68d8005e37bb6bc |
| conformance/fixtures/transfer/expected-episode.jsonl | 6993 | 15ddeb6f36947dcf3d83ee234768dd7126a725258f6fb59e1d268960a84341fa |
| conformance/fixtures/transfer/sample-export.txt | 1012 | ef08f101762ef906d0fc3320b1eb56cd27b7c10d4a5a2cf021ac1a4aebd10dc7 |
| conformance/fixtures/omp/sample-1.2/memories.jsonl | 25906 | e7b4ef3d2c5c748a55d381dd0858d0302ee77ee85fb2aa0654d931490c88ab93 |
| IMPLEMENTATIONS.md | 4272 | 2e54465da8e694315fefd2052cb38b841f6dd3bc85d5ac85d4b2f0286a35b357 |

The remaining fetched files (per-kind JSONL streams inside the
bundles, the 18 schemas, the minimal and transfer READMEs) are hashed
in the harness-era census kept with this record's working notes; every
bundle file's hash is independently re-verified on every harness run
through the bundles' own CHECKSUMS and manifest `files[]` entries.

## What was built

`~/workspace/hf-601/tools/portable-memory/` — a Rust crate
(`portable-memory`, edition 2021, MIT):

- `src/lib.rs` — Canonical JSON per spec §1.1: recursive key sorting
  ascending by Unicode code point (UTF-8 byte order, which is
  code-point order); RFC 8259 escaping with `/` never escaped,
  non-ASCII raw UTF-8, short escapes plus lowercase `\u00xx` for the
  remaining control characters; numbers by the ECMAScript
  Number-to-string rule for doubles (shortest round-trip digits,
  re-laid out by the ECMAScript digit/exponent rules), with integer
  lexemes passed through exactly, so integers beyond 2^53 — through
  Int64.max and UInt64.max — survive a bigint-aware parse
  (serde_json `arbitrary_precision`). Plus a SHA-256 helper (sha2).
- `src/main.rs` — the conformance harness: golden vectors; per-bundle
  CHECKSUMS shape/sort/hash verification, manifest `files[]`
  agreement, `bundleDigest` recomputation, manifest canonical
  byte-identity, per-line canonical round-trip of every native
  record stream (foreign kinds framing-checked only, per §1.2
  verbatim passthrough), manifest counts vs actual lines; and the
  signed-fixture suite (verify, one-byte tamper, sign + verify)
  through ed25519-dalek 2.2.0. Maintained crates only; no
  hand-rolled cryptography.
- 6 unit tests in the library, all passing.

## Results (raw output: `slice-1-harness-2026-12-20.txt`, exit 0)

- **Golden vectors: 26/26 matched** — canonical bytes and SHA-256
  both, every case: whole-valued floats, negative zero, shortest
  fractions (0.7, 0.92, 0.30000000000000004), 8×10^15 as digits,
  2^53, 2^53+1, Int64.max, UInt64.max, key sorting (recursive,
  code-point order across digits/upper/lower), raw non-ASCII,
  slash unescaped, escape forms, array order preserved.
- **Fixture bundles: 5/5 fully green** — 112 harness checks passed,
  0 failed in total. Every bundle's CHECKSUMS verified against the
  file bytes, every manifest `files[]` entry agreed, both
  `bundleDigest` values (1.1 and 1.2 bundles) recomputed exactly,
  every manifest itself canonical bytes, every native record line
  in every stream re-canonicalized to its exact published bytes
  (including the 1.2 bundle's foreign-field-carrying records and
  typed-provenance records), both foreign-kind files
  (vendorThing, example.note) framing-clean, and every manifest
  count matched its stream's line count.
- **Signed fixture: all checks passed** — the token parses as
  `ed25519:<pubHex>:<sigHex>` under the published test key;
  `manifest.sig` verifies over the exact `manifest.json` bytes;
  one flipped byte fails verification; the published seed derives
  the published public key; a signature we produce verifies. Note:
  our deterministic signature also byte-matched the published
  signature — recorded as information only; the spec requires
  verify-interoperability, not byte equality.
- Unit tests: 6/6 pass.

## Named sensitivities

- Number formatting rests on Rust's shortest-round-trip digit
  generation re-laid out by the ECMAScript rules. The vectors pin
  the tested domain; integral magnitudes ≥ 1e16 and values in
  exponent layout range are the specification's own stated
  non-guaranteed domain (§1.1) — the formatter implements the
  ECMAScript layout there (unit-tested for 1e21 and 1e-7), but no
  published vector proves it in that range.
- Key sorting follows the spec text (Unicode code point). The
  vectors README names non-BMP keys as a known cross-implementation
  residual (UTF-16 code-unit vs code-point ordering in the
  reference SDKs); native record keys are all ASCII, so this can
  only bite exotic foreign `ext` keys.
- Foreign-kind streams are framing-checked only, by design (§1.2):
  their bytes are never re-canonicalized, so a malformed foreign
  line would pass this slice unnoticed — the same posture the
  format itself takes.
- Manifest counts were asserted only where a manifest states them;
  streams a manifest does not count were counted by the harness
  but asserted against nothing.
- Byte round-trips do not exercise store behavior: the §3.2 `ext`
  sidecar split/merge, §4.1 merge-by-key and supersession, and the
  §5 tombstone-first no-resurrection rule are unproven until
  slice 2. No L1 or L2 claim is made by this slice; the slice
  proves the L0-facing byte core (canonical serialization and
  integrity) plus §1.3 verification.

## Not run, with reasons

- `manifest-diagnostics.json` (11 cases): these pin the reference
  validators' issue wording, which the vectors README explicitly
  leaves free to other implementations ("the cases are still a
  list of what a validator should catch"). They become checkable
  if and when a validator is built; scoped to a later slice.
- `transfer/` adapter fixture and `omp/` interchange fixture:
  adapter parity work, named in slice 2.

## Next slice (slice 2)

Store-level behavior against the same fixtures: import each bundle
into an in-memory store and re-export, byte-identical streams and
CHECKSUMS out the other side (the L1 shape), including the §3.2
`ext` split/merge on every kind proven by the 1.2 bundle; the §5
bundle-level probe — tombstones applied before additions, a stale
bundle re-import never resurrecting a deleted record of any kind;
then the transfer adapter fixture (sample-export.txt →
expected-episode.jsonl byte parity). Finish check stays with the
row: 2027-01-15.
