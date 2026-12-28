use super::*;
impl App {
    pub(super) unsafe fn switch(&mut self, mine: bool) {
        if self.mine == mine {
            return;
        }
        self.mine = mine;
        trace!("메뉴 전환 대상={}", self.section());
        let pos = self.ui.selected();
        std::mem::swap(&mut self.posts, &mut self.other_posts);
        self.ui.section(mine);
        self.ui.fill(&self.posts, self.other_position, self.preview);
        self.other_position = pos;
        self.begin(false);
        self.restoring = !self.posts.is_empty() && !(mine && self.mine_dirty);
    }
    pub(super) fn finish(&mut self) {
        if self.busy {
            let (images, videos) = self.web.media_counts();
            trace!("타임라인 미디어 처리 이미지대체={images} 미디어제한={videos}");
            self.play("loaded.wav");
        }
        self.stop_loading();
    }
    pub(super) fn stop_loading(&mut self) {
        self.incoming.clear();
        self.published = 0;
        self.busy = false;
        self.paused = None;
        self.response = None;
        self.next_index = None;
    }
    pub(super) unsafe fn down(&mut self, repeat: bool) -> bool {
        if self.ui.notifications {
            return self.notice_down(repeat);
        }
        if !repeat {
            self.down_held = false;
        }
        if self.down_held {
            return true;
        }
        if self.posts.is_empty()
            || self.ui.selected() + 1 != self.posts.len()
            || [VK_CONTROL, VK_SHIFT, VK_MENU]
                .iter()
                .any(|&key| GetKeyState(key as i32) < 0)
        {
            return false;
        }
        self.cancel_expansion();
        self.down_held = true;
        if self.next_index.is_none() {
            self.next_index = Some(self.posts.len());
            trace!(
                "목록 끝 다음 글 요청 순번={} 로딩중={}",
                self.posts.len() + 1,
                self.busy
            );
            // An active batch can provide the next item. Do not interrupt a scrap.
            if !self.busy && self.pending.is_none() && self.requests.is_empty() {
                self.begin(true);
            }
        }
        true
    }
    unsafe fn advance(&mut self) {
        let Some(index) = self.next_index else { return };
        if self.ui.selected() + 1 != index || GetFocus() != self.ui.list {
            self.next_index = None;
            return;
        }
        if self.posts.len() > index {
            self.next_index = None;
            self.ui.select_next(index);
            trace!("다음 게시물 자동 선택 순번={}", index + 1);
        }
    }
    pub(super) unsafe fn begin(&mut self, append: bool) {
        self.begin_timeline(append, None);
    }
    pub(super) unsafe fn begin_timeline(&mut self, append: bool, destination: Option<&str>) {
        trace!(
            "게시물 가져오기 시작 대상={} 방식={} 기존={} 미리보기={} 이전작업중={}",
            self.section(),
            if append { "추가" } else { "갱신" },
            self.posts.len(),
            self.preview,
            self.busy
        );
        if !self.busy {
            self.play("loading.wav");
        }
        self.cancel_requests();
        self.wait_reason.clear();
        self.batch = Default::default();
        self.incoming.clear();
        self.published = 0;
        if !append {
            self.next_index = None;
        }
        self.paused = None;
        self.restoring = false;
        self.busy = true;
        self.append = append;
        // Revisit visible cards first: the previous filtered batch may have
        // reached its limit partway through this page.
        self.scroll = append && !self.current_filter().active();
        self.start = Instant::now();
        self.response = None;
        self.attempts = 0;

        // A view change reuses the focused list. Announce its name instead
        // of a progress hint, even when automatic hints are disabled.
        if let Some(name) = destination {
            self.ui.announce(name, true);
        } else if self.current_filter().active() {
            self.ui.say(&tr!(
                filter_loading_posts,
                self.current_filter().description()
            ));
        } else {
            self.ui.say(tr!(loading_posts));
        }
        self.web.start_reading();
        if !append || self.left_feed {
            if let Err(e) = self.web.navigate(self.mine, self.author_url()) {
                trace!("웹 이동 실패 코드={:?}", e.code());
                self.fail();
            }
        }
        self.left_feed = false;
    }
    unsafe fn fail(&mut self) {
        trace!(
            "게시물 가져오기 실패 대상={} 경과_ms={} 추가시도={} 목록={}",
            self.section(),
            self.start.elapsed().as_millis(),
            self.attempts,
            self.posts.len()
        );
        self.finish();
        self.ui
            .error(&tr!(loading_failed_f5_retry_f6_web, self.batch.summary()));
    }
    pub(super) unsafe fn poll_timeline(&mut self) {
        // Only charge time spent running this request. A new request can start
        // after the original timeline was paused (for example, on dialog exit).
        if let Some(paused) = self.paused.take() {
            let now = Instant::now();
            if self.busy {
                self.start += now.saturating_duration_since(paused.max(self.start));
            }
            if let Some((_, _, start)) = &mut self.pending {
                *start += now.saturating_duration_since(paused.max(*start));
            }
        }
        if let Some((_, _, start)) = self.pending {
            self.fetch_full();
            if self.busy && self.pending.is_none() {
                self.start += start.max(self.start).elapsed();
            }
            return;
        }
        if let Some((index, action, card)) = self.requests.pop_front() {
            if !self.posts.get(index).is_some_and(|p| p.card == card) {
                alert(self.ui.main, tr!(list_changed_full_text_request_canceled));
            } else if !matches!(action, Action::Read) || self.ui.selected() == index {
                self.perform_post(index, action);
            }
            return;
        }
        if !self.busy {
            if self.next_index.is_some() {
                self.begin(true);
            }
            return;
        }

        if self.start.elapsed() >= LOAD_TIMEOUT && !self.login {
            trace!(
                "게시물 가져오기 시간 초과 대기={} 확보={}",
                self.wait_reason,
                self.published + self.incoming.len()
            );
            if self.published == 0 && self.incoming.is_empty() && !self.append {
                self.fail();
            } else {
                self.publish(false);
            }

            return;
        }
        if let Some(rx) = &self.response {
            match rx.try_recv() {
                Ok(Some(snapshot)) => {
                    self.response = None;
                    self.apply(snapshot);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                _ => {
                    trace!("웹 응답 수신 또는 해석 실패");
                    self.response = None;
                }
            }
        } else {
            let script = self.web.snapshot_script(
                self.scroll,
                self.mine,
                "",
                self.preview && !self.auto.enabled(),
                self.author_url(),
                self.current_filter(),
            );
            self.response = self
                .web
                .request(script, Some(self.ui.main as isize))
                .inspect_err(|e| trace!("웹 게시물 요청 실패 코드={:?}", e.code()))
                .ok();
            self.scroll = false;
        }
    }
    unsafe fn apply(&mut self, mut s: Snapshot) {
        let reason = match (s.state.as_str(), s.wait.as_str()) {
            (
                "wait",
                r @ ("origin" | "address" | "profile" | "home" | "root" | "owner" | "filter"
                | "feed" | "scroll" | "expand"),
            ) => r,
            ("wait", _) => "unknown",
            ("empty", _) => "empty",
            _ => "",
        };
        if self.wait_reason != reason {
            self.wait_reason = reason.into();
            if !reason.is_empty() && reason != "scroll" {
                trace!(
                    "게시물 로딩 대기 단계={reason} 경과_ms={}",
                    self.start.elapsed().as_millis()
                );
            }
        }
        if self.author.is_none() && matches!(s.state.as_str(), "ok" | "empty") {
            self.observe_profile(s.profile.take());
        }
        if !self.session_seen && matches!(s.state.as_str(), "ok" | "empty") {
            self.session_seen = true;
            if !self.login {
                trace!("로그인된 세션 확인");
            }
        }
        if self.login && matches!(s.state.as_str(), "ok" | "empty") {
            self.login = false;
            self.web.start_reading();
            self.start = Instant::now();
            self.hide_browser();
            trace!("로그인 성공 대상={}", self.section());
            self.play("login-success.wav");
        }
        match s.state.as_str() {
            "browser" => {
                if !self.login && self.start.elapsed() > Duration::from_secs(1) {
                    self.ui.error(tr!(log_in_or_check_facebook));
                    self.show_login();
                }
                return;
            }
            "filter_error" => {
                trace!("게시물 필터 적용 실패");
                self.finish();
                self.ui
                    .announce(tr!(filter_unavailable_press_to_edit_or_reset), true);
                return;
            }
            "wait" => return,
            "empty" if self.current_filter().active() && self.attempts >= FILTER_SCROLL_LIMIT => {
                self.publish(false);
                return;
            }
            "empty"
                if self.current_filter().active() && !self.append && self.incoming.is_empty() =>
            {
                if self.start.elapsed() >= Duration::from_secs(13) {
                    self.finish();
                    self.ui
                        .announce(tr!(no_matches_press_to_edit_or_reset), true);
                }
                return;
            }
            "empty" if self.append || self.published > 0 || !self.incoming.is_empty() => {
                if self.author_url() == MEMORIES && self.attempts >= 3 {
                    self.publish(false);
                    return;
                }
                self.attempts += 1;
                self.scroll = true;
                return;
            }
            "empty"
                if self.author_url() == MEMORIES
                    && self.start.elapsed() >= Duration::from_secs(4) =>
            {
                self.finish();
                self.posts.clear();
                self.ui.relabel(&[], 0, self.preview);
                self.ui.announce(tr!(mem_empty), true);
                return;
            }
            "empty" if self.start.elapsed() < Duration::from_secs(8) => {
                // The first screen can be all recommendations or filtered cards.
                self.scroll = self.start.elapsed() >= Duration::from_secs(3);
                return;
            }
            "empty" => {
                trace!(
                    "게시물 가져오기 결과 없음 대상={} 경과_ms={}",
                    self.section(),
                    self.start.elapsed().as_millis()
                );
                self.finish();
                self.ui
                    .error(&tr!(no_posts_f5_retry_f6_web, self.batch.summary()));
                return;
            }
            "ok" => {}
            _ => {
                self.fail();
                return;
            }
        }
        let old = self.posts.len();
        trace!(
            "게시물 수신 대상={} 회차={} 수신={} 일부본문={} 경과_ms={}",
            self.section(),
            self.attempts + 1,
            s.posts.len(),
            s.posts.iter().filter(|p| p.partial).count(),
            self.start.elapsed().as_millis()
        );
        if self.restoring {
            trace!("목록 복원 개수={old}");
            self.restoring = false;
            let filter = self.current_filter();
            let prefix = if filter.active() {
                tr!(filter, filter.description())
            } else {
                String::new()
            };
            self.ui.say(&tr!(back_to_posts_f5_refresh, prefix, old));
            if self.next_index.is_some() {
                self.begin(true);
            } else {
                self.finish();
            }
            return;
        }
        // Facebook recycles cards as the viewport moves. Exclude posts already
        // visible, including those shown earlier in this load.
        let mut candidates = s.posts;
        candidates.retain(|p| !self.removed.contains(&p.url));
        if self.append || self.published > 0 {
            let known: std::collections::HashMap<_, _> = self
                .posts
                .iter()
                .enumerate()
                .map(|(i, p)| (p.key(), i))
                .collect();
            candidates.retain(|post| {
                let Some(&index) = known.get(&post.key()) else {
                    return true;
                };
                if self.posts[index].partial && !post.partial {
                    self.install_full(index, post.clone(), Action::Expand);
                }
                false
            });
        }
        let before = self.incoming.len();
        merge_batch(&mut self.incoming, candidates);
        let filtered = self.current_filter().active();
        if filtered {
            self.incoming
                .truncate(BATCH_SIZE.saturating_sub(self.published));
        }
        if (self.author_url() == MEMORIES
            && (self.attempts >= 3
                || (!self.append && self.attempts >= 1 && before == self.incoming.len())))
            || self.published + self.incoming.len() >= BATCH_SIZE
            || (filtered && self.attempts >= FILTER_SCROLL_LIMIT)
        {
            self.publish(false);
            return;
        }
        // Every timeline uses the same display policy. A refresh with an
        // existing selection waits for the batch to restore it by post key.
        // Keep incomplete stories in order until the page finishes expanding.
        let ready = if self.preview && !self.auto.enabled() {
            self.incoming.len()
        } else {
            self.incoming.iter().take_while(|p| !p.partial).count()
        };
        if ready > 0 && (self.posts.is_empty() || self.append || self.published > 0) {
            let waiting = self.incoming.split_off(ready);
            self.publish(true);
            self.incoming = waiting;
        } else if before != self.incoming.len() && self.published == 0 {
            self.ui
                .say(&tr!(found_new_posts_loading_more, self.incoming.len()));
        }
        self.attempts += 1;
        self.scroll = true;
    }
    unsafe fn trim_timeline(&mut self) {
        // Keep the current selection and enough preceding posts for reverse navigation.
        const WINDOW: usize = 500;
        let pos = self.ui.selected();
        let remove = self
            .posts
            .len()
            .saturating_sub(WINDOW)
            .min(pos.saturating_sub(50));
        if remove < 50 {
            return;
        }
        self.posts.drain(..remove);
        self.next_index = self.next_index.map(|n| n.saturating_sub(remove));
        self.ui.fill(&self.posts, pos - remove, self.preview);
        trace!("오래된 게시물 목록 정리 개수={remove}");
    }
    unsafe fn publish(&mut self, more: bool) {
        let display = Instant::now();
        let old = self.posts.len();
        let posts = std::mem::take(&mut self.incoming);
        let added = self.published + posts.len();
        let mut folder_error = None;
        if self.auto.enabled() && !posts.is_empty() {
            match scrap::directory(self.profile.as_ref()) {
                Ok(dir) => {
                    let [saved_a, saved_s] =
                        self.history
                            .capture(&mut self.batch, self.auto, &posts, &dir);
                    if saved_a {
                        self.play("scrap-a.wav");
                    }
                    if saved_s {
                        self.play("scrap-s.wav");
                    }
                }
                Err(e) => {
                    trace!("자동 스크랩 폴더 준비 실패 오류={:?}", e.kind());
                    folder_error = Some(e);
                }
            }
        }
        let extend = self.append || self.published > 0;
        if !extend
            && self.mine
            && self.author.is_none()
            && !self.current_filter().active()
            && added > 0
        {
            self.mine_dirty = false;
        }
        if extend {
            // The incoming batch is already unique and excludes visible posts.
            self.posts.extend(posts);
            self.ui.extend(&self.posts[old..], self.preview);
            self.advance();
            self.trim_timeline();
        } else {
            let pos = self.posts.get(self.ui.selected()).and_then(|selected| {
                let key = selected.key();
                posts.iter().position(|post| post.key() == key)
            });
            self.posts = posts;
            self.next_index = None;
            self.ui.fill(&self.posts, pos.unwrap_or(0), self.preview);
        }
        trace!(
            "목록 반영 대상={} 소요_ms={} 첫표시={} 경과_ms={}",
            self.section(),
            display.elapsed().as_millis(),
            self.published == 0 && added > 0,
            self.start.elapsed().as_millis()
        );
        if more {
            self.published = added;
            trace!(
                "목록 중간 표시 대상={} 이번={added} 전체={} 경과_ms={}",
                self.section(),
                self.posts.len(),
                self.start.elapsed().as_millis()
            );
            if let Some(e) = folder_error {
                self.ui.error(&tr!(auto_save_failed, e));
            } else {
                // Do not interrupt the screen reader as new items arrive.
                self.ui
                    .announce(&tr!(posts_loading_more, self.posts.len()), false);
            }
            return;
        }
        let status = if self.append {
            if added == 0 {
                tr!(no_more_posts_down_on_last_item).into()
            } else {
                tr!(added_total, added, self.posts.len())
            }
        } else {
            tr!(label_posts, self.posts.len())
        };
        trace!(
            "게시물 가져오기 성공 대상={} 이번={} 전체={} 추가시도={} 경과_ms={}",
            self.section(),
            added,
            self.posts.len(),
            self.attempts,
            self.start.elapsed().as_millis()
        );
        let status = if self.current_filter().active() {
            tr!(label_filter, self.current_filter().description(), status)
        } else {
            status
        };
        let summary = self.batch.summary();
        if !summary.is_empty() {
            trace!("자동 스크랩 결과{summary}");
        }
        if let Some(e) = folder_error {
            self.ui.error(&tr!(label_auto_save_failed, status, e));
        } else if self.published > 0 && summary.is_empty() {
            self.ui.announce(&status, false);
        } else {
            self.ui.say(&(status + &summary));
        }
        self.finish();
        self.expand_selection();
    }
}
