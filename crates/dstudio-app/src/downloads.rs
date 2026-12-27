//! Settings › Downloads: the models Device can use once they are downloaded, for speech
//! recognition (src/voice.rs) and for splitting a clip into stems (src/clip_render.rs).
//!
//! Each comes from a pinned URL, is checked against a pinned SHA-256 and is kept in `models/`
//! next to the preferences. What uses a model works on this computer; nothing is sent anywhere.

use crate::DownloadRow;
use crate::controller::{Controller, JobResult, sync_model};
use sha2::{Digest, Sha256};
use slint::SharedString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Settings › Downloads in `settings::PAGES`.
pub const DOWNLOADS_PAGE: usize = 6;

/// What there is to download, in the order of the page's rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Download {
    Speech,
    Stems,
}

struct ModelSpec {
    name: &'static str,
    /// What it is for, under the name.
    purpose: &'static str,
    /// The status line once it is downloaded.
    ready: &'static str,
    /// File name under the models folder.
    file: &'static str,
    /// Pinned to one revision of the model repository, so the hash below never changes.
    url: &'static str,
    sha256: &'static str,
    bytes: u64,
    /// Environment variables naming another file, and another address (tests, development).
    file_env: &'static str,
    url_env: &'static str,
}

/// whisper.cpp "base" (multilingual, 8-bit): good accuracy for short requests and fast enough on
/// a laptop's processor.
const SPEECH: ModelSpec = ModelSpec {
    name: "Speech recognition",
    purpose: "For talking to the assistant. It works on this computer: your voice is not sent.",
    ready: "Speech recognition is ready: click the mic in the assistant to talk",
    file: "speech-base-q8_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q8_0.bin",
    sha256: "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9",
    bytes: 81_768_585,
    file_env: "DSTUDIO_SPEECH_MODEL",
    url_env: "DSTUDIO_SPEECH_MODEL_URL",
};

/// Meta's Hybrid Transformer Demucs (MIT), its four-stem version in 16-bit floats.
const STEMS: ModelSpec = ModelSpec {
    name: "Stem splitter",
    purpose: "For splitting an audio clip into drums, bass, vocals and the rest. It works on this computer.",
    ready: "The stem splitter is ready: right-click an audio clip and choose Split into stems",
    file: "stems-htdemucs-f16.gguf",
    url: "https://huggingface.co/cstr/htdemucs-GGUF/resolve/e24b8c69380f69b5ad96d8fa5d0e01b1aa2867db/htdemucs-f16.gguf",
    sha256: "4e7c4dcb8ac6315115848ff642ff8465f56b96d0a8ac7450be82acfc3534f006",
    bytes: 84_329_376,
    file_env: "DSTUDIO_STEM_MODEL",
    url_env: "DSTUDIO_STEM_MODEL_URL",
};

impl Download {
    pub const ALL: [Download; 2] = [Download::Speech, Download::Stems];

    fn spec(self) -> &'static ModelSpec {
        match self {
            Download::Speech => &SPEECH,
            Download::Stems => &STEMS,
        }
    }

    #[cfg(test)]
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    /// Where the model lives: the file its environment variable names, else `models/` next to
    /// the preferences.
    fn path(self) -> Option<PathBuf> {
        let named = std::env::var_os(self.spec().file_env).map(PathBuf::from);
        named.or_else(|| Some(crate::prefs::support_dir()?.join("models").join(self.spec().file)))
    }

    /// The model is there and complete (its size; the hash was checked when it was downloaded).
    /// A file named by the environment variable only has to exist.
    fn is_at(self, path: &Path) -> bool {
        std::fs::metadata(path)
            .is_ok_and(|m| m.is_file() && (std::env::var_os(self.spec().file_env).is_some() || m.len() == self.spec().bytes))
    }
}

struct Running {
    progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Slot {
    running: Option<Running>,
    /// The last download failed: shown in the row until the next try.
    error: Option<String>,
    /// Whether the model is on disk (checked once, then after each download or removal).
    ready: Option<bool>,
    /// TEST: where the model is looked for (the self-test points it at a missing file, so it runs
    /// the same on every machine).
    test_path: Option<PathBuf>,
}

#[derive(Default)]
pub struct Downloads([Slot; 2]);

impl Downloads {
    /// TEST: look for `what` at `path`.
    pub fn look_at(&mut self, what: Download, path: PathBuf) {
        self.0[what as usize] = Slot { test_path: Some(path), ..Slot::default() };
    }

    /// SCREENSHOT-ONLY: as if `what` were on disk.
    pub fn show_ready(&mut self, what: Download) {
        self.0[what as usize].ready = Some(true);
    }

    /// SCREENSHOT-ONLY: as if `bytes` of `what` had arrived.
    pub fn show_progress(&mut self, what: Download, bytes: u64) {
        self.0[what as usize].running = Some(Running { progress: Arc::new(AtomicU64::new(bytes)), cancel: Arc::default() });
    }
}

impl Controller {
    fn download_path(&self, what: Download) -> Option<PathBuf> {
        self.downloads.0[what as usize].test_path.clone().or_else(|| what.path())
    }

    /// The model's file, if it is downloaded.
    pub fn downloaded(&self, what: Download) -> Option<PathBuf> {
        self.download_path(what).filter(|p| what.is_at(p))
    }

    /// The model is downloaded (cached; see `Slot::ready`).
    pub fn is_downloaded(&mut self, what: Download) -> bool {
        let ready = self.downloads.0[what as usize].ready.unwrap_or_else(|| self.downloaded(what).is_some());
        self.downloads.0[what as usize].ready = Some(ready);
        ready
    }

    /// Opens the page to download what is missing, saying why.
    pub fn ask_to_download(&mut self, why: &str) {
        self.set_status(why, 6);
        self.open_settings();
        self.settings_page(DOWNLOADS_PAGE);
    }

    fn download_in_use(&self, what: Download) -> bool {
        match what {
            Download::Speech => !matches!(self.voice.phase, crate::assistant::voice::Phase::Idle),
            Download::Stems => self.clip_render.splitting(),
        }
    }

    /// Every frame: the page redraws while something arrives.
    pub fn downloads_tick(&mut self) {
        self.ui_dirty |= self.downloads.0.iter().any(|s| s.running.is_some());
    }

    /// Download / Cancel / Remove on a model's row.
    pub fn download_action(&mut self, what: Download) {
        self.ui_dirty = true;
        let slot = &mut self.downloads.0[what as usize];
        if let Some(d) = &slot.running {
            d.cancel.store(true, Ordering::Relaxed);
            return;
        }
        slot.error = None;
        let spec = what.spec();
        let Some(path) = self.download_path(what) else {
            self.downloads.0[what as usize].error = Some("Device can't find a folder for downloads on this computer.".into());
            return;
        };
        if what.is_at(&path) {
            if self.download_in_use(what) {
                return;
            }
            self.downloads.0[what as usize].ready = None;
            return match std::fs::remove_file(&path) {
                Ok(()) => self.set_status(format!("{} removed", spec.name), 3),
                Err(e) => self.set_status(format!("Couldn't remove the download: {e}"), 5),
            };
        }
        let (progress, cancel) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let running = Running { progress: progress.clone(), cancel: cancel.clone() };
        let tx = self.jobs_tx.clone();
        let url = std::env::var(spec.url_env).unwrap_or_else(|_| spec.url.to_string());
        let spawned = std::thread::Builder::new().name("model-download".into()).spawn(move || {
            let r = download(&url, spec.sha256, spec.bytes, &path, &progress, &cancel);
            let _ = tx.send(JobResult::Download(what, r));
        });
        let slot = &mut self.downloads.0[what as usize];
        match spawned {
            Ok(_) => {
                slot.running = Some(running);
                self.pending_jobs += 1;
            }
            Err(_) => slot.error = Some("Couldn't start the download.".into()),
        }
    }

    pub fn finish_download(&mut self, what: Download, result: Result<(), String>) {
        let slot = &mut self.downloads.0[what as usize];
        let cancelled = slot.running.take().is_some_and(|d| d.cancel.load(Ordering::Relaxed));
        slot.ready = None;
        self.ui_dirty = true;
        match result {
            Ok(()) => self.set_status(what.spec().ready, 5),
            Err(_) if cancelled => {}
            Err(e) => slot.error = Some(e),
        }
    }

    /// The page's rows.
    pub(crate) fn push_downloads(&self) {
        sync_model(&self.downloads_model, Download::ALL.map(|what| self.download_row(what)).into());
    }

    fn download_row(&self, what: Download) -> DownloadRow {
        let spec = what.spec();
        let size = size_label(spec.bytes);
        let row = |state, button: &str, line, progress| DownloadRow {
            name: spec.name.into(),
            purpose: spec.purpose.into(),
            state,
            button: button.into(),
            line: SharedString::from(line),
            progress,
        };
        let slot = &self.downloads.0[what as usize];
        if let Some(d) = &slot.running {
            let got = d.progress.load(Ordering::Relaxed);
            let part = (got as f64 / spec.bytes as f64).clamp(0.0, 1.0) as f32;
            return row(1, "Cancel", format!("Downloading… {} of {size}", size_label(got)), part);
        }
        if slot.ready.unwrap_or_else(|| self.downloaded(what).is_some()) {
            return row(2, "Remove", format!("Downloaded · {size}"), 1.0);
        }
        row(0, "Download", slot.error.clone().unwrap_or_else(|| format!("Not downloaded · {size}")), 0.0)
    }
}

/// "82 MB".
fn size_label(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round() as u64)
}

/// Downloads `url` to `dest`, checking its size and SHA-256. Writes to `dest.part` and renames
/// it only when the hash matches, so a failed, cancelled or corrupt download leaves nothing at
/// `dest` (and removes the part file). `progress` receives the bytes received so far.
fn download(url: &str, sha256: &str, bytes: u64, dest: &Path, progress: &AtomicU64, cancel: &AtomicBool) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1:") {
        return Err("Downloads must use HTTPS.".into());
    }
    let dir = dest.parent().ok_or("The download folder is missing.")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let part = dest.with_extension("part");
    let result = fetch_to(url, sha256, bytes, &part, progress, cancel);
    match result {
        Ok(()) => std::fs::rename(&part, dest).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            format!("Couldn't save the download: {e}")
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

fn fetch_to(url: &str, sha256: &str, bytes: u64, part: &Path, progress: &AtomicU64, cancel: &AtomicBool) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .user_agent(format!("Device/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|_| "Couldn't connect. Check your internet connection and try again.".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("The download failed (HTTP {}). Try again later.", resp.status().as_u16()));
    }
    let mut body = resp.into_body();
    let mut reader = body.with_config().limit(bytes + 1).reader();
    let mut file = std::fs::File::create(part).map_err(|e| format!("Couldn't save the download: {e}"))?;
    let mut hash = Sha256::new();
    let mut got = 0u64;
    let mut buf = vec![0u8; 1 << 16];
    progress.store(0, Ordering::Relaxed);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".into());
        }
        let n = reader.read(&mut buf).map_err(|_| "The download was interrupted. Try again.".to_string())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > bytes {
            return Err("The download is not the expected file.".into());
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Couldn't save the download: {e}"))?;
        progress.store(got, Ordering::Relaxed);
    }
    file.sync_all().map_err(|e| format!("Couldn't save the download: {e}"))?;
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != bytes || hex != sha256 {
        return Err("The download is damaged or not the expected file. Try again.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_shown_in_whole_megabytes() {
        assert_eq!(size_label(81_768_585), "82 MB");
    }

    /// A one-shot HTTP server on 127.0.0.1 that answers every request with `body`.
    fn serve(body: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut req = [0u8; 2048];
                let _ = s.read(&mut req);
                let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://{addr}/model.bin")
    }

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn download_keeps_a_good_file_and_removes_a_bad_one() {
        let dir = std::env::temp_dir().join(format!("dstudio-download-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dest = dir.join("m.bin");
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let (progress, cancel) = (AtomicU64::new(0), AtomicBool::new(false));

        let url = serve(body.clone());
        download(&url, &sha(&body), body.len() as u64, &dest, &progress, &cancel).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(progress.load(Ordering::Relaxed), body.len() as u64);
        std::fs::remove_file(&dest).unwrap();

        let url = serve(body.clone());
        let err = download(&url, &sha(b"other"), body.len() as u64, &dest, &progress, &cancel).unwrap_err();
        assert!(err.contains("damaged"), "{err}");
        assert!(!dest.exists() && !dest.with_extension("part").exists());

        let url = serve(body.clone());
        cancel.store(true, Ordering::Relaxed);
        assert!(download(&url, &sha(&body), body.len() as u64, &dest, &progress, &cancel).is_err());
        assert!(!dest.exists() && !dest.with_extension("part").exists());

        assert!(download("ftp://example.com/x", "", 1, &dest, &progress, &cancel).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
