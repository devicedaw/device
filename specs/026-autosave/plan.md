# Plan: Autosave and crash recovery

Spec: [spec.md](spec.md)

## Approach

All of it lives in the app (`crates/dstudio-app/src/autosave.rs`); core and the engine do not change.

A 5 s UI timer calls `Controller::autosave_tick`. When a backup is due, it syncs plugin states into the model (as Save
does), clones the project and hands the clone to a short-lived thread that runs `persist::save` and writes the note.
One write runs at a time; the next tick collects its result. Cloning costs about 1 ms for a 7 MB project, against 30
ms or more for the write (`benches/save.rs`).

Every launch names its files after a new session name and holds a lock (`File::try_lock`) on `<session>.lock`. The
system drops the lock when the process ends, however it ends, so a backup on disk at launch whose lock is free belongs
to a session that crashed. Process ids, used up to 0.5.3, can't tell: in a Flatpak every launch has about the same one,
and after a restart another program may have it. Recovery opens the backup, renames it to this session's name, removes
it from Open Recent, points the project back at the original folder and marks it edited (`Document::mark_edited`, added
for plugin-window edits in S0.1). It is renamed only once it opened, so a normal quit never removes one that did not.

Takes: the engine's take writer puts a fixed 58-byte header first and fills in its sizes at the end of the pass.
`repair_take` checks for exactly that header and rewrites the RIFF, `fact` and `data` sizes from the file's length.

Alternatives: backups beside the project would land in synced folders (and in version control), and an unsaved
project has no folder; a restore dialog adds a choice the unsaved state already gives.

## Principles check

- Real-time safety: nothing runs on the audio thread; the write runs on its own thread.
- One mutation path: recovery opens a project like Open does; nothing edits the model outside commands except the
  existing plugin-state sync.
- Projects keep loading: the backup is an ordinary project written by `persist::save`.
- Cross-platform: the standard library's file locks work on macOS, Windows and Linux; where a disk has none, backups are
  offered rather than skipped. Process checks remain only for backups of versions up to 0.5.3.

## Tests and evidence

- Tests: the unit tests in `autosave.rs`.
- Benchmarks: `benches/save.rs` (dstudio-core).
- Screenshots: the only visible change is a status line message.

## Risks

- A write still running at quit: `autosave_finish` joins it before removing the backup.
- A backup removed while a write is running would come back: nothing is removed while a write is under way.
