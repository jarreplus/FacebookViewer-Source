use super::*;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    System::DataExchange::GetClipboardSequenceNumber,
    UI::Controls::EM_SETSEL,
};

#[derive(Default)]
pub struct Tools {
    finding: bool,
    previous: Option<Web>,
    job: Option<Job>,
}
struct Job {
    action: &'static str,
    post: Post,
    start: Instant,
    permalink: bool,
    revealed: bool,
    menu: bool,
    compose: bool,
    rx: Option<Receiver<Option<String>>>,
}
impl Tools {
    pub fn active(&self) -> bool {
        self.finding || self.job.is_some()
    }
}
#[derive(Clone, Copy)]
pub struct Finder {
    window: HWND,
    input: HWND,
    prev: HWND,
    close: HWND,
    clip: HWND,
}
impl Finder {
    pub(super) unsafe fn copy(&self, value: &str) -> bool {
        let h = self.clip;
        let before = GetClipboardSequenceNumber();
        SetWindowTextW(h, wide(value).as_ptr());
        SendMessageW(h, EM_SETSEL, 0, -1);
        SendMessageW(h, WM_COPY, 0, 0);
        SetWindowTextW(h, wide("").as_ptr());
        GetClipboardSequenceNumber() != before
    }
    pub unsafe fn clear(&self) {
        SetWindowTextW(self.input, wide("").as_ptr());
    }
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let label = control(window, "Static", tr!(pt_find), WS_VISIBLE);
        let input = control(
            window,
            "Edit",
            "",
            WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        );
        let [next, prev, close] = [tr!(pt_next), tr!(pt_prev), tr!(close)]
            .map(|t| control(window, "Button", t, WS_VISIBLE | WS_TABSTOP));
        let clip = control(window, "Edit", "", ES_AUTOHSCROLL as u32);
        MoveWindow(label, 16, 10, 460, 26, 1);
        MoveWindow(input, 16, 40, 464, 32, 1);
        for (i, h) in [next, prev, close].into_iter().enumerate() {
            MoveWindow(h, 16 + 156 * i as i32, 92, 148, 36, 1);
        }
        Self {
            window,
            input,

            prev,
            close,
            clip,
        }
    }
}
impl App {
    unsafe fn finder(&mut self, show: bool) {
        let f = self.ui.finder;
        self.tools.finding = show;
        EnableWindow(self.ui.main, (!show) as i32);
        ShowWindow(f.window, if show { SW_SHOW } else { SW_HIDE });
        SetForegroundWindow(if show { f.window } else { self.ui.main });
        SetFocus(if show { f.input } else { self.ui.list });
        if show {
            SendMessageW(f.input, EM_SETSEL, 0, -1);
        }
    }
    unsafe fn find_loaded(&mut self, back: bool) {
        let f = self.ui.finder;
        let term = discussion::text(f.input).trim().to_lowercase();
        if term.is_empty() {
            self.finder(true);
            return;
        }
        let n = self.posts.len();
        let from = self.ui.selected().min(n);
        let found = (1..=n)
            .map(|d| (from + if back { n - d } else { d }) % n)
            .find(|&i| {
                let p = &self.posts[i];
                p.author.to_lowercase().contains(&term) || p.body.to_lowercase().contains(&term)
            });
        trace!("게시물 찾기 이전={back} 성공={}", found.is_some());
        if let Some(i) = found {
            if self.tools.finding {
                self.finder(false);
            }
            self.next_index = None;
            self.ui.select_next(i);
            self.expand_selection();
        } else {
            self.finder(true);
            alert(f.window, tr!(pt_empty));
            SetFocus(f.input);
        }
    }
    unsafe fn post_popup(&self, h: HWND) -> i32 {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        let item = |id: usize, letter: char, title: &str, key: &str| {
            AppendMenuW(
                menu,
                MF_STRING,
                id,
                wide(&format!("{title} (&{letter})\t{key}")).as_ptr(),
            );
        };
        if let Some(p) = self.posts.get(self.ui.selected()) {
            item(1, 'C', tr!(pt_copy), "Ctrl+Shift+C");
            item(13, 'T', tr!(gt_translate), "T");
            item(2, 'R', tr!(pt_share), "");
            let own = self
                .profile
                .as_ref()
                .and_then(|v| v.url())
                .is_some_and(|v| v.eq_ignore_ascii_case(&p.author_url));
            if own {
                item(3, 'E', tr!(pt_edit), "");
                item(4, 'A', tr!(pt_audience), "");
            }
            item(5, 'S', tr!(pt_save), "");
            if !own {
                item(6, 'H', tr!(pt_hide), "");
                item(7, 'U', tr!(pt_follow), "");
            }
        }
        if !self.ui.detail && self.author_url().contains("/groups/") {
            item(14, 'B', tr!(lib_group), "Ctrl+L");
        }
        if self.author_url() != MEMORIES {
            item(15, 'Y', tr!(memories), "Y");
        }
        item(8, 'L', tr!(pt_saved), "Ctrl+Shift+S");
        if !self.ui.detail {
            item(9, 'F', tr!(pt_find), "Ctrl+F");
            item(11, 'G', tr!(pt_next), "Ctrl+G");
            item(12, 'P', tr!(pt_prev), "Ctrl+Shift+G");
            item(10, 'N', tr!(na_count), "Ctrl+Shift+N");
        }
        let mut rect = RECT::default();
        GetWindowRect(h, &mut rect);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            rect.left + 10,
            rect.top + 10,
            0,
            self.ui.main,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        cmd
    }
    pub(super) unsafe fn post_tool_message(&mut self, m: &MSG) -> bool {
        if !matches!(
            m.message,
            WM_KEYDOWN | WM_SYSKEYDOWN | RESTORE | BACK | DISMISS | WM_LBUTTONDOWN | OPEN | SELECT
        ) {
            return false;
        }
        let f = self.ui.finder;
        let k = m.wParam as u16;
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        if self.tools.finding && (m.hwnd == f.window || IsChild(f.window, m.hwnd) != 0) {
            let h = if m.message == DISMISS {
                m.lParam as HWND
            } else {
                GetFocus()
            };
            match m.message {
                BACK | DISMISS | WM_KEYDOWN
                    if m.message != WM_KEYDOWN || matches!(k, VK_ESCAPE | VK_RETURN) =>
                {
                    if repeated(m) {
                        return true;
                    }
                    if m.message == BACK
                        || (m.message == WM_KEYDOWN && k == VK_ESCAPE)
                        || h == f.close
                    {
                        self.finder(false);
                        if h != f.close {
                            self.play_back();
                        }
                    } else {
                        self.find_loaded(h == f.prev || (h == f.input && shift));
                    }
                }
                WM_KEYDOWN if k == VK_TAB => tab(f.window, h),
                WM_KEYDOWN if k == VK_A && ctrl && h == f.input => {
                    SendMessageW(h, EM_SETSEL, 0, -1);
                }
                RESTORE if h == f.window => {
                    SetFocus(f.input);
                }
                _ => return false,
            }
            return true;
        }
        let main = self.ui.main;
        if (m.hwnd != main && IsChild(main, m.hwnd) == 0) || IsWindowEnabled(main) == 0 {
            return false;
        }
        if self.tools.job.is_some() {
            if m.message == WM_KEYDOWN && k == VK_ESCAPE {
                self.tools.job = None;
                self.play_back();
                if !self.restore_task_page() {
                    self.left_feed = self.web.navigate(self.mine, self.author_url()).is_err();
                }
            }
            return matches!(
                m.message,
                WM_KEYDOWN | WM_LBUTTONDOWN | DISMISS | OPEN | SELECT
            );
        }
        if !matches!(m.message, WM_KEYDOWN | WM_SYSKEYDOWN)
            || self.login
            || self.account_check.is_some()
            || self.ui.helping
            || GetKeyState(VK_MENU as i32) < 0
        {
            return false;
        }
        let h = GetFocus();
        let list = h == self.ui.list && !self.ui.notifications;
        let post = list || self.ui.detail;
        let cmd = match k {
            VK_F10 | VK_APPS if post && !ctrl && (k == VK_APPS || shift) => {
                if repeated(m) {
                    return true;
                }
                self.post_popup(h)
            }
            VK_Y if list && !ctrl && !shift => 15,
            VK_L if list && ctrl && !shift && self.author_url().contains("/groups/") => 14,
            VK_T if post && !ctrl && !shift => 13,
            VK_F if list && ctrl && !shift => 9,
            VK_G if list && ctrl => {
                self.find_loaded(shift);
                return true;
            }
            VK_C if post && ctrl && shift => 1,
            VK_S if post && ctrl && shift => 8,
            VK_N if !self.ui.detail && ctrl && shift => 10,
            _ => return false,
        };
        if !repeated(m) {
            trace!("게시물 메뉴 선택 명령={cmd}");
            self.run_post_tool(cmd);
        }
        true
    }
    // A Facebook editor can block navigation even after its host window closes.
    // Keep the reading page alive and discard the task controller on return.
    pub(super) unsafe fn open_task_page(&mut self, url: &str) -> bool {
        if self.tools.previous.is_some() || !url.starts_with("https://www.facebook.com/") {
            return false;
        }
        let Ok(page) = Web::facebook(self.ui.browser, &self.settings) else {
            return false;
        };
        if page.navigate(false, url).is_err() {
            return false;
        }
        self.web.visible(false);
        self.tools.previous = Some(std::mem::replace(&mut self.web, page));
        true
    }
    pub(super) unsafe fn restore_task_page(&mut self) -> bool {
        if let Some(previous) = self.tools.previous.take() {
            self.web = previous;
            self.web.visible(true);
            trace!("게시물 작업 원래 화면 복원");
            return true;
        }
        false
    }
    unsafe fn run_post_tool(&mut self, cmd: i32) {
        match cmd {
            0 => return,
            13 => {
                self.translate_post();
                return;
            }
            9 => {
                self.finder(true);
                return;
            }
            11 | 12 => {
                self.find_loaded(cmd == 12);
                return;
            }
            10 => {
                self.read_badge();
                return;
            }
            15 => {
                if self.author_url() == MEMORIES {
                    self.begin_timeline(false, Some(tr!(memories)));
                } else {
                    self.visit_author(Favorite {
                        name: tr!(memories).into(),
                        url: MEMORIES.into(),
                    });
                }
                return;
            }
            8 | 14 => {
                self.open_library(
                    if cmd == 8 {
                        library::Mode::Saved
                    } else {
                        library::Mode::Group
                    },
                    String::new(),
                );
                return;
            }
            _ => {}
        }
        let Some(post) = self.posts.get(self.ui.selected()) else {
            return;
        };
        if cmd == 1 {
            if post.url.starts_with("https://www.facebook.com/") && self.ui.finder.copy(&post.url) {
                trace!("게시물 작업 주소 복사 성공");
                self.ui.announce(tr!(pt_copied), self.ui.voice_enabled);
                return;
            }
            self.ui.error(tr!(pt_missing));
            return;
        }
        let action = match cmd {
            2 => "share",
            3 => "edit",
            4 => "audience",
            5 => "save",
            6 => "hide",
            7 => "follow",
            _ => return,
        };
        trace!("게시물 작업 시작 종류={action}");
        self.next_index = None;
        let post = post.clone();
        let permalink = matches!(cmd, 2..=4);
        if permalink && !self.open_task_page(&post.url) {
            self.ui.error(tr!(pt_missing));
            return;
        }
        self.tools.job = Some(Job {
            action,
            post,
            start: Instant::now(),
            permalink,
            revealed: false,
            menu: false,
            compose: false,
            rx: None,
        });
        self.cancel_expansion();
        self.ui.announce(tr!(pt_wait), self.ui.voice_enabled);
    }
    pub(super) unsafe fn poll_post_tool(&mut self) {
        let Some(mut j) = self.tools.job.take() else {
            return;
        };
        let result = if j.start.elapsed() > Duration::from_secs(8) {
            "timeout".into()
        } else if let Some(rx) = j.rx.take() {
            match rx.try_recv() {
                Ok(Some(v)) => v,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    j.rx = Some(rx);
                    self.tools.job = Some(j);
                    return;
                }
                _ => "failed".into(),
            }
        } else {
            let q = serde_json::json!({"action":j.action,"compose":j.compose,"revealed":j.revealed,"menu":j.menu,"permalink":j.permalink,"card":j.post.card,"url":j.post.url,"author":j.post.author_url});
            let js = format!(
                "({})({q},{})",
                include_str!("post_tools.js"),
                crate::web::FACEBOOK
            );
            if let Ok(rx) = self.web.read_page(js) {
                j.rx = Some(rx);
                self.tools.job = Some(j);
                return;
            }
            "failed".into()
        };
        if j.compose {
            if let Some(original) = result.strip_prefix("draft:") {
                trace!("게시물 문안 준비 종류={}", j.action);
                self.open_library(
                    if j.action == "share" {
                        library::Mode::Share
                    } else {
                        library::Mode::Edit
                    },
                    original.to_owned(),
                );
                return;
            }
        }
        match result.as_str() {
            "compose" => j.compose = true,
            "manual" => {
                trace!("게시물 문안 웹 편집 전환 종류={}", j.action);
                self.show_browser(web_title());
                return;
            }
            "wait" => {}
            "menu" => j.menu = true,
            "revealed" => j.revealed = true,
            "card" | "author" | "trigger"
                if !j.permalink
                    && j.post.url.starts_with("https://www.facebook.com/")
                    && self.open_task_page(&j.post.url) =>
            {
                trace!("게시물 작업 원문 전환 이유={result}");
                j.permalink = true;
            }
            state => {
                let title = match state {
                    "opened" => web_title(),
                    "focused" => tr!(pt_focus),
                    _ => tr!(pt_missing),
                };
                trace!(
                    "게시물 작업 종료 종류={} 원문={} 메뉴={} 결과={} 경과ms={}",
                    j.action,
                    j.permalink,
                    j.menu,
                    if matches!(
                        state,
                        "opened" | "focused" | "missing" | "timeout" | "blocked"
                    ) {
                        state
                    } else {
                        "failed"
                    },
                    j.start.elapsed().as_millis()
                );
                if j.menu || j.permalink || matches!(state, "opened" | "missing") {
                    if !j.permalink {
                        self.left_feed = true;
                    }
                    self.show_browser(title);
                } else {
                    self.ui.error(title);
                }
                return;
            }
        }
        self.tools.job = Some(j);
    }
}
