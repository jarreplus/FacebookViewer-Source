use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static FAILED: AtomicBool = AtomicBool::new(false);

const LOG_LIMIT: u64 = 5 * 1024 * 1024;
fn log_file() -> io::Result<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(ROOT.get().unwrap().join("diagnostic.log"))
}
struct Session {
    log: File,
    bytes: u64,
    marker: File,
    path: PathBuf,
}

impl Session {
    fn write(&mut self, entry: &str) -> io::Result<()> {
        if self.bytes >= LOG_LIMIT {
            let root = ROOT.get().unwrap();
            // Windows allows rename of a shared file. Keep writing the existing
            // handle if another process has the file locked.
            let path = root.join("diagnostic.log");
            let backup = root.join("diagnostic.previous.log");
            if fs::rename(&path, &backup).is_ok() {
                match log_file() {
                    Ok(file) => self.log = file,
                    Err(error) => {
                        let _ = fs::rename(backup, path);
                        return Err(error);
                    }
                }
                self.bytes = 0;
            } else {
                self.bytes = LOG_LIMIT - 65536;
            }
        }
        self.log.write_all(entry.as_bytes())?;
        self.bytes += entry.len() as u64;
        Ok(())
    }
}

fn data() -> PathBuf {
    ROOT.get()
        .expect("diagnostics initialized")
        .join("ViewerData")
}

fn line(message: fmt::Arguments<'_>) -> String {
    let mut t = Default::default();
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} [PID {} {:?}] {}\r\n",
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        t.wMilliseconds,
        std::process::id(),
        std::thread::current().id(),
        message
    )
}

// Only pass fixed event names, counters and codes. Never format web or user data.
pub fn record(message: fmt::Arguments<'_>) {
    if let Ok(mut slot) = SESSION.lock() {
        if let Some(session) = slot.as_mut() {
            if session.write(&line(message)).is_err() {
                FAILED.store(true, Ordering::Relaxed);
            }
        }
    }
}
pub fn write_failed() -> bool {
    FAILED.swap(false, Ordering::Relaxed)
}
pub fn enabled() -> bool {
    SESSION.lock().is_ok_and(|s| s.is_some())
}

fn open() -> io::Result<Session> {
    let mut log = log_file()?;
    let dir = data().join("Diagnostics");
    fs::create_dir_all(&dir)?;
    // Live markers deny sharing. A process that died cannot hold its marker open.
    for entry in fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        let Some(pid) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if path.extension().is_some_and(|ext| ext == "running")
            && entry.metadata().is_ok_and(|m| m.is_file() && m.len() == 14)
            && fs::read(&path).is_ok_and(|bytes| bytes == b"FacebookViewer")
        {
            log.write_all(
                line(format_args!(
                    "경고 이전 실행 정상 종료 기록 없음 이전_PID={pid} (충돌 또는 강제 종료 가능)"
                ))
                .as_bytes(),
            )?;
            fs::remove_file(path)?;
        }
    }
    let path = dir.join(format!("{}.running", std::process::id()));
    let mut marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&path)?;
    if let Err(error) = marker.write_all(b"FacebookViewer") {
        drop(marker);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(Session {
        bytes: log.metadata()?.len(),
        log,
        marker,
        path,
    })
}
fn close(session: Session) {
    drop(session.marker);
    let _ = fs::remove_file(session.path);
}

pub fn init(root: &Path, on: bool) -> io::Result<()> {
    let _ = ROOT.set(root.to_owned());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Avoid locking a mutex held by a panicking thread or logging the panic payload.
        if let Ok(mut slot) = SESSION.try_lock() {
            if let Some(session) = slot.as_mut() {
                let at = info.location();
                let file = at
                    .and_then(|l| Path::new(l.file()).file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown");
                let _ = session.log.write_all(
                    line(format_args!(
                        "치명적 오류 Rust panic {file}:{}:{}",
                        at.map_or(0, |l| l.line()),
                        at.map_or(0, |l| l.column())
                    ))
                    .as_bytes(),
                );
                let _ = session.log.sync_data();
            }
        }
        previous(info);
    }));
    if on {
        *SESSION.lock().unwrap() = Some(open()?);
        record(format_args!("앱 시작 버전={}", env!("CARGO_PKG_VERSION")));
    }
    Ok(())
}
pub fn set(on: bool, persist: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    if enabled() == on {
        return persist();
    }
    if on {
        let session = open()?;
        if let Err(e) = persist() {
            close(session);
            return Err(e);
        }
        *SESSION.lock().unwrap() = Some(session);
        record(format_args!(
            "진단 로그 시작 버전={}",
            env!("CARGO_PKG_VERSION")
        ));
    } else {
        persist()?;
        stop("진단 로그 끄기");
    }
    Ok(())
}
pub fn stop(reason: &'static str) {
    if let Some(mut session) = SESSION.lock().unwrap().take() {
        let _ = session
            .log
            .write_all(line(format_args!("{reason}")).as_bytes());
        let _ = session.log.sync_data();
        close(session);
    }
}
