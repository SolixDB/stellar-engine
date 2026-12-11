# scval.rs

Turns a Soroban value (`ScVal`) into plain JSON people can read and query.

```
{"symbol":"transfer"}  →  "transfer"
{"i128":"100"}         →  "100"
```

## Rules

| ScVal | Readable | Example |
|---|---|---|
| `bool` | `true` / `false` | `true` |
| `void` | `null` | `null` |
| `u32`, `i32`, `u64`, `i64`, `timepoint`, `duration` | decimal string | `"5"` |
| `u128`, `i128`, `u256`, `i256` | decimal string, exact | `"10100000"` |
| `symbol`, `string` | string | `"transfer"` |
| `address` | `G…` / `C…` | `"GAVN…5EK"` |
| `bytes` | hex | `"ab01"` |
| `vec` | array | `["Balance","1"]` |
| `map`, all keys symbol or string | object | `{"amount":"100","to":null}` |
| `map`, other keys | array of `[key, value]` | `[["1","a"],["2","b"]]` |
| `error`, `contract_instance`, `ledger_key_nonce`, … | typed JSON, as before | `{"error":{"contract":3}}` |

- **Numbers are strings.** `i128` and up don't fit in a JSON number (JS and floats lose digits). All integers use the same form, so queries don't need to guess.
- **The type is gone.** `symbol "x"` and `string "x"` look the same. The exact value is kept as XDR next to it (see below).

## Functions

| Function | Returns |
|---|---|
| `readable(value)` | `serde_json::Value` |
| `to_readable_json(value)` | the same, as a JSON string |

## Readable + XDR

Every event stores both:

| Column | Holds | For |
|---|---|---|
| `topics`, `data` | readable JSON | queries: `WHERE topics[1] = '"transfer"'` |
| `xdr` | the whole `ContractEvent`, raw XDR bytes, `ZSTD(3)` | exact value; any SDK: `xdr.ContractEvent.fromXDR(bytes)` |

One `xdr` per event, not one per topic: a single column, and SDKs decode it in one call.

If the readable rules ever change, rebuild `topics` and `data` from `xdr`, with no data lake re-download.

Measured on 1,000 pubnet ledgers (871,776 events), after merge:

| Column | Compressed |
|---|---|
| `topics` | 15.7 MiB |
| `data` | 2.9 MiB |
| `xdr` | 9.1 MiB (from 166 MiB, 18×) |

`xdr` adds ~9 MB per 1,000 ledgers, ~6% of everything stored.

## Tests

Unit tests in `src/scval.rs`:

| Test | Checks |
|---|---|
| `scalars` | bool, void, ints, symbol, string, bytes |
| `big_numbers_are_exact_strings` | `i128::MIN`, `u256::MAX` |
| `addresses_are_strkeys` | address → `G…` |
| `vecs_are_arrays` | vec, empty vec |
| `maps_with_text_keys_are_objects` | symbol keys → object |
| `other_maps_are_pairs` | number keys → `[key, value]` |
| `rare_values_keep_their_type` | `error`, `ledger_key_contract_instance` |

In `tests/extract_fixture.rs`:

| Test | Checks |
|---|---|
| `event_values_are_readable` | Tx 8 payment: `"transfer"`, two `G…`, `"native"`, `"10100000"` |
| `event_xdr_decodes_to_the_same_event` | Both fixtures: every `xdr` decodes to the same contract and data |

Prev: [extract.md](extract.md) · Next: [datalake.md](datalake.md)
