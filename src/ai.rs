use crate::{ui::bounds, App, Post, Web};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(serde::Deserialize)]
struct Reply {
    state: String,
    #[serde(default)]
    body: String,
}

pub enum Progress {
    Waiting,
    Connected,
    Confirm,
    Done(String),
}

#[derive(Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Check,
    Fill,
    Send,
    Answer,
}
pub struct Draft {
    web: Web,
    partial: Option<Post>,
    recovery: crate::recovery::Recovery,
    source: String,
    marker: String,
    check_only: bool,
    pub reply: bool,
    step: Step,
    start: Instant,
    response: Option<Receiver<Option<Reply>>>,
}

fn failed() -> &'static str {
    tr!(no_chatgpt_response_confirmed_draft_kept)
}
impl Draft {
    pub unsafe fn new(
        settings: &std::path::Path,
        post: &Post,
        window: HWND,
        reply: Option<&str>,
    ) -> Result<Self, &'static str> {
        let check_only = std::env::args_os().any(|arg| arg == "--ai-check-only");
        let is_reply = reply.is_some();
        let (source, partial) = if check_only {
            (String::new(), None)
        } else if let Some(body) = reply {
            (body.to_owned(), None)
        } else {
            (post.body.clone(), post.partial.then(|| post.clone()))
        };
        if !check_only && source.trim().is_empty() {
            return Err(tr!(no_source_text));
        }
        let web = Web::new(
            windows::Win32::Foundation::HWND(window),
            &settings.with_file_name("ChatGPT"),
        )
        .map_err(|_| tr!(cannot_open_chatgpt))?;
        web.view
            .Navigate(windows::core::w!("https://chatgpt.com/"))
            .map_err(|_| failed())?;
        Ok(Self {
            web,
            partial,
            recovery: Default::default(),
            source,
            marker: String::new(),
            check_only,
            reply: is_reply,
            step: Step::Check,
            start: Instant::now(),
            response: None,
        })
    }

    pub fn approve(&mut self) {
        if self.check_only {
            return;
        }
        let kind = if self.reply {
            tr!(reply_to_a_comment)
        } else {
            tr!(comment_on_a_post)
        };
        // Some layouts lack author roles. A per-request delimiter also separates the
        // generated draft from surrounding controls on those pages.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        self.marker = format!("FV{nonce:x}");
        self.source = tr!(ai_reply_prompt, kind, self.marker, self.source);
        self.step = Step::Fill;
        self.start = Instant::now();
    }

    pub unsafe fn resize(&self, window: HWND) {
        let (w, h) = bounds(window);
        self.web.resize(w, h);
    }

    pub unsafe fn poll(&mut self, app: &mut App, window: HWND) -> Result<Progress, &'static str> {
        let elapsed = self.start.elapsed();
        if elapsed > Duration::from_secs(if self.step == Step::Check { 240 } else { 100 }) {
            return Err(failed());
        }
        if let Some(post) = &self.partial {
            let partial = tr!(full_post_unavailable_nothing_sent_to_chatgpt);
            if let Some(full) = self
                .recovery
                .poll(app, post, self.start, true)
                .map_err(|_| partial)?
            {
                self.source.clone_from(&full.body);
                if let Some(i) = app
                    .posts
                    .iter()
                    .position(|p| p.partial && p.card == post.card && p.url == post.url)
                {
                    app.install_full(i, full, crate::Action::Expand);
                }
                self.partial = None;
                self.recovery = Default::default();
            }
            return Ok(Progress::Waiting);
        }
        if self.step == Step::Check
            && elapsed > Duration::from_secs(5)
            && IsWindowVisible(window) == 0
        {
            self.resize(window);
            ShowWindow(window, SW_SHOW);
            SetForegroundWindow(window);
            self.web.focus();
            trace!("AI 웹 확인 화면 표시");
        }
        if let Some(rx) = &self.response {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(Progress::Waiting),
                Ok(result) => result,
                _ => return Err(failed()),
            };
            self.response = None;
            let Some(result) = result else {
                if self.step == Step::Check {
                    return Ok(Progress::Waiting);
                }
                return Err(failed());
            };
            match (self.step, result.state.as_str()) {
                (_, "wait") => {}
                (Step::Check, "ready") if self.check_only => return Ok(Progress::Connected),
                (Step::Check, "ready") => return Ok(Progress::Confirm),
                (Step::Fill, "filled") => self.step = Step::Send,
                (Step::Send, "sent") => {
                    self.step = Step::Answer;
                    trace!("AI 답변 요청 전송");
                }
                (Step::Answer, "done")
                    if !result.body.trim().is_empty() && !result.body.contains('\0') =>
                {
                    return Ok(Progress::Done(result.body))
                }
                _ => return Err(failed()),
            }
        } else {
            // Never include the source in a URL, logs, or the readiness check.
            let prompt = if self.step == Step::Check {
                ""
            } else {
                &self.source
            };
            let script = format!(
                "({})({},{},{})",
                include_str!("chatgpt.js"),
                serde_json::json!(self.step),
                serde_json::json!(prompt),
                serde_json::json!(self.marker)
            );
            self.response = Some(self.web.read_page(script).map_err(|_| failed())?);
        }
        Ok(Progress::Waiting)
    }
}
