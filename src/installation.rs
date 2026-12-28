use super::*;
use std::{fs, io, os::windows::fs::MetadataExt, path::Path};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
    System::Threading::CreateMutexW,
    UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub unsafe fn lock() -> Result<Instance> {
    let lock = claim(r"Local\FacebookViewer.Session")?;
    let mode = std::env::args_os().nth(1).unwrap_or_default();
    if mode != "--confirm-removal"
        && mode != "--remove-local-data"
        && mode != "--logout-only"
        && removing()?
    {
        return Err(tr!(viewer_running).into());
    }
    Ok(lock)
}
unsafe fn removing() -> Result<bool> {
    let h = CreateMutexW(
        null_mut(),
        0,
        wide(r"Local\FacebookViewer.Uninstall").as_ptr(),
    );
    if h.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let exists = GetLastError() == ERROR_ALREADY_EXISTS;
    CloseHandle(h);
    Ok(exists)
}
unsafe fn claim(name: &str) -> Result<Instance> {
    let h = CreateMutexW(null_mut(), 0, wide(name).as_ptr());
    if h.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let guard = Instance(h);
    if GetLastError() == ERROR_ALREADY_EXISTS {
        return Err(tr!(viewer_running).into());
    }
    Ok(guard)
}

fn plain(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_attributes() & 0x400 != 0 => Err(tr!(unsafe_data_path).into()),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub unsafe fn data_root(program: &Path) -> Result<PathBuf> {
    // The installer always manages its own profile, even when portable mode is enabled.
    let mode = std::env::args_os().nth(1).unwrap_or_default();
    let installed_only = mode == "--migrate-from"
        || mode == "--confirm-removal"
        || mode == "--remove-local-data"
        || (mode == "--logout-only" && removing()?);
    if !installed_only {
        let ini = program.join("portable.ini");
        if plain(&ini)?
            && fs::read_to_string(&ini)?
                .trim_start_matches('\u{feff}')
                .trim()
                .eq_ignore_ascii_case("yes")
        {
            plain(&program.join("ViewerData"))?;
            return Ok(program.to_owned());
        }
    }

    let mut ptr = null_mut();
    let hr = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut ptr);
    windows::core::HRESULT(hr).ok()?;
    let name = windows::core::PWSTR(ptr).to_string();
    CoTaskMemFree(Some(ptr.cast()));
    let root = PathBuf::from(name?).join("FacebookViewer");
    plain(&root)?;
    plain(&root.join("ViewerData"))?;
    Ok(root)
}

const LOGS: [&str; 2] = ["diagnostic.log", "diagnostic.previous.log"];
fn migrate(old: &Path, root: &Path) -> Result<()> {
    let source = old.join("ViewerData");
    let dest = root.join("ViewerData");
    if !old.is_absolute()
        || !old.join("facebook-viewer.exe").is_file()
        || !plain(&source)?
        || !source.is_dir()
        || plain(&dest)?
        || !(source.join("settings.json").is_file() || source.join("Browser").is_dir())
    {
        return Err(tr!(migration_failed).into());
    }
    // Do not merge profiles or copy an open Chromium database. Rename the whole directory atomically.
    for file in ["Browser", "Reader", "ChatGPT", "settings.json"] {
        plain(&source.join(file))?;
    }
    fs::create_dir_all(root)?;
    fs::rename(source, dest).map_err(|e| format!("{}\n{e}", tr!(migration_failed)))?;
    for file in LOGS {
        let log = old.join(file);
        let target = root.join(file);
        if matches!(plain(&log), Ok(true)) && log.is_file() && matches!(plain(&target), Ok(false)) {
            let _ = fs::rename(log, target);
        }
    }
    Ok(())
}

unsafe fn ask(text: &str) -> bool {
    MessageBoxW(
        null_mut(),
        wide(text).as_ptr(),
        wide("Facebook Viewer").as_ptr(),
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
    ) == IDYES
}

pub unsafe fn maintenance(root: &Path, program: &Path) -> Result<Option<i32>> {
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next() else {
        return Ok(None);
    };
    if mode == "--migrate-from" {
        let old = args.next().ok_or(tr!(migration_failed))?;
        migrate(Path::new(&old), root)?;
        return Ok(Some(0));
    }
    let dir = root.join("ViewerData");
    // Read preferences without creating a fresh profile during removal.
    let config = fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<settings::Settings>(&data).ok());
    if let Some(c) = &config {
        i18n::init(c.language);
    }
    if mode == "--confirm-removal" {
        return Ok(Some(if removing()? && ask(tr!(remove_confirm)) {
            0
        } else {
            2
        }));
    }
    if mode == "--logout-only" {
        if !plain(&dir.join("Browser"))? {
            return Ok(Some(0));
        }
        let sound = config.is_some_and(|c| c.sound);
        let sounds = sound::Sounds::new(program.join("sounds"), sound);
        sounds.play("logout.wav");
        let signed_out = sign_out(&dir).unwrap_or(false);
        sounds.drain();
        if signed_out {
            return Ok(Some(0));
        }
        return Ok(Some(3));
    }
    if mode != "--remove-local-data" {
        return Ok(None);
    }
    if !removing()? {
        return Ok(Some(2));
    }
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--unconfirmed"))
        && !ask(tr!(remove_offline))
    {
        return Ok(Some(2));
    }
    // WebView2 may hold profile files briefly after Controller.Close.
    for retry in 0..=40 {
        if !plain(&dir)? {
            break;
        }
        match fs::remove_dir_all(&dir) {
            Ok(()) => break,
            Err(e) if retry == 40 => return Err(e.into()),
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    for file in LOGS {
        let path = root.join(file);
        if plain(&path)? {
            fs::remove_file(path)?
        }
    }
    // Never recursively remove the parent or the user's Documents folder.
    if plain(root)? && fs::read_dir(root)?.next().is_none() {
        fs::remove_dir(root)?;
    }
    Ok(Some(0))
}

unsafe fn pump(until: Instant) -> Result<()> {
    while Instant::now() < until {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                return Err("WebView2 closed".into());
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if Instant::now() >= until {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

// Only use the viewer's own session. Never open the normal feed or the sign-in dialog.
unsafe fn sign_out(dir: &Path) -> Result<bool> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let parent = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        std::ptr::null(),
        WS_POPUP,
        0,
        0,
        1120,
        850,
        null_mut(),
        null_mut(),
        null_mut(),
        std::ptr::null(),
    );
    if parent.is_null() {
        let error = io::Error::last_os_error();
        CoUninitialize();
        return Err(error.into());
    }
    let result = logout_page(parent, dir);
    DestroyWindow(parent);
    CoUninitialize();
    result
}
unsafe fn logout_page(parent: windows_sys::Win32::Foundation::HWND, dir: &Path) -> Result<bool> {
    let web = Web::facebook(parent, &dir.join("settings.json"))?;
    web.navigate(false, "")?;
    let end = Instant::now() + Duration::from_secs(30);
    let mut step = "ready";
    while Instant::now() < end {
        let rx = web.logout_step(step)?;
        let done = loop {
            match rx.try_recv() {
                Ok(Some(value)) => break value,
                Err(std::sync::mpsc::TryRecvError::Empty) if Instant::now() < end => {
                    pump(Instant::now() + Duration::from_millis(30))?
                }
                _ => break false,
            }
        };
        step = match (step, done) {
            ("ready", true) => "open",
            ("ready", false) => "signed-out",
            ("signed-out", true) | ("check", true) => {
                let clear = web.clear_cookies()?;
                let until = Instant::now() + Duration::from_secs(10);
                loop {
                    match clear.try_recv() {
                        Ok(done) => return Ok(done),
                        Err(std::sync::mpsc::TryRecvError::Empty) if Instant::now() < until => {
                            pump(Instant::now() + Duration::from_millis(30))?
                        }
                        _ => return Ok(false),
                    }
                }
            }
            ("signed-out", false) => "ready",
            ("open" | "menu", true) => "check",
            ("open", false) => "menu",
            _ => step,
        };
        pump(Instant::now() + Duration::from_millis(200))?;
    }
    Ok(false)
}
