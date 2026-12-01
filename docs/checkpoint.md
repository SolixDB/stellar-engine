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

## Tests

| Test | Checks |
|---|---|
| `missing_file_is_none` | No file → `None` |
| `reads_ledger` | `65473815\n` → `Some(65473815)` |
| `rejects_garbage` | Not a number → `InvalidCheckpoint` |
| `load_dir_fails` | Path is a folder → `CheckpointRead` |
| `save_then_load` | What's saved loads back |
| `save_overwrites` | A new save replaces the old one |
| `save_leaves_no_temp_file` | `checkpoint.tmp` is gone after saving |
| `save_into_missing_dir_fails` | Folder doesn't exist → `CheckpointWrite` |

Prev: [fetch_batch.md](fetch_batch.md) · Next: [replay.md](replay.md)
