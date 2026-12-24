#![windows_subsystem = "windows"]
mod i18n;
macro_rules! tr {
    ($key:ident $(, $arg:expr)* $(,)?) => {
        crate::i18n::$key($(&$arg),*)
    };
}
mod diagnostics;
macro_rules! trace {
    ($($arg:tt)*) => { crate::diagnostics::record(format_args!($($arg)*)) }
}
mod account;
mod ai;
mod cache;
mod compose;
mod discussion;
mod events;
mod favorites;
mod feed;
mod filter;
mod keyboard;
mod links;
mod loading;
mod navigation;
mod notices;
mod posts;
mod preferences;
mod recovery;
mod removal;
mod scrap;
mod search;
mod settings;
mod timeline;
mod ui;
mod web;
use account::Logout;
use favorites::{Favorite, Favorites};
use feed::*;
use std::{
    path::PathBuf,
    ptr::null_mut,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use ui::*;
use web::*;
use windows::Win32::System::Com::*;
use windows_sys::Win32::Media::Audio::{
    PlaySoundW, SND_ASYNC, SND_FILENAME, SND_FLAGS, SND_NODEFAULT, SND_SYNC,
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

fn web_title() -> &'static str {
    tr!(facebook_web_alt_f4_to_return)
}

fn play_file(path: &std::path::Path, mode: SND_FLAGS) {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let played = PlaySoundW(
            path.as_ptr(),
            null_mut(),
            SND_FILENAME | SND_NODEFAULT | mode,
        );
        if played == 0 {
            trace!("알림음 재생 실패");
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Read,
    Expand,
    Append,
    Separate,
}
const BATCH_SIZE: usize = 5;
const FILTER_SCROLL_LIMIT: u32 = 5;
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

// Session-only comparison. Never persist draft text or target URLs.
fn action_key(kind: &str, url: &str, id: &str, value: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::hash::DefaultHasher::new();
    (kind, url, id, value.trim()).hash(&mut hash);
    hash.finish()
}

// Keep the original page alive so preview expansion and scrolling still work on return.
struct AuthorTimeline {
    previous: Option<Box<AuthorTimeline>>,
    results: search::Search,
    name: String,
    filter: filter::Filter,
    url: String,
    previous_web: Web,
    posts: Vec<Post>,
    position: usize,
    top: usize,
    left_feed: bool,
}

struct App {
    notices: notices::Notices,
    browser_return: Option<(windows_sys::Win32::Foundation::HWND, Option<u64>)>,
    unconfirmed: std::collections::HashSet<u64>,
    removal: Option<removal::Removal>,
    removed: std::collections::HashSet<String>,
    account_check: Option<account::Check>,
    composer: Option<compose::Session>,
    discussion: Option<discussion::Discussion>,
    links: Option<links::Session>,
    mine_filter: filter::Filter,
    search: search::Search,
    favorites: Option<Favorites>,
    author: Option<AuthorTimeline>,
    ui: Ui,
    web: Web,
    posts: Vec<Post>,
    other_posts: Vec<Post>,
    other_position: usize,
    mine: bool,
    mine_dirty: bool,
    preview: bool,
    settings: PathBuf,
    sound: bool,
    profile: Option<scrap::Profile>,
    auto: scrap::AutoScrap,
    history: scrap::History,
    batch: scrap::Batch,
    pending: Option<(usize, Action, Instant)>,
    retry: recovery::Recovery,
    response: Option<Receiver<Option<Snapshot>>>,
    start: Instant,
    busy: bool,
    append: bool,
    scroll: bool,
    login: bool,
    session_seen: bool,
    ai: Option<ai::Draft>,
    cache: Option<cache::Job>,
    logout: Option<Logout>,
    attempts: u32,
    next_index: Option<usize>,
    down_held: bool,
    incoming: Vec<Post>,
    // Number already shown from the current load, excluding previous batches.
    published: usize,
    paused: Option<Instant>,
    sound_dir: PathBuf,
    sounds: std::sync::mpsc::Sender<&'static str>,
    left_feed: bool,
    restoring: bool,
}
impl App {
    fn section(&self) -> &'static str {
        if self.author.is_some() {
            tr!(author)
        } else if self.ui.notifications {
            tr!(notifications)
        } else if self.mine {
            tr!(my_timeline)
        } else {
            tr!(home)
        }
    }
    fn play(&self, file: &'static str) {
        if self.sound {
            let _ = self.sounds.send(file);
        }
    }
    unsafe fn timeline_blocked(&self) -> bool {
        self.removal.is_some()
            || self.account_check.is_some()
            || self.composer.is_some()
            || self.logout.is_some()
            || self.ai.is_some()
            || self.discussion.is_some()
            || self.links.is_some()
            || self.favorites.is_some()
            || self.cache.is_some()
            || self.ui.helping
            || self.ui.detail
            || (!self.login && IsWindowVisible(self.ui.browser) != 0)
            || [self.ui.search, self.ui.filter.window, self.ui.settings]
                .into_iter()
                .any(|w| IsWindowVisible(w) != 0)
    }

    unsafe fn tick(&mut self) {
        if diagnostics::write_failed() {
            self.ui
                .error(tr!(logging_failed_check_space_and_permissions));
        }
        if !self.timeline_blocked() {
            if self.ui.notifications {
                self.poll_notices()
            } else {
                self.poll_timeline();
            }
            return;
        }
        if self.busy || self.pending.is_some() {
            self.paused.get_or_insert_with(Instant::now);
        }
        if self.removal.is_some() {
            self.poll_removal();
        } else if self.account_check.is_some() {
            self.poll_account();
        } else if self.composer.is_some() {
            self.poll_compose();
        } else if self.logout.is_some() {
            self.poll_logout();
        } else if self.ai.is_some() {
            self.poll_ai();
        } else if self.links.is_some() {
            self.poll_links();
        } else if self.discussion.is_some() {
            self.poll_discussion();
        } else if self.favorites.is_none() && IsWindowVisible(self.ui.search) != 0 {
            self.poll_search();
        }
    }
}
unsafe fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().ok_or(tr!(executable_not_found))?;
    let dir = root.join("ViewerData");
    std::fs::create_dir_all(&dir)?;
    let settings = dir.join("settings.json");
    let config = settings::load(&settings)
        .map_err(|e| tr!(cannot_load_viewerdata_check_settings_json_and, e))?;
    i18n::init(config.language);
    if diagnostics::init(root, config.diagnostics).is_err() {
        alert(null_mut(), tr!(cannot_open_log_check_permissions_and_space));
    }
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let preview = config.preview;
    let ui = Ui::new(config.voice, config.language);
    ui.layout();
    ShowWindow(ui.main, SW_SHOW);
    SetFocus(ui.list);
    trace!("WebView2 초기화 시작");
    let web = Web::facebook(ui.browser, &settings)?;
    trace!("WebView2 초기화 완료");
    let sound_dir = root.join("sounds");
    let (sounds, files) = std::sync::mpsc::channel::<&'static str>();
    let playback_dir = sound_dir.clone();
    let playback = std::thread::spawn(move || {
        for file in files {
            trace!("알림음 재생 시작 파일={file}");
            play_file(&playback_dir.join(file), SND_SYNC);
        }
    });
    let mut app = App {
        notices: Default::default(),
        browser_return: None,
        unconfirmed: Default::default(),
        removal: None,
        removed: Default::default(),
        account_check: None,
        composer: None,
        discussion: None,
        links: None,
        mine_filter: Default::default(),
        search: Default::default(),
        favorites: None,
        author: None,
        next_index: None,
        down_held: false,
        incoming: Vec::new(),
        published: 0,
        paused: None,
        sound_dir,
        sounds,
        left_feed: false,
        ui,
        web,
        posts: vec![],
        other_posts: vec![],
        other_position: 0,
        mine: false,
        mine_dirty: false,
        preview,
        settings,
        history: Default::default(),
        batch: Default::default(),
        profile: None,
        auto: config.auto_scrap,
        sound: config.sound,
        pending: None,
        retry: Default::default(),
        response: None,
        start: Instant::now(),
        busy: false,
        append: false,
        scroll: false,
        login: false,
        session_seen: false,
        ai: None,
        cache: None,
        logout: None,
        attempts: 0,
        restoring: false,
    };
    trace!("앱 준비 완료 소리={} 미리보기={}", app.sound, app.preview);

    app.begin(false);
    SetTimer(app.ui.main, 1, 200, None);
    if !events::dispatch(&mut app) {
        return Ok(1);
    }
    let exit_sound = app.sound;
    drop(app);
    if exit_sound {
        let _ = playback.join();
        play_file(&root.join("sounds/exit.wav"), SND_SYNC);
    }
    Ok(0)
}
fn main() {
    let code = unsafe { run() }.unwrap_or_else(|e| {
        let code = e
            .downcast_ref::<windows::core::Error>()
            .map(|err| err.code().0)
            .or_else(|| {
                e.downcast_ref::<std::io::Error>()
                    .and_then(|err| err.raw_os_error())
            });
        trace!("앱 초기화 실패 코드={code:?}");
        unsafe {
            alert(null_mut(), &tr!(startup_error, e));
        }
        1
    });
    diagnostics::stop(if code == 0 {
        "앱 정상 종료"
    } else {
        "앱 오류 종료"
    });
    std::process::exit(code)
}
