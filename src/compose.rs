use crate::{
    discussion::{confirm, text},
    ui::*,
    App, Web,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{EM_SETLIMITTEXT, EM_SETREADONLY, EM_SETSEL},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Report {
    state: String,
    current: String,
    choices: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Phase {
    Loading,
    Editing,
    Preparing,
    Publishing,
    Observing,
    Retry,
    Stopped,
}

pub struct Session {
    previous: HWND,
    web: Web,
    account: String,
    target: String,
    title: String,
    phase: Phase,
    started: Instant,
    response: Option<Receiver<Option<Report>>>,
    options: Vec<String>,
    body: String,
    scope: String,
    last_wait: &'static str,
}

impl Session {
    fn key(&self) -> u64 {
        crate::action_key("post", &self.target, &self.account, &self.body)
    }
    fn transition(&mut self, phase: Phase) {
        trace!(
            "게시물 작성 단계={:?} 다음={phase:?} 경과_ms={}",
            self.phase,
            self.started.elapsed().as_millis()
        );
        self.phase = phase;
        self.started = Instant::now();
        self.response = None;
        self.last_wait = "wait";
    }
    unsafe fn retry(
        &mut self,
        app_window: HWND,
        settings: &std::path::Path,
        d: Dialog,
    ) -> Result<(), &'static str> {
        let web = Web::facebook(app_window, settings).map_err(|_| tr!(cannot_prepare_editor))?;
        web.navigate(false, &self.target)
            .map_err(|_| tr!(cannot_open_destination))?;
        self.web = web;
        self.transition(Phase::Loading);
        EnableWindow(d.post, 0);
        EnableWindow(d.combo, 0);
        SetFocus(d.edit);
        Ok(())
    }
    unsafe fn poll(&mut self) -> Option<Report> {
        if let Some(rx) = &self.response {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Some(report)) => report,
                _ => Report::default(),
            };
            self.response = None;
            return Some(result);
        }
        let request = match self.phase {
            Phase::Loading => json!({}),
            Phase::Preparing | Phase::Publishing => json!({
                "action": if self.phase == Phase::Preparing { "prepare" } else { "publish" },
                "scope": self.scope,
                "body": self.body
            }),
            Phase::Observing => json!({"action":"observe"}),
            _ => return None,
        };
        let script = format!(
            "({})({},{},{},{})",
            include_str!("compose.js"),
            json!(self.target),
            json!(self.account),
            crate::web::FACEBOOK,
            request
        );
        self.response = self.web.read_page(script).ok();
        if self.response.is_none() {
            return Some(Report::default());
        }
        None
    }
}

#[derive(Clone, Copy)]
pub struct Dialog {
    pub window: HWND,
    edit: HWND,
    combo: HWND,
    fixed: HWND,
    post: HWND,
    cancel: HWND,
    status: HWND,
}
pub const BODY_ID: usize = 321;
impl Dialog {
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let add = |class, name, style, x, y, w, h| {
            let hwnd = control(window, class, name, style);
            MoveWindow(hwnd, x, y, w, h, 1);
            hwnd
        };
        let tab = WS_TABSTOP | WS_VISIBLE;
        add("Static", tr!(post_text), WS_VISIBLE, 18, 12, 650, 23);
        let edit = add(
            "Edit",
            "",
            tab | WS_BORDER | WS_VSCROLL | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32,
            18,
            38,
            662,
            222,
        );
        SetWindowLongPtrW(edit, GWLP_ID, BODY_ID as isize);
        SendMessageW(edit, EM_SETLIMITTEXT, 63206, 0);
        add("Static", tr!(audience), WS_VISIBLE, 18, 272, 650, 22);
        let combo = add(
            "ComboBox",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            18,
            298,
            662,
            250,
        );
        let fixed = add(
            "Edit",
            "",
            WS_TABSTOP | WS_BORDER | (ES_READONLY | ES_AUTOHSCROLL) as u32,
            18,
            298,
            662,
            28,
        );
        let post = add("Button", tr!(post), tab, 18, 379, 515, 36);
        let cancel = add("Button", tr!(cancel), tab, 545, 379, 135, 36);
        let status = add("Static", "", WS_VISIBLE, 18, 336, 662, 40);
        Self {
            window,
            edit,
            combo,
            fixed,
            post,
            cancel,
            status,
        }
    }
    unsafe fn open(&self, main: HWND, title: &str) {
        SetWindowTextW(self.window, wide(&tr!(create_post, title)).as_ptr());
        SetWindowTextW(self.post, wide(&tr!(post_to, title)).as_ptr());
        SetWindowTextW(self.edit, wide("").as_ptr());
        SendMessageW(self.edit, EM_SETREADONLY, 0, 0);
        SendMessageW(self.combo, CB_RESETCONTENT, 0, 0);
        for h in [self.combo, self.fixed] {
            ShowWindow(h, SW_HIDE);
        }
        EnableWindow(self.edit, 0);
        EnableWindow(self.post, 0);
        EnableWindow(main, 0);
        ShowWindow(self.window, SW_SHOW);
        SetFocus(self.cancel);
    }
    unsafe fn ready(&self, r: Report) -> Vec<String> {
        let mut choices = r.choices;
        if choices.is_empty() {
            SetWindowTextW(self.fixed, wide(&tr!(fixed, r.current)).as_ptr());
            ShowWindow(self.fixed, SW_SHOW);
            choices.push(r.current);
        } else {
            let index = choices.iter().position(|n| *n == r.current);
            if index.is_none() {
                choices.insert(0, r.current);
            }
            for (i, name) in choices.iter().enumerate() {
                let title = if index.is_none() && i == 0 {
                    tr!(keep_current_audience, name)
                } else {
                    name.clone()
                };
                SendMessageW(self.combo, CB_ADDSTRING, 0, wide(&title).as_ptr() as isize);
            }
            SendMessageW(self.combo, CB_SETCURSEL, index.unwrap_or(0), 0);
            EnableWindow(self.combo, 1);
            ShowWindow(self.combo, SW_SHOW);
        }
        SetWindowTextW(self.status, wide("").as_ptr());
        EnableWindow(self.edit, 1);
        SetFocus(self.edit);
        choices
    }
    unsafe fn update_label(&self, s: &Session) {
        if let Some(scope) = self.selection(s) {
            SetWindowTextW(
                self.post,
                wide(&tr!(post_to_audience, s.title, scope)).as_ptr(),
            );
        }
    }
    unsafe fn selection(&self, session: &Session) -> Option<String> {
        let i = if IsWindowVisible(self.combo) != 0 {
            SendMessageW(self.combo, CB_GETCURSEL, 0, 0) as usize
        } else {
            0
        };
        session.options.get(i).cloned()
    }
}

impl App {
    pub unsafe fn start_compose(&mut self) {
        if self.composer.is_some() || self.login || self.logout.is_some() {
            return;
        }
        let Some(profile) = &self.profile else {
            alert(self.ui.main, tr!(cannot_verify_account_refresh_home));
            return;
        };
        let url = self.author_url();
        if url == crate::MEMORIES || url.contains("/pages/") {
            alert(self.ui.main, tr!(only_personal_timelines_support_writing));
            return;
        }
        let own = profile.url();
        let (target, title) = match &self.author {
            Some(a) if !own.as_ref().is_some_and(|u| u.eq_ignore_ascii_case(url)) => (
                a.url.clone(),
                if a.url.contains("/groups/") {
                    format!("{} — {}", tr!(group_label), a.name)
                } else {
                    tr!(s_timeline, a.name)
                },
            ),
            _ => (String::new(), tr!(my_timeline).into()),
        };
        let Ok(web) = Web::facebook(self.ui.browser, &self.settings) else {
            alert(self.ui.main, tr!(cannot_open_posting_page));
            return;
        };
        if web.navigate(false, &target).is_err() {
            alert(self.ui.main, tr!(cannot_open_timeline));
            return;
        }
        self.next_index = None;
        let previous = GetFocus();
        self.ui.compose.open(self.ui.main, &title);
        self.ui.feedback(
            self.ui.compose.status,
            tr!(checking_destination_and_audience),
        );
        self.play("loading.wav");
        trace!("게시물 작성창 준비");
        self.composer = Some(Session {
            previous,
            web,
            target,
            title,
            account: profile.key.clone(),
            phase: Phase::Loading,
            started: Instant::now(),
            response: None,
            options: vec![],
            body: String::new(),
            scope: String::new(),
            last_wait: "wait",
        });
    }
    unsafe fn close_compose(&mut self) {
        let d = self.ui.compose;
        let Some(session) = self.composer.take() else {
            return;
        };
        EnableWindow(self.ui.main, 1);
        ShowWindow(d.window, SW_HIDE);
        SetWindowTextW(d.edit, wide("").as_ptr());
        SetForegroundWindow(self.ui.main);
        self.ui.restore(session.previous);
    }
    pub unsafe fn poll_compose(&mut self) {
        let d = self.ui.compose;
        let Some(s) = &mut self.composer else { return };
        if matches!(s.phase, Phase::Editing | Phase::Stopped | Phase::Retry) {
            return;
        }
        let expired = s.started.elapsed() > Duration::from_secs(18);
        let report = if expired {
            Report::default()
        } else if let Some(r) = s.poll() {
            r
        } else {
            return;
        };
        let state = report.state.as_str();
        if let Some(code) = [
            "options",
            "scope",
            "actor",
            "recipient",
            "account",
            "body",
            "target",
            "dialog",
            "missing",
            "opening",
        ]
        .into_iter()
        .find(|code| *code == state)
        {
            s.last_wait = code;
        }
        match (s.phase, state) {
            (Phase::Loading, "ready") if !report.current.trim().is_empty() => {
                let retry = !s.body.is_empty();
                SendMessageW(d.combo, CB_RESETCONTENT, 0, 0);
                ShowWindow(d.combo, SW_HIDE);
                ShowWindow(d.fixed, SW_HIDE);
                s.options = d.ready(report);
                s.transition(Phase::Editing);
                if retry {
                    if let Some(i) = s.options.iter().position(|v| v == &s.scope) {
                        SendMessageW(d.combo, CB_SETCURSEL, i, 0);
                    } else {
                        let message = if IsWindowVisible(d.combo) != 0 {
                            SendMessageW(d.combo, CB_SETCURSEL, usize::MAX, 0);
                            SetWindowTextW(d.post, wide(tr!(post)).as_ptr());
                            tr!(previous_audience_unavailable_choose_again)
                        } else {
                            tr!(previous_audience_unavailable_check_the_new_fixed)
                        };
                        alert(d.window, message);
                    }
                    SendMessageW(d.edit, EM_SETREADONLY, 0, 0);
                    EnableWindow(
                        d.post,
                        (!text(d.edit).trim().is_empty() && d.selection(s).is_some()) as i32,
                    );
                    self.ui
                        .feedback(d.status, tr!(draft_kept_check_audience_before_posting));
                }
                d.update_label(s);
                trace!("게시물 작성 준비 완료");
                self.play("loaded.wav");
                return;
            }
            (Phase::Preparing, "verified") => {
                s.transition(Phase::Publishing);
                return;
            }
            (Phase::Publishing, "sent" | "") => {
                // A lost callback may follow a real click. Observe only.
                s.transition(Phase::Observing);
                return;
            }
            (Phase::Observing, "success" | "matched" | "pending") => {
                let message = if state == "pending" {
                    tr!(post_awaiting_approval).to_owned()
                } else {
                    tr!(posted_to, s.title)
                };
                trace!("게시물 전송 결과 확인 방식={state}");
                self.unconfirmed.remove(&s.key());
                let own = s.target.is_empty() && state != "pending";
                let refresh = state != "pending"
                    && !self.current_filter().active()
                    && (if own {
                        self.mine && self.author.is_none()
                            || self
                                .profile
                                .as_ref()
                                .and_then(|p| p.url())
                                .is_some_and(|url| url.eq_ignore_ascii_case(self.author_url()))
                    } else {
                        true
                    });
                self.close_compose();
                self.play(if state != "pending" {
                    "post.wav"
                } else {
                    "loaded.wav"
                });
                if own {
                    self.mine_dirty = true;
                }
                if refresh {
                    self.begin(false);
                }
                self.ui.say(&message);
                return;
            }
            (Phase::Publishing, _) => {}
            (
                _,
                "wait" | "opening" | "dialog" | "options" | "scope" | "actor" | "recipient"
                | "account" | "body" | "target",
            ) => return,
            (_, "missing") if s.started.elapsed() < Duration::from_secs(9) => return,
            _ => {}
        }
        let loading = s.phase == Phase::Loading && s.body.is_empty();
        // Only an explicit pre-click refusal permits preparing another attempt.
        let refused = !expired
            && matches!(
                state,
                "wait"
                    | "scope"
                    | "body"
                    | "actor"
                    | "recipient"
                    | "target"
                    | "account"
                    | "login"
                    | "attachment"
                    | "draft"
                    | "blocked"
                    | "dialog"
                    | "missing"
                    | "options"
                    | "opening"
            );
        let uncertain = s.phase == Phase::Observing || (s.phase == Phase::Publishing && !refused);
        let cause = if expired { s.last_wait } else { state };
        let message = match cause {
            "failed" => tr!(facebook_could_not_publish_the_post),
            _ if uncertain => tr!(publication_unconfirmed_check_timeline_before_retrying),
            "scope" | "options" => tr!(cannot_verify_audience),
            "target" | "recipient" => tr!(cannot_verify_destination),
            "actor" | "account" => tr!(cannot_verify_posting_account),
            "body" => tr!(text_mismatch_sending_stopped),
            "blocked" | "dialog" | "opening" => tr!(editor_unavailable_or_another_dialog_is_open),
            "login" => tr!(log_in_to_facebook_press_f6),
            "draft" => tr!(existing_facebook_draft_posting_stopped),
            "missing" => tr!(post_button_missing_only_personal_timelines_supported),
            "changed" => tr!(account_destination_or_audience_changed_stopped),
            "attachment" => tr!(check_attachments_text_only),
            _ if loading => tr!(cannot_verify_destination_or_audience_press_f6),
            _ => tr!(cannot_verify_text_or_audience_stopped_copy),
        };
        let reason = [
            "scope",
            "options",
            "target",
            "recipient",
            "actor",
            "account",
            "body",
            "login",
            "failed",
            "draft",
            "attachment",
            "changed",
            "blocked",
            "dialog",
            "opening",
            "missing",
            "wait",
        ]
        .into_iter()
        .find(|&v| v == cause)
        .unwrap_or("response");
        trace!(
            "게시물 작성 중단 단계={:?} 사유={reason} 시간초과={expired} 결과미확인={uncertain}",
            s.phase
        );
        if uncertain {
            self.unconfirmed.insert(s.key());
        }
        s.transition(if uncertain {
            Phase::Stopped
        } else {
            Phase::Retry
        });
        self.play("loaded.wav");
        if loading {
            self.close_compose();
            alert(self.ui.main, message);
        } else {
            EnableWindow(d.cancel, 1);
            let msg = if uncertain {
                tr!(copy_your_draft_close_and_check_the, message)
            } else {
                SendMessageW(d.edit, EM_SETREADONLY, 0, 0);
                SetWindowTextW(d.post, wide(tr!(reopen_editor_f5)).as_ptr());
                EnableWindow(d.post, 1);
                tr!(draft_kept_press_f5_to_reopen_editor, message)
            };
            SetWindowTextW(d.status, wide(&msg).as_ptr());
            alert(d.window, &msg);
            SetFocus(d.edit);
        }
    }

    pub unsafe fn compose_message(&mut self, msg: &MSG) -> bool {
        let d = self.ui.compose;
        let Some(s) = &mut self.composer else {
            return false;
        };
        let focus = GetFocus();
        let sending = matches!(
            s.phase,
            Phase::Preparing | Phase::Publishing | Phase::Observing
        );
        let button = match msg.message {
            RESTORE if focus == d.window => {
                SetFocus(if s.phase == Phase::Loading {
                    d.cancel
                } else {
                    d.edit
                });
                return true;
            }
            EDIT_CHANGED | SELECT
                if msg.lParam == d.edit as isize || msg.lParam == d.combo as isize =>
            {
                if s.phase != Phase::Editing {
                    return true;
                }
                if msg.message == SELECT {
                    d.update_label(s);
                }
                let enabled = !text(d.edit).trim().is_empty() && d.selection(s).is_some();
                EnableWindow(d.post, enabled as i32);
                return true;
            }
            BACK => d.cancel,
            DISMISS => msg.lParam as HWND,
            WM_KEYDOWN => {
                let k = msg.wParam as u16;
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if focus == d.combo
                    && SendMessageW(focus, CB_GETDROPPEDSTATE, 0, 0) != 0
                    && matches!(k, VK_RETURN | VK_ESCAPE)
                {
                    return false;
                }
                match k {
                    VK_ESCAPE => d.cancel,
                    VK_F5 if s.phase == Phase::Retry => d.post,
                    VK_TAB => {
                        crate::ui::tab(d.window, focus);
                        return true;
                    }
                    VK_A if ctrl && focus == d.edit => {
                        SendMessageW(focus, EM_SETSEL, 0, -1);
                        return true;
                    }
                    VK_F4 => {
                        let status = text(d.status);
                        alert(d.window, if status.is_empty() { &s.title } else { &status });
                        return true;
                    }
                    VK_RETURN if ctrl || crate::ui::repeated(msg) && focus != d.edit => {
                        return true
                    }
                    VK_RETURN if focus == d.post || focus == d.cancel => focus,
                    _ => return false,
                }
            }
            _ => return false,
        };
        if sending {
            return true;
        }
        if button == d.cancel {
            if GetWindowTextLengthW(d.edit) == 0 || confirm(d.window, tr!(discard_this_post)) {
                trace!("게시물 작성 닫기");
                self.close_compose();
                if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE {
                    self.play_back();
                }
            }
        } else if button == d.post && s.phase == Phase::Retry {
            match s.retry(self.ui.browser, &self.settings, d) {
                Ok(()) => {
                    self.ui.feedback(d.status, tr!(reopening_editor));
                    self.play("loading.wav");
                }
                Err(msg) => alert(d.window, msg),
            }
        } else if button == d.post && s.phase == Phase::Editing && IsWindowEnabled(d.post) != 0 {
            let body = text(d.edit).replace("\r\n", "\n");
            let Some(scope) = d.selection(s) else {
                return true;
            };
            let previous = crate::action_key("post", &s.target, &s.account, &body);
            let warning = if self.unconfirmed.contains(&previous) {
                tr!(previous_result_unknown_this_may_duplicate_a)
            } else {
                ""
            };
            if body.trim().is_empty()
                || !confirm(d.window, &tr!(post_to_naudience, warning, s.title, scope))
            {
                return true;
            }
            s.body = body;
            s.scope = scope;
            s.transition(Phase::Preparing);
            SendMessageW(d.edit, EM_SETREADONLY, 1, 0);
            EnableWindow(d.combo, 0);
            EnableWindow(d.post, 0);
            EnableWindow(d.cancel, 0);
            SetFocus(d.edit);
            self.ui.feedback(d.status, tr!(checking_and_posting));
            self.play("loading.wav");
            trace!("사용자가 게시물 전송 확인");
        }
        true
    }
}
