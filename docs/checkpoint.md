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
| 2 | fsync `checkpoint.tmp`, so the number is on disk |
| 3 | rename `checkpoint.tmp` over `checkpoint` |
| 4 | fsync the folder, so the rename is on disk (Unix only) |

A rename is all-or-nothing, so a crash mid-save leaves the old checkpoint, never a half-written one. The fsyncs make that hold after a power cut too, not just a process crash. Fails with `CheckpointWrite`.

An fsync is slow: about 7 ms on a Mac, so ~140 saves/sec instead of ~8,000. Saving after every ledger would slow a backfill down, so `replay` and `follow` use a `Saver`.

**`Saver`**: saves at most once a second.

| Call | What |
|---|---|
| `Saver::new(path)` | nothing saved yet |
| `done(ledger)` | remember it; save if the last save was 1 s ago or more |
| `flush()` | save the remembered ledger now, if there is one |
| dropped | `flush`, ignoring errors |

`replay` and `follow` call `flush` before they return, on success or error, so the file then holds the exact last ledger. If the process is killed (power cut, `kill -9`), up to 1 s of ledgers are handled again on restart, so the handler should be fine seeing a ledger twice.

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
| `saver_waits_then_flushes` | Two `done`s inside 1 s → nothing saved; `flush` → the last one |
| `saver_saves_after_interval` | 1 s since the last save → `done` saves |
| `saver_flushes_on_drop` | Dropping a `Saver` saves what it holds |

Prev: [fetch_batch.md](fetch_batch.md) · Next: [replay.md](replay.md)
