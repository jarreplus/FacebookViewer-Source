use super::*;
impl App {
    pub(super) fn cancel_expansion(&mut self) {
        if matches!(self.pending, Some((_, Action::Expand, _))) {
            self.pending = None;
            self.retry = Default::default();
        }
    }
    pub(super) unsafe fn cancel_requests(&mut self) {
        self.cancel_expansion();
        let count = self.requests.len() + usize::from(self.pending.take().is_some());
        self.requests.clear();
        self.retry = Default::default();
        if count > 0 {
            trace!("전문 요청 취소 사유=목록변경 건수={count}");
            alert(self.ui.main, tr!(list_changed_full_text_request_canceled));
        }
    }
    pub(super) unsafe fn expand_selection(&mut self) {
        self.cancel_expansion();
        let index = self.ui.selected();
        if !self.preview
            && !self.busy
            && self.pending.is_none()
            && self.requests.is_empty()
            && !self.left_feed
            && self.posts.get(index).is_some_and(|p| p.partial)
        {
            self.pending = Some((index, Action::Expand, Instant::now()));
        }
    }
    pub(super) unsafe fn use_post(&mut self, index: usize, action: Action) {
        let Some(post) = self.posts.get(index) else {
            return;
        };
        trace!(
            "게시물 작업 대상={} 순번={} 동작={action:?} 일부본문={}",
            self.section(),
            index + 1,
            post.partial
        );
        // Keep manual saves in key order, even if a later post is already complete.
        if matches!(
            self.pending,
            Some((_, Action::Read | Action::Append | Action::Separate, _))
        ) || !self.requests.is_empty()
        {
            if self.requests.len() >= 32 {
                alert(self.ui.main, tr!(post_queue_full));
                return;
            }
            self.requests.push_back((index, action, post.card.clone()));
            trace!("게시물 작업 대기 건수={}", self.requests.len());
            return;
        }
        self.perform_post(index, action);
    }
    pub(super) unsafe fn perform_post(&mut self, index: usize, action: Action) {
        let Some(post) = self.posts.get(index) else {
            return;
        };
        if post.partial {
            if let Some((current, Action::Expand, _)) = self.pending {
                if current == index {
                    self.pending = Some((index, action, Instant::now()));
                    return;
                }
                self.cancel_expansion();
            }
            if self.pending.is_none() {
                self.pending = Some((index, action, Instant::now()));
                self.ui.say(tr!(loading_full_post));
            }
            return;
        }
        if matches!(action, Action::Read) {
            self.show_post_detail(index);
            return;
        }
        let separate = matches!(action, Action::Separate);
        let key = if separate { "S" } else { "A" };
        let saving = Instant::now();
        trace!("스크랩 저장 시작 키={key}");
        match scrap::directory(self.profile.as_ref())
            .and_then(|dir| scrap::save(&dir, post, separate))
        {
            Ok(()) => {
                trace!(
                    "스크랩 저장 완료 키={key} 경과_ms={}",
                    saving.elapsed().as_millis()
                );
                self.history
                    .manual(&mut self.batch, post, separate, self.auto);
                self.play(if separate {
                    "scrap-s.wav"
                } else {
                    "scrap-a.wav"
                });
                self.ui.say(if separate {
                    tr!(saved_to_a_new_file)
                } else {
                    tr!(added_to_scrap_txt)
                });
            }
            Err(e) => {
                trace!(
                    "스크랩 저장 실패 키={key} 오류={:?} 코드={:?}",
                    e.kind(),
                    e.raw_os_error()
                );
                alert(self.ui.main, &tr!(save_failed, e))
            }
        }
    }
    pub(super) unsafe fn install_full(&mut self, index: usize, post: Post, action: Action) {
        self.history
            .resolved(&mut self.batch, &self.posts[index].scrap_key());
        self.posts[index] = post;
        self.ui.update_post(&self.posts, index, self.preview);
        let mut auto = self.auto;
        if matches!(action, Action::Append) {
            auto.append = false;
        }
        if matches!(action, Action::Separate) {
            auto.separate = false;
        }
        if !auto.enabled() {
            return;
        }
        let Ok(dir) = scrap::directory(self.profile.as_ref()) else {
            self.ui.error(tr!(cannot_open_auto_save_folder));
            return;
        };
        let failures = self.batch.failures();
        let [a, s] = self
            .history
            .recovered(&mut self.batch, auto, &self.posts[index], &dir);
        if a {
            self.play("scrap-a.wav");
        }
        if s {
            self.play("scrap-s.wav");
        }
        if self.batch.failures() > failures {
            self.ui.error(tr!(full_text_loaded_auto_save_failed));
        } else if a || s {
            self.ui.say(tr!(full_text_saved_automatically));
        }
    }
    pub(super) unsafe fn fetch_full(&mut self) {
        let Some((index, action, start)) = self.pending else {
            return;
        };
        let Some(original) = self.posts.get(index) else {
            self.cancel_requests();
            return;
        };
        let mut retry = std::mem::take(&mut self.retry);
        match retry.poll(self, original, start, !matches!(action, Action::Expand)) {
            Ok(None) => {
                self.retry = retry;
                return;
            }
            Ok(Some(post)) => {
                trace!(
                    "게시물 전문 수신 성공 동작={action:?} 경과_ms={}",
                    start.elapsed().as_millis()
                );
                self.pending = None;
                self.install_full(index, post, action);
                if !matches!(action, Action::Expand)
                    && (!matches!(action, Action::Read) || self.ui.selected() == index)
                {
                    self.perform_post(index, action);
                }
                return;
            }
            Err(()) => {}
        }
        trace!("게시물 전문 수신 시간 초과 동작={action:?}");
        self.retry = Default::default();
        self.pending = None;
        if matches!(action, Action::Expand) {
            return;
        }
        if matches!(action, Action::Read) {
            if self.ui.selected() == index {
                self.show_post_detail(index);
            }
            return;
        }
        alert(
            self.ui.main,
            tr!(full_text_unavailable_not_saved_refresh_with),
        );
    }
    pub(super) unsafe fn show_post_detail(&mut self, index: usize) {
        let post = self.posts.get(index);
        let own = self.profile.as_ref().and_then(|p| p.url());
        let removable = post.is_some_and(|p| {
            p.url.starts_with("https://www.facebook.com/")
                && own.is_some_and(|url| url.eq_ignore_ascii_case(&p.author_url))
        });
        EnableWindow(self.ui.post_actions[4], removable as i32);
        self.ui.content(post);
    }
}
