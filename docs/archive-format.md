# Archive format (v1, draft)

Every Stellar ledger from genesis to the live tip, repacked from the SDF data lake into one big file per ~day, so a reader can jump to any ledger or stream any range with HTTP range requests. The same file tree works on local disk, Backblaze B2 (behind Cloudflare), S3 or any HTTP mirror; a mirror is a plain copy.

Status: draft, D16. Chunks, `.lcm`, `.idx`, `.hdr` agreed (Task 3). Sections still to come: URLs and caching, live tail and sealing, manifest, tx and account indexes.

## Scope

- **Network:** pubnet only. The network is still the top folder and is stored in every index header, so another network would be the same tree in its own folder.
- **History:** ledger 2 to now (the lake has no ledger 1; it's genesis, and 0 doesn't exist). That's ~4,140 chunks at the end of 2026, +~395 per year (6.3M ledgers/year at 5 s).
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

Each chunk is three objects:

```
{network}/v1/chunks/{id:06}.lcm   ledgers
{network}/v1/chunks/{id:06}.idx   where each ledger sits in the .lcm   (needed for every read)
{network}/v1/chunks/{id:06}.hdr   each ledger's hash and close time    (verification, time and hash lookups)
```

`v1` is the format's major version; a breaking change gets a new prefix and old files stay readable. All three are written once and never change.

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

All integers little-endian. Keys and values are UTF-8 text, at most 255 bytes each. Required keys:

| Key | Example | Why |
|---|---|---|
| `kind` | `ledger-offsets`, `ledger-headers` | A reader never mistakes one index for another |
| `network` | `Public Global Stellar Network ; September 2015` | Files from two networks can't be mixed |
| `first` | `65472000` | First ledger covered (decimal text) |
| `count` | `16000` | Entries in the file |
| `codec` | `zstd` | `.idx` only: how `.lcm` records are encoded |
| `packer` | `stellar-engine 0.2.0` | Which build wrote the file |

A reader rejects a file whose magic, version, `kind` or `network` it doesn't expect, whose `first` isn't what it asked for, or whose size isn't `H + count × entry size`. Unknown keys are ignored, so adding a key never breaks old readers.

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
- **Hash → ledger:** a later global index can point into these.
- ~640 KB per chunk. Not needed for plain reads, so it's a separate file.

## Reading

One ledger, e.g. 65473815:

1. Chunk 65473815 / 16000 = **4092**, first ledger 65472000, entry **1815**.
2. Read entry 1815 from `004092.idx`: bytes `H + 12 × 1815` to `H + 12 × 1815 + 11` (or use the cached `.idx`).
3. Read `offset .. offset + length − 1` from `004092.lcm`, then `decode_batch`.

A range `a..=b`: one request per chunk for `offset(a) .. offset(b) + length(b) − 1`, cut into records with the `.idx` lengths. A replay splits the range across threads, each streaming its own piece and taking work from slow ones (Jetstreamer's firehose), instead of one request per ledger as with the lake.

## Checks

- **Pack time:** the MD5 of each record equals the lake object's ETag (the lake uses single-part uploads), so every record is verified without a second download. Each ledger's header is decoded: sha256 of the header must equal its hash, and its `previousLedgerHash` must equal the previous ledger's hash (also across chunk boundaries).
- **Read time:** zstd's frame checksum on every record; the manifest's sha256 per file.
- **`verify` command (later):** re-runs the pack-time checks from the `.lcm` files and compares chunk ends with history-archive checkpoints.
- **Test (D17):** pack a chunk, then every record equals the lake object byte for byte and every decoded ledger has the expected sequence and hash.
- **Golden files:** `fixtures/archive/ledgers-0-4.*` (ledgers 0–1 absent, 2–4 real) for any reader or packer to test against.

## Why this shape

- **Lake bytes unchanged** instead of recompressing in v1: no recompression cost (the packer only decompresses to read headers), byte-identical and checkable against the lake, any ledger readable on its own. The `codec` key leaves room for dictionary compression once history is large enough to make it pay.
- **Fixed-width entries** (Jetstreamer's `slot-ranges`) instead of a hash index: ledger numbers have no gaps, so the entry number is the ledger number minus `first`. Old Faithful's 6 + 3 byte packing would save 64 KB per chunk; not worth odd integer sizes.
- **Separate small files** (`.idx`, `.hdr`) instead of footers in the `.lcm`: each reader fetches only what it needs, small files cache well, and the `.lcm` stays a plain zstd stream.
- **Self-describing headers** (Old Faithful's `indexmeta`): every file says what it is, which network and which range, so mirrors, local copies and mixed tools can't confuse files.
- **Chunk id from arithmetic** instead of a list of chunks: readers need the manifest only to learn how far the archive goes.
