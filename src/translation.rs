use super::*;
use crate::i18n::Language;
use std::collections::VecDeque;
use windows_sys::Win32::{Foundation::HWND, UI::Controls::EM_SETSEL};

#[derive(Clone, Copy)]
pub struct Dialog {
    window: HWND,
    reader: HWND,
    close: HWND,
    browser: HWND,
    label: HWND,
    pub target: HWND,
}
impl Dialog {
    pub unsafe fn new(
        window: HWND,
        browser: HWND,
        settings: HWND,
        control: impl Fn(HWND, &str, &str, u32) -> HWND,
    ) -> Self {
        let label = control(settings, "Static", tr!(gt_target), WS_VISIBLE);
        let target = control(
            settings,
            "ComboBox",
            "",
            WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        for (lang, name) in i18n::OPTIONS {
            let name = if lang == Language::System {
                tr!(gt_current)
            } else {
                name
            };
            SendMessageW(target, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
        let title = control(window, "Static", tr!(gt_result), WS_VISIBLE);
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
        let close = control(window, "Button", tr!(close), WS_VISIBLE | WS_TABSTOP);
        MoveWindow(title, 14, 10, 710, 24, 1);
        MoveWindow(reader, 14, 36, 710, 360, 1);
        MoveWindow(close, 588, 411, 136, 34, 1);
        Self {
            window,
            reader,
            close,
            browser,
            label,
            target,
        }
    }
    pub unsafe fn layout(self, y: i32) {
        MoveWindow(self.label, 18, y, 384, 24, 1);
        MoveWindow(self.target, 18, y + 24, 384, 185, 1);
    }
    pub unsafe fn select(self, lang: Language) {
        let index = i18n::OPTIONS.iter().position(|v| v.0 == lang).unwrap_or(0);
        SendMessageW(self.target, CB_SETCURSEL, index, 0);
    }
    unsafe fn show_text(self, text: &str) {
        let value = text.replace("\r\n", "\n").replace('\n', "\r\n");
        SetWindowTextW(self.reader, wide(&value).as_ptr());
        SendMessageW(self.reader, EM_SETSEL, 0, 0);
    }
}
pub struct Translator {
    pub target: Language,
    session: Option<Session>,
    cache: VecDeque<(String, &'static str, String)>,
}
impl Translator {
    pub fn new(target: Language) -> Self {
        Self {
            target,
            session: None,
            cache: VecDeque::new(),
        }
    }
    pub fn active(&self) -> bool {
        self.session.is_some()
    }
    pub fn clear(&mut self) {
        self.cache.clear();
    }
    fn code(&self) -> &'static str {
        match self.target {
            Language::System => ["ko", "en", "zh-CN", "ja"][i18n::index()],
            Language::Ko => "ko",
            Language::En => "en",
            Language::Zh => "zh-CN",
            Language::Ja => "ja",
        }
    }
}
struct Session {
    owner: HWND,
    focus: HWND,
    job: Option<Job>,
}
#[derive(serde::Deserialize)]
struct Reply {
    state: String,
    #[serde(default)]
    text: String,
}
struct Job {
    start: Instant,
    partial: Option<Post>,
    recovery: recovery::Recovery,
    source: String,
    target: &'static str,
    parts: VecDeque<String>,
    result: String,
    web: Option<Web>,
    pending: Option<Receiver<Option<Reply>>>,
    sent: bool,
    candidate: String,
    since: Instant,
}
// Keep comfortable headroom below the web input limit, including surrogate pairs.
fn split(mut text: &str) -> VecDeque<String> {
    let mut parts = VecDeque::new();
    while !text.is_empty() {
        let mut units = 0;
        let end = text
            .char_indices()
            .find_map(|(i, c)| {
                units += c.len_utf16();
                (units > 4500).then_some(i)
            })
            .unwrap_or(text.len());
        let mut at = end;
        if end < text.len() {
            let prefix = &text[..end];
            for sep in ["\n\n", "\n", ". ", "。", " "] {
                if let Some(pos) = prefix.rfind(sep).filter(|p| *p > end / 2) {
                    at = pos + sep.len();
                    break;
                }
            }
        }
        let part = text[..at].trim();
        if !part.is_empty() {
            parts.push_back(part.to_owned());
        }
        text = &text[at..];
    }
    parts
}
impl Job {
    unsafe fn poll(&mut self, app: &mut App) -> Result<bool, &'static str> {
        if let Some(original) = &self.partial {
            let Some(post) = self
                .recovery
                .poll(app, original, self.start, true)
                .map_err(|_| tr!(gt_partial))?
            else {
                return Ok(false);
            };
            self.source = post.body.clone();
            if let Some(i) = app
                .posts
                .iter()
                .position(|p| p.card == original.card && p.url == original.url)
            {
                app.install_full(i, post, Action::Expand);
            }
            self.partial = None;
            self.recovery = Default::default();
        }
        if self.web.is_none() {
            if self.source.trim().is_empty() || self.source == tr!(text_unavailable) {
                return Err(tr!(no_source_text));
            }
            if self.result.is_empty() {
                if let Some((_, _, hit)) = app
                    .translation
                    .cache
                    .iter()
                    .find(|(s, t, _)| s == &self.source && *t == self.target)
                {
                    self.result.clone_from(hit);
                    trace!("구글 번역 메모리 재사용");
                    return Ok(true);
                }
                self.parts = split(&self.source);
                trace!(
                    "구글 번역 준비 언어={} 분할={}",
                    self.target,
                    self.parts.len()
                );
            }
            let page = Web::private(
                windows::Win32::Foundation::HWND(app.ui.translator.browser),
                &app.settings.with_file_name("Reader"),
            )
            .map_err(|_| tr!(gt_error))?;
            page.navigate(
                false,
                &format!(
                    "https://translate.google.com/?sl=auto&tl={}&op=translate&hl=en",
                    self.target
                ),
            )
            .map_err(|_| tr!(gt_error))?;
            self.web = Some(page);
            self.since = Instant::now();
            self.sent = false;
            return Ok(false);
        }
        if self.since.elapsed() > Duration::from_secs(30) {
            trace!("구글 번역 시간 초과 입력={}", self.sent);
            return Err(tr!(gt_error));
        }
        if let Some(rx) = self.pending.take() {
            let reply = match rx.try_recv() {
                Ok(Some(v)) => v,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pending = Some(rx);
                    return Ok(false);
                }
                _ => return Err(tr!(gt_error)),
            };
            match reply.state.as_str() {
                "wait" => self.candidate.clear(),
                "sent" => {
                    self.sent = true;
                    trace!("구글 번역 입력 완료");
                }
                "ok" if self.sent && !reply.text.trim().is_empty() => {
                    if self.candidate != reply.text {
                        self.candidate = reply.text;
                        return Ok(false);
                    }
                    if !self.result.is_empty() {
                        self.result.push_str("\n\n");
                    }
                    self.result.push_str(&reply.text);
                    self.candidate.clear();
                    self.web = None;
                    self.parts.pop_front();
                    if self.parts.is_empty() {
                        let cache = &mut app.translation.cache;
                        if cache.len() >= 20 {
                            cache.pop_front();
                        }
                        cache.push_back((
                            std::mem::take(&mut self.source),
                            self.target,
                            self.result.clone(),
                        ));
                        return Ok(true);
                    }
                    return Ok(false);
                }
                _ => return Err(tr!(gt_error)),
            }
        }
        let text = if self.sent { None } else { self.parts.front() };
        let q = serde_json::json!({"target":self.target,"text":text});
        let script = format!("({})({q})", include_str!("translation.js"));
        self.pending = Some(
            self.web
                .as_ref()
                .ok_or(tr!(gt_error))?
                .read_page(script)
                .map_err(|_| tr!(gt_error))?,
        );
        Ok(false)
    }
}
impl App {
    pub(super) unsafe fn translation_changed(&mut self) {
        let d = self.ui.translator;
        let Some(&(target, _)) =
            i18n::OPTIONS.get(SendMessageW(d.target, CB_GETCURSEL, 0, 0) as usize)
        else {
            return;
        };
        if settings::update(&self.settings, |s| s.translation = target).is_err() {
            d.select(self.translation.target);
            alert(self.ui.settings, tr!(gt_save_error));
            return;
        }
        self.translation.target = target;
        trace!("구글 번역 도착 언어 변경");
    }
    pub(super) unsafe fn translate_post(&mut self) {
        let Some(p) = self.posts.get(self.ui.selected()).cloned() else {
            return;
        };
        self.cancel_expansion();
        self.next_index = None;
        self.start_translation(self.ui.main, p.body.clone(), p.partial.then_some(p));
    }
    pub(crate) unsafe fn translate_comment(&mut self, body: String) {
        self.start_translation(self.ui.discussion.window, body, None);
    }
    unsafe fn start_translation(&mut self, owner: HWND, source: String, partial: Option<Post>) {
        if self.translation.active() {
            return;
        }
        let d = self.ui.translator;
        let focus = GetFocus();
        let target = self.translation.code();
        trace!(
            "구글 번역 시작 댓글={} 전문필요={}",
            owner != self.ui.main,
            partial.is_some()
        );
        self.translation.session = Some(Session {
            owner,
            focus,
            job: Some(Job {
                start: Instant::now(),
                source,
                target,
                partial,
                recovery: Default::default(),
                parts: Default::default(),
                result: String::new(),
                web: None,
                pending: None,
                sent: false,
                candidate: String::new(),
                since: Instant::now(),
            }),
        });
        self.play("loading.wav");
        d.show_text(if self.ui.voice_enabled {
            tr!(gt_loading)
        } else {
            ""
        });
        EnableWindow(owner, 0);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        SetFocus(d.close);
    }
    pub(super) unsafe fn poll_translation(&mut self) {
        let Some(mut job) = self.translation.session.as_mut().and_then(|s| s.job.take()) else {
            return;
        };
        let result = job.poll(self);
        let Some(s) = self.translation.session.as_mut() else {
            return;
        };
        if matches!(result, Ok(false)) {
            s.job = Some(job);
            return;
        }
        trace!(
            "구글 번역 종료 성공={} 경과ms={}",
            result.is_ok(),
            job.start.elapsed().as_millis()
        );
        let d = self.ui.translator;
        d.show_text(match result {
            Ok(_) => &job.result,
            Err(msg) => msg,
        });
        self.play("loaded.wav");
        if GetForegroundWindow() == d.window {
            SetFocus(d.reader);
        }
    }
    pub(super) unsafe fn translation_message(&mut self, m: &MSG) -> bool {
        let Some(s) = self.translation.session.as_ref() else {
            return false;
        };
        let d = self.ui.translator;
        if m.hwnd != d.window && IsChild(d.window, m.hwnd) == 0 {
            return (m.hwnd == s.owner || IsChild(s.owner, m.hwnd) != 0)
                && matches!(
                    m.message,
                    WM_KEYDOWN | DISMISS | BACK | OPEN | SELECT | RESTORE
                );
        }
        let h = GetFocus();
        match m.message {
            RESTORE if h == d.window => {
                SetFocus(if s.job.is_some() { d.close } else { d.reader });
            }
            WM_KEYDOWN if m.wParam as u16 == VK_TAB => tab(d.window, h),
            WM_KEYDOWN
                if m.wParam as u16 == VK_A
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && h == d.reader =>
            {
                SendMessageW(h, EM_SETSEL, 0, -1);
            }
            BACK | DISMISS | WM_KEYDOWN
                if m.message != WM_KEYDOWN
                    || matches!(m.wParam as u16, VK_BACK | VK_ESCAPE)
                    || (m.wParam as u16 == VK_RETURN && h == d.close) =>
            {
                if repeated(m) {
                    return true;
                }
                let Some(session) = self.translation.session.take() else {
                    return true;
                };
                trace!("구글 번역 닫기 취소={}", session.job.is_some());
                EnableWindow(session.owner, 1);
                ShowWindow(d.window, SW_HIDE);
                d.show_text("");
                SetForegroundWindow(session.owner);
                SetFocus(session.focus);
                if m.message == WM_KEYDOWN && m.wParam as u16 != VK_RETURN {
                    self.play_back();
                }
            }
            _ => return false,
        }
        true
    }
}
