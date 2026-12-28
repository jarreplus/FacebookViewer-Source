use super::*;
use crate::timeline::ContentList;
use windows_sys::Win32::Foundation::HWND;

#[derive(Clone, Copy)]
pub struct Dialog {
    pub(super) window: HWND,
    prompt: HWND,
    filter: HWND,
    reader: HWND,
    picker: HWND,
    find: HWND,
    input_label: HWND,
    input: HWND,
    title: HWND,
    list: ContentList,
    status: HWND,
    web: HWND,
    close: HWND,
}
impl Dialog {
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let label = |s| control(window, "Static", s, WS_VISIBLE);
        let prompt = label(tr!(ms_filter));
        let filter = control(
            window,
            "Edit",
            "",
            WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        );
        let title = label(tr!(ms_chats));
        let reader = control(
            window,
            "Edit",
            "",
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        );
        let picker = control(
            window,
            "ListBox",
            "",
            WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32,
        );
        let find = control(
            window,
            "Edit",
            "",
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
        );
        for h in [reader, picker, find] {
            MoveWindow(h, 16, 38, 662, if h == find { 30 } else { 310 }, 1);
        }
        let list = ContentList::new(window, "Messenger", tr!(ms_chats), || {
            control(
                window,
                "ListBox",
                "",
                WS_VISIBLE | WS_BORDER | WS_TABSTOP | WS_VSCROLL | LBS_NOTIFY as u32,
            )
        });
        let input_label = label(tr!(ms_input));
        let input = control(
            window,
            "Edit",
            "",
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
        );
        MoveWindow(input_label, 16, 270, 662, 22, 1);
        MoveWindow(input, 16, 293, 662, 57, 1);
        let status = label("");
        let web = control(window, "Button", tr!(ms_web), WS_VISIBLE | WS_TABSTOP);
        let close = control(window, "Button", tr!(close), WS_VISIBLE | WS_TABSTOP);
        MoveWindow(prompt, 16, 12, 280, 26, 1);
        MoveWindow(filter, 302, 10, 376, 28, 1);
        MoveWindow(title, 16, 48, 660, 24, 1);
        MoveWindow(list.hwnd, 16, 75, 662, 272, 1);
        MoveWindow(status, 16, 354, 662, 56, 1);
        MoveWindow(web, 16, 415, 315, 34, 1);
        MoveWindow(close, 346, 415, 332, 34, 1);
        Self {
            window,
            prompt,
            filter,
            title,
            list,
            reader,
            picker,
            find,
            input_label,
            input,
            status,
            web,
            close,
        }
    }
    unsafe fn mode(self, thread: bool) {
        for h in [self.prompt, self.filter] {
            ShowWindow(h, if thread { SW_HIDE } else { SW_SHOW });
        }
        for h in [self.input_label, self.input] {
            ShowWindow(h, if thread { SW_SHOW } else { SW_HIDE });
        }
        EnableWindow(self.input, 0);
        if thread {
            MoveWindow(self.title, 16, 10, 662, 24, 1);
            MoveWindow(self.list.hwnd, 16, 38, 662, 225, 1);
        } else {
            MoveWindow(self.title, 16, 48, 660, 24, 1);
            MoveWindow(self.list.hwnd, 16, 75, 662, 272, 1);
        }
        let label = if thread {
            tr!(ms_messages)
        } else {
            tr!(ms_chats)
        };
        SetWindowTextW(self.title, wide(label).as_ptr());
        self.list.name(label);
        SetWindowTextW(
            self.close,
            wide(if thread { tr!(ms_back) } else { tr!(close) }).as_ptr(),
        );
        SetWindowTextW(self.web, wide(tr!(ms_web)).as_ptr());
    }
    unsafe fn status(self, s: &str, voice: bool) {
        SetWindowTextW(self.status, wide(s).as_ptr());
        if voice {
            Ui::notify(self.status, s);
        }
    }
}
#[derive(serde::Deserialize)]
struct Row {
    path: String,
    value: String,
    #[serde(default)]
    own: bool,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    media: Vec<String>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    links: Vec<crate::feed::Link>,
}
#[derive(serde::Deserialize)]
struct Reply {
    state: String,
    rows: Vec<Row>,
    pin: bool,
    #[serde(default)]
    recipient: String,
    #[serde(default)]
    editable: bool,
    #[serde(default)]
    counts: [usize; 5],
}
#[derive(Default)]
pub struct Session {
    chats: Vec<Row>,
    from_list: bool,
    contact: bool,
    from_search: bool,
    action: Option<WebAction>,
    restore_row: Option<String>,
    reply: Option<String>,
    pane: Option<Pane>,
    choices: Vec<Row>,
    managing: bool,
    older: Option<Instant>,
    visible: Vec<usize>,
    path: String,
    selected: String,
    query: String,
    started: Option<Instant>,
    rx: Option<Receiver<Option<Reply>>>,
    pin: bool,
    web: bool,
    stage: String,
    recipient: String,
    sending: Option<SendJob>,
    messages: Vec<Row>,
    next: Option<Instant>,
}
struct WebAction {
    op: &'static str,
    target: String,
    stats: [usize; 5],
    started: Instant,
}
struct SendJob {
    started: Instant,
    op: &'static str,
    text: String,
    rx: Option<Receiver<Option<Reply>>>,
}
fn script(path: &str, op: &str, recipient: &str, text: &str) -> String {
    message_script(path, op, recipient, text, None)
}
fn message_script(
    path: &str,
    op: &str,
    recipient: &str,
    text: &str,
    reply: Option<&str>,
) -> String {
    let q = serde_json::json!({"path":path,"reply":reply,"op":if op=="empty"{"read"}else{op},"allowEmpty":op=="empty","recipient":recipient,"text":text});
    format!("({})({q},{})", include_str!("messenger.js"), web::FACEBOOK)
}
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Read,
    Find,
    Pick,
}

impl Dialog {
    unsafe fn panel(self, pane: Option<Pane>) {
        for h in [self.list.hwnd, self.input_label, self.input, self.web] {
            ShowWindow(h, if pane.is_some() { SW_HIDE } else { SW_SHOW });
        }
        for (p, h) in [
            (Pane::Read, self.reader),
            (Pane::Pick, self.picker),
            (Pane::Find, self.find),
        ] {
            ShowWindow(h, if pane == Some(p) { SW_SHOW } else { SW_HIDE });
        }
        SetWindowTextW(
            self.close,
            wide(if pane.is_some() {
                tr!(close)
            } else {
                tr!(ms_back)
            })
            .as_ptr(),
        );
    }
}
impl Row {
    fn enrich(&mut self) {
        for kind in &self.media {
            let name = match kind.as_str() {
                "photo" => tr!(ms_photo),
                "audio" => tr!(ms_audio),
                "video" => tr!(ms_video),
                "file" => tr!(ms_file),
                _ => continue,
            };
            if !self.value.contains(name) {
                self.value.push_str(&format!(" [{name}]"));
            }
        }
        if !self.detail.is_empty()
            && self
                .value
                .split_whitespace()
                .eq(self.detail.split_whitespace())
        {
            self.value.clone_from(&self.detail);
        }
    }
}
impl Session {
    unsafe fn show_panel(&mut self, d: Dialog, pane: Pane) {
        self.pane = Some(pane);
        let (title, h) = match pane {
            Pane::Read => (tr!(ms_body), d.reader),
            Pane::Pick => (
                if self.managing {
                    tr!(mg_title)
                } else {
                    tr!(ms_picker)
                },
                d.picker,
            ),
            Pane::Find => (tr!(ms_find), d.find),
        };
        SetWindowTextW(d.title, wide(title).as_ptr());
        d.panel(Some(pane));
        SetFocus(h);
        if pane != Pane::Pick {
            SendMessageW(
                h,
                windows_sys::Win32::UI::Controls::EM_SETSEL,
                0,
                if pane == Pane::Find { -1 } else { 0 },
            );
        }
        d.status(
            if pane == Pane::Pick {
                if self.managing {
                    tr!(mg_hint)
                } else {
                    tr!(ms_pick_hint)
                }
            } else {
                ""
            },
            false,
        );
    }
    unsafe fn back_label(&self, d: Dialog) {
        if self.from_search {
            SetWindowTextW(d.close, wide(tr!(ms_previous)).as_ptr());
        }
    }
    unsafe fn close_panel(&mut self, d: Dialog) {
        self.pane = None;
        d.panel(None);
        self.back_label(d);
        SetWindowTextW(d.reader, wide("").as_ptr());
        SetWindowTextW(d.title, wide(&self.recipient).as_ptr());
        SendMessageW(d.picker, LB_RESETCONTENT, 0, 0);
        self.choices.clear();
        SetFocus(d.list.hwnd);
        d.status(tr!(ms_keys), false);
    }
    unsafe fn find_message(&self, d: Dialog, back: bool, voice: bool) {
        let term = discussion::text(d.find).trim().to_lowercase();
        let len = self.messages.len();
        let pos = d.list.index().min(len);
        if !term.is_empty() {
            for step in 1..=len {
                let i = if back {
                    (pos + len - step) % len
                } else {
                    (pos + step) % len
                };
                let row = &self.messages[i];
                if row.value.to_lowercase().contains(&term)
                    || row.detail.to_lowercase().contains(&term)
                {
                    d.list.select_and_notify(i);
                    d.status(&tr!(ms_count, len), false);
                    return;
                }
            }
        }
        d.status(tr!(no_results), voice);
    }
    unsafe fn reply_label(&mut self, d: Dialog, target: Option<String>) {
        SetWindowTextW(
            d.input_label,
            wide(if target.is_some() {
                tr!(ms_reply_input)
            } else {
                tr!(ms_input)
            })
            .as_ptr(),
        );
        self.reply = target;
    }
}
fn reaction_name(s: &str) -> &str {
    match s.trim_end_matches('\u{fe0f}') {
        "❤" | "♥" => tr!(love),
        "😆" | "😂" => tr!(haha),
        "😮" => tr!(wow),
        "😢" => tr!(sad),
        "😡" => tr!(angry),
        "👍" => tr!(like),
        _ => s,
    }
}
impl Session {
    unsafe fn render(&mut self, d: Dialog, voice: bool) {
        self.visible.clear();
        d.list.clear();
        let mut pos = 0;
        let term = self.query.trim().to_lowercase();
        for (i, r) in self.chats.iter().enumerate() {
            if !term.is_empty() && !r.value.to_lowercase().contains(&term) {
                continue;
            }
            if self.selected == r.path {
                pos = self.visible.len();
            }
            self.visible.push(i);
            if r.unread {
                d.list.push(&format!("{} · {}", tr!(unread), r.value));
            } else {
                d.list.push(&r.value);
            }
        }
        if !self.visible.is_empty() {
            if self.selected.is_empty() && self.from_list {
                pos = self
                    .visible
                    .iter()
                    .position(|&i| self.chats[i].unread)
                    .unwrap_or(0);
            }
            d.list.select(pos);
        }
        d.status(
            &format!(
                "{}. {} {}",
                tr!(ms_count, self.visible.len()),
                tr!(ms_hint),
                if self.pin { tr!(ms_pin) } else { "" }
            ),
            voice,
        );
    }
}
impl App {
    pub(super) unsafe fn message_contact(&mut self, person: Favorite) {
        if self.login
            || self.messenger.is_some()
            || !person.url.starts_with("https://www.facebook.com/")
        {
            return;
        }
        if !self.open_task_page(&person.url) {
            self.ui.search_message(tr!(ms_error));
            return;
        }
        self.suspend_search();
        self.messenger = Some(Session {
            contact: true,
            path: person.url,
            recipient: person.name,
            ..Session::default()
        });
        let d = self.ui.messenger;
        EnableWindow(self.ui.main, 0);
        d.mode(false);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        SetFocus(d.close);
        self.start_message_action("contact", String::new());
    }
    unsafe fn start_message_action(&mut self, op: &'static str, target: String) {
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        m.rx = None;
        m.action = Some(WebAction {
            op,
            target,
            stats: [0; 5],
            started: Instant::now(),
        });
        self.ui
            .messenger
            .status(tr!(ms_wait), self.ui.voice_enabled);
        trace!("메신저 웹 작업 시작 종류={op}");
        self.play("loading.wav");
    }
    unsafe fn poll_message_action(&mut self) {
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        let Some(job) = m.action.as_mut() else { return };
        let op = job.op;
        let response =
            if job.started.elapsed() >= Duration::from_secs(if m.contact { 9 } else { 4 }) {
                None
            } else if let Some(rx) = m.rx.take() {
                match rx.try_recv() {
                    Ok(Some(reply)) if reply.state == "wait" => {
                        job.stats = reply.counts;
                        return;
                    }
                    Ok(r) => r,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        m.rx = Some(rx);
                        return;
                    }
                    _ => None,
                }
            } else {
                let Ok(rx) = self
                    .web
                    .read_page(script(&m.path, op, &m.recipient, &job.target))
                else {
                    job.started = Instant::now() - Duration::from_secs(10);
                    return;
                };
                m.rx = Some(rx);
                return;
            };
        let state = response.as_ref().map_or("error", |r| r.state.as_str());
        let next = match (op, state) {
            ("contact", "opened") => Some("settings"),
            ("settings", "menu") => Some("fullChat"),
            ("fullChat", "moving") => Some("chatPath"),
            ("reply", "opened") => Some("replyReady"),
            ("manage", "opened") => Some("listActions"),
            ("react", "opened") => Some("options"),
            ("dismiss", "closing") => Some("closed"),
            _ => None,
        };
        if let Some(step) = next {
            job.op = step;
            return;
        }
        let Some(job) = m.action.take() else { return };
        let d = self.ui.messenger;
        let voice = self.ui.voice_enabled;
        trace!(
            "메신저 작업 단계={op} 성공={} 구조={:?}",
            matches!(
                state,
                "threadPath" | "ready" | "choices" | "requested" | "closed" | "editor" | "focused"
            ),
            job.stats
        );
        if m.contact {
            if state == "threadPath" {
                if let Some(path) = response
                    .as_ref()
                    .and_then(|r| r.rows.first())
                    .map(|r| &r.path)
                    .filter(|p| p.starts_with("/messages/") && !p.contains(['?', '#', '\\']))
                {
                    m.path.clone_from(path);
                    m.contact = false;
                    m.from_search = true;
                    trace!("메신저 프로필 대화 주소 확인");
                    self.load_messenger(true);
                    return;
                }
            }
            m.web = true;
            ShowWindow(d.window, SW_HIDE);
            self.show_browser(if op != "contact" {
                tr!(ms_contact)
            } else {
                tr!(ms_manual)
            });
        } else {
            match (op, state) {
                ("replyReady", "ready") => {
                    m.reply_label(d, Some(job.target));
                    SetFocus(d.input);
                    d.status(tr!(ms_reply_hint), voice);
                }
                ("listActions", _) if state != "choices" => {
                    trace!("메시지 관리 웹 전환 상태={state}");
                    m.web = true;
                    m.restore_row = Some(job.target);
                    ShowWindow(d.window, SW_HIDE);
                    self.show_browser(tr!(ms_manual));
                }
                ("manageItem", "editor" | "focused") => {
                    m.web = true;
                    m.restore_row = m.messages.get(d.list.index()).map(|r| r.path.clone());
                    ShowWindow(d.window, SW_HIDE);
                    self.show_browser(match state {
                        "focused" => tr!(pt_focus),
                        "editor" => web_title(),
                        _ => tr!(ms_manual),
                    });
                }
                ("options" | "listActions", "choices") => {
                    m.managing = op == "listActions";
                    m.choices = response.map(|r| r.rows).unwrap_or_default();
                    SendMessageW(d.picker, LB_RESETCONTENT, 0, 0);
                    for item in &m.choices {
                        let name = reaction_name(&item.value);
                        let name = if item.own {
                            tr!(ms_toggle, name)
                        } else {
                            name.to_string()
                        };
                        SendMessageW(d.picker, LB_ADDSTRING, 0, wide(&name).as_ptr() as _);
                    }
                    SendMessageW(d.picker, LB_SETCURSEL, 0, 0);
                    trace!("메신저 선택 항목={} 관리={}", m.choices.len(), m.managing);
                    m.show_panel(d, Pane::Pick);
                }
                ("choose", "requested") => {
                    d.status(tr!(ms_requested), voice);
                    m.next = Some(Instant::now());
                }
                ("closed", "closed") => {
                    d.status(tr!(ms_keys), false);
                    self.play_back();
                    return;
                }
                _ => {
                    self.load_messenger(true);
                    if matches!(op, "dismiss" | "closed") {
                        return;
                    }
                    alert(
                        d.window,
                        if op == "choose" {
                            tr!(ms_uncertain)
                        } else {
                            tr!(ms_unavailable)
                        },
                    );
                    return;
                }
            }
        }
        self.play("loaded.wav");
    }
    unsafe fn end_message_contact(&mut self) {
        self.clear_messenger();
        self.browser_return = None;
        EnableWindow(self.ui.main, 1);
        self.resume_search();
    }
    pub(super) unsafe fn open_messenger(&mut self) {
        if self.messenger.is_some() || self.login {
            return;
        }
        if !self.open_task_page("https://www.facebook.com/") {
            alert(self.ui.main, tr!(ms_error));
            return;
        }
        self.next_index = None;
        self.cancel_expansion();
        self.response = None;
        self.messenger = Some(Session {
            from_list: GetFocus() == self.ui.list,
            ..Session::default()
        });
        let d = self.ui.messenger;
        EnableWindow(self.ui.main, 0);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        self.load_messenger(false);
    }
    unsafe fn load_messenger(&mut self, navigate: bool) {
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        let d = self.ui.messenger;
        let thread = !m.path.is_empty();
        m.rx = None;
        m.stage.clear();
        m.next = None;
        m.messages.clear();
        m.reply_label(d, None);
        SetWindowTextW(d.find, wide("").as_ptr());
        m.older = None;
        m.recipient.clear();
        m.pin = false;
        m.started = Some(Instant::now());
        d.mode(thread);
        m.back_label(d);
        d.list.clear();
        m.visible.clear();
        SetFocus(d.list.hwnd);
        if navigate
            && self
                .web
                .navigate(
                    false,
                    &format!(
                        "https://www.facebook.com{}",
                        if thread { &m.path } else { "/" }
                    ),
                )
                .is_err()
        {
            m.started = None;
            d.status(tr!(ms_error), true);
            return;
        }
        trace!("메신저 로딩 대화열기={thread}");
        d.status(tr!(ms_wait), self.ui.voice_enabled);
        self.play("loading.wav");
    }
    pub(super) unsafe fn poll_messenger(&mut self) {
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        if m.web || m.pane.is_some() {
            return;
        }
        if self.links.is_some() {
            self.poll_links();
            return;
        }
        if m.action.is_some() {
            self.poll_message_action();
            return;
        }
        if m.sending.is_some() {
            self.poll_send_message();
            return;
        }
        let d = self.ui.messenger;
        if m.path.is_empty() {
            let query = discussion::text(d.filter);
            if m.query != query {
                m.query = query;
                if m.started.is_none() && !m.chats.is_empty() {
                    m.render(d, false);
                }
            }
        }
        let Some(start) = m.started else {
            self.poll_live();
            return;
        };
        let elapsed = start.elapsed();
        let mut rows = Vec::new();
        if elapsed < Duration::from_secs(15) {
            let Some(rx) = m.rx.take() else {
                m.rx = self
                    .web
                    .read_page(script(
                        &m.path,
                        if elapsed.as_secs() >= 6 {
                            "empty"
                        } else {
                            "read"
                        },
                        "",
                        "",
                    ))
                    .ok();
                return;
            };
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    m.rx = Some(rx);
                    return;
                }
                Ok(Some(r)) => {
                    m.pin = r.pin;
                    if !m.path.is_empty()
                        && m.stage != r.state
                        && matches!(r.state.as_str(), "ok" | "messages")
                    {
                        trace!(
                            "메신저 구조 문서/게시물/그룹/레이블/자식={:?} 입력가능={}",
                            r.counts,
                            r.editable
                        );
                    }
                    if r.state == "restore" {
                        trace!("메신저 공식 화면에서 기록 복원 필요");
                    } else if r.state != "ok" {
                        if matches!(
                            r.state.as_str(),
                            "origin"
                                | "home"
                                | "dialog"
                                | "header"
                                | "chats"
                                | "links"
                                | "address"
                                | "main"
                                | "thread"
                                | "messages"
                        ) && m.stage != r.state
                        {
                            m.stage = r.state;
                            trace!("메신저 대기 단계={} 복원안내={}", m.stage, m.pin);
                        }
                        return;
                    }
                    if !m.path.is_empty() && r.state == "ok" {
                        m.recipient = r.recipient;
                        if !m.recipient.is_empty() {
                            SetWindowTextW(d.title, wide(&m.recipient).as_ptr());
                            d.list
                                .name(&format!("{} {}", tr!(ms_messages), m.recipient));
                            EnableWindow(d.input, r.editable as i32);
                        }
                    }
                    rows = r.rows;
                }
                _ => return,
            }
        }
        m.started = None;
        m.rx = None;
        trace!(
            "메신저 로딩 완료 대화열기={} 항목={} 경과ms={} 복원안내={}",
            !m.path.is_empty(),
            rows.len(),
            elapsed.as_millis(),
            m.pin
        );
        if rows.is_empty() && IsWindowEnabled(d.input) == 0 {
            if m.path.is_empty() {
                m.chats.clear();
            }
            d.status(if m.pin { tr!(ms_pin) } else { tr!(ms_error) }, true);
        } else if m.path.is_empty() {
            trace!(
                "메신저 읽지 않은 대화 수={}",
                rows.iter().filter(|r| r.unread).count()
            );
            m.chats = std::mem::take(&mut rows);
            m.render(d, self.ui.voice_enabled);
        } else {
            for r in &mut rows {
                r.enrich();
                d.list.push(&r.value);
            }
            if !rows.is_empty() {
                let index = m
                    .restore_row
                    .take()
                    .and_then(|id| rows.iter().position(|r| r.path == id))
                    .unwrap_or(rows.len() - 1);
                d.list.select(index);
            } else {
                SetFocus(d.input);
            }
            d.status(
                &format!(
                    "{}. {}",
                    tr!(ms_count, rows.len()),
                    if m.pin {
                        tr!(ms_pin)
                    } else if IsWindowEnabled(d.input) != 0 {
                        tr!(ms_keys)
                    } else {
                        tr!(ms_error)
                    }
                ),
                self.ui.voice_enabled,
            );
        }
        if !m.path.is_empty() && !m.recipient.is_empty() {
            m.messages = rows;
            m.next = Some(Instant::now() + Duration::from_secs(2));
        }
        self.play("loaded.wav");
    }
    pub(super) unsafe fn clear_messenger(&mut self) {
        if self.messenger.take().is_none() {
            return;
        }
        let d = self.ui.messenger;
        ShowWindow(d.window, SW_HIDE);
        d.panel(None);
        for h in [d.find, d.reader] {
            SetWindowTextW(h, wide("").as_ptr());
        }
        SendMessageW(d.picker, LB_RESETCONTENT, 0, 0);
        SetWindowTextW(d.input_label, wide(tr!(ms_input)).as_ptr());
        d.list.clear();
        SetWindowTextW(d.filter, wide("").as_ptr());
        SetWindowTextW(d.input, wide("").as_ptr());
        d.mode(false);
        self.restore_task_page();
    }
    pub(super) unsafe fn return_messenger(&mut self) {
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        if m.contact {
            self.end_message_contact();
            return;
        }
        m.web = false;
        self.browser_return = None;
        let d = self.ui.messenger;
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        // Re-read the restored thread without reloading the encryption session.
        let reload = m.path.is_empty();
        self.load_messenger(reload);
    }
    pub(super) unsafe fn messenger_event(&mut self, msg: &MSG) -> bool {
        let Some(m) = self.messenger.as_mut() else {
            return false;
        };
        let d = self.ui.messenger;
        if m.web || (msg.hwnd != d.window && IsChild(d.window, msg.hwnd) == 0) {
            return false;
        }
        let focus = GetFocus();
        let k = match msg.message {
            RESTORE if focus == d.window => {
                SetFocus(d.list.hwnd);
                return true;
            }
            BACK => VK_ESCAPE,
            DISMISS if msg.lParam == d.web as isize => VK_F6,
            DISMISS => VK_ESCAPE,
            OPEN => VK_RETURN,
            WM_SYSKEYDOWN if msg.wParam == VK_F10 as usize => VK_F10,
            WM_KEYDOWN => msg.wParam as u16,
            _ => return false,
        };
        if repeated(msg) && matches!(k, VK_ESCAPE | VK_RETURN) {
            return true;
        }
        if m.action.is_some() {
            if (k == VK_ESCAPE || (focus == d.close && k == VK_RETURN))
                && !m.action.as_ref().is_some_and(|a| a.op == "choose")
            {
                if m.contact {
                    self.end_message_contact();
                } else {
                    m.action = None;
                    m.rx = None;
                    self.load_messenger(true);
                }
            }
            return true;
        }
        let thread = !m.path.is_empty();
        if let Some(pane) = m.pane {
            if k == VK_ESCAPE
                || (k == VK_BACK && pane != Pane::Find)
                || (k == VK_RETURN && focus == d.close)
            {
                m.close_panel(d);
                if pane == Pane::Pick {
                    self.start_message_action("dismiss", String::new());
                } else {
                    self.play_back();
                }
                return true;
            }
            if k == VK_TAB {
                tab(d.window, focus);
                return true;
            }
            if k == VK_A
                && GetKeyState(VK_CONTROL as i32) < 0
                && (focus == d.reader || focus == d.find)
            {
                SendMessageW(focus, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
                return true;
            }
            if k == VK_RETURN && !repeated(msg) {
                if pane == Pane::Find {
                    m.close_panel(d);
                    m.find_message(d, false, self.ui.voice_enabled);
                } else if pane == Pane::Pick && focus == d.picker {
                    let i = SendMessageW(d.picker, LB_GETCURSEL, 0, 0) as usize;
                    if let Some(item) = m.choices.get(i) {
                        let id = item.path.clone();
                        let op = if m.managing { "manageItem" } else { "choose" };
                        m.close_panel(d);
                        self.start_message_action(op, id);
                    }
                }
                return true;
            }
            return false;
        }
        if m.reply.is_some() && m.sending.is_none() {
            if k == VK_ESCAPE
                || (k == VK_BACK && focus != d.input)
                || (k == VK_RETURN && focus == d.close)
            {
                if GetWindowTextLengthW(d.input) == 0
                    || discussion::confirm(d.window, tr!(ms_cancel_reply))
                {
                    SetWindowTextW(d.input, wide("").as_ptr());
                    m.reply_label(d, None);
                    SetFocus(d.list.hwnd);
                    self.start_message_action("dismiss", String::new());
                }
                return true;
            }
            if matches!(k, VK_F5 | VK_F6)
                || (focus == d.web && k == VK_RETURN)
                || (focus == d.list.hwnd
                    && matches!(k, VK_B | VK_R | VK_UP)
                    && (k != VK_UP || d.list.index() == 0))
            {
                d.status(tr!(ms_reply_hint), self.ui.voice_enabled);
                return true;
            }
        }
        if m.sending.is_some()
            && matches!(k, VK_ESCAPE | VK_F5 | VK_F6 | VK_RETURN | VK_BACK | VK_UP)
        {
            return true;
        }
        if focus == d.input && msg.message == WM_KEYDOWN {
            match k {
                VK_RETURN => {
                    if repeated(msg) {
                        return true;
                    }
                    use windows_sys::Win32::UI::Input::Ime::*;
                    let ctx = ImmGetContext(d.input);
                    if !ctx.is_null() {
                        let composing =
                            ImmGetCompositionStringW(ctx, GCS_COMPSTR, null_mut(), 0) > 0;
                        ImmReleaseContext(d.input, ctx);
                        if composing {
                            return false;
                        }
                    }
                    if GetKeyState(VK_CONTROL as i32) < 0 {
                        SendMessageW(
                            d.input,
                            windows_sys::Win32::UI::Controls::EM_REPLACESEL,
                            1,
                            wide("\r\n").as_ptr() as _,
                        );
                    } else if GetKeyState(VK_SHIFT as i32) >= 0 && GetKeyState(VK_MENU as i32) >= 0
                    {
                        let text = discussion::text(d.input);
                        if !text.trim().is_empty() && !m.recipient.is_empty() && thread {
                            m.rx = None;
                            m.older = None;
                            m.sending = Some(SendJob {
                                started: Instant::now(),
                                text,
                                op: "prepare",
                                rx: None,
                            });
                            SendMessageW(
                                d.input,
                                windows_sys::Win32::UI::Controls::EM_SETREADONLY,
                                1,
                                0,
                            );
                            d.status(tr!(ms_sending), self.ui.voice_enabled);
                            trace!("메신저 전송 요청");
                        }
                    }
                    return true;
                }
                VK_ESCAPE | VK_TAB | VK_F4 | VK_F5 | VK_F6 => {}
                _ => return false,
            }
        }
        if repeated(msg)
            && matches!(k, VK_ESCAPE | VK_BACK | VK_F5 | VK_RETURN | VK_F6 | VK_N)
            && focus != d.filter
        {
            return true;
        }
        match k {
            VK_RETURN | VK_F | VK_F3
                if thread
                    && focus == d.list.hwnd
                    && (k != VK_F || GetKeyState(VK_CONTROL as i32) < 0) =>
            {
                if m.older.is_some() || m.sending.is_some() || repeated(msg) {
                    return true;
                }
                if k == VK_RETURN {
                    if let Some(row) = m.messages.get(d.list.index()) {
                        let text = if row.detail.is_empty()
                            || row
                                .detail
                                .split_whitespace()
                                .eq(row.value.split_whitespace())
                        {
                            &row.value
                        } else {
                            &row.detail
                        };
                        let body = text.replace("\r\n", "\n").replace('\n', "\r\n");
                        SetWindowTextW(d.reader, wide(&body).as_ptr());
                        m.show_panel(d, Pane::Read);
                    }
                } else if k == VK_F || discussion::text(d.find).trim().is_empty() {
                    m.show_panel(d, Pane::Find);
                } else {
                    m.find_message(d, GetKeyState(VK_SHIFT as i32) < 0, self.ui.voice_enabled);
                }
            }
            VK_APPS | VK_F10 | VK_DELETE | VK_F2
                if thread
                    && focus == d.list.hwnd
                    && (k != VK_F10 || GetKeyState(VK_SHIFT as i32) < 0) =>
            {
                if repeated(msg) || m.reply.is_some() || m.sending.is_some() || m.older.is_some() {
                    return true;
                }
                let Some(row) = m.messages.get(d.list.index()) else {
                    return true;
                };
                if GetWindowTextLengthW(d.input) > 0 {
                    d.status(tr!(mg_draft), true);
                    return true;
                }
                let target = row.path.clone();
                self.start_message_action("manage", target);
            }
            VK_L | VK_B | VK_R
                if thread
                    && focus == d.list.hwnd
                    && [VK_CONTROL, VK_MENU, VK_SHIFT]
                        .iter()
                        .all(|&v| GetKeyState(v as i32) >= 0) =>
            {
                if repeated(msg) || m.sending.is_some() || m.older.is_some() {
                    return true;
                }
                let Some(row) = m.messages.get(d.list.index()) else {
                    return true;
                };
                if k == VK_L {
                    let links: Vec<_> = row.links.iter().filter(|l| l.allowed()).cloned().collect();
                    if links.is_empty() {
                        d.status(tr!(ms_no_links), true);
                    } else {
                        self.open_links(links, d.window, false);
                    }
                } else {
                    if k == VK_B
                        && (GetWindowTextLengthW(d.input) > 0 || IsWindowEnabled(d.input) == 0)
                    {
                        d.status(tr!(ms_draft), true);
                        return true;
                    }
                    let target = row.path.clone();
                    self.start_message_action(if k == VK_B { "reply" } else { "react" }, target);
                }
            }
            VK_U if !thread && focus == d.list.hwnd && GetKeyState(VK_CONTROL as i32) >= 0 => {
                let len = m.visible.len();
                let pos = d.list.index().min(len);
                if let Some(i) = (1..=len)
                    .map(|step| (pos + step) % len)
                    .find(|&i| m.chats[m.visible[i]].unread)
                {
                    d.list.select(i);
                    d.status(tr!(unread), self.ui.voice_enabled);
                } else {
                    d.status(tr!(ms_no_unread), self.ui.voice_enabled);
                }
            }
            VK_C | VK_INSERT
                if thread && focus == d.list.hwnd && GetKeyState(VK_CONTROL as i32) < 0 =>
            {
                if let Some(row) = m.messages.get(d.list.index()) {
                    let ok = self.ui.finder.copy(&row.value);
                    d.status(
                        if ok {
                            tr!(copied_all)
                        } else {
                            tr!(copy_failed)
                        },
                        !ok || self.ui.voice_enabled,
                    );
                }
            }
            VK_UP
                if thread
                    && focus == d.list.hwnd
                    && d.list.index() == 0
                    && !m.messages.is_empty() =>
            {
                if !repeated(msg) && m.older.is_none() && m.sending.is_none() {
                    m.rx = self
                        .web
                        .read_page(script(&m.path, "older", &m.recipient, ""))
                        .ok();
                    m.older = Some(Instant::now());
                    m.next = Some(Instant::now() + Duration::from_millis(350));
                    d.status(tr!(ms_wait), self.ui.voice_enabled);
                    trace!("메신저 이전 기록 요청");
                    self.play("loading.wav");
                }
            }
            VK_F if !thread && GetKeyState(VK_CONTROL as i32) < 0 => {
                SetFocus(d.filter);
            }
            VK_TAB if thread && IsWindowEnabled(d.input) != 0 => {
                SetFocus(if focus == d.list.hwnd {
                    d.input
                } else {
                    d.list.hwnd
                });
            }
            VK_TAB => tab(d.window, focus),
            VK_F4 if GetKeyState(VK_MENU as i32) >= 0 => return false,
            VK_F4 => alert(d.window, &discussion::text(d.status)),
            VK_F5 => {
                if !thread {
                    if let Some(&i) = m.visible.get(d.list.index()) {
                        m.selected.clone_from(&m.chats[i].path);
                    }
                }
                self.load_messenger(true);
            }
            VK_ESCAPE | VK_BACK | VK_RETURN
                if k == VK_ESCAPE
                    || (k == VK_BACK && focus != d.filter)
                    || (k == VK_RETURN && focus == d.close) =>
            {
                if thread {
                    if GetWindowTextLengthW(d.input) > 0
                        && !discussion::confirm(d.window, tr!(ms_discard))
                    {
                        return true;
                    }
                    SetWindowTextW(d.input, wide("").as_ptr());
                    if m.from_search {
                        self.end_message_contact();
                        self.play_back();
                        return true;
                    }
                    m.path.clear();
                    self.load_messenger(true);
                } else {
                    let from_list = m.from_list;
                    self.clear_messenger();
                    EnableWindow(self.ui.main, 1);
                    SetForegroundWindow(self.ui.main);
                    SetFocus(if from_list {
                        self.ui.list
                    } else {
                        self.ui.menu
                    });
                }
                self.play_back();
            }
            VK_N if thread && focus == d.list.hwnd => {
                SetFocus(d.input);
            }
            VK_F6 | VK_RETURN if k == VK_F6 || focus == d.web => {
                m.restore_row = m.messages.get(d.list.index()).map(|row| row.path.clone());
                m.web = true;
                m.rx = None;
                ShowWindow(d.window, SW_HIDE);
                self.show_browser(web_title());
            }
            VK_RETURN if focus == d.filter => {
                m.query = discussion::text(d.filter);
                if m.started.is_none() && !m.chats.is_empty() {
                    m.render(d, false);
                }
                SetFocus(d.list.hwnd);
            }
            VK_RETURN if focus == d.list.hwnd && !thread => {
                if let Some(&i) = m.visible.get(d.list.index()) {
                    let path = &m.chats[i].path;
                    if !path.starts_with("/messages/") || path.contains(['?', '#', '\\']) {
                        return true;
                    }
                    m.path.clone_from(path);
                    m.selected.clone_from(path);
                    self.load_messenger(true);
                }
            }
            _ => return false,
        }
        true
    }
}

impl Session {
    unsafe fn update_rows(&mut self, d: Dialog, mut rows: Vec<Row>, sent: bool) -> bool {
        for row in &mut rows {
            row.enrich();
        }
        if rows.is_empty() {
            return false;
        }
        let pos = d.list.index();
        let anchor = self.messages.get(pos).map(|r| &r.path);
        let previous = self
            .messages
            .last()
            .and_then(|old| rows.iter().position(|r| r.path == old.path));
        let incoming = previous.is_some_and(|i| rows[i + 1..].iter().any(|r| !r.own));
        if !sent
            && self
                .messages
                .iter()
                .map(|r| (&r.path, &r.value))
                .eq(rows.iter().map(|r| (&r.path, &r.value)))
        {
            self.messages = rows;
            return false;
        }
        let end = sent
            || (self.older.is_none()
                && pos >= self.messages.len().saturating_sub(1)
                && previous.is_some_and(|i| i + 1 < rows.len()));
        let target = if end {
            rows.len() - 1
        } else {
            rows.iter()
                .position(|r| Some(&r.path) == anchor)
                .unwrap_or(pos.min(rows.len() - 1))
        };
        let top = d.list.top();
        d.list.clear();
        for row in &rows {
            d.list.push(&row.value);
        }
        d.list.select(target);
        if !end {
            d.list
                .restore_top(top.saturating_add(target).saturating_sub(pos));
        }
        self.messages = rows;
        incoming && !sent
    }
}
impl App {
    unsafe fn poll_live(&mut self) {
        let d = self.ui.messenger;
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        let Some(next) = m.next else { return };
        if Instant::now() < next {
            return;
        }
        if m.older
            .is_some_and(|start| start.elapsed() >= Duration::from_secs(6))
        {
            m.older = None;
            m.rx = None;
            m.next = Some(Instant::now() + Duration::from_secs(2));
            d.status(tr!(ms_no_older), self.ui.voice_enabled);
            trace!("메신저 이전 기록 추가 없음");
            self.play("loaded.wav");
            return;
        }
        if let Some(rx) = m.rx.take() {
            match rx.try_recv() {
                Ok(Some(r)) if r.state == "ok" && r.recipient == m.recipient => {
                    if m.older.is_some() {
                        let added = m
                            .messages
                            .first()
                            .and_then(|old| r.rows.iter().position(|row| row.path == old.path))
                            .unwrap_or(0);
                        if added > 0 {
                            let move_back = GetFocus() == d.list.hwnd && d.list.index() == 0;
                            let incoming = m.update_rows(d, r.rows, false);
                            if move_back {
                                d.list.select(added - 1);
                            }
                            m.older = None;
                            m.next = Some(Instant::now() + Duration::from_secs(2));
                            d.status(&tr!(ms_older, added), self.ui.voice_enabled);
                            trace!("메신저 이전 기록 추가={added}");
                            self.play(if incoming && self.watcher.options.sound {
                                "message-in.wav"
                            } else {
                                "loaded.wav"
                            });
                            return;
                        }
                        m.next = Some(Instant::now() + Duration::from_millis(400));
                        return;
                    }
                    if m.update_rows(d, r.rows, false) {
                        trace!("메신저 수신 목록 갱신");
                        if self.watcher.options.sound {
                            self.play("message-in.wav");
                        }
                        if self.ui.voice_enabled && self.watcher.options.voice {
                            Ui::notify(d.status, tr!(ms_received));
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty)
                    if next.elapsed() < Duration::from_secs(6) =>
                {
                    m.rx = Some(rx);
                    return;
                }
                _ => {}
            }
            if let Some(m) = self.messenger.as_mut() {
                m.next = Some(Instant::now() + Duration::from_secs(2));
            }
        } else {
            m.rx = self.web.read_page(script(&m.path, "live", "", "")).ok();
            if m.rx.is_none() {
                m.next = Some(Instant::now() + Duration::from_secs(3));
            }
        }
    }
    unsafe fn poll_send_message(&mut self) {
        let d = self.ui.messenger;
        let Some(m) = self.messenger.as_mut() else {
            return;
        };
        let Some(mut job) = m.sending.take() else {
            return;
        };
        // Only the read-only verification may repeat. Never retry a click.
        let reply = if job.started.elapsed() > Duration::from_secs(12) {
            None
        } else if let Some(rx) = job.rx.take() {
            match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    job.rx = Some(rx);
                    m.sending = Some(job);
                    return;
                }
                _ => None,
            }
        } else {
            if let Ok(rx) = self.web.read_page(message_script(
                &m.path,
                job.op,
                &m.recipient,
                &job.text,
                m.reply.as_deref(),
            )) {
                job.rx = Some(rx);
                m.sending = Some(job);
                return;
            }
            None
        };
        let state = reply.as_ref().map_or("error", |r| r.state.as_str());
        let next = match (job.op, state) {
            ("prepare", "prepared") => Some("send"),
            ("send", "clicked") | ("check", "pending") => Some("check"),
            _ => None,
        };
        if let Some(op) = next {
            job.op = op;
            m.sending = Some(job);
            return;
        }
        let sent = job.op == "check" && state == "shown";
        let unknown = job.op == "check" || (job.op == "send" && state == "error");
        trace!(
            "메신저 전송 단계={} 표시확인={sent} 결과불명={unknown} 버튼없음={} 입력불일치={}",
            job.op,
            state == "no_button",
            state == "mismatch"
        );
        SendMessageW(
            d.input,
            windows_sys::Win32::UI::Controls::EM_SETREADONLY,
            0,
            0,
        );
        m.next = Some(Instant::now() + Duration::from_secs(2));
        if sent {
            if let Some(r) = reply {
                m.update_rows(d, r.rows, true);
            }
            SetWindowTextW(d.input, wide("").as_ptr());
            m.reply_label(d, None);
            d.status(tr!(ms_shown), self.ui.voice_enabled);
            self.play("message-out.wav");
        } else {
            d.status(
                if unknown {
                    tr!(ms_unknown)
                } else {
                    tr!(ms_unsent)
                },
                true,
            );
        }
    }
}
