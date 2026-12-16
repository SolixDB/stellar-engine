# Archive format (v1, draft)

Every Stellar ledger from genesis to the live tip, repacked from the SDF data lake into one big file per ~day, so a reader can jump to any ledger or stream any range with HTTP range requests. The same file tree works on local disk, Backblaze B2 (behind a Cloudflare Worker), S3 or any HTTP mirror; a mirror is a plain copy.

Status: v1 draft, agreed 2026-12-16; not built yet. What has been tested and what is still open: [Verification](#verification).

## At a glance

**What:** every Stellar pubnet ledger (genesis → now), copied from the SDF data lake into one big file per ~day, with indexes to find any ledger, transaction or account history in one small read. Plain files over HTTP: no database, no servers.

```
pubnet/v1/
├── manifest.json                         what exists now (the only file that changes; cached 60 s)
├── chunks/{id}.lcm .idx .hdr .json       16,000 ledgers per chunk (~22 h, ~2.9 GB), never change
├── tail/{first}-{last}.lcm .idx .hdr     newest ledgers, one file per hour, until the chunk is sealed
├── txidx/{base|recent|tail}/g{n}/…       transaction hash → ledger
└── acctidx/{base|recent|tail}/g{n}/…     account → ledgers
```

**Reading**

- **A ledger:** chunk = ledger / 16000 → its entry in `.idx` → one range read of `.lcm`.
- **A range:** one streamed request per chunk, split across threads (Jetstreamer's approach), instead of one request per ledger as with the lake.
- **A transaction:** look up its hash in the three index levels at once → candidate ledger → decode it and confirm the full hash.
- **An account's history:** same index format, read backwards from "before ledger X", newest first, 50 per page.

**Updating** (one command, `stellar-engine pack`, run only by GitHub Actions)

- **Hourly:** new ledgers → one tail file; rebuild the `tail` index level.
- **When a chunk fills (~daily):** repack it from the lake, check every ledger's hash chain, merge its entries into `recent`.
- **Monthly:** merge `recent` into `base`. **Weekly:** read chunks back through the public URL and re-check them.
- The manifest is always written last, so readers never see half-written data.

**Storage and cost**

- Private Backblaze B2 bucket; the only door is a Cloudflare Worker at `archive.solixdb.com` (its own repo, `archive-gateway`). Big `.lcm` files stream through; small files cache for a year.
- **First pack** (Protocol 25 → now, ~5.1M ledgers): ~1.04 TB with indexes, **~$12/month**.
- **Full history** (~66M ledgers): ~5.6 TB of ledgers + ~0.4 TB of indexes ≈ 6 TB, **~$47/month**.

**Status:** 14 claims tested on real data on 2026-12-16 (formats, hash chain, history-archive match, both indexes, Horizon match, sizes across all of history); 14 still open, each with a test day and a fallback (one is a decision: where the API runs). See [Verification](#verification). The rest of this document is the byte-level reference.

## Scope

- **Network:** pubnet only. The network is still the top folder and is stored in every index header, so another network would be the same tree in its own folder.
- **History:** ledger 2 to now (the lake has no ledger 1; it's genesis, and 0 doesn't exist). That's ~4,127 chunks today (ledger 66,027,455), +~395 per year (6.3M ledgers/year at 5 s).
- **Size (measured, 14 samples every 5M ledgers, ledger 2 to 66,027,455):** ~5.6 TB of ledgers, ~11.8B tx index keys (~141 GB), ~19.4B account index entries (~233 GB); ~6 TB in all. Protocol 25 to now alone: ~0.97 TB. Busiest era: 2021–2024 (up to ~205 KB and ~730 account entries per ledger).
- **Build order:** the first pack covers Protocol 25 onward. Its first ledger, 60889907, is in chunk 3805, which is packed whole (from 60880000) like every other chunk. Older chunks are backfilled later into the same tree; nothing in the format depends on where packing started.

## Chunks

A chunk holds 16,000 consecutive ledger numbers.

```
chunk id     = ledger / 16000
first ledger = id * 16000
entry        = ledger - first ledger      (0..15999)
```

- Finding the file for a ledger is arithmetic, with no lookup, at any history length.
- 16,000 = 250 × 64, so **every chunk ends on a history-archive checkpoint ledger** (Stellar checkpoints every 64 ledgers). A chunk's last ledger hash can be checked against the validator-signed history archives.
- 16,000 divides the lake's 64,000-ledger partitions, so a chunk never spans two of them.
- Size today: ~22 h, ~2.9 GB. Early chunks (2015–2017) are a few MB.
- **Missing ledgers:** only 0 and 1 may be absent. The packer retries network errors (the lake client does 5 retries with backoff); any other ledger the lake doesn't have fails the whole chunk, and nothing is written. A silent gap would also break the hash chain.

Each chunk is four objects:

```
{network}/v1/chunks/{id:06}.lcm   ledgers
{network}/v1/chunks/{id:06}.idx   where each ledger sits in the .lcm   (needed for every read)
{network}/v1/chunks/{id:06}.hdr   each ledger's hash and close time    (verification, time and hash lookups)
{network}/v1/chunks/{id:06}.json  sizes, sha256, boundary hashes     (see Manifest)
```

`v1` is the format's major version; a breaking change gets a new prefix and old files stay readable. All four are written once and never change.

## `.lcm`: the ledgers

The lake's `.xdr.zst` objects, byte for byte, back to back in ledger order. No header, no padding.

- Each record is one zstd frame holding an XDR `LedgerCloseMetaBatch` with exactly one ledger. `decode_batch` reads it as-is.
- Lake frames carry a zstd content checksum, so a damaged record fails on decompress.
- Frames joined back to back are still a valid zstd stream: `zstd -d < 004092.lcm` gives the XDR batches in order.
- The codec is named in the `.idx` header (`zstd`). A later codec (e.g. zstd with a trained dictionary: fewer bytes on the wire means faster replays) is a new codec name with its dictionary stored next to the chunks, not a new format version.

## Shared index header

`.idx`, `.hdr` and every later index file (tx, account) start with the same self-describing header, after Old Faithful's `indexmeta`:

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | magic `SLXDBIDX` |
| 8 | 4 | header length `H` in bytes (entries start at `H`) |
| 12 | 2 | format version, `1` |
| 14 | 1 | number of key/value pairs |
| 15 | … | pairs: key length (1 byte), key, value length (1 byte), value |

All integers little-endian. Keys and values are UTF-8 text, at most 255 bytes each. Keys for the ledger files (`.idx`, `.hdr`); other kinds list their own:

| Key | Example | Why |
|---|---|---|
| `kind` | `ledger-offsets`, `ledger-headers` | A reader never mistakes one index for another |
| `network` | `Public Global Stellar Network ; September 2015` | Files from two networks can't be mixed |
| `first` | `65472000` | First ledger covered (decimal text) |
| `count` | `16000` | Entries in the file |
| `codec` | `zstd` | `.idx` only: how `.lcm` records are encoded |
| `packer` | `stellar-engine 0.2.0` | Which build wrote the file |

A reader rejects a file whose magic, version, `kind` or `network` it doesn't expect, whose `first` (or `shard`) isn't what it asked for, or whose size doesn't match its `count`. Unknown keys are ignored, so adding a key never breaks old readers.

## `.idx`: where each ledger is (`ledger-offsets`)

One 12-byte entry per ledger number:

| Offset | Size | Field |
|---|---|---|
| H + 12·i | 8 | offset of ledger `first + i` in the `.lcm` |
| H + 12·i + 8 | 4 | length in bytes; **0 = no such ledger** |

- Entries are contiguous: each offset = previous offset + previous length; the `.lcm` size = last offset + last length.
- Length 0 marks ledgers that don't exist (0 and 1 in chunk 0), Jetstreamer's convention for skipped slots. It keeps the arithmetic the same for every chunk.
- 8-byte offsets because a busy chunk can pass 4 GB (476 KB max ledger × 16,000 = 7.6 GB).
- ~192 KB per chunk; readers fetch it once and cache it.
- Hourly tail files use the same format with their own `first` and `count`.

## `.hdr`: hash and close time (`ledger-headers`)

One 40-byte entry per ledger number:

| Offset | Size | Field |
|---|---|---|
| H + 40·i | 32 | ledger hash, raw bytes as in the XDR (`LedgerHeaderHistoryEntry.hash` = sha256 of the header); all zero = no such ledger |
| H + 40·i + 32 | 8 | close time, unix seconds; zero = no such ledger |

- **Checkpoint check without decoding:** each chunk's last hash can be compared with the validator-signed history-archive checkpoint for that ledger, using only this file.
- **Full chain check needs decoding:** `.hdr` holds each ledger's hash, not its previous hash, so proving the links means decoding each header from the `.lcm` (sha256 of the header = the hash; its `previousLedgerHash` = the previous hash). The packer does this for every ledger it writes.
- **Time → ledger:** binary search on close times (Old Faithful's `blocktimeindex`).
- **Ledger hash → ledger:** would need its own index (not in v1). Transaction hashes have one: [Lookup indexes](#lookup-indexes).
- ~640 KB per chunk. Not needed for plain reads, so it's a separate file.

## Reading

One ledger, e.g. 65473815:

1. Chunk 65473815 / 16000 = **4092**, first ledger 65472000, entry **1815**.
2. Read entry 1815 from `004092.idx`: bytes `H + 12 × 1815` to `H + 12 × 1815 + 11` (or use the cached `.idx`).
3. Read `offset .. offset + length − 1` from `004092.lcm`, then `decode_batch`.

A range `a..=b`: one request per chunk for `offset(a) .. offset(b) + length(b) − 1`, cut into records with the `.idx` lengths. A replay splits the range across threads, each streaming its own piece and taking work from slow ones (Jetstreamer's firehose), instead of one request per ledger as with the lake.

## Lookup indexes

Two indexes, one file format and one lookup rule:

- **Tx index:** "which ledger holds transaction `a3f9c1…`?" ~11.8B keys at full history.
- **Account index:** "which ledgers did account `GABC…` appear in, newest first?" ~19.4B entries at full history.

Both answer in one small read per level, with all levels read in parallel: one round trip.

### What goes in

- **Tx index:** every transaction's hash, failed ones too. A fee-bump has two hashes (the outer one, and the inner transaction it wraps); both go in, pointing at the same ledger.
- **Account index:** every address `addresses()` returns for a ledger: transaction source and fee payer, each operation's source and destination, the invoked contract, and addresses in contract-event topics (how token transfers to an account show up). Muxed `M…` addresses go in under their own key **and** under their base `G…` account. One entry per (address, ledger).

### Entries and shards

- **Entry (12 bytes):** `key` u64 then ledger u32, little-endian. Tx index: `key` = first 8 bytes of the tx hash read big-endian. Account index: `key` = first 8 bytes of sha256 of the address text (`G…`, `C…`, `M…`) read big-endian.
- Entries are sorted by (`key`, ledger), so one account's ledgers sit together, oldest to newest.
- **Shards:** the top `shard_bits` of `key` pick the shard file.
- **Shard file** (shared header; `kind` = `tx-ledger` or `account-ledger`, plus keys `level`, `generation`, `shard`, `shard_bits`, `count`, `block` = 1024):

| Offset | Size | Field |
|---|---|---|
| H | 12 × ⌈count / 1024⌉ | fence table: the first entry (key, ledger) of each block of 1,024 entries |
| after the fence | 12 × count | entries, sorted by (key, ledger) |

### Three levels

| Level | Covers | Rebuilt | `shard_bits` | Size at full history (tx + account) |
|---|---|---|---|---|
| `base` | Sealed chunks up to the last monthly rebuild | Monthly | 12 (4,096 shards) | ~374 GB, shards ~34–57 MB |
| `recent` | Sealed chunks since then (≤ ~31) | When a chunk seals (daily) | 8 (256 shards) | ~5–7 GB |
| `tail` | The unsealed tail files | Hourly | 4 (16 shards) | ≤ ~250 MB |

```
{network}/v1/{txidx|acctidx}/{level}/g{generation:06}/{shard:03x}.idx
```

Every entry is in exactly one level. `generation` is the manifest generation that first published it; each generation is a new folder, written once and never changed, so shards cache for a year. The manifest's `indexes` field names the current generation of each level.

### Lookup

For each level, in parallel:

1. Shard = top `shard_bits` of `key`. Read its header and fence table (once; cached).
2. **Tx:** read the blocks from the last block whose first entry is below (`key`, 0) through the last block whose first entry is at or below (`key`, max): one block (12 KB) almost always. Each entry with that key is a candidate ledger.
3. **Account, a page of `limit` ledgers before ledger `X`** (first page: `X` = max): start at the block holding the last entry below (`key`, `X`) and read backwards until `limit` entries with that key are found or the key's run ends. Pages come out newest first; the next page uses the last ledger returned as `X`. Levels are joined newest first: tail, then recent, then base.
4. Decode each candidate ledger and keep only what really matches: a transaction with the full 32-byte hash, or a ledger where `addresses()` returns the account. This makes a shared 8-byte key harmless (expected about once in all tx history).

### Updating

- `pack` writes each chunk's tx and account entries, sorted, as work files in the same shard file format (`level` = `work`, `shard_bits` = 0, one file per index): `work/{txidx|acctidx}/{chunk:06}.idx`, outside the public tree, deleted after they're merged.
- **Sealing a chunk:** merge its entries into `recent` (one linear pass per shard) and rebuild `tail` without it.
- **Monthly:** merge `recent` into `base` (one linear pass per shard, shards in parallel across runners); `recent` starts empty.
- **Hourly:** rebuild `tail` from the tail files' entries.
- Merging is not the bottleneck (556M entries/s on one core); moving the files is.

### Prototype results

- **Tx index, 200 real ledgers** (69,225 hashes, 15,417 fee-bumps): every hash found its ledger; every inner hash matched the one in the transaction result; 100,000 made-up hashes found nothing; a merge of two halves gave the same bytes as one full build; a key repeated 3,000 times across blocks returned every ledger (this caught and fixed a block-range bug).
- **Account index, 2,500 real ledgers** (1.1M entries, 60,401 addresses): every address's full history paged back newest first, 50 per page, exactly; first page ≤ 2 blocks; the busiest account (2,448 of 2,500 ledgers) paged "before X" in 1 block; 10,000 made-up accounts found nothing; no key collisions.
- **Against Horizon:** 22 sample accounts matched Horizon's transaction history ledger for ledger; Horizon had none we lacked. One account was ours only: it appeared only in a token-transfer event, which Horizon's history doesn't track.

## Serving

Readers take a **base URL** (or a local folder) and append the paths above, like Jetstreamer's `JETSTREAMER_HTTP_BASE_URL`. The official base is `https://archive.solixdb.com`:

```
https://archive.solixdb.com/pubnet/v1/chunks/004092.lcm
```

A mirror is a plain copy of the tree on another host (`rclone sync`); nothing in the files names a host.

- **Storage:** a **private** Backblaze B2 bucket. The only way in is a Cloudflare Worker (Workers Paid) holding a **read-only** B2 key as a secret. No one can download from B2 directly, so B2's paid egress (free only up to 3× stored per month) is never triggered; B2 → Cloudflare is free. Cloudflare's CDN terms require a paid service such as Workers to serve large files hosted outside Cloudflare.
- **Worker rules:** `GET` and `HEAD` only, paths under `pubnet/v1/` only (anything else is 404); `Range` passed through unchanged; responses streamed, never buffered; CORS open (`Access-Control-Allow-Origin: *`, exposes `Content-Range`, `Content-Length`, `ETag`, `Accept-Ranges`) so the site can read files from the browser.
- **Caching:**

| Files | Cached at Cloudflare | Why |
|---|---|---|
| `.lcm` | No | Larger than Cloudflare's 512 MB cacheable limit; streamed from B2 each time |
| `.idx`, `.hdr`, index shards | 1 year, `immutable` | Written once, never changed |
| `manifest.json` | 60 s | Changes every hour; readers see new ledgers within ~1 min |

- **B2 bucket:** lifecycle "keep only the last version" (an overwritten or deleted file is removed after 1 day; only the manifest is overwritten, tail files are deleted after sealing). `Content-Type`: `application/octet-stream`, manifest `application/json`.
- **Fixing a published file** (should never happen): rewrite it, then purge that URL from Cloudflare's cache.
- The Worker is its own repo (`SolixDB/archive-gateway`, TypeScript, deployed with `wrangler`), built on D19. It shares no code with the engine; this path layout is the only contract between them.

## Updating: `pack`, tail files, sealing

One command writes every file: `stellar-engine pack`. It does in one pass what Old Faithful's `create-cars.sh` does with several tools, big servers and a second indexing pass. Everything runs on GitHub Actions; no servers.

### `pack --chunk N`

1. Fetch the chunk's ledgers from the lake, in parallel, in order. Check each object's MD5 against its ETag.
2. Decode each ledger's header: sha256 of the header = its hash; its `previousLedgerHash` = the previous ledger's hash (for the first ledger, the last entry of chunk N−1's `.hdr`, when that chunk exists).
3. Stream the records straight into a B2 multipart upload of `.lcm` in fixed 64 MiB parts (the largest possible chunk, 7.6 GB, is ~120 parts; the limit is 10,000), computing its sha256 on the way. No local disk.
4. Build `.idx`, `.hdr` and the chunk's index pieces (its tx and account entries, sorted) in memory, in the same pass (no second read of the `.lcm`).
5. Upload `.idx` and `.hdr`; write the index pieces under `work/` (outside the public tree, deleted after they're merged); check every object's size with `HEAD`.
6. Return the files' sizes and sha256 for the manifest. `pack` never writes the manifest itself.

- **Deterministic:** the same chunk always gives the same bytes (`fixtures/archive` tests this).
- **Re-runnable:** a chunk already in the manifest with the same sha256 is skipped. A crashed run publishes nothing; its unfinished multipart upload is aborted, and the hourly job aborts any older than a day.
- **Missing ledgers:** as in [Chunks](#chunks): network errors are retried, any missing ledger (other than 0, 1) fails the chunk.

### Tail files

Ledgers newer than the last sealed chunk live in tail files, same formats as a chunk:

```
{network}/v1/tail/{first:010}-{last:010}.lcm   .idx   .hdr
```

- Written by `pack --tail`: from the manifest's latest ledger + 1 to the lake's tip, stopping at the first ledger the lake doesn't have yet (the tip, not an error) or at the chunk's last ledger, whichever comes first. **A tail file never crosses a chunk boundary.**
- One tail file per hour, ~720 ledgers, ~130 MB.

### Sealing

When the manifest's latest ledger reaches a chunk's last ledger, the chunk is sealed:

1. `pack --chunk N` rebuilds the whole chunk **from the lake**: the same code as the backfill, so every sealed chunk is made and checked the same way. The tail files are not joined.
2. Its `.hdr` must equal the chunk's tail `.hdr` entries joined in order (cheap cross-check).
3. The chunk's tx and account entries are merged into new `recent` generations, and `tail` is rebuilt without them (see [Lookup indexes](#lookup-indexes)).
4. The manifest gains the chunk and the new index generations, and drops its tail files.
5. The tail objects and old index generations are deleted a day later, so readers holding an old manifest (cached 60 s) never hit a missing file.

### Order of writes

Data objects (`.lcm`) → small objects (`.idx`, `.hdr`) → index generations → size checks → **manifest last**. A reader that follows the manifest never sees a half-written chunk or tail file. The manifest's latest ledger is also the restart point: a failed or late run is simply run again.

### Workflows (GitHub Actions, in `stellar-engine`)

| Workflow | When | Does |
|---|---|---|
| `archive-hourly` | Every hour (cron) | Seal any finished chunk (merge its entries into `recent`), write one tail file, rebuild `tail`, abort stale multipart uploads, write the manifest |
| `archive-backfill` | By hand, with a chunk range | Matrix of `pack --chunk N` jobs in parallel; a final job merges their entries into a new `base` (shards in parallel) and adds everything to the manifest in one write |
| `archive-monthly` | Monthly | Merge `recent` into a new `base` (shards in parallel); empty `recent`; write the manifest |
| `archive-verify` | Weekly | Read random chunks back through the public URL: sha256, hash chain, chunk-end hashes against Stellar's history-archive checkpoints |

- **One writer:** every workflow that writes the manifest shares one concurrency group, so two runs never write it at once.
- **Late or doubled runs** (GitHub cron can start late): the next run continues from the manifest's latest ledger; nothing is written twice.
- **Failures:** a failed run opens a GitHub issue; each run writes a job summary. The site's status panel reads the manifest.

## Manifest

Two kinds of JSON file: one small manifest that changes, and one small file per sealed chunk that never does (like Old Faithful's per-epoch configs). A single list of every chunk with checksums would reach ~1.2 MB at full history and be re-fetched every minute.

### `{network}/v1/manifest.json` (changes; cached 60 s; ~1 KB forever)

```json
{
  "format": "solixdb-archive",
  "version": "1.0",
  "network": "Public Global Stellar Network ; September 2015",
  "chunk_size": 16000,
  "generation": 1234,
  "updated_at": "2026-12-16T17:00:00Z",
  "sealed": [[3805, 4092]],
  "tail": [
    { "first": 65488000, "last": 65488719, "path": "tail/0065488000-0065488719",
      "lcm": { "size": 131000000, "sha256": "…" },
      "idx": { "size": 8811, "sha256": "…" },
      "hdr": { "size": 28951, "sha256": "…" } }
  ],
  "latest": { "ledger": 65488719, "hash": "…", "close_time": 1794743617 },
  "size_bytes": 830000000000,
  "indexes": {
    "tx":      { "base":   { "path": "txidx/base/g001100",   "shard_bits": 12 },
                 "recent": { "path": "txidx/recent/g001234", "shard_bits": 8 },
                 "tail":   { "path": "txidx/tail/g001240",   "shard_bits": 4 } },
    "account": { "base":   { "path": "acctidx/base/g001100",   "shard_bits": 12 },
                 "recent": { "path": "acctidx/recent/g001234", "shard_bits": 8 },
                 "tail":   { "path": "acctidx/tail/g001240",   "shard_bits": 4 } }
  }
}
```

| Field | Read by | Why |
|---|---|---|
| `format`, `version` | every reader | `major.minor`; a reader rejects an unknown major and ignores unknown fields, so a minor bump only adds fields |
| `network`, `chunk_size` | every reader | Right archive; chunk arithmetic |
| `generation` | readers, hourly job | +1 on every write: readers see a change, the writer sees nothing raced it |
| `updated_at` | site | "Last update" |
| `sealed` | every reader | Inclusive chunk-id ranges; stays tiny even with backfill gaps |
| `tail` | every reader | Unsealed ledgers, oldest first, with each file's size and sha256 (at most ~24 entries) |
| `latest` | hourly job, site | Restart point and hash-chain link for the next tail; freshness on the site. Hashes are lowercase hex |
| `size_bytes` | site | Total stored size |
| `indexes` | API, hourly and monthly jobs | Current generation of each level of each index (folder, shard count). `base` + `recent` cover exactly the chunks in `sealed`; `tail` exactly the files in `tail` |

### `{network}/v1/chunks/{id:06}.json` (written once; cached 1 year)

```json
{
  "chunk": 4092, "first": 65472000, "last": 65487999,
  "prev_hash": "…", "first_hash": "…", "last_hash": "…",
  "files": {
    "lcm": { "size": 2863000000, "sha256": "…" },
    "idx": { "size": 192150, "sha256": "…" },
    "hdr": { "size": 640130, "sha256": "…" }
  },
  "packer": "stellar-engine 0.2.0",
  "packed_at": "2026-12-16T17:00:00Z"
}
```

- `prev_hash` is the hash of the ledger before `first` (all zero for chunk 0); with `last_hash` it links chunks without reading their `.hdr` files.
- The verify job and anyone checking a chunk read it; plain reads don't need it (chunk arithmetic + `sealed` locate everything).

### Rules

- Written **last**, after every file it points to (see [Order of writes](#order-of-writes)). A B2 overwrite swaps the whole object, so readers see the old or the new manifest, never a mix.
- One writer: the GitHub Actions concurrency group.
- Tail cleanup needs no state: the hourly job deletes tail files of chunks whose `chunks/{id}.json` is more than a day old.
- Each index level names its current generation in `indexes`; old generations are deleted a day after they stop being current.
- Not in v1: a mirrors list, a JSON Schema file.

## Checks

- **Pack time:** the MD5 of each record equals the lake object's ETag (the lake uses single-part uploads), so every record is verified without a second download. Each ledger's header is decoded: sha256 of the header must equal its hash, and its `previousLedgerHash` must equal the previous ledger's hash (also across chunk boundaries).
- **Read time:** zstd's frame checksum on every record; the manifest's sha256 per file.
- **`archive-verify` workflow (weekly):** reads chunks back through the public URL, re-runs the pack-time checks and compares chunk ends with history-archive checkpoints.
- **Test (D17):** pack a chunk, then every record equals the lake object byte for byte and every decoded ledger has the expected sequence and hash.
- **Golden files:** `fixtures/archive/ledgers-0-4.*` (ledgers 0–1 absent, 2–4 real) for any reader or packer to test against.

## Verification

Every claim this design rests on, what was tested on 2026-12-16 and what is still open. Open items have a test day and a fallback that keeps the format unchanged.

### Tested

| # | Claim | Result |
|---|---|---|
| V1 | The `.lcm` / `.idx` / `.hdr` layouts and shared header work | Prototype on ledgers 0–4 (0, 1 absent) and 65473814–16: every field, size and record checked; golden files in `fixtures/archive` |
| V2 | Ledger hash = sha256 of the header; `previousLedgerHash` links ledgers | Ledgers 2–4 (2015) and 65473814–16 (2026) |
| V3 | Lake ETag = MD5 of the object | 3 ledgers; all objects sampled held one ledger |
| V4 | Our hashes match Stellar's history archive | 64 of 64 for checkpoint 65473855 (`history.stellar.org`, `core_live_001`) |
| V5 | Tx index finds every hash, rejects unknown ones, merges exactly | 200 ledgers, 69,225 hashes (see [Prototype results](#prototype-results)) |
| V6 | Fee-bump inner hash is computed right | 15,417 of 15,417 matched the transaction results |
| V7 | Account index pages every history exactly, newest first | 2,500 ledgers, 60,401 addresses |
| V8 | Account index covers what users expect | 22 of 22 sample accounts matched Horizon; extra only for token-transfer events (by design) |
| V9 | 8-byte keys are enough | 0 collisions in 60,401 addresses and 69,225 tx hashes; API filters anyway |
| V10 | Merging is cheap | 556M entries/s on one core |
| V11 | API CPU per ledger | 2.5 ms decode + 4.3 ms address extraction; a 50-ledger page ≈ 0.35 s CPU |
| V12 | Sizes across all of history | 14 samples, ledger 2 to 65M; totals in [Scope](#scope). Replaced an earlier guess that was ~3× too low for the account index |
| V13 | Every era decodes | All 7,000 sampled ledgers from 2015 to 2026 decoded with `stellar-xdr` 30 |
| V14 | Platform limits | Read from Cloudflare and Backblaze docs: Workers 128 MB, cache limit 512 MB, CDN terms for large files, R2 equal part sizes, B2 pricing |

### Still open

| # | Claim | Test | If wrong |
|---|---|---|---|
| O1 | Range reads from B2 through the Worker are faster than the SDF lake | D17 speed test (GitHub runner, 16 threads) | Move storage to R2 |
| O2 | A Worker on Workers Paid satisfies Cloudflare's rule for large files hosted outside Cloudflare (our reading) | Ask Cloudflare before launch | R2, or chunks direct from B2 |
| O3 | The Worker streams multi-GB range responses | D19 | Serve `.lcm` direct from B2 |
| O4 | A range read of an index shard through the Worker fetches only that range from B2 | D19 | More `shard_bits` (smaller shards) |
| O5 | B2 multipart parts may differ in size; unfinished uploads can be listed and aborted | D17 (with a B2 key) | Fixed 5 MiB parts; B2 native cancel |
| O6 | A B2 overwrite of `manifest.json` is atomic for readers | D19 | Versioned manifest names + pointer file |
| O7 | One concurrency group keeps a single manifest writer; cron delays stay within ~1 h | D19 | Writer checks `generation` before writing |
| O8 | A GitHub runner packs a chunk in minutes | D17 | Bigger runners or fewer chunks per job |
| O9 | Every lake object in history holds one ledger, has ETag = MD5, and decodes | D18 backfill (pack checks every ledger) | Hash chain only; split batches; per-era decoders |
| O10 | Daily `recent` (~5–7 GB) and monthly `base` (~374 GB) rebuilds fit on parallel runners | D22 | More parallel jobs; base rebuilt quarterly |
| O11 | Readers holding a manifest ≤ 60 s old never need a file deleted within a day | D19 | Longer delay |
| O12 | A 50-ledger history page (~9 MB) is fast enough end to end | D26 API | Smaller pages; cache decoded ledgers |
| O13 | The 8 busiest sample accounts also match Horizon (not compared: Horizon returned 429/503) | Re-run when Horizon allows | Add roles from ledger-entry changes |
| O14 | **Where the API runs.** It decodes ledgers (Rust XDR) on every lookup, and the design has no servers. Options: Rust compiled to WebAssembly in a second Cloudflare Worker (same $5 plan), or a small server (~€4/month) | **Decide before D26** | — (a decision, not a test) |

## Why this shape

- **Lake bytes unchanged** instead of recompressing in v1: no recompression cost (the packer only decompresses to read headers), byte-identical and checkable against the lake, any ledger readable on its own. The `codec` key leaves room for dictionary compression once history is large enough to make it pay.
- **Fixed-width entries** (Jetstreamer's `slot-ranges`) instead of a hash index: ledger numbers have no gaps, so the entry number is the ledger number minus `first`. Old Faithful's 6 + 3 byte packing would save 64 KB per chunk; not worth odd integer sizes.
- **Separate small files** (`.idx`, `.hdr`) instead of footers in the `.lcm`: each reader fetches only what it needs, small files cache well, and the `.lcm` stays a plain zstd stream.
- **Self-describing headers** (Old Faithful's `indexmeta`): every file says what it is, which network and which range, so mirrors, local copies and mixed tools can't confuse files.
- **Sorted, sharded indexes** instead of Old Faithful's per-epoch `sig-to-cid` / `gsfa` + epoch-by-epoch search: one read per level instead of one per chunk, for transactions and for quiet accounts alike. Instead of its compactindex (perfect hashing, ~7 B/entry): our 12 B entries cost a little more storage but merge in one linear pass, where a compactindex must be rebuilt from scratch.
- **Three levels** (`base` monthly, `recent` daily, `tail` hourly) instead of one: same lookups (all levels in parallel), same space, but the daily rewrite is ~5–7 GB instead of ~374 GB at full history.
- **One format for both indexes:** the tx and account indexes share entries, shards, fences and merge code.
- **Chunk id from arithmetic** instead of a list of chunks: readers need the manifest only to learn how far the archive goes.
