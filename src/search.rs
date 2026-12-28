use crate::{ui::wide, App, Favorite, Web};
use serde::Deserialize;
use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

#[derive(Deserialize)]
struct Person {
    person: Favorite,
    info: String,
}

#[derive(Deserialize)]
pub struct Results {
    state: String,
    people: Vec<Person>,
    #[serde(default)]
    probe: crate::pager::Probe,
}

struct Pending {
    started: Instant,
    scroll: bool,
    is_more: bool,
    announced: bool,
    generation: Option<u64>,
    response: Option<Receiver<Option<Results>>>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Kind {
    #[default]
    People,
    Friends,
    Pages,
    Groups,
    Joined,
    Managed,
    Received,
    Sent,
    Suggested,
}

impl Kind {
    fn directory(self) -> &'static [Self] {
        use Kind::*;
        match self {
            Joined | Managed => &[Joined, Managed],
            Friends | Received | Sent | Suggested => &[Friends, Received, Sent, Suggested],
            _ => &[],
        }
    }
    fn location(self) -> Option<&'static str> {
        use Kind::*;
        match self {
            Friends => Some("friends/list"),
            Joined | Managed => Some("groups/joins"),
            Received | Sent => Some("friends/requests"),
            Suggested => Some("friends/suggestions"),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::People => tr!(people_results),
            Self::Friends => tr!(my_friends),
            Self::Pages => tr!(page_results),
            Self::Groups => tr!(group_results),
            Self::Joined => tr!(dir_joined),
            Self::Managed => tr!(dir_managed),
            Self::Received => tr!(dir_received),
            Self::Sent => tr!(dir_sent),
            Self::Suggested => tr!(dir_suggested),
        }
    }
    fn path(self) -> &'static str {
        match self {
            Self::People => "people",
            Self::Friends => "friends",
            Self::Pages => "pages",
            Self::Groups => "groups",
            Self::Joined => "joined",
            Self::Managed => "managed",
            Self::Received => "received",
            Self::Sent => "sent",
            Self::Suggested => "suggested",
        }
    }
}

enum Request {
    New(Kind),
    Fallback(Kind),
    More,
}

pub struct Search {
    web: Option<Web>,
    query: String,
    previous: Option<Box<Search>>,
    from_menu: bool,
    order: usize,
    keep: Option<String>,
    kind: Kind,
    automatic: bool,
    people: Vec<Person>,
    pending: Option<Pending>,
    return_to_results: bool,
    position: usize,
    pager: crate::pager::Pager,
}
impl Default for Search {
    fn default() -> Self {
        Self {
            web: None,
            query: String::new(),
            previous: None,
            from_menu: false,
            order: 0,
            keep: None,
            kind: Kind::default(),
            automatic: false,
            people: Vec::new(),
            pending: None,
            return_to_results: false,
            position: 0,
            pager: crate::pager::Pager::new(crate::pager::Policy::new(
                Duration::from_secs(2),
                Duration::from_secs(8),
            )),
        }
    }
}

impl Search {
    pub(super) fn action_source(&self) -> Option<(&Web, &'static str)> {
        if !matches!(self.kind, Kind::Sent | Kind::Received | Kind::Suggested) {
            return None;
        }
        Some((self.web.as_ref()?, self.kind.path()))
    }
    pub fn suspended(&self) -> bool {
        self.return_to_results
    }
}
impl Person {
    fn label(&self) -> String {
        if self.info.is_empty() {
            self.person.name.clone()
        } else {
            format!("{}, {}", self.person.name, self.info)
        }
    }
}
impl App {
    pub unsafe fn search_focus(&self) -> windows_sys::Win32::Foundation::HWND {
        if self.search.kind.directory().is_empty() {
            self.ui.query
        } else {
            self.ui.category
        }
    }
    unsafe fn search_layout(&self) {
        let u = &self.ui;
        let kind = self.search.kind;
        let types = kind.directory();
        let dir = !types.is_empty();
        ShowWindow(
            u.result_message,
            if matches!(kind, Kind::People | Kind::Friends) {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        for h in [u.friends, u.pages, u.groups, u.search_submit] {
            ShowWindow(h, if dir { SW_HIDE } else { SW_SHOW });
        }
        for h in [u.category_label, u.category] {
            ShowWindow(h, if dir { SW_SHOW } else { SW_HIDE });
        }
        SendMessageW(u.category, CB_RESETCONTENT, 0, 0);
        for (i, t) in types.iter().enumerate() {
            SendMessageW(u.category, CB_ADDSTRING, 0, wide(t.label()).as_ptr() as _);
            if *t == kind {
                SendMessageW(u.category, CB_SETCURSEL, i, 0);
            }
        }
        let sort = kind == Kind::Joined;
        for h in [u.order_label, u.order] {
            ShowWindow(h, if sort { SW_SHOW } else { SW_HIDE });
        }
        SendMessageW(u.order, CB_SETCURSEL, self.search.order, 0);
        let x = if sort {
            478
        } else if dir {
            284
        } else {
            16
        };
        MoveWindow(u.prompt, x, 10, 260, 22, 1);
        MoveWindow(u.query, x, 35, if sort { 206 } else { 260 }, 30, 1);
        SetWindowTextW(
            u.prompt,
            wide(if kind == Kind::Friends {
                tr!(dir_filter)
            } else if dir {
                tr!(dir_find)
            } else {
                tr!(search)
            })
            .as_ptr(),
        );
        SetWindowTextW(u.search, wide(if dir { kind.label() } else { "" }).as_ptr());
    }
    pub unsafe fn open_directory(&mut self, groups: bool) {
        self.next_index = None;
        if IsWindowVisible(self.ui.search) != 0 {
            if self
                .search
                .previous
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Friends)
            {
                self.search_back();
                return;
            }
            self.save_search();
        } else {
            self.search.from_menu = true;
            self.ui.show_search(false);
        }
        SetWindowTextW(self.ui.query, wide("").as_ptr());
        self.start_search(Request::New(if groups {
            Kind::Joined
        } else {
            Kind::Friends
        }));
        SetFocus(self.ui.category);
    }
    unsafe fn pause_search(&mut self) {
        self.search.position = self.search_index();
        self.search.query = self.query_text();
        self.search.pending = None;
        self.search.pager.cancel();
        if let Some(w) = &self.search.web {
            let _ = w.controller.SetIsVisible(false);
        }
        self.search.return_to_results = true;
    }
    unsafe fn save_search(&mut self) {
        self.pause_search();
        let prev = std::mem::take(&mut self.search);
        self.search.previous = Some(Box::new(prev));
        self.ui.results.name(self.search.kind.label());
        SetWindowTextW(
            self.ui.result_label,
            wide(self.search.kind.label()).as_ptr(),
        );
        self.ui.results.clear();
    }
    pub(super) unsafe fn refresh_relations(&mut self) {
        if !matches!(
            self.search.kind,
            Kind::Received | Kind::Suggested | Kind::Sent
        ) {
            return;
        }
        let pos = self.search_index();
        self.start_search(Request::New(self.search.kind));
        self.search.position = pos;
    }
    pub unsafe fn search_back(&mut self) {
        if let Some(prev) = self.search.previous.take() {
            self.search = *prev;
            self.resume_search();
            if self.search.people.is_empty() {
                SetFocus(self.search_focus());
            }
        } else {
            let menu = self.search.from_menu;
            self.clear_search();
            if menu {
                SetFocus(self.ui.menu);
            }
        }
    }
    pub unsafe fn result_message(&mut self) {
        if matches!(self.search.kind, Kind::People | Kind::Friends) {
            if let Some(person) = self.selected_person() {
                self.message_contact(person);
            } else {
                self.ui.search_message(tr!(no_results));
            }
        }
    }
    pub unsafe fn result_info(&mut self, web: bool) {
        if let Some(entry) = self.selected_person() {
            self.show_info(entry, web);
        } else {
            self.ui.search_message(tr!(dir_empty));
        }
    }
    pub unsafe fn open_search(&mut self) {
        if !self.search.kind.directory().is_empty() {
            if self.search.previous.is_some() {
                self.search_back();
                return;
            }
            self.save_search();
            SetWindowTextW(self.ui.query, wide("").as_ptr());
        }
        self.search_layout();
        self.next_index = None;
        self.search.return_to_results = false;
        SetWindowTextW(self.ui.search_status, wide("").as_ptr());
        self.ui.show_search(false);
    }
    pub unsafe fn clear_search(&mut self) {
        if IsWindowVisible(self.ui.search) != 0 {
            self.ui.hide_search();
        }
        self.search = Search::default();
        self.search_layout();
        self.ui.results.name(tr!(people_results));
        SetWindowTextW(self.ui.result_label, wide(tr!(people_results)).as_ptr());
        SetWindowTextW(self.ui.query, wide("").as_ptr());
        SetWindowTextW(self.ui.search_status, wide("").as_ptr());
        self.ui.results.clear();
    }
    unsafe fn search_index(&self) -> usize {
        self.ui.results.index()
    }
    pub unsafe fn selected_person(&self) -> Option<Favorite> {
        self.search
            .people
            .get(self.search_index())
            .map(|row| row.person.clone())
    }
    pub unsafe fn suspend_search(&mut self) {
        if IsWindowVisible(self.ui.search) == 0 {
            return;
        }
        self.pause_search();
        self.ui.hide_search();
        self.ui.results.clear();
        SetWindowTextW(self.ui.query, wide("").as_ptr());
    }
    pub unsafe fn resume_search(&mut self) {
        if self.search.return_to_results {
            self.search.return_to_results = false;
            if let Some(web) = &self.search.web {
                let _ = web.controller.SetIsVisible(true);
            }
            self.search_layout();
            let label = self.search.kind.label();
            self.ui.results.name(label);
            SetWindowTextW(self.ui.result_label, wide(label).as_ptr());
            SetWindowTextW(self.ui.query, wide(&self.search.query).as_ptr());
            SetWindowTextW(self.ui.search_status, wide("").as_ptr());
            self.ui.results.clear();
            for row in &self.search.people {
                self.ui.results.push(&row.label());
            }
            self.ui.results.select(self.search.position);
            self.ui.show_search(!self.search.people.is_empty());
        }
    }
    unsafe fn query_text(&self) -> String {
        let mut buf = [0u16; 161];
        let len = GetWindowTextW(self.ui.query, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..len as usize])
            .trim()
            .to_string()
    }
    pub unsafe fn submit_search(&mut self, button: windows_sys::Win32::Foundation::HWND) {
        if button == self.ui.friends {
            return self.open_directory(false);
        }
        let kind = if button == self.ui.pages {
            Kind::Pages
        } else if button == self.ui.groups {
            Kind::Groups
        } else {
            Kind::People
        };
        self.start_search(Request::New(kind));
    }
    unsafe fn start_search(&mut self, request: Request) {
        let kind = match request {
            Request::New(kind) | Request::Fallback(kind) => kind,
            Request::More => self.search.kind,
        };
        let more = matches!(request, Request::More);
        let continuing = matches!(request, Request::Fallback(_));
        let friends = kind == Kind::Friends;
        if more {
            if self.search.pending.is_some() {
                self.search.pager.cancel();
                return;
            }
        } else {
            let query = self.query_text();
            if kind.location().is_none() && query.is_empty() {
                SetFocus(self.ui.query);
                self.ui.search_message(tr!(enter_a_search_term));
                return;
            }
            // A new controller isolates navigation and stale responses from the timeline.
            self.search = Search {
                kind,
                previous: self.search.previous.take(),
                from_menu: self.search.from_menu,
                order: if kind == Kind::Joined {
                    self.search.order
                } else {
                    0
                },
                ..Default::default()
            };
            self.search_layout();
            self.search.automatic = continuing || kind == Kind::People;
            self.ui.results.name(kind.label());
            SetWindowTextW(self.ui.result_label, wide(kind.label()).as_ptr());
            self.ui.results.clear();
            let Ok(web) = Web::facebook(self.ui.browser, &self.settings) else {
                self.ui.search_message(tr!(cannot_open_search));
                return;
            };
            let url = if let Some(path) = kind.location() {
                format!("https://www.facebook.com/{path}/")
            } else {
                let mut url = format!("https://www.facebook.com/search/{}/?q=", kind.path());
                for byte in query.bytes() {
                    use std::fmt::Write;
                    let _ = write!(url, "%{byte:02X}");
                }
                url
            };
            if web
                .view
                .Navigate(&windows::core::HSTRING::from(url))
                .is_err()
            {
                self.ui.search_message(tr!(cannot_open_facebook_search));
                return;
            }
            self.search.web = Some(web);
            self.search.query = query;
        }
        self.search.pending = Some(Pending {
            started: Instant::now(),
            scroll: more,
            is_more: more,
            announced: false,
            generation: more.then(|| self.search.pager.generation()),
            response: None,
        });
        trace!("{} 시작 추가={more}", kind.label());
        if !more {
            if !continuing {
                self.play("loading.wav");
            }
            self.ui.feedback(
                self.ui.search_status,
                if friends {
                    tr!(loading_friends)
                } else {
                    match kind {
                        _ if kind.location().is_some() => tr!(dir_loading),
                        Kind::Pages => tr!(searching_pages),
                        Kind::Groups => tr!(searching_groups),
                        _ => tr!(searching_people),
                    }
                },
            );
        }
    }
    unsafe fn finish_search(&mut self, msg: &str) {
        self.end_search(msg, true);
    }
    unsafe fn end_search(&mut self, msg: &str, important: bool) {
        if let Some(p) = &self.search.pending {
            trace!(
                "목록 응답 종류={} 추가={} 경과ms={} 안내={}",
                self.search.kind.path(),
                p.is_more,
                p.started.elapsed().as_millis(),
                important
            );
        }
        self.search.pending = None;
        self.play("loaded.wav");
        trace!(
            "{} 종료 결과수={}",
            self.search.kind.label(),
            self.search.people.len()
        );
        if important {
            self.ui.search_message(msg);
        } else {
            self.ui.feedback(self.ui.search_status, msg);
        }
    }
    pub unsafe fn poll_search(&mut self) {
        let kind = self.search.kind;
        let friends = kind == Kind::Friends;
        if kind.location().is_none()
            && self.search.pending.is_some()
            && self.search.people.is_empty()
            && self.query_text() != self.search.query
        {
            self.finish_search(tr!(search_changed_press_enter_to_search_again));
            return;
        }
        let Some(pending) = &mut self.search.pending else {
            return;
        };
        let is_more = pending.is_more;
        let was_announced = pending.announced;
        let old = self.search.people.len();
        if is_more {
            if pending.generation != Some(self.search.pager.generation()) {
                self.search.pending = None;
                return;
            }
            if let crate::pager::PollOutcome::TimedOut { announced_loading } =
                self.search.pager.poll_timeout()
            {
                self.search.pending = None;
                if announced_loading || was_announced {
                    self.play("loaded.wav");
                }
                self.ui.search_message(if friends {
                    tr!(no_more_friends_found)
                } else {
                    tr!(no_more_results)
                });
                return;
            }
        } else if pending.started.elapsed() > Duration::from_secs(if old == 0 { 20 } else { 8 }) {
            trace!("목록 시간초과 종류={} 추가={}", kind.path(), is_more);
            self.finish_search(if friends {
                if old == 0 {
                    tr!(friends_unavailable_check_login_and_retry)
                } else {
                    tr!(no_more_friends_found)
                }
            } else if old == 0 {
                tr!(results_unavailable_check_login_and_retry)
            } else {
                tr!(no_more_results)
            });
            return;
        }
        let Some(web) = &self.search.web else {
            return;
        };
        let Some(rx) = &pending.response else {
            pending.response = web
                .people(
                    if kind.location().is_some() {
                        None
                    } else {
                        Some(&self.search.query)
                    },
                    kind.path(),
                    self.search.order,
                    &self.search.query,
                    pending.scroll,
                )
                .ok();
            pending.scroll = false;
            return;
        };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => None,
        };
        pending.response = None;
        let Some(result) = result else {
            return;
        };
        if matches!(result.state.as_str(), "login" | "empty" | "sort-error") {
            trace!(
                "목록 진단 종류={} 로그인필요={} 빈목록={} 정렬실패={}",
                kind.path(),
                result.state == "login",
                result.state == "empty",
                result.state == "sort-error"
            );
        }
        match result.state.as_str() {
            "sort-error" => return self.finish_search(tr!(dir_sort_error)),
            "login" if is_more => {
                self.search.pending = None;
                if self.search.pager.cancel() || was_announced {
                    self.play("loaded.wav");
                }
                self.ui
                    .search_message(tr!(login_required_close_search_and_press_f5));
                return;
            }
            "login" => return self.finish_search(tr!(login_required_close_search_and_press_f5)),
            "empty" if self.search.automatic && old == 0 && kind != Kind::Groups => {
                let next = if kind == Kind::People {
                    Kind::Pages
                } else {
                    Kind::Groups
                };
                return self.start_search(Request::Fallback(next));
            }
            "empty" if is_more => {
                self.search.pending = None;
                if self.search.pager.fail_exhausted() || was_announced {
                    self.play("loaded.wav");
                }
                self.ui.search_message(if friends {
                    tr!(no_more_friends_found)
                } else {
                    tr!(no_more_results)
                });
                return;
            }
            "empty" => {
                return self.finish_search(if friends {
                    tr!(no_friends_to_display)
                } else if kind.location().is_some() {
                    tr!(dir_empty)
                } else {
                    tr!(no_results)
                })
            }
            "ok" => {}
            _ => return,
        }
        for row in result.people {
            if row.person.is_home()
                || !row.person.valid()
                || self
                    .search
                    .people
                    .iter()
                    .any(|p| p.person.url.eq_ignore_ascii_case(&row.person.url))
            {
                continue;
            }
            if self.ui.results.push(&row.label()) {
                self.search.people.push(row);
            }
        }
        let total = self.search.people.len();
        if total == old {
            if is_more {
                match self.search.pager.note_probe(result.probe) {
                    crate::pager::ProbeEffect::AnnounceLoading => {
                        if let Some(p) = &mut self.search.pending {
                            p.announced = true;
                        }
                        self.play("loading.wav");
                        self.ui.feedback(
                            self.ui.search_status,
                            if friends {
                                tr!(loading_more_friends)
                            } else {
                                tr!(loading_more_results)
                            },
                        );
                    }
                    crate::pager::ProbeEffect::Exhausted => {
                        self.search.pending = None;
                        self.ui.search_message(if friends {
                            tr!(no_more_friends_found)
                        } else {
                            tr!(no_more_results)
                        });
                    }
                    crate::pager::ProbeEffect::Continue => {}
                }
            }
            return;
        }
        let advance_to = if is_more {
            let loaded = self.search.pager.on_items(
                total,
                self.search_index(),
                GetFocus() == self.ui.results.hwnd,
            );
            loaded.advance_to
        } else {
            self.search.pager.reset();
            let pos = self
                .search
                .keep
                .take()
                .and_then(|url| self.search.people.iter().position(|p| p.person.url == url))
                .unwrap_or(self.search.position.min(total.saturating_sub(1)));
            (GetFocus() != self.ui.search_close).then_some(pos)
        };
        let unit = if !matches!(
            kind,
            Kind::Joined | Kind::Managed | Kind::Groups | Kind::Pages
        ) {
            tr!(people)
        } else {
            tr!(items)
        };
        self.end_search(
            &tr!(enter_timeline_w_add_e_favorites, kind.label(), total, unit),
            false,
        );
        if let Some(target) = advance_to {
            if is_more {
                self.ui.results.select_and_notify(target);
            } else {
                self.ui.results.select(target);
                SetFocus(self.ui.results.hwnd);
            }
        }
    }
    pub unsafe fn search_key(&mut self, k: u16, repeat: bool) -> bool {
        let focus = GetFocus();
        let list = focus == self.ui.results.hwnd;
        let plain = [VK_CONTROL, VK_MENU, VK_SHIFT]
            .iter()
            .all(|&key| GetKeyState(key as i32) >= 0);
        if repeat && (k == VK_RETURN || (list && matches!(k, VK_W | VK_E | VK_Q))) {
            return true;
        }
        match k {
            VK_ESCAPE
                if [self.ui.category, self.ui.order].contains(&focus)
                    && SendMessageW(focus, CB_GETDROPPEDSTATE, 0, 0) != 0 =>
            {
                return false
            }
            VK_ESCAPE | VK_BACK if k == VK_ESCAPE || (plain && focus != self.ui.query) => {
                self.search_back();
                self.play_back();
            }
            VK_TAB | VK_RETURN
                if focus == self.ui.category && GetKeyState(VK_SHIFT as i32) >= 0 =>
            {
                SendMessageW(focus, CB_SHOWDROPDOWN, 0, 0);
                let i = SendMessageW(focus, CB_GETCURSEL, 0, 0) as usize;
                if let Some(&next) = self.search.kind.directory().get(i) {
                    if next != self.search.kind {
                        SetWindowTextW(self.ui.query, wide("").as_ptr());
                        self.start_search(Request::New(next));
                    } else if k == VK_TAB {
                        crate::ui::tab(self.ui.search, focus);
                    } else {
                        SetFocus(self.ui.results.hwnd);
                    }
                }
            }
            VK_TAB | VK_RETURN if focus == self.ui.order && GetKeyState(VK_SHIFT as i32) >= 0 => {
                SendMessageW(focus, CB_SHOWDROPDOWN, 0, 0);
                let i = SendMessageW(focus, CB_GETCURSEL, 0, 0) as usize;
                if i != self.search.order && i < 5 {
                    self.search.order = i;
                    self.start_search(Request::New(Kind::Joined));
                } else if k == VK_TAB {
                    SetFocus(self.ui.query);
                } else {
                    SetFocus(self.ui.results.hwnd);
                }
            }
            VK_F4 if GetKeyState(VK_MENU as i32) >= 0 => {
                let status = crate::discussion::text(self.ui.search_status);
                crate::ui::alert(
                    self.ui.search,
                    &format!(
                        "{} ({})\r\n{}",
                        self.search.kind.label(),
                        self.search.people.len(),
                        status
                    ),
                );
                crate::ui::restore_focus(focus, self.search_focus());
            }
            VK_F5 if plain => {
                let keep = self.selected_person().map(|p| p.url);
                self.start_search(Request::New(self.search.kind));
                self.search.keep = keep;
            }
            VK_F6 if plain => self.result_info(true),
            VK_RETURN if focus == self.ui.info_button || focus == self.ui.result_web => {
                self.result_info(focus == self.ui.result_web)
            }
            VK_RETURN if focus == self.ui.query && self.search.kind == Kind::Friends => {
                self.start_search(Request::New(Kind::Friends))
            }
            VK_RETURN if focus == self.ui.query && self.search.kind.location().is_some() => {
                let q = self.query_text().to_lowercase();
                if let Some(i) = self
                    .search
                    .people
                    .iter()
                    .position(|row| row.person.name.to_lowercase().contains(&q))
                {
                    self.ui.results.select(i);
                    SetFocus(self.ui.results.hwnd);
                } else {
                    self.ui.search_message(tr!(no_results));
                }
            }
            VK_TAB => {
                if [self.ui.category, self.ui.order].contains(&focus) {
                    SendMessageW(self.ui.order, CB_SETCURSEL, self.search.order, 0);
                    if let Some(i) = self
                        .search
                        .kind
                        .directory()
                        .iter()
                        .position(|&v| v == self.search.kind)
                    {
                        SendMessageW(self.ui.category, CB_SETCURSEL, i, 0);
                    }
                }
                crate::ui::tab(self.ui.search, focus);
            }
            VK_RETURN if focus == self.ui.result_message => self.result_message(),
            VK_RETURN if focus == self.ui.search_close => self.search_back(),
            VK_RETURN if !list => self.submit_search(focus),
            VK_RETURN if list => {
                if let Some(entry) = self.selected_person() {
                    self.suspend_search();
                    self.visit_author(entry);
                }
            }
            VK_DOWN if list => {
                match self.search.pager.on_down(
                    self.search_index(),
                    self.search.people.len(),
                    repeat,
                    !plain,
                ) {
                    crate::pager::Trigger::Start => self.start_search(Request::More),
                    crate::pager::Trigger::Busy | crate::pager::Trigger::Exhausted => {}
                    crate::pager::Trigger::Ignore => return false,
                }
            }
            VK_M if list && plain && matches!(self.search.kind, Kind::People | Kind::Friends) => {
                if !repeat {
                    self.result_message();
                }
            }
            VK_W if list && plain => self.favorite_action(true),
            VK_E if list && plain => self.favorite_action(false),
            VK_Q if list && plain => self.open_search(),
            VK_A if focus == self.ui.query && GetKeyState(VK_CONTROL as i32) < 0 => {
                SendMessageW(focus, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
            }
            _ => return false,
        }
        true
    }
}
