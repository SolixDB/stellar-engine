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

**`save(path, ledger)`**: writes the ledger number.

| Step | What |
|---|---|
| 1 | write `65473815` to `checkpoint.tmp` |
| 2 | rename `checkpoint.tmp` over `checkpoint` |

A rename is all-or-nothing, so a crash mid-save leaves the old checkpoint, never a half-written one. Fails with `CheckpointWrite`.

Prev: [fetch_batch.md](fetch_batch.md) · Next: [replay.md](replay.md)
