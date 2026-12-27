//! Autosave and crash recovery (spec 025, S0.3).
//!
//! While a project has unsaved changes, a backup copy of it is written every
//! [`INTERVAL`] to `<support dir>/Autosave/<session>.dsproj` (the same atomic project write
//! as Save), with `<session>.json` beside it saying which project it belongs to and when it
//! was written. The backup goes away once the project has no unsaved changes (it was
//! saved, or another project was opened), and when the app quits normally.
//!
//! Every launch has its own session name, and holds a lock on `<session>.lock` until its
//! process ends, however it ends. A process id would not do for either: in a Flatpak it is
//! about the same on every launch, and after a restart another program may have it. Versions
//! up to 0.5.3 did name backups by process id; those are still found ([`claim`]).
//!
//! So a backup that is still there at launch, and whose lock is free, is from a session that
//! crashed (or was killed). The next launch asks what to do with it ([`Crash`]). Restoring it
//! opens it as an unsaved project, under the original project's folder when it had one: Save
//! keeps it, closing without saving throws it away. Once open, the backup takes this session's
//! name, so it is not lost if this session crashes too. A backup that does not open stays where
//! it is, and so does one whose question was never answered: the next launch asks again.
//!
//! A recording pass writes its takes straight to disk, and the WAV header gets its sizes
//! only when the pass ends. So while audio is being recorded, `<session>.takes.json` says where
//! the takes go and when the pass began. If the session dies mid-pass, the next launch gives
//! every take it finds there a header that matches the audio that reached the disk
//! ([`repair_take`]) and says where they are.
//!
//! Self-tests and screenshot runs never autosave or recover (no support dir is given).

use crate::controller::Controller;
use dstudio_core::persist;
use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often a project with unsaved changes is backed up.
pub const INTERVAL: Duration = Duration::from_secs(120);

/// What session names start with, so that no version takes one for a process id.
const SESSION_PREFIX: &str = "session-";

/// How long a backup named by process id counts as in use while a process has that id. After
/// that the id was more likely reused, and offering the backup of a copy that does still run
/// loses nothing: its project is open there.
const OLD_BACKUP_IN_USE: Duration = Duration::from_secs(24 * 3600);

/// What `<session>.json` says about the backup next to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    /// The project's folder, or None for a project that was never saved.
    pub project_dir: Option<String>,
    /// When the backup was written (seconds since 1970).
    pub written: u64,
}

/// What `<session>.takes.json` says about a recording pass in progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TakesMeta {
    /// The folder the takes are written to.
    pub dir: String,
    /// When the pass began (seconds since 1970).
    pub started: u64,
}

#[derive(Debug, Default)]
pub struct Autosave {
    /// `<support dir>/Autosave`; None turns autosave off (self-tests, screenshot runs).
    pub dir: Option<PathBuf>,
    /// This session's name and lock, from its first use on ([`Autosave::session`]).
    session: Option<Session>,
    /// What the current backup holds ([`Controller::backup_key`]); None when there is no backup.
    pub saved_rev: Option<(u64, u64)>,
    /// When the project last went from saved to unsaved.
    pub dirty_since: Option<Instant>,
    pub last_write: Option<Instant>,
    /// Overrides [`INTERVAL`] (tests).
    pub interval: Option<Duration>,
    /// `<session>.takes.json` is written (audio is being recorded).
    pub takes_marked: bool,
    /// A backup being written on its own thread, and the revision it holds.
    pub pending: Option<((u64, u64), std::thread::JoinHandle<Result<(), String>>)>,
    /// The question about a crashed session's backups, while it is open.
    pub crash: Option<Crash>,
}

/// "Device quit unexpectedly": what to do with the backups that crashed sessions left. Until it
/// is answered they stay on disk as they are, and no other launch gets them.
#[derive(Debug)]
pub struct Crash {
    /// Newest first; never empty. The question is about the first.
    found: Vec<Leftover>,
    /// What the status line says about repaired takes, once the question is answered.
    takes: Option<String>,
}

impl Crash {
    /// The saved project the newest backup belongs to, if it is still there.
    fn saved_project(&self) -> Option<&Path> {
        let dir = Path::new(self.found[0].meta.project_dir.as_deref()?);
        dir.join(persist::PROJECT_FILE).exists().then_some(dir)
    }

    pub fn message(&self) -> String {
        let Meta { project_dir, written } = &self.found[0].meta;
        let name = project_dir.as_deref().and_then(|d| Path::new(d).file_stem()).map(|n| n.to_string_lossy());
        let project = name.map_or("a project that was never saved".into(), |n| format!("“{n}”"));
        format!("The last autosave of {project} was made {}. Restore it to get your unsaved changes back.", ago(*written))
    }

    /// The button beside "Restore autosave".
    pub fn decline_label(&self) -> &'static str {
        if self.saved_project().is_some() { "Open saved project" } else { "Discard autosave" }
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// This launch of the app: the name its files have, and the lock that says it is running.
#[derive(Debug)]
struct Session {
    name: String,
    /// Locked until the process ends. None when the file could not be made or locked.
    _lock: Option<File>,
}

impl Session {
    fn start(dir: &Path) -> Session {
        let _ = std::fs::create_dir_all(dir);
        let mut id = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        loop {
            id += 1;
            let name = format!("{SESSION_PREFIX}{id}");
            let path = lock_path(dir, &name);
            let file = match std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    eprintln!("autosave: {}: {e}", path.display());
                    return Session { name, _lock: None };
                }
            };
            match file.try_lock() {
                // Another launch may have tidied the file away before it was locked.
                Ok(()) if path.exists() => return Session { name, _lock: Some(file) },
                Ok(()) | Err(TryLockError::WouldBlock) => {}
                // A disk without locks: this session's backup may be offered while it runs.
                Err(TryLockError::Error(e)) => {
                    eprintln!("autosave: cannot lock {}: {e}", path.display());
                    return Session { name, _lock: None };
                }
            }
        }
    }
}

impl Autosave {
    /// The Autosave folder and this session's name in it; None when autosave is off.
    fn session(&mut self) -> Option<(PathBuf, String)> {
        let dir = self.dir.clone()?;
        let session = self.session.get_or_insert_with(|| Session::start(&dir));
        Some((dir, session.name.clone()))
    }
}

/// `<dir>/<session>.dsproj` and `<dir>/<session>.json`.
fn paths(dir: &Path, session: &str) -> (PathBuf, PathBuf) {
    (dir.join(format!("{session}.{}", persist::EXTENSION)), dir.join(format!("{session}.json")))
}

/// `<dir>/<session>.takes.json`.
fn takes_path(dir: &Path, session: &str) -> PathBuf {
    dir.join(format!("{session}.takes.json"))
}

fn lock_path(dir: &Path, session: &str) -> PathBuf {
    dir.join(format!("{session}.lock"))
}

/// Removes the session's backup.
fn remove(dir: &Path, session: &str) {
    let (project, meta) = paths(dir, session);
    let _ = std::fs::remove_file(meta);
    let _ = std::fs::remove_dir_all(project);
}

/// The sessions with a file called `<session><suffix>` in `dir`, apart from `own`.
fn other_sessions(dir: &Path, suffix: &str, own: &str) -> Vec<String> {
    let is_session = |n: &str| n.parse::<u32>().is_ok() || n.strip_prefix(SESSION_PREFIX).is_some_and(|t| t.parse::<u128>().is_ok());
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let names = files.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(suffix)?.to_owned()));
    names.filter(|n| n != own && is_session(n)).collect()
}

/// The right to the files of a session that ended. No other launch gets it while this is held.
#[derive(Debug)]
struct Claim {
    _lock: Option<File>,
}

/// Claims the files of `session`, last written at `written` (seconds since 1970). None when
/// that session is still running; when that can't be told, it counts as ended, so that its
/// work is offered rather than forgotten.
fn claim(dir: &Path, session: &str, written: u64) -> Option<Claim> {
    if let Ok(pid) = session.parse::<u32>() {
        // From a version that named backups by process id. Ours is not that process.
        let recent = now_secs().saturating_sub(written) < OLD_BACKUP_IN_USE.as_secs();
        let in_use = recent && pid != std::process::id() && running(pid);
        return (!in_use).then_some(Claim { _lock: None });
    }
    let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(lock_path(dir, session)) else {
        return Some(Claim { _lock: None });
    };
    match file.try_lock() {
        Ok(()) => Some(Claim { _lock: Some(file) }),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(_)) => Some(Claim { _lock: None }),
    }
}

/// Removes the lock files of ended sessions that left nothing else.
fn remove_old_locks(dir: &Path, own: &str) {
    for name in other_sessions(dir, ".lock", own) {
        let (project, meta) = paths(dir, &name);
        let empty = || !project.exists() && !meta.exists() && !takes_path(dir, &name).exists();
        if empty()
            && let Some(_claim) = claim(dir, &name, 0)
            && empty()
        {
            let _ = std::fs::remove_file(lock_path(dir, &name));
        }
    }
}

/// Size of the header the engine's take writer (`WavFloatWriter`) puts first: RIFF (12),
/// `fmt ` with 32-bit float (26), `fact` (12) and the `data` chunk header (8).
const TAKE_HEADER: u64 = 58;

/// Gives a take cut short by a crash a header that matches the audio on disk: the RIFF,
/// `fact` and `data` sizes, with any partial frame at the end dropped. Some(frames) when the
/// header was rewritten; None when the file is not a take or its header was already right.
pub fn repair_take(path: &Path) -> std::io::Result<Option<u64>> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let len = f.metadata()?.len();
    let mut h = [0u8; TAKE_HEADER as usize];
    if len < TAKE_HEADER || f.read_exact(&mut h).is_err() {
        return Ok(None);
    }
    let u16_at = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    let is_take = &h[0..4] == b"RIFF"
        && &h[8..12] == b"WAVE"
        && &h[12..16] == b"fmt "
        && u32_at(16) == 18
        && u16_at(20) == 3
        && u16_at(34) == 32
        && &h[38..42] == b"fact"
        && &h[50..54] == b"data";
    let channels = u64::from(u16_at(22));
    if !is_take || !(1..=2).contains(&channels) {
        return Ok(None);
    }
    let frame = channels * 4;
    let max_data = u64::from(u32::MAX) - TAKE_HEADER;
    let frames = (len - TAKE_HEADER).min(max_data) / frame;
    let data = frames * frame;
    if u64::from(u32_at(54)) == data && len == TAKE_HEADER + data {
        return Ok(None);
    }
    // Every size fits: data is at most u32::MAX - TAKE_HEADER.
    let (riff, frames32, data32) = ((TAKE_HEADER - 8 + data) as u32, frames as u32, data as u32);
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&riff.to_le_bytes())?;
    f.seek(SeekFrom::Start(46))?;
    f.write_all(&frames32.to_le_bytes())?;
    f.seek(SeekFrom::Start(54))?;
    f.write_all(&data32.to_le_bytes())?;
    f.set_len(TAKE_HEADER + data)?;
    f.sync_all()?;
    Ok(Some(frames))
}

/// Repairs the takes of recording passes that sessions no longer running left unfinished,
/// and forgets those passes: the files repaired, as (path, frames).
fn recover_takes(dir: &Path, own: &str) -> Vec<(PathBuf, u64)> {
    let mut repaired = Vec::new();
    for name in other_sessions(dir, ".takes.json", own) {
        let marker = takes_path(dir, &name);
        let meta = std::fs::read(&marker).ok().and_then(|b| serde_json::from_slice::<TakesMeta>(&b).ok());
        let Some(_claim) = claim(dir, &name, meta.as_ref().map_or(0, |m| m.started)) else { continue };
        if let Some(meta) = meta {
            let started = UNIX_EPOCH + Duration::from_secs(meta.started.saturating_sub(5));
            for take in std::fs::read_dir(&meta.dir).into_iter().flatten().flatten() {
                let p = take.path();
                let is_wav = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav"));
                let recent = take.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= started);
                if is_wav && recent {
                    match repair_take(&p) {
                        Ok(Some(frames)) => repaired.push((p, frames)),
                        Ok(None) => {}
                        Err(err) => eprintln!("autosave: cannot repair {}: {err}", p.display()),
                    }
                }
            }
        }
        let _ = std::fs::remove_file(marker);
    }
    repaired.sort();
    repaired
}

/// A process of this user has the id `pid`. (Another user's process never wrote to our folder.)
#[cfg(unix)]
fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only checks that the process exists; nothing is sent.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[cfg(windows)]
fn running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return false;
    }
    // SAFETY: plain Win32 calls on a handle this function opens and closes.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE as u32;
        CloseHandle(h);
        alive
    }
}

#[cfg(not(any(unix, windows)))]
fn running(_pid: u32) -> bool {
    false
}

/// The project folder's `project.json` was written after `written` (seconds since 1970): it
/// was saved after the backup, so the backup holds nothing newer.
fn saved_after(project_dir: Option<&str>, written: u64) -> bool {
    let Some(dir) = project_dir else { return false };
    let file = Path::new(dir).join(persist::PROJECT_FILE);
    let saved = std::fs::metadata(file).and_then(|m| m.modified()).ok();
    saved.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).is_some_and(|t| t.as_secs() > written)
}

/// A backup whose session ended without removing it.
#[derive(Debug)]
struct Leftover {
    session: String,
    meta: Meta,
    _claim: Claim,
}

/// The backups left by sessions that are no longer running, newest first.
fn leftovers(dir: &Path, own: &str) -> Vec<Leftover> {
    let mut found: Vec<Leftover> = other_sessions(dir, ".json", own)
        .into_iter()
        .filter_map(|session| {
            let (project, meta) = paths(dir, &session);
            let meta: Meta = serde_json::from_slice(&std::fs::read(meta).ok()?).ok()?;
            let _claim = claim(dir, &session, meta.written)?;
            project.join(persist::PROJECT_FILE).exists().then_some(Leftover { session, meta, _claim })
        })
        .collect();
    // A backup its project was saved over (a crash in the moment after Save) is stale.
    found.retain(|l| {
        let stale = saved_after(l.meta.project_dir.as_deref(), l.meta.written);
        if stale {
            remove(dir, &l.session);
        }
        !stale
    });
    found.sort_by_key(|l| std::cmp::Reverse(l.meta.written));
    found
}

/// Gives the backup of `from` to `to` (this session, which has none yet). The note is copied
/// before the project moves, so a crash at any point leaves one of them with a whole backup.
fn adopt(dir: &Path, from: &str, to: &str) -> std::io::Result<()> {
    let (from_project, from_meta) = paths(dir, from);
    let (to_project, to_meta) = paths(dir, to);
    std::fs::copy(&from_meta, &to_meta)?;
    if let Err(e) = std::fs::rename(&from_project, &to_project) {
        let _ = std::fs::remove_file(&to_meta);
        return Err(e);
    }
    let _ = std::fs::remove_file(&from_meta);
    Ok(())
}

/// Writes the backup, the chat in it and the note beside it (on the autosave thread).
fn write_backup(
    project: &dstudio_core::Project,
    chat: &[crate::assistant::panel::Entry],
    project_dir: Option<String>,
    dir: &Path,
    session: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (backup, meta) = paths(dir, session);
    persist::save(project, &backup).map_err(|e| e.to_string())?;
    crate::assistant::chat_file::save(chat, &backup).map_err(|e| e.to_string())?;
    let m = Meta { project_dir, written: now_secs() };
    let tmp = meta.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &meta).map_err(|e| e.to_string())
}

impl Controller {
    /// What a backup of the project as it is now holds: its revision, and the count of changes
    /// made outside the undo history (a plugin's own window), which move no revision.
    pub fn backup_key(&self) -> (u64, u64) {
        (self.doc.revision(), self.doc.outside_edits())
    }

    /// The project was just saved: the backup is out of date, so it goes now.
    pub fn autosave_saved(&mut self) {
        let Some((dir, session)) = self.autosave.session() else { return };
        if let Some((_, write)) = self.autosave.pending.take() {
            let _ = write.join();
        }
        if self.autosave.saved_rev.take().is_some() {
            remove(&dir, &session);
        }
        self.autosave.dirty_since = None;
    }

    /// UI timer: back up the project once it has had unsaved changes for [`INTERVAL`], and
    /// again every interval while it changes; drop the backup once nothing is unsaved. The
    /// write runs on its own thread (a large project takes tens of milliseconds to write).
    pub fn autosave_tick(&mut self) {
        let Some((dir, session)) = self.autosave.session() else { return };
        if self.autosave.takes_marked && !self.rec.recording {
            // The pass ended and the engine finished the takes' headers.
            let _ = std::fs::remove_file(takes_path(&dir, &session));
            self.autosave.takes_marked = false;
        }
        if let Some((rev, write)) = self.autosave.pending.take_if(|(_, w)| w.is_finished()) {
            match write.join() {
                Ok(Ok(())) => self.autosave.saved_rev = Some(rev),
                Ok(Err(e)) => eprintln!("autosave: {e}"),
                Err(_) => eprintln!("autosave: the backup write panicked"),
            }
        }
        if self.autosave.pending.is_some() {
            // One write at a time, and nothing is removed while one is under way.
            return;
        }
        if !self.doc.is_dirty() {
            if self.autosave.saved_rev.take().is_some() {
                remove(&dir, &session);
            }
            self.autosave.dirty_since = None;
            return;
        }
        let now = Instant::now();
        let since = *self.autosave.dirty_since.get_or_insert(now);
        let rev = self.backup_key();
        let interval = self.autosave.interval.unwrap_or(INTERVAL);
        let last = self.autosave.last_write.filter(|t| *t > since).unwrap_or(since);
        // Not while recording: the take joins the project when the pass ends.
        if self.rec.recording || self.autosave.saved_rev == Some(rev) || now.duration_since(last) < interval {
            return;
        }
        self.autosave.last_write = Some(now);
        // Pull plugin states and modulation bases into the model first, as Save does.
        self.prepare_for_save();
        let project = self.project().clone();
        let project_dir = self.project_dir.as_ref().map(|p| p.to_string_lossy().into_owned());
        let chat = self.assistant.settled();
        let write =
            std::thread::Builder::new().name("autosave".into()).spawn(move || write_backup(&project, &chat, project_dir, &dir, &session));
        match write {
            Ok(w) => self.autosave.pending = Some((rev, w)),
            Err(e) => eprintln!("autosave: {e}"),
        }
    }

    /// At a normal quit: let a backup being written finish, then remove everything this session
    /// wrote. What other sessions left stays.
    pub fn autosave_finish(&mut self) {
        if let Some((_, write)) = self.autosave.pending.take() {
            let _ = write.join();
        }
        if let (Some(dir), Some(session)) = (&self.autosave.dir, self.autosave.session.take()) {
            remove(dir, &session.name);
            let _ = std::fs::remove_file(takes_path(dir, &session.name));
            let _ = std::fs::remove_file(lock_path(dir, &session.name));
        }
    }

    /// A recording pass started writing takes to `takes_dir`: note it, so that the next
    /// launch can repair them if this session dies before the pass ends.
    pub fn autosave_mark_recording(&mut self, takes_dir: &Path) {
        let Some((dir, session)) = self.autosave.session() else { return };
        let meta = TakesMeta { dir: takes_dir.to_string_lossy().into_owned(), started: now_secs() };
        let path = takes_path(&dir, &session);
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, serde_json::to_vec(&meta).unwrap_or_default()));
        match written {
            Ok(()) => self.autosave.takes_marked = true,
            Err(e) => eprintln!("autosave: {}: {e}", path.display()),
        }
    }

    /// At launch: repair the takes a crashed session was recording, and ask about the backup it
    /// left. True when there is one to ask about.
    pub fn autosave_recover(&mut self) -> bool {
        let Some((dir, session)) = self.autosave.session() else { return false };
        let takes = takes_note(&recover_takes(&dir, &session));
        let found = leftovers(&dir, &session);
        remove_old_locks(&dir, &session);
        if !found.is_empty() {
            self.autosave.crash = Some(Crash { found, takes });
            self.ui_dirty = true;
            return true;
        }
        if let Some(takes) = takes {
            self.set_notice(format!("Device quit while recording. {takes}"), 20);
            self.ui_dirty = true;
        }
        false
    }

    /// The answer to "Device quit unexpectedly": restore the autosave, or open the project as it
    /// was last saved (a project never saved: start afresh) and throw the autosave away.
    pub fn crash_answer(&mut self, restore: bool) {
        let Some(crash) = self.autosave.crash.take() else { return };
        self.ui_dirty = true;
        let Some((dir, session)) = self.autosave.session() else { return };
        let notice = if restore {
            Some(match self.restore_backup(&dir, &session, crash.found) {
                Ok(when) => format!("Restored your unsaved changes from {when}. Save to keep them."),
                Err(kept) => format!("The autosave can't be opened. It is kept in {}.", kept.display()),
            })
        } else {
            let saved = crash.saved_project().map(Path::to_path_buf);
            if saved.is_some_and(|project| !self.open(&project)) {
                // Neither is thrown away, and the status line says why the project didn't open.
                return;
            }
            remove(&dir, &crash.found[0].session);
            drop(crash.found);
            None
        };
        // The crashed session's lock has nothing left to guard.
        remove_old_locks(&dir, &session);
        let notice: Vec<String> = notice.into_iter().chain(crash.takes).collect();
        if !notice.is_empty() {
            self.set_notice(notice.join(" "), 20);
        }
    }

    /// Opens the newest of `found` that opens: how long ago it was written, in words. Err with
    /// the newest one when none of them does.
    fn restore_backup(&mut self, dir: &Path, own: &str, found: Vec<Leftover>) -> Result<String, PathBuf> {
        let newest = paths(dir, &found[0].session).0;
        // Opened where it is: only a backup that opened becomes this session's, to remove.
        let Some(Leftover { session: from, meta, _claim }) = found.into_iter().find(|l| self.open(&paths(dir, &l.session).0)) else {
            return Err(newest);
        };
        let backup = paths(dir, &from).0;
        // open() remembered the backup as a recent project and made it the project's folder.
        let b = backup.to_string_lossy().into_owned();
        if let Some(i) = self.settings.prefs.recent_projects.iter().position(|p| *p == b) {
            self.settings.prefs.recent_projects.remove(i);
            if i < self.settings.prefs.recent_resolved.len() {
                self.settings.prefs.recent_resolved.remove(i);
            }
            self.save_prefs();
        }
        self.project_dir = meta.project_dir.map(PathBuf::from);
        self.doc.mark_edited();
        match adopt(dir, &from, own) {
            Ok(()) => {
                self.autosave.saved_rev = Some(self.backup_key());
                self.autosave.last_write = Some(Instant::now());
            }
            // The backup stays under its old name, and the next tick due writes one of our own.
            Err(e) => eprintln!("autosave: cannot take over the backup of {from}: {e}"),
        }
        Ok(ago(meta.written))
    }
}

/// What the status line says about takes [`recover_takes`] repaired.
fn takes_note(takes: &[(PathBuf, u64)]) -> Option<String> {
    let (first, _) = takes.first()?;
    let folder = first.parent().map(|p| p.display().to_string()).unwrap_or_default();
    Some(match takes.len() {
        1 => format!("The take being recorded was saved up to the crash, in {folder}: drag it in from there."),
        n => format!("The {n} takes being recorded were saved up to the crash, in {folder}: drag them in from there."),
    })
}

/// How long ago `written` (seconds since 1970) was, in words.
fn ago(written: u64) -> String {
    let ago = now_secs().saturating_sub(written) / 60;
    match ago {
        0 => "less than a minute ago".into(),
        1 => "a minute ago".into(),
        n if n < 120 => format!("{n} minutes ago"),
        n => format!("{} hours ago", n / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::{Autosave, Meta, TakesMeta, adopt, leftovers, paths, recover_takes, remove, repair_take, takes_path};

    /// One timer tick, then another once the backup it started is written.
    fn tick(c: &mut crate::controller::Controller) {
        c.autosave_tick();
        while c.autosave.pending.as_ref().is_some_and(|(_, w)| !w.is_finished()) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        c.autosave_tick();
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dstudio-autosave-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn backup(dir: &std::path::Path, session: &str, written: u64) {
        let (p, m) = paths(dir, session);
        dstudio_core::persist::save(&dstudio_core::Project::default(), &p).unwrap();
        let meta = Meta { project_dir: Some("/songs/a.dsproj".into()), written };
        std::fs::write(m, serde_json::to_vec(&meta).unwrap()).unwrap();
    }

    #[test]
    fn a_change_in_a_plugin_window_is_backed_up_and_save_drops_the_backup_at_once() {
        use crate::controller::Controller;
        use std::sync::Arc;
        let dir = scratch("outside");
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.autosave.dir = Some(dir.clone());
        c.autosave.interval = Some(std::time::Duration::ZERO);
        c.execute(dstudio_core::Command::SetTempo { bpm: 97.0, at: None });
        tick(&mut c);
        let first = c.autosave.saved_rev.expect("a backup");
        // A parameter moved in a plugin's own window: no revision change, still a new backup.
        c.doc.mark_edited();
        tick(&mut c);
        assert_ne!(c.autosave.saved_rev, Some(first), "backed up again");
        assert_eq!(c.autosave.saved_rev, Some(c.backup_key()));
        let backup = paths(&dir, &c.autosave.session().unwrap().1).0;
        assert!(backup.exists());
        c.autosave_mark_recording(&dir);
        c.save_to(&dir.join("Song.dsproj"));
        assert!(!backup.exists(), "gone with the save, before any timer tick");
        assert!(takes_path(&dir, &c.autosave.session().unwrap().1).exists(), "a pass still recording stays noted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_its_project_was_saved_over_is_not_offered() {
        let dir = scratch("stale");
        let song = dir.join("Song.dsproj");
        dstudio_core::persist::save(&dstudio_core::Project::default(), &song).unwrap();
        let dead = "session-5";
        let (p, m) = paths(&dir, dead);
        dstudio_core::persist::save(&dstudio_core::Project::default(), &p).unwrap();
        // Written a minute before the project was last saved.
        let meta = Meta { project_dir: Some(song.to_string_lossy().into_owned()), written: super::now_secs() - 60 };
        std::fs::write(&m, serde_json::to_vec(&meta).unwrap()).unwrap();
        assert!(leftovers(&dir, "session-1").is_empty(), "the save is newer");
        assert!(!p.exists() && !m.exists(), "and the stale backup is removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_from_a_finished_process_is_recovered_and_taken_over() {
        let dir = scratch("leftover");
        let mut own = Autosave { dir: Some(dir.clone()), ..Default::default() };
        let (_, me) = own.session().unwrap();
        // Two dead sessions, one of them from a version that named backups by process id (this
        // one is above any system's limit), and our own backup.
        backup(&dir, "session-1", 100);
        backup(&dir, "2000000002", 200);
        backup(&dir, &me, 300);
        let found = leftovers(&dir, &me);
        let names: Vec<_> = found.iter().map(|l| (l.session.as_str(), l.meta.written)).collect();
        assert_eq!(names, [("2000000002", 200), ("session-1", 100)], "newest first, only from sessions that are gone");
        remove(&dir, &me);
        adopt(&dir, "2000000002", &me).unwrap();
        assert!(!paths(&dir, "2000000002").0.exists() && !paths(&dir, "2000000002").1.exists());
        assert!(dstudio_core::persist::load(&paths(&dir, &me).0).is_ok() && paths(&dir, &me).1.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsaved_changes_are_backed_up_and_the_backup_goes_once_saved() {
        use crate::controller::Controller;
        use std::sync::Arc;
        use std::time::Duration;
        let dir = scratch("tick");
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.autosave.dir = Some(dir.clone());
        c.autosave.interval = Some(Duration::ZERO);
        let backup = paths(&dir, &c.autosave.session().unwrap().1).0;
        tick(&mut c);
        assert!(!backup.exists(), "nothing unsaved: no backup");
        c.execute(dstudio_core::Command::SetTempo { bpm: 97.0, at: None });
        tick(&mut c);
        let saved = dstudio_core::persist::load(&backup).expect("a backup of the unsaved project").project;
        assert_eq!(saved.transport.bpm, 97.0);
        let song = dir.join("Song.dsproj");
        c.save_to(&song);
        tick(&mut c);
        assert!(!backup.exists(), "saved: the backup goes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A take as the engine's `WavFloatWriter` leaves it when the app dies mid-pass: the
    /// header it wrote at the start (every size 0), then the audio that reached the disk.
    fn cut_take(path: &std::path::Path, channels: u16, samples: &[f32], extra: &[u8]) {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&50u32.to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&18u32.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&(48_000 * u32::from(channels) * 4).to_le_bytes());
        b.extend_from_slice(&(channels * 4).to_le_bytes());
        b.extend_from_slice(&32u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(b"fact");
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(b.len(), 58);
        for s in samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b.extend_from_slice(extra);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn a_take_cut_short_gets_a_header_that_matches_its_audio() {
        let dir = scratch("repair");
        let take = dir.join("Audio 1.wav");
        let samples: Vec<f32> = (0..2_000).map(|i| (i as f32 * 0.01).sin()).collect();
        // Half a sample of a frame that was being written when the app died.
        cut_take(&take, 2, &samples, &[1, 2, 3]);
        let (_, _, before) = crate::wavgen::read_wav(&take).unwrap();
        assert!(before.is_empty(), "a cut-short take reads as silence");
        assert_eq!(repair_take(&take).unwrap(), Some(1_000));
        let (rate, ch, after) = crate::wavgen::read_wav(&take).unwrap();
        assert_eq!((rate, ch), (48_000, 2));
        assert_eq!(after, samples, "every whole frame on disk is kept");
        assert_eq!(std::fs::metadata(&take).unwrap().len(), 58 + 8_000, "the partial frame is dropped");
        assert_eq!(repair_take(&take).unwrap(), None, "a take with the right header is left alone");
        let other = dir.join("notes.wav");
        std::fs::write(&other, b"RIFF....WAVEsomething else entirely, longer than a take header").unwrap();
        assert_eq!(repair_take(&other).unwrap(), None, "only the engine's take format is touched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_next_launch_repairs_the_takes_of_a_pass_that_never_ended() {
        let dir = scratch("takes");
        let takes = dir.join("media");
        std::fs::create_dir_all(&takes).unwrap();
        cut_take(&takes.join("Audio 1.wav"), 1, &[0.5; 480], &[]);
        cut_take(&takes.join("Audio 2.wav"), 1, &[0.25; 96], &[]);
        let dead = "session-3";
        let meta = TakesMeta { dir: takes.to_string_lossy().into_owned(), started: super::now_secs() };
        std::fs::write(takes_path(&dir, dead), serde_json::to_vec(&meta).unwrap()).unwrap();
        // This session's own pass is still running: it is not touched.
        let me = "session-4";
        std::fs::write(takes_path(&dir, me), serde_json::to_vec(&meta).unwrap()).unwrap();
        let fixed = recover_takes(&dir, me);
        let names: Vec<_> = fixed.iter().map(|(p, n)| (p.file_name().unwrap().to_string_lossy().into_owned(), *n)).collect();
        assert_eq!(names, vec![("Audio 1.wav".into(), 480), ("Audio 2.wav".into(), 96)]);
        assert!(!takes_path(&dir, dead).exists(), "the finished pass is forgotten");
        assert!(takes_path(&dir, me).exists());
        assert!(recover_takes(&dir, me).is_empty());
        let note = super::takes_note(&fixed).unwrap();
        assert!(note.starts_with("The 2 takes being recorded were saved up to the crash, in "), "{note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crashed_sessions_changes_open_unsaved_and_go_when_declined() {
        use crate::controller::Controller;
        use std::sync::Arc;
        let dir = scratch("recover");
        let dead = "session-4";
        let (p, m) = paths(&dir, dead);
        let mut project = dstudio_core::Project::default();
        project.transport.bpm = 133.0;
        dstudio_core::persist::save(&project, &p).unwrap();
        let meta = Meta { project_dir: Some("/songs/Song.dsproj".into()), written: super::now_secs() - 300 };
        std::fs::write(m, serde_json::to_vec(&meta).unwrap()).unwrap();
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.autosave.dir = Some(dir.clone());
        assert!(c.autosave_recover());
        let crash = c.autosave.crash.as_ref().unwrap();
        assert!(crash.message().starts_with("The last autosave of “Song” was made 5 minutes ago."), "{}", crash.message());
        assert_eq!(crash.decline_label(), "Discard autosave", "the project it belongs to is gone");
        assert_ne!(c.project().transport.bpm, 133.0, "nothing opens before the answer");
        c.crash_answer(true);
        assert_eq!(c.project().transport.bpm, 133.0, "the backup's changes are open");
        assert!(c.doc.is_dirty(), "as unsaved changes");
        assert_eq!(c.project_dir.as_deref(), Some(std::path::Path::new("/songs/Song.dsproj")), "Save goes to the original project");
        let status = c.status_text().unwrap_or_default().to_owned();
        assert!(status.contains("Restored your unsaved changes from 5 minutes ago"), "{status}");
        c.set_background_status("Plugins: 0 found", 4);
        assert_eq!(c.status_text(), Some(status.as_str()), "the launch plugin scan does not hide it");
        let mine = paths(&dir, &c.autosave.session().unwrap().1).0;
        assert!(mine.exists() && !paths(&dir, dead).0.exists(), "this session took the backup over");
        // Don't Save: the changes, and with them the backup, are thrown away.
        c.new_project();
        tick(&mut c);
        assert!(!mine.exists());
        assert!(!c.autosave_recover(), "nothing left to recover");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unanswered_crash_question_comes_back_and_the_saved_project_can_be_opened_instead() {
        let dir = scratch("question");
        let song = dir.join("Song.dsproj");
        let mut first = controller(&dir);
        first.execute(dstudio_core::Command::SetTempo { bpm: 90.0, at: None });
        first.save_to(&song);
        first.execute(dstudio_core::Command::SetTempo { bpm: 97.0, at: None });
        tick(&mut first);
        drop(first); // it crashed
        let mut second = controller(&dir);
        assert!(second.autosave_recover());
        second.autosave_finish(); // quit without an answer
        drop(second);
        let mut third = controller(&dir);
        assert!(third.autosave_recover(), "asked again");
        assert_eq!(third.autosave.crash.as_ref().unwrap().decline_label(), "Open saved project");
        third.crash_answer(false);
        assert_eq!((third.project().transport.bpm, third.doc.is_dirty()), (90.0, false), "as it was last saved");
        third.autosave_finish();
        drop(third);
        assert!(!controller(&dir).autosave_recover(), "the autosave is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn controller(dir: &std::path::Path) -> crate::controller::Controller {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = crate::controller::Controller::new(engine, dstudio_core::Project::default());
        c.autosave.dir = Some(dir.to_path_buf());
        c.autosave.interval = Some(std::time::Duration::ZERO);
        c
    }

    /// In a Flatpak every launch has about the same process id, as these sessions do.
    #[test]
    fn a_crash_is_recovered_by_a_session_with_the_same_process_id_but_not_while_it_runs() {
        let dir = scratch("same-pid");
        let mut first = controller(&dir);
        first.execute(dstudio_core::Command::SetTempo { bpm: 97.0, at: None });
        tick(&mut first);
        assert!(first.autosave.saved_rev.is_some());
        let mut second = controller(&dir);
        assert!(!second.autosave_recover(), "the first session still runs");
        second.autosave_finish();
        drop(first); // no autosave_finish: it crashed
        let mut next = controller(&dir);
        assert!(next.autosave_recover(), "the second session's quit left the backup alone");
        next.crash_answer(true);
        assert_eq!(next.project().transport.bpm, 97.0);
        next.autosave_finish();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "a normal quit leaves nothing behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_from_an_older_version_is_recovered_when_its_process_id_is_in_use_again() {
        let dir = scratch("old-version");
        // 0.5 named backups by process id. This one is ours now.
        let old = std::process::id().to_string();
        let mut project = dstudio_core::Project::default();
        project.transport.bpm = 133.0;
        dstudio_core::persist::save(&project, &dir.join(format!("{old}.dsproj"))).unwrap();
        let meta = Meta { project_dir: None, written: super::now_secs() - 300 };
        std::fs::write(dir.join(format!("{old}.json")), serde_json::to_vec(&meta).unwrap()).unwrap();
        let mut c = controller(&dir);
        assert!(c.autosave_recover());
        c.crash_answer(true);
        assert_eq!(c.project().transport.bpm, 133.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_that_does_not_open_is_kept_at_quit() {
        let dir = scratch("unreadable");
        let backup = dir.join("2000000006.dsproj");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join("project.json"), b"from a newer version").unwrap();
        let meta = Meta { project_dir: None, written: super::now_secs() - 300 };
        std::fs::write(dir.join("2000000006.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        let mut c = controller(&dir);
        assert!(c.autosave_recover());
        c.crash_answer(true);
        assert!(c.status_text().is_some_and(|s| s.contains("can't be opened")));
        c.autosave_finish();
        assert!(backup.join("project.json").exists() && dir.join("2000000006.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
