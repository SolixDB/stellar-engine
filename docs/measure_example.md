# examples/measure.rs

Measures a range of pubnet ledgers for the archive format spec (`tasks/archive-format-plan.md`): bytes per ledger, close time, fee-bump share, and how big the account index gets.

```bash
cargo run --release --example measure -- <start> [count] [concurrency]
```

`count` defaults to 1000, `concurrency` to 64. Reads the data lake only; nothing is stored.

One full chunk (16,000 ledgers, 2026-12-16, concurrency 128, ~45 min on a home connection):

```
ledgers 65456000..=65471999  (16000)
close time        5.00 s/ledger  -> 16000 ledgers = 22.2 h
compressed        178.9 KB/ledger avg, 476.1 KB max
transactions      306.2/ledger, fee-bump 35.69%
address rows      2216.2/ledger
distinct accounts 156507  by first char {'C': 6304, 'G': 149000, 'M': 1203}
(account, ledger) 469.2/ledger  (account index entries)
distinct growth   [(4000, 80362), (8000, 108539), (12000, 131337), (16000, 156507)]  (ledgers seen, distinct accounts)
hottest accounts  (ledgers present of 16000):
  GB3FQB7JYQ37PVYL3DE7ZWYMQCDXZFQBLA23HHJOYA3MIOHCSLT3BCYY  15879
  GDZVMJL4SGY2X3ZZDRSOXUSURZ2HSTPY7VMMHRTGGA4OKV4LQHUTFLOF  15790
  GA6KFS3IIG462BHDZCPKW3F3OHJ6Z2GY5JCLU6OPOSXSQYBKL5DTGSID  15775
  GAKSVHKK4LLBEFPFRYEYOFEQVHVIRBMZKZQQQJ3ADUDFJLABGQWYWTW6  15761
  GA2JRQOF6EA3HQWDCEDBPPMLYPJCFLDDGYZLEQGMS5SOBQIB3BAFHVAW  15611
```

The 1k bench range (65473815, 1000 ledgers) gave 158.1 KB/ledger, 276.7 tx/ledger, fee-bump 29.65%, 397.9 (account, ledger)/ledger: a single day varies by 10–20%, so size from the 16k run.

## Lines

| Line | Means |
|---|---|
| close time | (last − first close time) ÷ ledgers; how many hours one 16k chunk covers |
| compressed | Size of the lake `.xdr.zst` objects, which the archive stores unchanged |
| fee-bump | Share of transactions with a fee-bump envelope; each has two hashes for the tx index |
| address rows | Rows `addresses()` returns (one per role, so an account can appear many times per ledger) |
| distinct accounts | Different addresses in the range, by first character (G account, C contract, M muxed) |
| (account, ledger) | Distinct pairs = entries the account → ledgers index has to hold |
| distinct growth | Distinct accounts after each quarter of the range; flattening = the same accounts keep coming back |
| hottest accounts | Accounts in the most ledgers = the longest posting lists |

## Code

- Downloads with `buffered(concurrency)` like `replay`, but keeps the compressed bytes so their size can be counted.
- Addresses come from `addresses()` (same as `AddressIndexPlugin`), deduplicated per ledger.
- Fails if the lake has more than 1 ledger per object, or if fewer ledgers arrive than asked.

Prev: [bench_example.md](bench_example.md)
