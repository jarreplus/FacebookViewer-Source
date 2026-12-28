use crate::{
    ui::{alert, wide},
    web::Web,
    App,
};
use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*};

const MB: u64 = 1024 * 1024;
const LIMIT: u64 = 100 * MB;

fn directory_size(dir: &Path) -> io::Result<u64> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut bytes = 0;
    for entry in entries {
        let entry = entry?;
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            continue;
        }
        if meta.is_file() {
            bytes += meta.len();
        } else if meta.is_dir() {
            bytes += directory_size(&entry.path())?;
        }
    }
    Ok(bytes)
}

fn usage(settings: &Path) -> io::Result<[u64; 3]> {
    let size = |profile: &str| -> io::Result<u64> {
        let root = settings.with_file_name(profile).join("EBWebView/Default");
        Ok(directory_size(&root.join("Cache"))? + directory_size(&root.join("Code Cache"))?)
    };
    Ok([size("Browser")?, size("Reader")?, size("ChatGPT")?])
}

pub struct Job {
    before: u64,
    started: Instant,
    pending: Vec<Receiver<bool>>,
    failed: bool,
    // Keep auxiliary profiles alive until their callbacks finish.
    auxiliary: Vec<Web>,
    pub closing: bool,
}

impl App {
    pub unsafe fn start_cache(&mut self, closing: bool) {
        let owner = self.ui.settings;
        let Ok([browser, reader, chat]) = usage(&self.settings) else {
            trace!("캐시 용량 측정 실패 자동={closing}");
            if !closing {
                alert(owner, tr!(cannot_measure_cache));
            }
            return;
        };
        let before = browser + reader + chat;
        if closing && before <= LIMIT {
            trace!("캐시 유지 용량_바이트={before} 기준_바이트={LIMIT}");
            return;
        }
        if !closing {
            if before == 0 {
                alert(owner, tr!(cache_is_empty));
                return;
            }
            let prompt = tr!(
                clear_mb_of_cache_login_and_settings,
                format!("{:.1}", before as f64 / MB as f64)
            );
            if MessageBoxW(
                owner,
                wide(&prompt).as_ptr(),
                wide(tr!(clear_cache)).as_ptr(),
                MB_YESNO | MB_DEFBUTTON2,
            ) != IDYES
            {
                trace!("캐시 삭제 취소");
                return;
            }
        }
        self.translation.clear();
        trace!("캐시 삭제 시작 자동={closing} 이전_바이트={before} Facebook_바이트={browser} 기사_바이트={reader} ChatGPT_바이트={chat}");
        let mut job = Job {
            before,
            closing,
            started: Instant::now(),
            pending: Vec::new(),
            failed: false,
            auxiliary: Vec::new(),
        };
        if browser > 0 {
            match self.web.clear_cache() {
                Ok(rx) => job.pending.push(rx),
                Err(_) => job.failed = true,
            }
        }
        for (profile, bytes) in [("Reader", reader), ("ChatGPT", chat)] {
            if bytes == 0 {
                continue;
            }
            let parent = windows::Win32::Foundation::HWND(self.ui.browser);
            let Ok(web) = Web::new(parent, &self.settings.with_file_name(profile)) else {
                job.failed = true;
                continue;
            };
            match web.clear_cache() {
                Ok(rx) => job.pending.push(rx),
                Err(_) => job.failed = true,
            }
            job.auxiliary.push(web);
        }
        self.cache = Some(job);
    }

    // Poll on the UI timer so WebView2 can deliver callbacks on the same STA.
    pub unsafe fn poll_cache(&mut self) -> bool {
        let Some(mut job) = self.cache.take() else {
            return false;
        };
        job.pending.retain(|rx| match rx.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(true) => false,
            _ => {
                job.failed = true;
                false
            }
        });
        if !job.pending.is_empty() && job.started.elapsed() < Duration::from_secs(12) {
            self.cache = Some(job);
            return false;
        }
        let after = usage(&self.settings)
            .ok()
            .map(|sizes| sizes.into_iter().sum::<u64>());
        let ok = !job.failed && job.pending.is_empty() && after.is_some();
        trace!(
            "캐시 삭제 완료 자동={} 성공={ok} 이전_바이트={} 이후_바이트={} 시간초과={} 경과_ms={}",
            job.closing,
            job.before,
            after.map_or_else(|| "측정실패".to_owned(), |n| n.to_string()),
            !job.pending.is_empty(),
            job.started.elapsed().as_millis()
        );
        if !job.closing {
            let msg = match after {
                Some(n) if ok => tr!(
                    cache_cleared_mb_before_mb_after,
                    format!("{:.1}", job.before as f64 / MB as f64),
                    format!("{:.1}", n as f64 / MB as f64)
                ),
                _ => tr!(cannot_clear_cache_retry_later).to_owned(),
            };
            alert(self.ui.settings, &msg);
            SetFocus(self.ui.clear_cache);
        }
        job.closing
    }
}
