# extract.rs

Turns a decoded `LedgerCloseMeta` into plain structs the rest of the engine can store.

```
LedgerCloseMeta (V0 | V1 | V2)  →  Ledger
                                →  envelope for each result
                                →  Transaction for each result
```

## Ledger

| Field | From | Fixture |
|---|---|---|
| `sequence` | `header.ledger_seq` | 65473815 |
| `hash` | `LedgerHeaderHistoryEntry.hash`, as hex | `eee3c847…252db6b6` |
| `close_time` | `header.scp_value.close_time`, Unix seconds | 1794655117 |
| `protocol_version` | `header.ledger_version` | 29 |

Hashes are hex strings so they go straight into JSON and ClickHouse.

## Transaction

| Field | From | Fee bump |
|---|---|---|
| `hash` | `TransactionResultPair.transaction_hash`, as hex | Outer hash |
| `index` | Position in `tx_processing` (the order it ran), starting at 1 | Same |
| `source_account` | Transaction `source_account`, as `G…` | Inner transaction's source |
| `fee_account` | Same as source | Outer `fee_source` |
| `fee_charged` | `TransactionResult.fee_charged`, stroops | Outer (what was really paid) |
| `successful` | Result is `TxSuccess` or `TxFeeBumpInnerSuccess` | Same |
| `result_code` | `TransactionResultCode` as a number | Outer code |

Muxed accounts (`M…`) are stored as their base `G…` address, dropping the mux id.

Result codes in the fixture:

| Code | Name | Count |
|---|---|---|
| 0 | `TxSuccess` | 113 |
| 1 | `TxFeeBumpInnerSuccess` | 7 |
| -1 | `TxFailed` | 34 |

## Matching transactions to results

A ledger keeps transactions (envelopes) and results in two lists, in different orders. Results only carry the transaction hash, so we hash every envelope and look it up.

Where the envelopes live:

| Meta | Envelopes |
|---|---|
| V0 | `tx_set.txs` |
| V1, V2 | `tx_set.phases[]`: classic phase → components → `txs`; parallel (Soroban) phase → stages → clusters → envelopes |

Transaction hash = SHA-256 of (network id + transaction). Network id = SHA-256 of the passphrase. A wrong passphrase gives different hashes, so nothing matches.

## Functions

**`extract_ledger(meta)`**: reads the header fields above. Works on every `LedgerCloseMeta` version, using `header` from [decode.rs](decode.md).

**`network_id(passphrase)`**: SHA-256 of the passphrase, e.g. `network_id(PUBNET_PASSPHRASE)`.

**`extract_transactions(meta, network_id)`**: one `Transaction` per result, in the order they ran. Uses `match_envelopes` to find each envelope.

**`match_envelopes(meta, network_id)`**: returns one envelope per entry of `tx_processing`, in the same order. A result with no envelope gives `MissingEnvelope`.

## Tests

In `tests/extract_fixture.rs`, using the real file in `fixtures/`.

| Test | Checks |
|---|---|
| `extracts_ledger_header` | Sequence, hash, close time and protocol of ledger 65473815 |
| `matches_every_result_to_its_envelope` | All 154 results find their envelope |
| `wrong_passphrase_gives_missing_envelope` | Testnet passphrase gives `MissingEnvelope` |
| `extracts_transactions` | 120 successful and 34 failed, matching Horizon |
| `fee_bump_uses_inner_source` | Fee bump #13: inner source, outer fee account |

Unit test in `src/extract.rs`: `muxed_account_becomes_base_address` (no muxed accounts in the fixture).

Prev: [decode.md](decode.md) · Next: [datalake.md](datalake.md)
