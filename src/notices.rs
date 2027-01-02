use super::*;
use serde::Deserialize;
use std::sync::mpsc::TryRecvError;

const PAGE: &str = "https://www.facebook.com/notifications/";
#[derive(Deserialize, Clone)]
struct Notice {
    id: String,
    text: String,
    time: String,
    unread: Option<bool>,
    memories: bool,
    url: String,
    post: String,
    target: String,
    parent: String,
}
impl Notice {
    fn kind(&self) -> &'static str {
        if self.memories {
            tr!(memories)
        } else if self.url == PAGE {
            tr!(notifications_page)
        } else if self.post.is_empty() {
            tr!(web)
        } else if self.target.is_empty() {
            tr!(label_post)
        } else if self.parent.is_empty() {
            tr!(comment)
        } else {
            tr!(reply)
        }
    }
    fn label(&self) -> String {
        let read = match self.unread {
            Some(true) => tr!(unread),
            Some(false) => tr!(read),
            None => tr!(read_status_unknown),
        };
        [
            read,
            &self.text,
            &crate::i18n::timestamp(&self.time),
            self.kind(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Reply {
    rows: Vec<Notice>,
    empty: bool,
    posts: Vec<Post>,
    probe: crate::pager::Probe,
}
pub(super) struct Saved {
    pub posts: Vec<Post>,
    pub pos: usize,
    top: usize,
}
enum Task {
    Refresh,
    More {
        scroll: bool,
        announced: bool,
        generation: u64,
    },
    Open {
        row: Box<Notice>,
        web: Web,
    },
}
struct Job {
    task: Task,
    started: Instant,
    rx: Option<Receiver<Option<Reply>>>,
}
pub(super) struct Notices {
    pub saved: Option<Saved>,
    rows: Vec<Notice>,
    pos: usize,
    page: Option<Web>,
    job: Option<Job>,
    status: String,
    pager: crate::pager::Pager,
}
impl Default for Notices {
    fn default() -> Self {
        Self {
            saved: None,
            rows: Vec::new(),
            pos: 0,
            page: None,
            job: None,
            status: String::new(),
            pager: crate::pager::Pager::new(crate::pager::Policy::new(
                Duration::from_secs(2),
                Duration::from_secs(6),
            )),
        }
    }
}
impl Notices {
    unsafe fn hide_page(&self) {
        if let Some(page) = &self.page {
            let _ = page.controller.SetIsVisible(false);
        }
    }
}
impl App {
    pub(super) unsafe fn choose_menu(&mut self, index: isize) {
        if index == 2 {
            if self.ui.notifications {
                return;
            }
            self.stop_loading();
            self.cancel_requests();
            self.notices.saved = Some(Saved {
                posts: std::mem::take(&mut self.posts),
                pos: self.ui.selected(),
                top: self.ui.timeline_top(),
            });
            self.render_notices(self.notices.pos);
            if self.notices.page.is_none() || self.notices.rows.is_empty() {
                self.load_notices();
            }
        } else if matches!(index, 0 | 1) {
            let mine = index == 1;
            if let Some(old) = self.notices.saved.take() {
                self.notices.hide_page();
                self.notices.pos = self.ui.selected();
                if let Some(job) = self.notices.job.take() {
                    if matches!(job.task, Task::More { .. }) {
                        self.notices.pager.cancel();
                    }
                    self.notices.status = tr!(notification_request_canceled).into();
                    if matches!(job.task, Task::Refresh) {
                        self.notices.page = None;
                    }
                }
                self.posts = old.posts;
                self.ui.section(self.mine);
                self.ui.fill(&self.posts, old.pos, self.preview);
                self.ui.restore_top(old.top);
                if mine == self.mine {
                    if self.posts.is_empty() || self.mine && self.mine_dirty {
                        self.begin(false);
                    } else {
                        self.ui
                            .say(&tr!(section_post_count, self.section(), self.posts.len()));
                        self.expand_selection();
                    }
                    return;
                }
            }
            self.switch(mine);
        }
    }
    pub(super) unsafe fn render_notices(&mut self, pos: usize) {
        if !self.ui.notifications {
            self.ui
                .section_title(tr!(notifications), tr!(notifications_list), true);
        }
        self.ui.timeline.clear();
        for n in &self.notices.rows {
            self.ui.timeline.push(&n.label());
        }
        if !self.notices.rows.is_empty() {
            self.ui
                .timeline
                .select(pos.min(self.notices.rows.len() - 1));
        }
        self.ui.timeline_status(&self.notices.status, false);
    }
    unsafe fn notice_status(&mut self, text: &str) {
        self.notices.hide_page();
        self.notices.status = text.into();
        self.ui.say(text);
    }
    unsafe fn notice_job(&mut self, task: Task) {
        let message = if matches!(task, Task::Open { .. }) {
            tr!(checking_notification_target)
        } else {
            tr!(loading_notifications)
        };
        self.notice_status(message);
        if matches!(task, Task::More { .. }) {
            if let Some(page) = &self.notices.page {
                let _ = page.controller.SetIsVisible(true);
            }
        }
        self.notices.job = Some(Job {
            task,
            started: Instant::now(),
            rx: None,
        });

        self.play("loading.wav");
    }
    unsafe fn load_notices(&mut self) {
        self.notices.job = None;
        self.notices.pager.reset();
        let page = Web::facebook(self.ui.browser, &self.settings)
            .ok()
            .filter(|w| {
                let _ = w.controller.SetIsVisible(false);
                w.navigate(false, PAGE).is_ok()
            });
        if page.is_none() {
            self.notice_status(tr!(cannot_open_notifications_press_f6));
            return;
        }
        self.notices.page = page;
        self.notice_job(Task::Refresh);
    }
    pub(super) unsafe fn notice_down(&mut self, repeat: bool) -> bool {
        if self.ui.helping || self.ui.detail {
            return false;
        }
        if matches!(
            self.notices.job,
            Some(Job {
                task: Task::Refresh | Task::Open { .. },
                ..
            })
        ) {
            return false;
        }
        let modifiers = [VK_CONTROL, VK_SHIFT, VK_MENU]
            .iter()
            .any(|&key| GetKeyState(key as i32) < 0);
        match self.notices.pager.on_down(
            self.ui.selected(),
            self.notices.rows.len(),
            repeat,
            modifiers,
        ) {
            crate::pager::Trigger::Ignore => false,
            crate::pager::Trigger::Busy | crate::pager::Trigger::Exhausted => true,
            crate::pager::Trigger::Start => {
                if self.notices.page.is_none() {
                    self.notices.pager.reset();
                    self.load_notices();
                } else {
                    if let Some(page) = &self.notices.page {
                        let _ = page.controller.SetIsVisible(true);
                    }
                    self.notices.job = Some(Job {
                        task: Task::More {
                            scroll: true,
                            announced: false,
                            generation: self.notices.pager.generation(),
                        },
                        started: Instant::now(),
                        rx: None,
                    });
                }
                true
            }
        }
    }
    pub(super) unsafe fn notice_key(&mut self, k: u16, plain: bool) -> bool {
        let menu = GetFocus() == self.ui.menu;
        if matches!(k, VK_F5 | VK_RETURN)
            && matches!(
                self.notices.job,
                Some(Job {
                    task: Task::More { .. },
                    ..
                })
            )
        {
            self.notices.pager.cancel();
            self.notices.job = None;
            self.notices.hide_page();
        }
        match k {
            VK_RETURN if menu => {
                SetFocus(self.ui.list);
            }
            VK_F4 if GetKeyState(VK_MENU as i32) >= 0 => {
                let rows = &self.notices.rows;
                let unread = rows.iter().filter(|n| n.unread == Some(true)).count();
                alert(
                    self.ui.main,
                    &tr!(
                        item_of_unread,
                        rows.len(),
                        (self.ui.selected() + 1).min(rows.len()),
                        unread,
                        self.notices.status
                    ),
                );
            }
            VK_F5 if self.notices.job.is_none() => self.load_notices(),
            VK_F6 => self.open_notice_web(true),
            VK_O if plain && !menu => self.open_notice_web(false),
            VK_ESCAPE if self.notices.job.is_some() => {
                let job = self.notices.job.take().unwrap();
                let was_announced = match job.task {
                    Task::More { announced, .. } => self.notices.pager.cancel() || announced,
                    _ => true,
                };
                self.notice_status(tr!(notification_request_canceled));
                if was_announced {
                    self.play("loaded.wav");
                }
            }
            VK_RETURN if self.notices.job.is_none() => {
                let Some(row) = self.notices.rows.get(self.ui.selected()).cloned() else {
                    return true;
                };
                trace!("알림 열기 유형={}", row.kind());
                if row.memories {
                    self.open_memories();
                } else if row.post.is_empty() {
                    self.open_notice_web(false);
                } else if let Ok(web) = Web::facebook(self.ui.discussion.browser, &self.settings) {
                    if web.navigate(false, &row.url).is_ok() {
                        self.notice_job(Task::Open {
                            row: Box::new(row),
                            web,
                        });
                    } else {
                        self.open_notice_web(false);
                    }
                } else {
                    self.open_notice_web(false);
                }
            }
            VK_RETURN | VK_F5 => {}
            _ => return false,
        }
        true
    }
    pub(super) unsafe fn open_notice_web(&mut self, all: bool) {
        let pos = if self.ui.detail {
            self.ui.timeline.index()
        } else {
            self.ui.selected()
        };
        let url = if all {
            PAGE
        } else {
            self.notices.rows.get(pos).map_or(PAGE, |n| n.url.as_str())
        };
        if let Some(job) = self.notices.job.take() {
            if matches!(job.task, Task::More { .. }) {
                self.notices.pager.cancel();
            }
        }
        self.notices.status = if all {
            tr!(opened_notifications_on_the_web)
        } else if url == PAGE {
            tr!(no_individual_link_opening_notifications)
        } else {
            tr!(opened_notification_on_the_web)
        }
        .into();
        self.ui.say(&self.notices.status);
        self.notices.hide_page();
        if !url.starts_with("https://www.facebook.com/") || self.web.navigate(false, url).is_err() {
            self.notice_status(tr!(cannot_open_notification_page));
            return;
        }
        self.left_feed = true;
        self.show_browser(tr!(facebook_notifications_alt_f4_to_return));
    }
    pub(super) unsafe fn poll_notices(&mut self) {
        let Some(mut job) = self.notices.job.take() else {
            return;
        };
        let elapsed = job.started.elapsed();
        let more_timeout = if let Task::More { generation, .. } = job.task {
            if generation != self.notices.pager.generation() {
                self.notices.hide_page();
                return;
            }
            match self.notices.pager.poll_timeout() {
                crate::pager::PollOutcome::Pending => None,
                crate::pager::PollOutcome::TimedOut { announced_loading } => {
                    Some(announced_loading)
                }
            }
        } else {
            None
        };
        let expired = if matches!(job.task, Task::More { .. }) {
            more_timeout.is_some()
        } else {
            elapsed >= Duration::from_secs(9)
        };
        let mut failed = false;
        let mut result = None;
        if let Some(rx) = job.rx.take() {
            match rx.try_recv() {
                Ok(Some(r)) => result = Some(r),
                Err(TryRecvError::Empty) => job.rx = Some(rx),
                _ if elapsed < Duration::from_secs(3) => {}
                _ => failed = true,
            }
        }
        if let Task::Open { row, .. } = &job.task {
            if GetFocus() != self.ui.list
                || self
                    .notices
                    .rows
                    .get(self.ui.selected())
                    .is_none_or(|n| n.id != row.id)
            {
                self.notice_status(tr!(selection_changed_opening_canceled));
                self.play("loaded.wav");
                return;
            }
        }
        if let Some(mut r) = result {
            match &mut job.task {
                Task::Open { row, .. } if r.posts.len() == 1 && r.posts[0].url == row.post => {
                    self.posts = std::mem::take(&mut r.posts);
                    self.notices.status = tr!(notification_target_opened).into();
                    let Task::Open { row, web } = job.task else {
                        unreachable!()
                    };
                    if row.target.is_empty() {
                        self.show_post_detail(0);
                        self.play("loaded.wav");
                    } else {
                        self.start_notice_discussion(web, row.target, row.parent);
                    }
                    return;
                }
                Task::Refresh if !r.rows.is_empty() || r.empty => {
                    let pos = self
                        .notices
                        .rows
                        .get(self.ui.selected())
                        .and_then(|old| r.rows.iter().position(|n| n.id == old.id))
                        .unwrap_or(0);
                    self.notices.rows = r.rows;
                    self.notices.pager.reset();
                    self.render_notices(pos);
                    self.notices_loaded(0);
                    return;
                }
                Task::More { announced, .. } => {
                    let before = self.notices.rows.len();
                    let ids: std::collections::HashSet<_> =
                        self.notices.rows.iter().map(|n| n.id.clone()).collect();
                    for n in r.rows.into_iter().filter(|n| !ids.contains(&n.id)) {
                        if self.ui.timeline.push(&n.label()) {
                            self.notices.rows.push(n);
                        }
                    }
                    if self.notices.rows.len() > before {
                        let loaded = self.notices.pager.on_items(
                            self.notices.rows.len(),
                            self.ui.selected(),
                            GetFocus() == self.ui.list,
                        );
                        if let Some(next) = loaded.advance_to {
                            self.ui.select_next(next);
                        }
                        self.notices_loaded(before);
                        return;
                    }
                    match self.notices.pager.note_probe(r.probe) {
                        crate::pager::ProbeEffect::AnnounceLoading => {
                            *announced = true;
                            self.notices.status = tr!(loading_notifications).into();
                            self.ui.say(tr!(loading_notifications));
                            self.play("loading.wav");
                            self.notices.job = Some(job);
                            return;
                        }
                        crate::pager::ProbeEffect::Exhausted => {
                            self.notice_status(tr!(no_more_notifications));
                            return;
                        }
                        crate::pager::ProbeEffect::Continue => {}
                    }
                }
                _ => {}
            }
        }
        if !expired && !failed && job.rx.is_none() {
            job.rx = match &mut job.task {
                Task::Open { row, web } => {
                    let input = serde_json::json!({"notice":true,"url":row.post,"card":row.post});
                    web.read_page(format!(
                        "({})(false,false,'',false,'',{},null,{})",
                        crate::i18n::script(include_str!("feed.js")),
                        include_str!("profile_url.js"),
                        input
                    ))
                    .ok()
                }
                task => {
                    let scroll = matches!(task, Task::More { scroll: true, .. });
                    if let Task::More { scroll, .. } = task {
                        *scroll = false;
                    }
                    self.notices.page.as_ref().and_then(|w| {
                        w.read_page(format!(
                            "({})({scroll}, {})",
                            include_str!("notices.js"),
                            crate::web::FACEBOOK
                        ))
                        .ok()
                    })
                }
            };
            failed = job.rx.is_none();
        }
        if expired || failed {
            trace!("알림 처리 종료 시간초과={expired} 오류={failed}");
            match job.task {
                Task::Open { .. } => {
                    self.play("loaded.wav");
                    self.open_notice_web(false);
                }
                Task::More { announced, .. } => {
                    let was_announced = self.notices.pager.fail_exhausted()
                        || more_timeout == Some(true)
                        || announced;
                    if was_announced {
                        self.play("loaded.wav");
                    }
                    self.notice_status(if failed {
                        tr!(cannot_load_notifications_f5_retry_f6_web)
                    } else {
                        tr!(no_more_notifications)
                    });
                }
                Task::Refresh => {
                    self.play("loaded.wav");
                    self.notice_status(tr!(cannot_load_notifications_f5_retry_f6_web));
                }
            }
        } else {
            self.notices.job = Some(job);
        }
    }
    unsafe fn notices_loaded(&mut self, before: usize) {
        let total = self.notices.rows.len();
        trace!("알림 처리 성공 이번={} 전체={total}", total - before);
        self.play("loaded.wav");
        if total == 0 {
            self.notice_status(tr!(no_notifications));
        } else {
            self.notice_status(&tr!(loaded_notifications_total, total - before, total));
        }
    }
}
