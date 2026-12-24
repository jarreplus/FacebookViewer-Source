use super::*;
impl App {
    pub(super) unsafe fn start_ai(&mut self, job: Result<crate::ai::Draft, &'static str>) {
        let d = self.ui.discussion;
        match job {
            Ok(job) => {
                self.ai = Some(job);
                set(d.generate, tr!(cancel_ai_reply));
                SetFocus(d.generate);
                EnableWindow(d.accept, 0);
                EnableWindow(d.input, 0);
                self.play("loading.wav");
                self.ui
                    .feedback(d.status, tr!(connecting_to_chatgpt_esc_cancels));
                trace!("AI 답변 연결 시작");
            }
            Err(msg) => {
                SetFocus(d.input);
                d.error(msg);
            }
        }
    }

    pub(super) unsafe fn finish_ai(&mut self, body: Option<String>, error: Option<&str>) {
        let d = self.ui.discussion;
        ShowWindow(d.chat, SW_HIDE);
        self.ai = None;
        EnableWindow(d.input, 1);
        EnableWindow(d.accept, 1);
        set(d.generate, tr!(generate_ai_reply));
        trace!(
            "AI 답변 종료 생성={} 오류={}",
            body.is_some(),
            error.is_some()
        );
        if let Some(body) = body {
            set(d.input, &body.replace("\r\n", "\n").replace('\n', "\r\n"));
            SendMessageW(d.input, EM_SETSEL, 0, 0);
            self.ui
                .feedback(d.status, tr!(ai_draft_inserted_review_before_posting));
        } else if error.is_none() {
            self.ui.feedback(d.status, tr!(ai_reply_canceled));
        }
        SetForegroundWindow(d.window);
        SetFocus(d.input);
        self.play("loaded.wav");
        if let Some(msg) = error {
            d.error(msg);
        }
    }

    pub unsafe fn poll_ai(&mut self) {
        use crate::ai::Progress;
        let Some(mut ai) = self.ai.take() else {
            return;
        };
        let d = self.ui.discussion;
        match ai.poll(self, d.chat) {
            Ok(Progress::Waiting) => self.ai = Some(ai),
            Ok(Progress::Connected) => {
                drop(ai);
                self.finish_ai(None, None);
                trace!("AI 입력창 확인 완료 전송 차단");
                self.ui
                    .feedback(d.status, tr!(chatgpt_ready_connection_check_sends_no_text));
            }
            Ok(Progress::Confirm) => {
                ShowWindow(d.chat, SW_HIDE);
                SetForegroundWindow(d.window);
                let source = if ai.reply {
                    tr!(selected_comment)
                } else {
                    tr!(post_text)
                };
                let replace = if GetWindowTextLengthW(d.input) > 0 {
                    tr!(this_replaces_your_draft)
                } else {
                    ""
                };
                trace!("AI 입력창 확인 전송 대기");
                let prompt = tr!(send_the_to_chatgpt_com_it_may, source, replace);
                if confirm(d.window, &prompt) {
                    ai.approve();
                    self.ai = Some(ai);
                    SetFocus(d.generate);
                    self.ui
                        .feedback(d.status, tr!(generating_esc_stops_but_cannot_recall_sent));
                } else {
                    drop(ai);
                    self.finish_ai(None, None);
                }
            }
            Ok(Progress::Done(body)) => {
                drop(ai);
                self.finish_ai(Some(body), None)
            }
            Err(msg) => {
                drop(ai);
                self.finish_ai(None, Some(msg))
            }
        }
    }
}
