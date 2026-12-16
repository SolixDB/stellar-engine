# addresses.rs

Every address one ledger touches, and how it touched it.

```rust
let mut rows = Rows::default();
rows.add(&meta, network_id)?;
let found: Vec<AddressRow> = addresses(&meta, &rows, network_id)?;
```

`rows` must hold only this ledger. The [address index plugin](address_index_plugin.md) calls this once per ledger.

## AddressRow

| Field | What |
|---|---|
| `address` | `G…` account, `M…` muxed account or `C…` contract |
| `ledger_sequence` | the ledger |
| `transaction_index` | 1-based, as in `transactions` |
| `operation_index` | 1-based, `None` for tx-level roles and tx-level events |
| `role` | see below |

## Roles

| `Role` | Stored as | Comes from |
|---|---|---|
| `TxSource` | `tx_source` | tx source account (inner tx for fee bumps) |
| `FeePayer` | `fee_payer` | fee-bump `fee_source`. Plain txs have none |
| `OpSource` | `op_source` | each operation's source (tx source when unset) |
| `Destination` | `destination` | `Payment`, both `PathPayment`s, `AccountMerge`, `CreateAccount`, each `CreateClaimableBalance` claimant |
| `InvokedContract` | `invoked_contract` | `InvokeHostFunction` → `InvokeContract` |
| `EventTopic` | `event_topic` | any event topic that is a `G…`/`C…` strkey |

## Muxed accounts

A muxed `M…` account gives two rows: its `G…` base and the `M…` form, same role. So a lookup by `G…` finds payments to every `M…` built on it.

## Duplicates

Rows are unique on (address, tx, op, role). An account that is both tx source and op source gets one row per role.

## Tests

`tests/address_fixture.rs`, offline:

| Test | Checks |
|---|---|
| `every_transaction_has_a_tx_source` | both fixtures: one `tx_source` per transaction |
| `fee_bump_gives_separate_fee_payer` | tx 13 of 65473815: inner source + fee payer |
| `fee_payer_only_on_fee_bumps` | `G…` fee payers = number of fee-bump envelopes |
| `soroban_ledger_has_every_role_without_duplicates` | all 6 roles appear, no duplicate rows |

Unit tests in the file: `muxed_account_keeps_m_form`, `plain_account_has_no_m_form`, `only_strkey_topics_are_addresses`.

Prev: [clickhouse_plugin.md](clickhouse_plugin.md) · Next: [address_index_plugin.md](address_index_plugin.md)
