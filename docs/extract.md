# extract.rs

Turns a decoded `LedgerCloseMeta` into plain structs the rest of the engine can store.

```
LedgerCloseMeta (V0 | V1 | V2)  →  Ledger
                                →  envelope for each result
                                →  Transaction for each result
                                →  Operation for each operation
                                →  Event for each contract event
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

## Operation

| Field | From |
|---|---|
| `transaction_index` | `index` of its `Transaction` |
| `index` | Position in the transaction's operations, starting at 1 |
| `source_account` | The operation's own `source_account`, else the transaction's, as `G…` |
| `kind` | Operation type, e.g. `Payment`, `ManageSellOffer` |
| `body` | The operation body as JSON |
| `result` | The operation's result as JSON, or none |
| `return_value` | What the contract call returned, as JSON. Only for `InvokeHostFunction` |

Fee bumps: operations and results come from the inner transaction.

`result` is none when the transaction failed before running its operations (e.g. `TxBadSeq`). `TxFailed` still has a result for every operation.

Example (fixture, transaction 1):

| Field | Value |
|---|---|
| `kind` | `Payment` |
| `body` | `{"payment":{"destination":"GDPQ…","asset":{"credit_alphanum4":{"asset_code":"EOS",…}},"amount":"20031250000000"}}` |
| `result` | `{"op_inner":{"payment":"no_trust"}}` |

## Event

| Field | From |
|---|---|
| `transaction_index` | `index` of its `Transaction` |
| `index` | Position among the transaction's events (diagnostic ones skipped), starting at 1 |
| `operation_index` | Operation that emitted it. None for fee events |
| `contract_id` | Contract that emitted it, as `C…` |
| `kind` | `Contract` or `System` |
| `topics` | Each topic as readable JSON, see [scval.md](scval.md) |
| `data` | The event data as readable JSON |
| `xdr` | The whole `ContractEvent` as raw XDR bytes |

Diagnostic events (debug output) are skipped.

Where events live in `TransactionMeta`:

| Protocol | Meta | Events |
|---|---|---|
| Before 23 | V3 | `soroban_meta.events`, one list per transaction. Soroban transactions have one operation, so `operation_index` is 1 |
| 23 on | V4 | `operations[].events`, per operation, plus `events` for fees (charge and refund) |

From protocol 23, classic operations emit events too, e.g. a payment emits a `transfer` event from the asset's contract.

**The data lake is all V4.** Its files were rebuilt with a newer Stellar Core, so even protocol 19–22 ledgers have V4 meta, classic events and fee events. The V3 path only matters for other sources, and only a unit test covers it.

Fixture example (transaction 8, a payment):

| Field | Value |
|---|---|
| `contract_id` | `CAS3J7GY…VH34XOWMA` (native XLM) |
| `topics` | `"transfer"`, `"GAVN…"`, `"GAZE…"`, `"native"` |
| `data` | `"10100000"` |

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

**`extract_operations(meta, network_id)`**: every operation of every transaction, in order.

**`extract_events(meta)`**: every non-diagnostic contract event, in order.

**`match_envelopes(meta, network_id)`**: returns one envelope per entry of `tx_processing`, in the same order. A result with no envelope gives `MissingEnvelope`.

## Tests

In `tests/extract_fixture.rs`, using the real files in `fixtures/`:

| Fixture | Ledger | Protocol | Meta |
|---|---|---|---|
| `FC18F2E8--65473815.xdr.zst` | 65473815 (Nov 2026) | 29 | V2 |
| `FCF8DA7F--50800000.xdr.zst` | 50800000 (Mar 2024, early Soroban) | 20 | V1 |

| Test | Checks |
|---|---|
| `extracts_ledger_header` | Sequence, hash, close time and protocol of ledger 65473815 |
| `matches_every_result_to_its_envelope` | All 154 results find their envelope |
| `wrong_passphrase_gives_missing_envelope` | Testnet passphrase gives `MissingEnvelope` |
| `extracts_transactions` | 120 successful and 34 failed, matching Horizon |
| `fee_bump_uses_inner_source` | Fee bump #13: inner source, outer fee account |
| `operation_counts_add_up` | 417 operations, counts per kind, indexes run 1, 2, 3… per transaction |
| `operation_source_falls_back_to_transaction` | Tx 1 uses the transaction's source, tx 6 its own |
| `successful_transactions_have_operation_results` | All 274 operations of successful transactions have a result |
| `contract_events_have_contract_ids` | 310 events (152 from operations, 158 fee), all with a contract ID |
| `event_operation_indexes_are_in_range` | Every `operation_index` points at a real operation |
| `event_values_are_readable` | Tx 8 payment has readable topics and data |
| `event_xdr_decodes_to_the_same_event` | Every event's `xdr` decodes back to it |
| `event_indexes_count_up_per_transaction` | Both fixtures: event `index` runs 1, 2, 3… per transaction |
| `contract_calls_have_return_values` | All 4 `InvokeHostFunction` have a return value, nothing else does |
| `early_soroban_ledger_extracts_with_events` | Early fixture: 444 txs, 982 operations, 1033 events (445 fee), the one contract call returns `void` |

Unit tests in `src/extract.rs`, for cases the fixture doesn't have:

| Test | Checks |
|---|---|
| `muxed_account_becomes_base_address` | `M…` becomes `G…` |
| `reads_events_before_protocol_23` | V3 events get `operation_index` 1 |

Prev: [decode.md](decode.md) · Next: [scval.md](scval.md)
