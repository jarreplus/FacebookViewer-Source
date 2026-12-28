use super::*;
use crate::timeline::ContentList;
use windows_sys::Win32::{Foundation::HWND, UI::Controls::EM_SETSEL};

#[derive(Clone, Copy)]
pub struct Dialog {
    pub(super) window: HWND,
    category: HWND,
    filter: HWND,
    list: ContentList,
    edit: HWND,
    status: HWND,
    browse: [HWND; 8],
    open: HWND,
    collection: HWND,
    more: HWND,
    site: HWND,
    close: HWND,
    draft_title: HWND,
}
impl Dialog {
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let label = |s| control(window, "Static", s, WS_VISIBLE);
        let button = |s| control(window, "Button", s, WS_VISIBLE | WS_TABSTOP);
        let c = label(tr!(lib_category));
        let category = control(
            window,
            "ComboBox",
            "",
            WS_TABSTOP | WS_VISIBLE | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        let f = label(tr!(lib_search));
        let filter = control(
            window,
            "Edit",
            "",
            WS_TABSTOP | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
        );
        let l = label(tr!(pt_saved));
        let list = ContentList::new(window, "Library", tr!(pt_saved), || {
            control(
                window,
                "ListBox",
                "",
                WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_BORDER | LBS_NOTIFY as u32,
            )
        });
        let draft_title = label(tr!(post_text));
        let edit = control(
            window,
            "Edit",
            "",
            WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
        );
        let status = label("");
        let open = button(tr!(lib_open));
        let collection = button(tr!(lib_collection));
        let more = button(tr!(lib_manage));
        let site = button(tr!(lib_fallback));
        let close = button(tr!(close));
        for (h, x, y, w, t) in [
            (c, 14, 10, 245, 23),
            (category, 14, 35, 245, 240),
            (f, 275, 10, 402, 23),
            (filter, 275, 35, 402, 28),
            (l, 14, 70, 662, 22),
            (list.hwnd, 14, 94, 662, 232),
            (draft_title, 14, 10, 662, 24),
            (edit, 14, 36, 662, 290),
            (status, 14, 332, 662, 46),
            (open, 14, 382, 320, 32),
            (collection, 350, 382, 326, 32),
            (more, 14, 423, 155, 32),
            (site, 176, 423, 316, 32),
            (close, 503, 423, 173, 32),
        ] {
            MoveWindow(h, x, y, w, t, 1);
        }
        Self {
            window,
            category,
            filter,
            list,
            edit,
            status,
            browse: [c, category, f, filter, l, list.hwnd, collection, more],
            open,
            collection,
            more,
            site,
            close,
            draft_title,
        }
    }
    unsafe fn say(self, s: &str, voice: bool) {
        SetWindowTextW(self.status, wide(s).as_ptr());
        if voice {
            Ui::notify(self.status, s);
        }
    }
    pub unsafe fn clear(self) {
        ShowWindow(self.window, SW_HIDE);
        self.list.clear();
        for h in [self.filter, self.edit, self.status] {
            SetWindowTextW(h, wide("").as_ptr());
        }
    }
}

#[derive(serde::Deserialize)]
struct Entry {
    key: String,
    title: String,
    url: String,
    kind: String,
    #[serde(default)]
    index: usize,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Group,
    Saved,
    Edit,
    Share,
}
impl Mode {
    fn draft(self) -> bool {
        matches!(self, Self::Edit | Self::Share)
    }
    fn title(self) -> &'static str {
        match self {
            Self::Group => tr!(lib_group),
            Self::Saved => tr!(pt_saved),
            Self::Edit => tr!(pt_edit),
            Self::Share => tr!(pt_share),
        }
    }
}
#[derive(Clone, Copy)]
enum Task {
    Read,
    More,
    Manage(bool),
    Transfer,
    Verify,
}
struct Pending {
    task: Task,
    start: Instant,
    sent: bool,
    next: Instant,
    rx: Option<Receiver<Option<Vec<Entry>>>>,
}
impl Pending {
    fn new(task: Task) -> Self {
        Self {
            task,
            start: Instant::now(),
            sent: false,
            next: Instant::now(),
            rx: None,
        }
    }
}
pub struct Session {
    mode: Mode,
    previous: HWND,
    entries: Vec<Entry>,
    visible: Vec<usize>,
    category: usize,
    query: String,
    pending: Option<Pending>,
    web: bool,
    original: String,
    selected: usize,
}
fn kind_name(kind: &str) -> &'static str {
    match kind {
        "post" => tr!(lib_post),
        "link" => tr!(lib_link),
        "video" => tr!(ms_video),
        "photo" => tr!(ms_photo),
        _ => tr!(lib_other),
    }
}
impl Session {
    unsafe fn refresh_filter(&mut self, d: Dialog) {
        if !self.mode.draft()
            && (self.query != discussion::text(d.filter)
                || self.category != SendMessageW(d.category, CB_GETCURSEL, 0, 0).max(0) as usize)
        {
            self.selected = 0;
            self.render(d, false);
        }
    }
    unsafe fn render(&mut self, d: Dialog, voice: bool) {
        let query = discussion::text(d.filter);
        let category = SendMessageW(d.category, CB_GETCURSEL, 0, 0).max(0) as usize;
        self.category = category;
        self.query = query;
        let term = self.query.trim().to_lowercase();
        d.list.clear();
        self.visible.clear();
        let group = self.mode == Mode::Group;
        for (i, e) in self.entries.iter().enumerate() {
            let include = if group {
                match category {
                    1 => e.kind.contains('m'),
                    2 => e.kind.contains('a'),
                    3 => e.kind.contains('l'),
                    _ => true,
                }
            } else {
                category == 0
                    || ["", "post", "link", "video", "photo", "other"].get(category)
                        == Some(&e.kind.as_str())
            };
            if !include || (!term.is_empty() && !e.title.to_lowercase().contains(&term)) {
                continue;
            }
            self.visible.push(i);
            if group {
                d.list.push(&e.title);
            } else {
                d.list
                    .push(&format!("{} · {}", kind_name(&e.kind), e.title));
            }
        }
        if !self.visible.is_empty() {
            d.list.select(
                self.visible
                    .iter()
                    .position(|i| *i == self.selected)
                    .unwrap_or(0),
            );
        }
        let count = tr!(ms_count, self.visible.len());
        d.say(
            if self.visible.is_empty() {
                tr!(no_results)
            } else {
                &count
            },
            voice,
        );
    }
}
impl App {
    pub(super) unsafe fn open_library(&mut self, mode: Mode, original: String) {
        if self.library.is_some() || self.login {
            return;
        }
        let d = self.ui.library;
        let saved = mode == Mode::Saved;
        if saved && !self.open_task_page("https://www.facebook.com/saved/") {
            self.ui.error(tr!(pt_missing));
            return;
        }
        self.next_index = None;
        self.cancel_expansion();
        let mut s = Session {
            mode,
            previous: GetFocus(),
            entries: Vec::new(),
            visible: Vec::new(),
            category: 0,
            query: String::new(),
            pending: None,
            web: false,
            original,
            selected: 0,
        };
        let title = mode.title();
        SetWindowTextW(d.window, wide(title).as_ptr());
        d.clear();
        for h in d.browse {
            ShowWindow(h, if mode.draft() { SW_HIDE } else { SW_SHOW });
        }
        for h in [d.collection, d.more, d.site] {
            ShowWindow(h, if saved { SW_SHOW } else { SW_HIDE });
        }
        for h in [d.edit, d.draft_title] {
            ShowWindow(h, if mode.draft() { SW_SHOW } else { SW_HIDE });
        }
        SetWindowTextW(
            d.open,
            wide(if mode.draft() {
                tr!(lib_review)
            } else {
                tr!(lib_open)
            })
            .as_ptr(),
        );
        SetWindowTextW(d.browse[4], wide(title).as_ptr());
        d.list.name(title);
        SendMessageW(d.category, CB_RESETCONTENT, 0, 0);
        let categories: &[&str] = if saved {
            &[
                tr!(lib_all),
                tr!(lib_post),
                tr!(lib_link),
                tr!(ms_video),
                tr!(ms_photo),
                tr!(lib_other),
            ]
        } else {
            &[tr!(lib_all), tr!(lib_mine), tr!(lib_author), tr!(lib_link)]
        };
        for c in categories {
            SendMessageW(d.category, CB_ADDSTRING, 0, wide(c).as_ptr() as _);
        }
        SendMessageW(d.category, CB_SETCURSEL, 0, 0);
        if mode == Mode::Group {
            s.selected = self.ui.selected();
            let author = self
                .posts
                .get(s.selected)
                .map(|p| p.author_url.as_str())
                .unwrap_or("");
            let own = self
                .profile
                .as_ref()
                .and_then(|p| p.url())
                .unwrap_or_default();
            for (index, p) in self.posts.iter().enumerate() {
                let mut kind = String::new();
                if !own.is_empty() && p.author_url.eq_ignore_ascii_case(&own) {
                    kind.push('m');
                }
                if !author.is_empty() && p.author_url.eq_ignore_ascii_case(author) {
                    kind.push('a');
                }
                if !p.links.is_empty() {
                    kind.push('l');
                }
                s.entries.push(Entry {
                    key: String::new(),
                    title: p.label(false),
                    url: String::new(),
                    kind,
                    index,
                });
            }
            s.render(d, false);
        } else if saved {
            s.pending = Some(Pending::new(Task::Read));
            d.say(tr!(pt_wait), self.ui.voice_enabled);
            self.play("loading.wav");
        } else {
            SetWindowTextW(
                d.edit,
                wide(&s.original.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr(),
            );
            d.say(tr!(lib_review_hint), false);
        }
        self.library = Some(s);
        EnableWindow(self.ui.main, 0);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        SetFocus(if mode.draft() { d.edit } else { d.list.hwnd });
        trace!("목록 또는 문안 열기 종류={title}");
    }
    unsafe fn leave_library(&mut self, restore: bool) {
        let Some(s) = self.library.take() else { return };
        self.ui.library.clear();
        if restore && s.mode != Mode::Group {
            self.restore_task_page();
        }
        EnableWindow(self.ui.main, 1);
        SetForegroundWindow(self.ui.main);
        SetFocus(s.previous);
    }
    pub(super) unsafe fn resume_library(&mut self) {
        let Some(s) = self.library.as_mut() else {
            return;
        };
        self.browser_return = None;
        s.web = false;
        let d = self.ui.library;
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        if s.mode.draft() {
            SetFocus(d.edit);
            d.say(tr!(lib_recovered), true);
            return;
        }
        SetFocus(d.list.hwnd);
        if self
            .web
            .navigate(false, "https://www.facebook.com/saved/")
            .is_ok()
        {
            s.pending = Some(Pending::new(Task::Read));
            d.say(tr!(pt_wait), self.ui.voice_enabled);
        }
    }
    pub(super) unsafe fn library_event(&mut self, msg: &MSG) -> bool {
        let d = self.ui.library;
        let Some(s) = self.library.as_mut() else {
            return false;
        };
        if s.web || (msg.hwnd != d.window && IsChild(d.window, msg.hwnd) == 0) {
            return false;
        }
        let h = if msg.message == DISMISS {
            msg.lParam as HWND
        } else {
            GetFocus()
        };
        let k = match msg.message {
            BACK => VK_ESCAPE,
            OPEN | DISMISS => VK_RETURN,
            WM_KEYDOWN => msg.wParam as u16,
            RESTORE if h == d.window => {
                SetFocus(if s.mode.draft() { d.edit } else { d.list.hwnd });
                return true;
            }
            _ => return false,
        };
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        if repeated(msg) && matches!(k, VK_RETURN | VK_ESCAPE | VK_F5 | VK_F6) {
            return true;
        }
        if k == VK_TAB {
            tab(d.window, h);
            return true;
        }
        if h == d.category
            && matches!(k, VK_ESCAPE | VK_RETURN)
            && SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) != 0
        {
            return false;
        }
        if k == VK_ESCAPE || (k == VK_BACK && h == d.list.hwnd) || (k == VK_RETURN && h == d.close)
        {
            if s.mode.draft()
                && discussion::text(d.edit).replace("\r\n", "\n")
                    != s.original.replace("\r\n", "\n")
                && !discussion::confirm(d.window, tr!(lib_discard))
            {
                return true;
            }
            self.leave_library(true);
            self.play_back();
            return true;
        }
        if k == VK_A && ctrl && (h == d.edit || h == d.filter) {
            SendMessageW(h, EM_SETSEL, 0, -1);
            return true;
        }
        if s.mode.draft() {
            if s.pending.is_some() {
                return true;
            }
            if k == VK_RETURN && (h == d.open || ctrl) {
                if s.mode == Mode::Edit && discussion::text(d.edit).trim().is_empty() {
                    SetFocus(d.edit);
                    return true;
                }
                s.pending = Some(Pending::new(Task::Transfer));
                d.say(tr!(pt_wait), self.ui.voice_enabled);
                return true;
            }
            return false;
        }
        if k == VK_F && ctrl {
            SetFocus(d.filter);
            SendMessageW(d.filter, EM_SETSEL, 0, -1);
            return true;
        }
        if k == VK_RETURN && h == d.site {
            s.pending = None;
            s.web = true;
            ShowWindow(d.window, SW_HIDE);
            self.show_browser(web_title());
            return true;
        }
        if s.pending.is_some() {
            return matches!(k, VK_RETURN | VK_F5 | VK_F6);
        }
        if k == VK_RETURN && (h == d.category || h == d.filter) {
            s.render(d, false);
            SetFocus(d.list.hwnd);
            return true;
        }
        s.refresh_filter(d);
        let id = s.visible.get(d.list.index()).copied();
        if let Some(i) = id {
            s.selected = i;
        }
        if s.mode == Mode::Group {
            if k != VK_RETURN {
                return false;
            }
            if let Some(i) = id {
                let index = s.entries[i].index;
                self.leave_library(true);
                self.ui.select_next(index);
                self.expand_selection();
            }
            return true;
        }
        if k == VK_F5 {
            if self
                .web
                .navigate(false, "https://www.facebook.com/saved/")
                .is_ok()
            {
                s.pending = Some(Pending::new(Task::Read));
                d.say(tr!(pt_wait), self.ui.voice_enabled);
                self.play("loading.wav");
            }
            return true;
        }
        if k == VK_DOWN && h == d.list.hwnd && d.list.index().saturating_add(1) >= s.visible.len() {
            if !repeated(msg) && !s.entries.is_empty() {
                s.pending = Some(Pending::new(Task::More));
                d.say(tr!(pt_wait), self.ui.voice_enabled);
                self.play("loading.wav");
            }
            return true;
        }
        if !matches!(k, VK_RETURN | VK_F6) {
            return false;
        }
        let Some(i) = id else {
            d.say(tr!(no_results), true);
            return true;
        };
        if k == VK_F6 || h == d.more || h == d.collection || ctrl {
            s.pending = Some(Pending::new(Task::Manage(
                k != VK_F6 && (ctrl || h == d.collection),
            )));
            return true;
        }
        let item = &s.entries[i];
        if item.url.starts_with("https://www.facebook.com/") {
            if self.web.navigate(false, &item.url).is_ok() {
                s.web = true;
                ShowWindow(d.window, SW_HIDE);
                self.show_browser(web_title());
            }
        } else {
            let link = Link {
                url: item.url.clone(),
                title: item.title.clone(),
            };
            if link.allowed() {
                self.open_links(vec![link], d.window, false);
            }
        }
        true
    }
    pub(super) unsafe fn poll_library(&mut self) {
        if self.links.is_some() {
            self.poll_links();
            return;
        }
        let Some(s) = self.library.as_mut() else {
            return;
        };
        if s.web {
            return;
        }
        let d = self.ui.library;
        let Some(mut p) = s.pending.take() else {
            s.refresh_filter(d);
            return;
        };
        let elapsed = p.start.elapsed();
        let task = p.task;
        let again = |s: &mut Session, mut p: Pending| {
            p.next = Instant::now() + Duration::from_millis(210);
            s.pending = Some(p);
        };
        let result = if elapsed
            >= Duration::from_secs(if matches!(task, Task::More) { 4 } else { 9 })
        {
            None
        } else if let Some(rx) = p.rx.take() {
            match rx.try_recv() {
                Ok(Some(rows)) => Some(rows),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    p.rx = Some(rx);
                    s.pending = Some(p);
                    return;
                }
                Ok(None) if !matches!(task, Task::Manage(_) | Task::Transfer) => {
                    again(s, p);
                    return;
                }
                _ => None,
            }
        } else {
            if Instant::now() < p.next {
                s.pending = Some(p);
                return;
            }
            let js = if s.mode.draft() {
                let q = serde_json::json!({"text":discussion::text(d.edit),"verify":matches!(task,Task::Verify)});
                format!("({})({q},{})", include_str!("draft.js"), web::FACEBOOK)
            } else {
                let mut q = serde_json::json!({"more":matches!(task,Task::More)&&!p.sent});
                if let Task::Manage(collection) = task {
                    let Some(e) = s.entries.get(s.selected) else {
                        return;
                    };
                    q = serde_json::json!({"key":e.key,"url":e.url,"title":e.title,"collection":collection});
                }
                format!("({})({q},{})", include_str!("saved.js"), web::FACEBOOK)
            };
            p.sent = true;
            if let Ok(rx) = self.web.read_page(js) {
                p.rx = Some(rx);
                s.pending = Some(p);
                return;
            }
            None
        };
        if s.mode.draft() {
            if matches!(task, Task::Transfer) && result.is_some() {
                p.task = Task::Verify;
                again(s, p);
                return;
            }
            let ok = matches!(task, Task::Verify) && result.is_some();
            trace!("문안 전달 확인={ok}");
            if ok {
                self.leave_library(false);
            } else {
                s.web = true;
                ShowWindow(d.window, SW_HIDE);
            }
            self.show_browser(if ok { web_title() } else { tr!(lib_failed) });
            return;
        }
        if matches!(task, Task::Manage(_)) {
            let ok = result.is_some_and(|r| r.len() == 1);
            trace!("저장 항목 작업 확인={ok}");
            s.web = true;
            ShowWindow(d.window, SW_HIDE);
            self.show_browser(if ok { web_title() } else { tr!(pt_missing) });
            return;
        }
        let more = matches!(task, Task::More);
        if let Some(rows) = result {
            let old = s.entries.len();
            let previous = s.entries.get(s.selected).map(|e| e.url.clone());
            if more {
                let mut known: std::collections::HashMap<_, _> = s
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(index, e)| (e.url.clone(), index))
                    .collect();
                for e in rows {
                    if let Some(&index) = known.get(&e.url) {
                        s.entries[index] = e;
                    } else {
                        known.insert(e.url.clone(), s.entries.len());
                        s.entries.push(e);
                    }
                }
                if s.entries.len() == old {
                    again(s, p);
                    return;
                }
                s.selected = old;
            } else {
                s.entries = rows;
                s.selected = s
                    .entries
                    .iter()
                    .position(|e| Some(&e.url) == previous.as_ref())
                    .unwrap_or(0);
            }
            s.render(d, self.ui.voice_enabled);
            if more {
                if let Some(pos) = s.visible.iter().position(|&i| i >= old) {
                    d.list.select_and_notify(pos);
                } else if !s.visible.is_empty() {
                    d.list.select(s.visible.len() - 1);
                    d.say(tr!(no_more_results), self.ui.voice_enabled);
                }
            }
            trace!(
                "저장 항목 결과 개수={} 경과ms={}",
                s.entries.len(),
                elapsed.as_millis()
            );
        } else {
            if !more {
                s.entries.clear();
                s.visible.clear();
                d.list.clear();
            }
            d.say(
                if more {
                    tr!(no_more_results)
                } else {
                    tr!(lib_empty)
                },
                true,
            );
        }
        self.play("loaded.wav");
    }
}
