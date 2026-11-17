//! Scryfall HTTP client with rate limiting, backoff, and progress reporting.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointClass {
    NamedOrSearch,
    Manifest,
    General,
}

impl EndpointClass {
    pub fn min_spacing(&self) -> Duration {
        match self {
            EndpointClass::NamedOrSearch => Duration::from_millis(500),
            EndpointClass::Manifest => Duration::from_millis(6000),
            EndpointClass::General => Duration::from_millis(100),
        }
    }
}

pub struct RateLimiter {
    last_named: Instant,
    last_manifest: Instant,
    last_general: Instant,
    blocked_until: Option<Instant>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        let past = Instant::now() - Duration::from_secs(100);
        Self {
            last_named: past,
            last_manifest: past,
            last_general: past,
            blocked_until: None,
        }
    }
}

impl RateLimiter {
    pub fn check_and_wait(&mut self, class: EndpointClass) -> Result<(), String> {
        let now = Instant::now();
        if let Some(until) = self.blocked_until {
            if now < until {
                let remaining = until.duration_since(now).as_secs();
                return Err(format!(
                    "Scryfall rate limit reached (HTTP 429). In a 60-second cooldown period ({remaining}s remaining)."
                ));
            } else {
                self.blocked_until = None;
            }
        }

        let (last_call, min_space) = match class {
            EndpointClass::NamedOrSearch => (self.last_named, class.min_spacing()),
            EndpointClass::Manifest => (self.last_manifest, class.min_spacing()),
            EndpointClass::General => (self.last_general, class.min_spacing()),
        };

        let elapsed = now.duration_since(last_call);
        if elapsed < min_space {
            std::thread::sleep(min_space - elapsed);
        }

        let updated_now = Instant::now();
        match class {
            EndpointClass::NamedOrSearch => self.last_named = updated_now,
            EndpointClass::Manifest => self.last_manifest = updated_now,
            EndpointClass::General => self.last_general = updated_now,
        }

        Ok(())
    }

    pub fn handle_status_429(&mut self) {
        self.blocked_until = Some(Instant::now() + Duration::from_secs(60));
    }
}

/// What a card data update is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum UpdatePhase {
    /// Downloading the bulk files.
    Downloading,
    /// Building the card database from the bulk files.
    Importing,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub phase: UpdatePhase,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub file_index: usize,
    pub file_count: usize,
}

/// How long a request may receive no data before it counts as stalled.
pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(30);
/// How many times a bulk file download resumes after a stall or a dropped connection.
pub const DOWNLOAD_RETRIES: u32 = 3;
/// The pause before the first resume. Each later resume waits one more of it.
const DEFAULT_RETRY_BACKOFF: Duration = Duration::from_secs(2);

/// The position of one bulk file download, kept across resumes.
struct DownloadState {
    bytes_done: u64,
    bytes_total: Option<u64>,
    file_index: usize,
    file_count: usize,
}

impl DownloadState {
    fn progress(&self) -> DownloadProgress {
        DownloadProgress {
            phase: UpdatePhase::Downloading,
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
            file_index: self.file_index,
            file_count: self.file_count,
        }
    }
}

/// Why one download request did not finish the file.
enum AttemptError {
    /// A stall, a dropped connection or a server error. The download resumes.
    Retryable(String),
    /// An error that a new request does not fix.
    Fatal(String),
}

fn header_u64(response: &ureq::http::Response<ureq::Body>, name: &str) -> Option<u64> {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
}

/// An HTTP agent that gives up on a connection that sends no data for `stall_timeout`.
fn build_agent(stall_timeout: Duration) -> ureq::Agent {
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .timeout_resolve(Some(stall_timeout))
        .timeout_connect(Some(stall_timeout))
        .timeout_recv_response(Some(stall_timeout))
        .timeout_per_read(Some(stall_timeout))
        .timeout_per_write(Some(stall_timeout))
        .build();
    ureq::Agent::new_with_config(config)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BulkDataItem {
    pub id: String,
    pub r#type: String,
    pub updated_at: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub jsonl_download_uri: String,
    pub compressed_size: Option<u64>,
}

/// The most image downloads that run at the same time.
pub const MAX_CONCURRENT_IMAGE_DOWNLOADS: usize = 4;

/// A counting semaphore for blocking threads, which limits the image downloads that run at once.
struct DownloadSlots {
    in_use: Mutex<usize>,
    freed: Condvar,
    capacity: usize,
}

impl DownloadSlots {
    fn new(capacity: usize) -> Self {
        Self {
            in_use: Mutex::new(0),
            freed: Condvar::new(),
            capacity,
        }
    }

    fn acquire(&self) -> DownloadSlot<'_> {
        let mut in_use = self.in_use.lock().unwrap_or_else(|e| e.into_inner());
        while *in_use >= self.capacity {
            in_use = self.freed.wait(in_use).unwrap_or_else(|e| e.into_inner());
        }
        *in_use += 1;
        DownloadSlot { slots: self }
    }
}

/// Releases its download slot when dropped.
struct DownloadSlot<'a> {
    slots: &'a DownloadSlots,
}

impl Drop for DownloadSlot<'_> {
    fn drop(&mut self) {
        let mut in_use = self.slots.in_use.lock().unwrap_or_else(|e| e.into_inner());
        *in_use -= 1;
        self.slots.freed.notify_one();
    }
}

#[derive(Clone)]
pub struct ScryfallClient {
    base_url: String,
    agent: ureq::Agent,
    limiter: Arc<Mutex<RateLimiter>>,
    image_slots: Arc<DownloadSlots>,
    stall_timeout: Duration,
    retry_backoff: Duration,
}

impl ScryfallClient {
    pub fn new(base_url: Option<&str>) -> Self {
        Self::with_shared_limiter(base_url, Arc::new(Mutex::new(RateLimiter::default())))
    }

    pub fn with_shared_limiter(base_url: Option<&str>, limiter: Arc<Mutex<RateLimiter>>) -> Self {
        let base_url = base_url
            .unwrap_or("https://api.scryfall.com")
            .trim_end_matches('/')
            .to_string();
        Self {
            base_url,
            agent: build_agent(DEFAULT_STALL_TIMEOUT),
            limiter,
            image_slots: Arc::new(DownloadSlots::new(MAX_CONCURRENT_IMAGE_DOWNLOADS)),
            stall_timeout: DEFAULT_STALL_TIMEOUT,
            retry_backoff: DEFAULT_RETRY_BACKOFF,
        }
    }

    /// Sets how long a request may receive no data before it counts as stalled, and the pause
    /// before a download resumes. Tests use short values.
    pub fn with_stall_timeout(mut self, stall_timeout: Duration, retry_backoff: Duration) -> Self {
        self.agent = build_agent(stall_timeout);
        self.stall_timeout = stall_timeout;
        self.retry_backoff = retry_backoff;
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn user_agent() -> String {
        format!("MTGSim/{}", mtg_core::ENGINE_VERSION)
    }

    fn rate_limit(&self, class: EndpointClass) -> Result<(), String> {
        let mut guard = self
            .limiter
            .lock()
            .map_err(|_| "Failed to lock Scryfall rate limiter".to_string())?;
        guard.check_and_wait(class)
    }

    fn on_429(&self) {
        if let Ok(mut guard) = self.limiter.lock() {
            guard.handle_status_429();
        }
    }

    /// Fetches the list of bulk data files from /bulk-data.
    pub fn get_bulk_data(&self) -> Result<Vec<BulkDataItem>, String> {
        self.rate_limit(EndpointClass::General)?;

        let url = format!("{}/bulk-data", self.base_url);
        let mut response = self
            .agent
            .get(&url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("Failed to call Scryfall /bulk-data: {e}"))?;

        if response.status() == 429 {
            self.on_429();
            return Err("Scryfall returned HTTP 429: Too Many Requests.".to_string());
        }

        if response.status() != 200 {
            return Err(format!(
                "Scryfall /bulk-data returned HTTP status {}",
                response.status()
            ));
        }

        let mut body = String::new();
        response
            .body_mut()
            .as_reader()
            .read_to_string(&mut body)
            .map_err(|e| format!("Failed to read /bulk-data body: {e}"))?;

        let val: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("Invalid JSON from /bulk-data: {e}"))?;

        let data = val
            .get("data")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "Missing 'data' array in /bulk-data response".to_string())?;

        let mut items = Vec::new();
        for item in data {
            if let Ok(b) = serde_json::from_value::<BulkDataItem>(item.clone()) {
                items.push(b);
            }
        }

        Ok(items)
    }

    /// Looks up a card by exact name using /cards/named?exact=.
    pub fn lookup_named(&self, exact: &str) -> Result<Option<serde_json::Value>, String> {
        self.rate_limit(EndpointClass::NamedOrSearch)?;

        let encoded = urlencoding::encode(exact);
        let url = format!("{}/cards/named?exact={}", self.base_url, encoded);

        let mut response = self
            .agent
            .get(&url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("Lookup request failed: {e}"))?;

        if response.status() == 429 {
            self.on_429();
            return Err("Scryfall returned HTTP 429: Too Many Requests.".to_string());
        }

        if response.status() == 404 {
            return Ok(None);
        }

        if response.status() != 200 {
            return Err(format!(
                "Lookup for '{exact}' returned HTTP status {}",
                response.status()
            ));
        }

        let mut body = String::new();
        response
            .body_mut()
            .as_reader()
            .read_to_string(&mut body)
            .map_err(|e| format!("Failed to read lookup response body: {e}"))?;

        let val: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("Invalid JSON from lookup response: {e}"))?;

        Ok(Some(val))
    }

    /// Looks up a card by set and collector number using /cards/{set}/{number}.
    pub fn lookup_set_number(
        &self,
        set: &str,
        number: &str,
    ) -> Result<Option<serde_json::Value>, String> {
        self.rate_limit(EndpointClass::General)?;

        let url = format!(
            "{}/cards/{}/{}",
            self.base_url,
            urlencoding::encode(set),
            urlencoding::encode(number)
        );

        let mut response = self
            .agent
            .get(&url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("Set/number lookup request failed: {e}"))?;

        if response.status() == 429 {
            self.on_429();
            return Err("Scryfall returned HTTP 429: Too Many Requests.".to_string());
        }

        if response.status() == 404 {
            return Ok(None);
        }

        if response.status() != 200 {
            return Err(format!(
                "Lookup for '{set}/{number}' returned HTTP status {}",
                response.status()
            ));
        }

        let mut body = String::new();
        response
            .body_mut()
            .as_reader()
            .read_to_string(&mut body)
            .map_err(|e| format!("Failed to read lookup response: {e}"))?;

        let val: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("Invalid JSON from set/number response: {e}"))?;

        Ok(Some(val))
    }

    /// Downloads a file from `url` to `dest_path`, reporting progress through the callback.
    ///
    /// The file goes to a temporary name and is renamed when it is complete. When the connection
    /// stalls or closes early, the download resumes where it stopped, with an HTTP range request,
    /// up to [`DOWNLOAD_RETRIES`] times.
    pub fn download_file<F>(
        &self,
        url: &str,
        dest_path: &Path,
        file_index: usize,
        file_count: usize,
        on_progress: F,
    ) -> Result<(), String>
    where
        F: Fn(DownloadProgress),
    {
        let parent_dir = dest_path
            .parent()
            .ok_or_else(|| "Destination path has no parent directory".to_string())?;
        std::fs::create_dir_all(parent_dir)
            .map_err(|e| format!("Failed to create download directory: {e}"))?;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_path = parent_dir.join(format!(".tmp-{}-{}.download", std::process::id(), nanos));

        let result = self.download_to_temp(url, &temp_path, file_index, file_count, &on_progress);
        if let Err(err) = result {
            let _ = std::fs::remove_file(&temp_path);
            return Err(err);
        }

        std::fs::rename(&temp_path, dest_path).map_err(|e| {
            let _ = std::fs::remove_file(&temp_path);
            format!("Failed to rename temporary download file: {e}")
        })
    }

    fn download_to_temp(
        &self,
        url: &str,
        temp_path: &Path,
        file_index: usize,
        file_count: usize,
        on_progress: &dyn Fn(DownloadProgress),
    ) -> Result<(), String> {
        let mut file = File::create(temp_path)
            .map_err(|e| format!("Failed to create temp download file: {e}"))?;
        let mut state = DownloadState {
            bytes_done: 0,
            bytes_total: None,
            file_index,
            file_count,
        };

        let mut retries = 0;
        loop {
            match self.download_attempt(url, &mut file, &mut state, on_progress) {
                Ok(()) => break,
                Err(AttemptError::Fatal(message)) => return Err(message),
                Err(AttemptError::Retryable(message)) => {
                    retries += 1;
                    if retries > DOWNLOAD_RETRIES {
                        return Err(format!(
                            "The download stopped at {} of {} bytes and did not resume after {DOWNLOAD_RETRIES} tries: {message}",
                            state.bytes_done,
                            state
                                .bytes_total
                                .map_or_else(|| "unknown".to_string(), |t| t.to_string()),
                        ));
                    }
                    std::thread::sleep(self.retry_backoff * retries);
                }
            }
        }

        file.flush()
            .map_err(|e| format!("Failed to flush download file: {e}"))
    }

    /// One request for the rest of the file. Bytes already on disk are kept, and a range request
    /// asks only for the bytes after them.
    fn download_attempt(
        &self,
        url: &str,
        file: &mut File,
        state: &mut DownloadState,
        on_progress: &dyn Fn(DownloadProgress),
    ) -> Result<(), AttemptError> {
        let mut request = self
            .agent
            .get(url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "*/*");
        if state.bytes_done > 0 {
            request = request.header("Range", &format!("bytes={}-", state.bytes_done));
        }
        let mut response = request
            .call()
            .map_err(|e| AttemptError::Retryable(format!("the request failed: {e}")))?;

        match response.status().as_u16() {
            200 => {
                // A full response to a range request means that the server ignored the range.
                if state.bytes_done > 0 {
                    file.set_len(0)
                        .and_then(|()| file.seek(SeekFrom::Start(0)).map(|_| ()))
                        .map_err(|e| {
                            AttemptError::Fatal(format!("Failed to reset download file: {e}"))
                        })?;
                    state.bytes_done = 0;
                }
                state.bytes_total = header_u64(&response, "content-length");
            }
            206 => {
                // "Content-Range: bytes 100-199/5422271" carries the size of the whole file.
                if let Some(total) = response
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.rsplit('/').next())
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    state.bytes_total = Some(total);
                }
            }
            429 => {
                self.on_429();
                return Err(AttemptError::Fatal(
                    "Scryfall returned HTTP 429: Too Many Requests.".to_string(),
                ));
            }
            status if status >= 500 => {
                return Err(AttemptError::Retryable(format!(
                    "the server returned HTTP {status}"
                )));
            }
            status => {
                return Err(AttemptError::Fatal(format!(
                    "Download from {url} returned HTTP status {status}"
                )));
            }
        }

        on_progress(state.progress());
        let mut reader = response.body_mut().as_reader();
        let mut buffer = [0u8; 64 * 1024];
        let mut last_progress_report = Instant::now();
        loop {
            let n = reader.read(&mut buffer).map_err(|e| {
                AttemptError::Retryable(format!(
                    "no data arrived for {} seconds ({e})",
                    self.stall_timeout.as_secs()
                ))
            })?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])
                .map_err(|e| AttemptError::Fatal(format!("Error writing download file: {e}")))?;
            state.bytes_done += n as u64;

            if last_progress_report.elapsed() >= Duration::from_millis(100) {
                on_progress(state.progress());
                last_progress_report = Instant::now();
            }
        }
        on_progress(state.progress());

        // A body that ends before the whole file means that the connection closed early.
        if let Some(total) = state.bytes_total
            && state.bytes_done < total
        {
            return Err(AttemptError::Retryable(
                "the connection closed before the end of the file".to_string(),
            ));
        }
        Ok(())
    }

    /// Downloads image bytes, with at most [`MAX_CONCURRENT_IMAGE_DOWNLOADS`] downloads at once
    /// across all clones of this client.
    pub fn download_image_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let _slot = self.image_slots.acquire();
        let mut response = self
            .agent
            .get(url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "image/*,*/*")
            .call()
            .map_err(|e| format!("Image download request failed: {e}"))?;

        if response.status() == 429 {
            self.on_429();
            return Err("Scryfall returned HTTP 429: Too Many Requests.".to_string());
        }

        if response.status() != 200 {
            return Err(format!(
                "Image download returned HTTP status {}",
                response.status()
            ));
        }

        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Failed to read image bytes: {e}"))?;

        Ok(bytes)
    }
}

mod urlencoding {
    pub fn encode(s: &str) -> String {
        let mut result = String::with_capacity(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
                result.push(b as char);
            } else {
                result.push_str(&format!("%{:02X}", b));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn download_slots_never_exceed_capacity() {
        let slots = Arc::new(DownloadSlots::new(MAX_CONCURRENT_IMAGE_DOWNLOADS));
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..16)
            .map(|_| {
                let slots = Arc::clone(&slots);
                let running = Arc::clone(&running);
                let peak = Arc::clone(&peak);
                std::thread::spawn(move || {
                    let _slot = slots.acquire();
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(20));
                    running.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("download thread panicked");
        }

        assert!(peak.load(Ordering::SeqCst) <= MAX_CONCURRENT_IMAGE_DOWNLOADS);
        assert_eq!(*slots.in_use.lock().expect("lock"), 0);
    }
}
