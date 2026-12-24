use crate::{discussion::confirm, ui::*, App, Post, Web};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Open,
    Inspect,
    Select,
    Confirm,
    Observe,
}
pub struct Removal {
    web: Web,
    url: String,
    own: String,
    previous: HWND,
    op: Step,
    kind: &'static str,
    start: Instant,
    response: Option<Receiver<Option<String>>>,
}
impl Removal {
    unsafe fn poll(&mut self) -> Option<String> {
        if self.start.elapsed() > Duration::from_secs(16) {
            return Some("timeout".into());
        }
        if let Some(rx) = &self.response {
            let state = match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Some(state)) => state,
                _ => return Some("error".into()),
            };
            self.response = None;
            return (state != "wait").then_some(state);
        }
        let q = serde_json::json!({"op":self.op,"url":self.url,"own":self.own,"kind":self.kind});
        self.response = self
            .web
            .read_page(format!(
                "({})({},{})",
                include_str!("removal.js"),
                q,
                crate::web::FACEBOOK
            ))
            .ok();
        self.response.is_none().then(|| "error".into())
    }
}

fn remove_from(posts: &mut Vec<Post>, pos: usize, url: &str) -> usize {
    let preceding = posts.iter().take(pos).filter(|p| p.url == url).count();
    posts.retain(|p| p.url != url);
    pos.saturating_sub(preceding)
        .min(posts.len().saturating_sub(1))
}

impl App {
    pub unsafe fn start_removal(&mut self) {
        if self.removal.is_some() || self.login || self.logout.is_some() {
            return;
        }
        let Some(post) = self.posts.get(self.ui.selected()) else {
            return;
        };
        let Some(own) = self.profile.as_ref().and_then(|p| p.url()) else {
            return alert(self.ui.main, tr!(account_unverified_refresh_home_with_f5));
        };
        if !own.eq_ignore_ascii_case(&post.author_url) {
            return alert(self.ui.main, tr!(only_verified_posts_of_your_own_can));
        }
        if !post.url.starts_with("https://www.facebook.com/") {
            return alert(self.ui.main, tr!(no_verified_link_check_with_f6));
        }
        let Ok(web) = Web::facebook(self.ui.browser, &self.settings) else {
            return alert(self.ui.main, tr!(cannot_prepare_deletion_confirmation));
        };
        if web.navigate(false, &post.url).is_err() {
            return alert(self.ui.main, tr!(label_cannot_open_original));
        }
        self.removal = Some(Removal {
            web,
            url: post.url.clone(),
            own,
            previous: GetFocus(),
            op: Step::Open,
            kind: "",
            start: Instant::now(),
            response: None,
        });
        self.next_index = None;
        self.pending = None;
        self.retry = Default::default();
        self.ui.say(tr!(checking_ownership_and_delete_permission));
        self.play("loading.wav");
        EnableWindow(self.ui.main, 0);
        trace!("게시물 삭제 권한 확인 시작");
    }
    pub unsafe fn poll_removal(&mut self) {
        let Some(mut job) = self.removal.take() else {
            return;
        };
        let Some(state) = job.poll() else {
            self.removal = Some(job);
            return;
        };
        match (job.op, state.as_str()) {
            (Step::Open, "opened") => job.op = Step::Inspect,
            (Step::Inspect, "trash" | "delete") => {
                EnableWindow(self.ui.main, 1);
                self.ui.restore(job.previous);
                self.play("loaded.wav");
                let Some(post) = self
                    .posts
                    .get(self.ui.selected())
                    .filter(|p| p.url == job.url && p.author_url.eq_ignore_ascii_case(&job.own))
                else {
                    return alert(self.ui.main, tr!(selection_changed_nothing_deleted));
                };
                let question = if state == "trash" {
                    job.kind = "trash";
                    tr!(label_move_this_post_to_facebook_trash)
                } else {
                    job.kind = "delete";
                    tr!(delete_this_facebook_post_this_may_be)
                };
                let excerpt = post.body.chars().take(240).collect::<String>();
                if !confirm(
                    self.ui.main,
                    &tr!(
                        r_nreplies_and_comments_may_also_disappear,
                        question,
                        post.heading(),
                        excerpt
                    ),
                ) {
                    self.ui.say(tr!(deletion_canceled));
                    trace!("게시물 삭제 취소");
                    return;
                }
                job.start = Instant::now();
                job.op = Step::Select;
                EnableWindow(self.ui.main, 0);
                self.ui.say(tr!(processing_post));
                self.play("loading.wav");
                trace!("사용자가 게시물 삭제 확인");
            }
            (Step::Select, "selected") => job.op = Step::Confirm,
            (Step::Confirm, "sent") => job.op = Step::Observe,
            (Step::Confirm | Step::Observe, "done") => {
                EnableWindow(self.ui.main, 1);
                self.forget_post(&job.url);
                self.play("interaction.wav");
                self.ui.say(if job.kind == "trash" {
                    tr!(post_moved_to_trash)
                } else {
                    tr!(post_deleted)
                });
                trace!("게시물 삭제 성공 확인");
                return;
            }
            _ => {
                EnableWindow(self.ui.main, 1);
                self.ui.restore(job.previous);
                self.play("loaded.wav");
                let message = if matches!(job.op, Step::Open | Step::Inspect) {
                    tr!(cannot_verify_deletion_menu_nothing_deleted_press)
                } else if state == "failed" {
                    tr!(deletion_failed_check_original)
                } else {
                    tr!(deletion_unconfirmed_check_with_f5_or_o)
                };
                trace!("게시물 삭제 중단 단계={:?}", job.op);
                self.ui.announce(message, false);
                alert(self.ui.main, message);
                return;
            }
        }
        self.removal = Some(job);
    }
    unsafe fn forget_post(&mut self, url: &str) {
        self.stop_loading();
        self.removed.insert(url.to_owned());
        let pos = remove_from(&mut self.posts, self.ui.selected(), url);
        self.other_position = remove_from(&mut self.other_posts, self.other_position, url);
        let mut parent = self.author.as_mut();
        while let Some(a) = parent {
            a.position = remove_from(&mut a.posts, a.position, url);
            a.top = a.top.min(a.position);
            parent = a.previous.as_deref_mut();
        }
        if let Some(saved) = self.notices.saved.as_mut() {
            saved.pos = remove_from(&mut saved.posts, saved.pos, url);
        }
        if !self.ui.notifications {
            self.ui.fill(&self.posts, pos, self.preview);
        }
        if self.ui.detail {
            self.ui.content(None);
        }
        SetFocus(self.ui.list);
    }
}
