use crate::{scrap, ui::*, web_title, App, Snapshot, Web};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

// A manually opened Facebook page can switch accounts without going through
// the viewer's logout flow. Check a fresh home document before unlocking actions.
pub struct Check {
    web: Web,
    response: Option<Receiver<Option<Snapshot>>>,
    started: Instant,
}
impl Check {
    unsafe fn poll(&mut self) -> Option<Option<crate::scrap::Profile>> {
        if self.started.elapsed() > Duration::from_secs(12) {
            return Some(None);
        }
        if let Some(rx) = &self.response {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Some(result)) => Some(result),
                _ => None,
            };
            self.response = None;
            if let Some(page) = result {
                if page.state == "browser" {
                    return Some(None);
                }
                if page.profile.is_some() {
                    return Some(page.profile);
                }
            }
        } else {
            let script = format!(
                "({})(false,false,'',true,'',{},null,null,true)",
                crate::i18n::script(include_str!("feed.js")),
                include_str!("profile_url.js")
            );
            self.response = self.web.read_page(script).ok();
        }
        None
    }
}
impl App {
    pub unsafe fn check_account(&mut self) {
        self.next_index = None;
        self.cancel_expansion();
        self.play("loading.wav");
        if let Ok(web) = Web::facebook(self.ui.browser, &self.settings) {
            if web.navigate(false, "").is_ok() {
                self.account_check = Some(Check {
                    web,
                    response: None,
                    started: Instant::now(),
                });
                return;
            }
        }
        self.reset_account();
    }
    pub unsafe fn poll_account(&mut self) {
        let Some(result) = self.account_check.as_mut().and_then(|c| c.poll()) else {
            return;
        };
        self.account_check = None;
        if let Some(profile) = result {
            if self
                .profile
                .as_ref()
                .is_some_and(|old| old.key == profile.key)
            {
                self.profile = Some(profile);
                self.play("loaded.wav");
                if self.library.is_some() {
                    self.resume_library();
                } else if self.messenger.is_some() {
                    self.return_messenger();
                } else if self.info.is_some() {
                    self.return_info();
                } else if self.discussion.is_some() {
                    self.return_discussion(false);
                } else {
                    EnableWindow(self.ui.main, 1);
                    self.resume_timeline();
                    self.hide_browser();
                }
                trace!("웹 화면 복귀 계정 확인 완료");
                return;
            }
        }
        self.reset_account();
    }
    unsafe fn clear_session(&mut self) {
        self.library = None;
        self.ui.library.clear();
        self.clear_messenger();
        self.restore_task_page();
        self.translation.clear();
        self.watcher.reset();
        self.tools = Default::default();
        self.ui.finder.clear();
        self.notices = Default::default();
        self.browser_return = None;
        self.unconfirmed.clear();
        self.mine_dirty = false;
        self.cancel_requests();
        self.discard_author();
        self.profile = None;
        self.removed.clear();
        self.batch = Default::default();
        self.session_seen = false;
        self.restoring = false;
        self.next_index = None;
        self.published = 0;
        self.incoming.clear();
        self.history = Default::default();
        self.posts.clear();
        self.other_posts.clear();
        self.other_position = 0;
        self.mine = false;
        self.ui.section(false);
        SendMessageW(self.ui.menu, LB_SETCURSEL, 0, 0);
        self.ui.fill(&[], 0, self.preview);
        if self.ui.detail {
            self.ui.content(None);
        }
    }
    unsafe fn reset_account(&mut self) {
        trace!("웹 화면 복귀 계정 변경 또는 확인 불가");
        self.stop_loading();
        self.close_info();
        if self.favorites.take().is_some() {
            self.ui.close_favorites();
        }
        self.clear_session();
        if self.discussion.is_some() {
            self.return_discussion(true);
        } else {
            EnableWindow(self.ui.main, 1);
            self.hide_browser();
        }
        self.begin(false);
        self.ui
            .error(tr!(account_changed_or_unknown_reloading_home));
    }
}

pub(super) enum Logout {
    Menu(Receiver<Option<bool>>),
    Checking(Receiver<Option<bool>>),
    Clearing(Receiver<bool>),
}

impl App {
    pub(super) unsafe fn show_login(&mut self) {
        trace!("로그인 창 표시");
        self.clear_session();
        self.login = true;
        self.append = false;
        self.show_browser(tr!(log_in_to_facebook));
        self.play("login-open.wav");
    }
    pub(super) unsafe fn show_browser(&mut self, title: &str) {
        if !self.login && self.profile.is_some() {
            self.browser_return = Some((GetFocus(), self.web.page_key()));
            self.response = None;
        }
        self.web.show_media();
        trace!("웹 화면 표시=true");
        SetWindowTextW(self.ui.browser, wide(title).as_ptr());
        if !self.login {
            EnableWindow(self.ui.main, 0);
        }
        ShowWindow(self.ui.browser, SW_SHOW);
        SetForegroundWindow(self.ui.browser);
        self.web.focus();
    }
    unsafe fn resume_timeline(&mut self) {
        if self.restore_task_page() {
            return;
        }
        let Some((_, before)) = self.browser_return else {
            return;
        };
        self.web.start_reading();
        let moved = self.left_feed || before.is_none() || before != self.web.page_key();
        trace!("웹 화면 복귀 페이지변경={moved} 로딩중={}", self.busy);
        if moved {
            self.scroll = false;
            self.response = None;
            self.retry = Default::default();
            self.left_feed = self.web.navigate(self.mine, self.author_url()).is_err();
            if self.left_feed {
                self.stop_loading();
                self.ui.error(tr!(cannot_reopen_timeline_press_f5));
            }
        } else {
            self.web.pause_video();
        }
    }
    pub(super) unsafe fn hide_browser(&mut self) {
        trace!("웹 화면 표시=false");
        ShowWindow(self.ui.browser, SW_HIDE);
        SetForegroundWindow(self.ui.main);
        self.ui.restore(
            self.browser_return
                .take()
                .map_or(self.ui.reading_control(), |v| v.0),
        );
    }
    unsafe fn logout_error(&mut self, message: &'static str) {
        trace!(
            "로그아웃 처리 오류 단계경과_ms={} {message}",
            self.start.elapsed().as_millis()
        );
        self.logout = None;
        EnableWindow(self.ui.main, 1);
        SetWindowTextW(self.ui.browser, wide(web_title()).as_ptr());
        self.ui.error(message);
        alert(self.ui.browser, message);
    }
    pub(super) unsafe fn poll_logout(&mut self) {
        use std::sync::mpsc::TryRecvError::Empty;
        let Some(state) = self.logout.as_ref() else {
            return;
        };
        let elapsed = self.start.elapsed();
        let unconfirmed = tr!(logout_unconfirmed_cookies_kept_check_facebook);
        let clear_failed = tr!(logged_out_check_facebook_to_verify_cookie);
        if let Logout::Clearing(rx) = state {
            match rx.try_recv() {
                Err(Empty) if elapsed < Duration::from_secs(30) => return,
                Ok(true) => {}
                _ => return self.logout_error(clear_failed),
            }
            trace!("뷰어 쿠키 삭제 완료");
            self.logout = None;
            EnableWindow(self.ui.main, 1);
            self.mine = false;
            self.other_position = 0;
            self.ui.section(false);
            SendMessageW(self.ui.menu, LB_SETCURSEL, 0, 0);
            if self
                .web
                .view
                .Navigate(windows::core::w!("https://www.facebook.com/login/"))
                .is_err()
            {
                return self.logout_error(tr!(cookies_cleared_press_f5_to_log_in));
            }
            self.busy = true;
            self.start = Instant::now();

            self.restoring = false;
            self.append = false;
            self.scroll = false;
            self.attempts = 0;
            self.paused = None;
            self.left_feed = false;
            self.ui.say(tr!(signed_out_and_cookies_cleared_log_in));
            self.show_login();
            return;
        }
        let checking = matches!(state, Logout::Checking(_));
        if elapsed > Duration::from_secs(if checking { 120 } else { 10 }) {
            return self.logout_error(unconfirmed);
        }
        let rx = match state {
            Logout::Menu(rx) | Logout::Checking(rx) => rx,
            Logout::Clearing(_) => unreachable!(),
        };
        let success = match rx.try_recv() {
            Err(Empty) => return,
            Ok(Some(done)) => done,
            _ if checking => false,
            _ => return self.logout_error(unconfirmed),
        };
        if checking && success {
            trace!("로그아웃 성공, 쿠키 삭제 시작");
            self.start = Instant::now();
            match self.web.clear_cookies() {
                Ok(rx) => self.logout = Some(Logout::Clearing(rx)),
                Err(_) => self.logout_error(clear_failed),
            }
            return;
        }
        if !checking && success {
            trace!("Facebook 로그아웃 메뉴 선택 완료");
        }
        let next = if checking || success { "check" } else { "menu" };
        match self.web.logout_step(next) {
            Ok(rx) => {
                self.logout = Some(if checking || success {
                    Logout::Checking(rx)
                } else {
                    Logout::Menu(rx)
                })
            }
            Err(_) => self.logout_error(unconfirmed),
        }
    }
    pub(super) unsafe fn observe_profile(&mut self, profile: Option<scrap::Profile>) {
        let previous = self.profile.as_ref().map(|p| &p.key);
        let current = profile.as_ref().map(|p| &p.key);
        if previous != current {
            self.translation.clear();
            self.watcher.reset();
            self.tools = Default::default();
            self.ui.finder.clear();
            self.notices = Default::default();
            self.unconfirmed.clear();
            self.mine_dirty = false;
            self.removed.clear();
            if previous.is_some()
                || !self.posts.is_empty()
                || !self.incoming.is_empty()
                || !self.other_posts.is_empty()
            {
                trace!("프로필 변경 또는 확인 불가, 이전 목록 초기화");
                self.cancel_requests();
                self.posts.clear();
                self.other_posts.clear();
                self.other_position = 0;
                self.incoming.clear();
                self.published = 0;
                self.ui.fill(&[], 0, self.preview);
                self.history = Default::default();
                self.batch = Default::default();
                self.next_index = None;
                self.append = false;
                self.restoring = false;
            }
            self.profile = profile;
        } else if profile.as_ref().is_some_and(|p| !p.name.is_empty()) {
            self.profile = profile;
        }
    }
    pub(super) unsafe fn start_logout(&mut self) {
        trace!("로그아웃 시도");
        self.preferences(false);
        self.stop_loading();
        self.clear_session();
        self.left_feed = true;
        self.login = false;
        self.ui.say(tr!(checking_logout));
        self.show_browser(tr!(log_out_of_facebook));
        self.start = Instant::now();
        match self.web.logout_step("open") {
            Ok(rx) => {
                self.logout = Some(Logout::Menu(rx));
                EnableWindow(self.ui.main, 0);
            }
            Err(_) => self.logout_error(tr!(cannot_start_logout_cookies_kept)),
        }
    }
}
