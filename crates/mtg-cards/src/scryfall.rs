//! Scryfall HTTP client with rate limiting, backoff, and progress reporting.

use std::fs::File;
use std::io::{Read, Write};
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

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub file_index: usize,
    pub file_count: usize,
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
        let config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .build();
        let agent = ureq::Agent::new_with_config(config);
        Self {
            base_url,
            agent,
            limiter,
            image_slots: Arc::new(DownloadSlots::new(MAX_CONCURRENT_IMAGE_DOWNLOADS)),
        }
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

    /// Downloads a file from url to dest_path atomically, reporting progress via callback.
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
        // Files on scryfall.io or configured base have no rate limit
        let mut response = self
            .agent
            .get(url)
            .header("User-Agent", &Self::user_agent())
            .header("Accept", "*/*")
            .call()
            .map_err(|e| format!("Download request to {url} failed: {e}"))?;

        if response.status() == 429 {
            self.on_429();
            return Err("Scryfall returned HTTP 429: Too Many Requests.".to_string());
        }

        if response.status() != 200 {
            return Err(format!(
                "Download from {url} returned HTTP status {}",
                response.status()
            ));
        }

        let content_length: Option<u64> = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let parent_dir = dest_path
            .parent()
            .ok_or_else(|| "Destination path has no parent directory".to_string())?;
        std::fs::create_dir_all(parent_dir)
            .map_err(|e| format!("Failed to create download directory: {e}"))?;

        // Write to a temporary file in the same directory, then rename
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_path = parent_dir.join(format!(".tmp-{}-{}.download", std::process::id(), nanos));

        let mut file = File::create(&temp_path)
            .map_err(|e| format!("Failed to create temp download file: {e}"))?;

        let mut reader = response.body_mut().as_reader();
        let mut buffer = [0u8; 64 * 1024];
        let mut bytes_done = 0u64;

        on_progress(DownloadProgress {
            bytes_done: 0,
            bytes_total: content_length,
            file_index,
            file_count,
        });

        let mut last_progress_report = Instant::now();

        loop {
            let n = reader
                .read(&mut buffer)
                .map_err(|e| format!("Error reading download stream: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])
                .map_err(|e| format!("Error writing download file: {e}"))?;
            bytes_done += n as u64;

            if last_progress_report.elapsed() >= Duration::from_millis(100) {
                on_progress(DownloadProgress {
                    bytes_done,
                    bytes_total: content_length,
                    file_index,
                    file_count,
                });
                last_progress_report = Instant::now();
            }
        }

        file.flush()
            .map_err(|e| format!("Failed to flush download file: {e}"))?;
        drop(file);

        on_progress(DownloadProgress {
            bytes_done,
            bytes_total: content_length,
            file_index,
            file_count,
        });

        // Atomic rename
        std::fs::rename(&temp_path, dest_path).map_err(|e| {
            let _ = std::fs::remove_file(&temp_path);
            format!("Failed to rename temporary download file: {e}")
        })?;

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
