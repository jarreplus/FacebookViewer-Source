use super::*;
use windows_sys::Win32::{Foundation::HWND, UI::Controls::EM_SETSEL};

#[derive(Clone, Copy)]
pub struct Dialog {
    pub window: HWND,
    browser: HWND,
    reader: HWND,
    web: HWND,
    close: HWND,
    timeline: HWND,
    actions: [HWND; 2],
}
impl Dialog {
    pub unsafe fn new(
        window: HWND,
        browser: HWND,
        control: impl Fn(HWND, &str, &str, u32) -> HWND,
    ) -> Self {
        let label = control(window, "Static", tr!(info_title), WS_VISIBLE);
        let reader = control(
            window,
            "Edit",
            "",
            WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        );
        let button = |text: &str| control(window, "Button", text, WS_VISIBLE | WS_TABSTOP);
        let actions = [button(""), button("")];
        let timeline = button(tr!(info_timeline));
        let web = button(tr!(web_f6));
        let close = button(tr!(close));
        MoveWindow(label, 15, 10, 640, 24, 1);
        MoveWindow(reader, 15, 36, 650, 316, 1);
        for (i, h) in actions.iter().enumerate() {
            MoveWindow(*h, 15 + 165 * i as i32, 366, 160, 34, 1);
            ShowWindow(*h, SW_HIDE);
        }
        MoveWindow(timeline, 345, 366, 125, 34, 1);
        MoveWindow(web, 475, 366, 95, 34, 1);
        MoveWindow(close, 575, 366, 90, 34, 1);
        Self {
            window,
            browser,
            reader,
            web,
            close,
            timeline,
            actions,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Discover,
    Click,
    Observe,
}
struct Relation {
    started: Instant,
    mode: Operation,
    response: Receiver<Option<Vec<String>>>,
}
fn action_label(action: &str) -> Option<&'static str> {
    match action {
        "send" => Some(tr!(friend_send)),
        "cancel" => Some(tr!(friend_cancel)),
        "accept" => Some(tr!(friend_accept)),
        "decline" => Some(tr!(friend_decline)),
        _ => None,
    }
}
#[derive(serde::Deserialize)]
struct Report {
    state: String,
    body: Option<String>,
}
pub struct Session {
    identity_wait: bool,
    actions: Vec<String>,
    relation: Option<Relation>,
    refresh: bool,
    status: &'static str,
    owner: HWND,
    previous: HWND,
    web: Web,
    target: Favorite,
    started: Option<Instant>,
    response: Option<Receiver<Option<Report>>>,
    web_only: bool,
}

impl App {
    pub(super) unsafe fn information_key(&mut self, msg: &MSG) -> bool {
        if msg.message != WM_KEYDOWN
            || msg.wParam != VK_I as usize
            || [VK_CONTROL, VK_MENU, VK_SHIFT]
                .iter()
                .any(|k| GetKeyState(*k as i32) < 0)
        {
            return false;
        }
        let f = GetFocus();
        let u = &self.ui;
        let target = if f == u.results.hwnd {
            self.selected_person()
        } else if f == u.favorite_list.hwnd {
            self.favorites
                .as_ref()
                .and_then(|v| v.entries.get(u.favorite_index()))
                .cloned()
        } else if self.discussion.is_some() {
            self.discussion_info(f)
        } else if !u.helping
            && !u.notifications
            && (f == u.list
                || (u.detail && (f == u.edit || f == u.author || u.post_actions.contains(&f))))
        {
            self.posts.get(u.selected()).map(Favorite::from_post)
        } else {
            None
        };
        let Some(target) = target else { return false };
        if !repeated(msg) {
            self.show_info(target, false);
        }
        true
    }
    pub(super) unsafe fn show_info(&mut self, target: Favorite, web_only: bool) {
        let previous = GetFocus();
        let owner = GetAncestor(previous, GA_ROOT);
        if !target.valid() || target.is_home() {
            alert(owner, tr!(cannot_verify_profile_link));
            return;
        }
        let d = self.ui.info;
        let Ok(web) = Web::facebook(d.browser, &self.settings) else {
            alert(owner, tr!(cannot_open_author_timeline));
            return;
        };
        if web.navigate(false, &target.url).is_err() {
            alert(owner, tr!(cannot_open_author_timeline));
            return;
        }
        self.next_index = None;
        ShowWindow(d.timeline, SW_SHOW);
        trace!(
            "정보 열기 그룹={} 웹전용={}",
            target.url.contains("/groups/"),
            web_only
        );
        EnableWindow(owner, 0);
        self.info = Some(Session {
            owner,
            actions: vec![],
            identity_wait: false,
            relation: None,
            refresh: false,
            status: tr!(info_wait),
            previous,
            web,
            target,
            started: None,
            response: None,
            web_only,
        });
        if web_only {
            self.info_web();
            return;
        }
        SetWindowTextW(d.reader, wide("").as_ptr());
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        SetFocus(d.reader);
        self.load_info();
    }
    unsafe fn load_info(&mut self) {
        let Some(s) = self.info.as_mut() else { return };
        s.started = Some(Instant::now());
        s.actions.clear();
        s.identity_wait = false;
        s.relation = None;
        s.status = tr!(info_wait);
        for b in self.ui.info.actions {
            ShowWindow(b, SW_HIDE);
        }
        s.response = None;
        let d = self.ui.info;
        SetWindowTextW(
            d.window,
            wide(&format!("{} — {}", tr!(info_title), s.target.name)).as_ptr(),
        );
        if self.ui.voice_enabled {
            Ui::notify(d.reader, tr!(info_wait));
        }
        self.play("loading.wav");
    }

    unsafe fn relation_query(&self, action: &str) -> Option<Receiver<Option<Vec<String>>>> {
        let s = self.info.as_ref()?;
        let (web, kind) = if s.owner == self.ui.search {
            self.search.action_source().unwrap_or((&s.web, "profile"))
        } else {
            (&s.web, "profile")
        };
        let script = format!(
            "({})({},{},{},{})",
            include_str!("relation.js"),
            serde_json::json!(s.target.url),
            serde_json::json!(kind),
            serde_json::json!(action),
            include_str!("profile_url.js")
        );
        web.read_page(script).ok()
    }
    unsafe fn relation_start(&mut self, index: usize) {
        let Some(s) = self.info.as_ref() else { return };
        let Some(a) = s.actions.get(index) else {
            return;
        };
        let Some(label) = action_label(a) else { return };
        if !discussion::confirm(
            self.ui.info.window,
            &tr!(friend_confirm, s.target.name, label),
        ) {
            trace!("친구 요청 확인 취소");
            SetFocus(self.ui.info.actions[index]);
            return;
        }
        let Some(response) = self.relation_query(a) else {
            alert(self.ui.info.window, tr!(friend_check));
            return;
        };
        let s = self.info.as_mut().unwrap();
        s.actions.clear();
        s.status = tr!(friend_work);
        s.relation = Some(Relation {
            started: Instant::now(),
            mode: Operation::Click,
            response,
        });
        SetFocus(self.ui.info.reader);
        for b in self.ui.info.actions {
            ShowWindow(b, SW_HIDE);
        }
        trace!("친구 요청 실행 버튼={index}");
    }
    unsafe fn poll_relation(&mut self) {
        let Some(s) = self.info.as_mut() else { return };
        let Some(mut task) = s.relation.take() else {
            return;
        };
        let time = task.started.elapsed();
        let data = match task.response.try_recv() {
            Ok(Some(data)) => data,
            Err(std::sync::mpsc::TryRecvError::Empty) if time < Duration::from_secs(7) => {
                s.relation = Some(task);
                return;
            }
            _ => vec![],
        };
        if task.mode == Operation::Discover {
            s.actions = data;
            for (a, h) in s.actions.iter().zip(self.ui.info.actions) {
                if let Some(name) = action_label(a) {
                    SetWindowTextW(h, wide(name).as_ptr());
                    ShowWindow(h, SW_SHOW);
                }
            }
            trace!("친구 관계 작업수={}", s.actions.len());
            return;
        }
        let done = data.first().is_some_and(|a| a == "done");
        if !done
            && time < Duration::from_secs(7)
            && (task.mode == Operation::Observe || data.first().is_some_and(|a| a == "clicked"))
        {
            if let Some(response) = self.relation_query("observe") {
                task.mode = Operation::Observe;
                task.response = response;
                self.info.as_mut().unwrap().relation = Some(task);
                return;
            }
        }
        let s = self.info.as_mut().unwrap();
        s.refresh = true;
        ShowWindow(self.ui.info.timeline, SW_HIDE);
        s.status = if done {
            tr!(friend_done)
        } else {
            tr!(friend_check)
        };
        trace!("친구 요청 결과확인={} 경과ms={}", done, time.as_millis());
        alert(self.ui.info.window, s.status);
    }
    pub(super) unsafe fn poll_info(&mut self) {
        self.poll_relation();
        let Some(s) = self.info.as_mut() else { return };
        let Some(start) = s.started else { return };
        let elapsed = start.elapsed();
        let mut result = None;
        if elapsed < Duration::from_secs(14) {
            if let Some(rx) = s.response.as_ref() {
                match rx.try_recv() {
                    Ok(Some(report)) => {
                        s.identity_wait = report.state == "identity";
                        result = report.body;
                    }
                    Ok(None) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => return,
                    Err(_) => {}
                }
                s.response = None;
            } else {
                let script = format!(
                    "({})({})",
                    include_str!("info.js"),
                    serde_json::json!(s.target)
                );
                s.response = s.web.read_page(script).ok();
            }
            if result.is_none() {
                return;
            }
        }
        result = result.filter(|v| !v.is_empty());
        trace!(
            "정보 조회 완료 대상확인대기={} 추가정보={} 경과ms={}",
            s.identity_wait,
            result.is_some(),
            elapsed.as_millis()
        );
        s.status = if result.is_some() {
            tr!(info_title)
        } else {
            tr!(info_missing)
        };
        let text = format!(
            "{}\r\n{}",
            s.target.name,
            result.as_deref().unwrap_or(tr!(info_missing))
        );
        s.started = None;
        s.response = None;
        let d = self.ui.info;
        SetWindowTextW(d.reader, wide(&text).as_ptr());
        SendMessageW(d.reader, EM_SETSEL, 0, 0);
        if GetFocus() == d.reader && (self.ui.voice_enabled || result.is_none()) {
            Ui::notify(d.reader, &text);
        }
        if !s.target.url.contains("/groups/")
            && (!s.identity_wait
                || (s.owner == self.ui.search && self.search.action_source().is_some()))
        {
            if let Some(response) = self.relation_query("") {
                self.info.as_mut().unwrap().relation = Some(Relation {
                    started: Instant::now(),
                    mode: Operation::Discover,
                    response,
                });
            }
        }
        self.play("loaded.wav");
    }
    unsafe fn info_timeline(&mut self) {
        let Some(s) = self.info.as_ref() else { return };
        let target = s.target.clone();
        let owner = s.owner;
        self.close_info();
        if owner == self.ui.favorites {
            self.favorite_key(VK_RETURN);
        } else if owner == self.ui.discussion.window {
            self.discussion_person(target, VK_P);
        } else {
            if owner == self.ui.search {
                self.suspend_search();
            }
            self.visit_author(target);
        }
    }
    unsafe fn info_web(&mut self) {
        let Some(s) = self.info.as_mut() else { return };
        let d = self.ui.info;
        s.started = None;
        s.response = None;
        s.relation = None;
        EnableWindow(d.window, 0);
        let (w, h) = bounds(d.browser);
        s.web.resize(w, h);
        s.web.show_media();
        ShowWindow(d.browser, SW_SHOW);
        SetForegroundWindow(d.browser);
        s.web.focus();
    }
    pub(super) unsafe fn return_info(&mut self) {
        if self.info.as_ref().is_some_and(|s| s.web_only) {
            self.close_info();
            return;
        }
        let d = self.ui.info;
        EnableWindow(d.window, 1);
        SetForegroundWindow(d.window);
        SetFocus(d.reader);
        if let Some(s) = self.info.as_ref() {
            s.web.pause_video();
            if s.web.navigate(false, &s.target.url).is_ok() {
                self.load_info();
            }
        }
    }
    pub(super) unsafe fn close_info(&mut self) {
        if let Some(s) = self.info.take() {
            let d = self.ui.info;
            ShowWindow(d.browser, SW_HIDE);
            EnableWindow(d.window, 1);
            ShowWindow(d.window, SW_HIDE);
            SetWindowTextW(d.reader, wide("").as_ptr());
            SetWindowTextW(d.window, wide(tr!(info_title)).as_ptr());
            EnableWindow(s.owner, 1);
            SetForegroundWindow(s.owner);
            restore_focus(s.previous, s.owner);
            trace!(
                "정보 닫기 초점복귀={} 처리중={}",
                GetFocus() == s.previous,
                s.started.is_some()
            );
            if s.refresh && s.owner == self.ui.search {
                self.refresh_relations();
            }
        }
    }
    pub(super) unsafe fn info_message(&mut self, msg: &MSG) -> bool {
        let d = self.ui.info;
        if self.info.is_none() {
            return false;
        }
        if msg.hwnd == d.browser {
            match msg.message {
                BACK => {
                    ShowWindow(d.browser, SW_HIDE);
                    if self.account_check.is_none() {
                        self.check_account();
                    }
                }
                RESIZE => {
                    let (w, h) = bounds(d.browser);
                    if let Some(s) = &self.info {
                        s.web.resize(w, h);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if msg.hwnd != d.window && IsChild(d.window, msg.hwnd) == 0 {
            return false;
        }
        if IsWindowEnabled(d.window) == 0 {
            return matches!(msg.message, BACK | DISMISS | WM_KEYDOWN);
        }
        let focus = GetFocus();
        if self.info.as_ref().is_some_and(|s| {
            s.relation
                .as_ref()
                .is_some_and(|r| r.mode != Operation::Discover)
        }) {
            return matches!(msg.message, BACK | DISMISS | WM_KEYDOWN);
        }
        match msg.message {
            RESTORE if focus == d.window => {
                SetFocus(d.reader);
            }
            BACK => self.close_info(),
            DISMISS if d.actions.contains(&(msg.lParam as HWND)) => {
                self.relation_start(usize::from(msg.lParam == d.actions[1] as isize))
            }
            DISMISS if msg.lParam == d.timeline as isize => self.info_timeline(),
            DISMISS if msg.lParam == d.web as isize => self.info_web(),
            DISMISS if msg.lParam == d.close as isize => self.close_info(),
            WM_KEYDOWN => match msg.wParam as u16 {
                VK_ESCAPE | VK_BACK if !repeated(msg) => {
                    self.close_info();
                    self.play_back();
                }
                VK_TAB => tab(d.window, focus),
                VK_RETURN if focus != d.reader && !repeated(msg) => {
                    SendMessageW(focus, BM_CLICK, 0, 0);
                }
                VK_F4 if GetKeyState(VK_MENU as i32) >= 0 => {
                    let s = self.info.as_ref().unwrap();
                    if s.status == tr!(info_title) {
                        let n = discussion::text(d.reader).lines().count();
                        alert(d.window, &tr!(info_ready, n, s.actions.len()));
                    } else {
                        alert(d.window, s.status);
                    }
                    restore_focus(focus, d.reader);
                }
                VK_F6 if !repeated(msg) => self.info_web(),
                VK_F5 if !repeated(msg) => {
                    let s = self.info.as_ref().unwrap();
                    if s.web.navigate(false, &s.target.url).is_ok() {
                        self.load_info();
                    }
                }
                VK_A if GetKeyState(VK_CONTROL as i32) < 0 => {
                    SendMessageW(d.reader, EM_SETSEL, 0, -1);
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
}
