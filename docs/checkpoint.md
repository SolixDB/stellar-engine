# checkpoint.rs

A text file holding the last ledger that finished, so a restart picks up where it stopped.

```
$ cat checkpoint
65473815
```

## Functions

**`load(path)`**: reads the file.

| File | Returns |
|---|---|
| missing | `Ok(None)` (nothing done yet) |
| `65473815` | `Ok(Some(65473815))` |
| not a number | `InvalidCheckpoint` |
| can't be read | `CheckpointRead` |

Whitespace around the number is ignored.

Prev: [fetch_batch.md](fetch_batch.md)
