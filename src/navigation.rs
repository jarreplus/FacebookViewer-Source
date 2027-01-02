use super::*;

impl App {
    pub(super) fn author_url(&self) -> &str {
        self.author.as_ref().map_or("", |a| a.url.as_str())
    }
    pub(super) unsafe fn favorite_action(&mut self, add: bool) {
        let owner = if IsWindowVisible(self.ui.search) != 0 {
            self.ui.search
        } else {
            self.ui.main
        };
        let mut favorites = match Favorites::load(&self.settings, self.profile.as_ref()) {
            Ok(f) => f,
            Err(e) => {
                trace!("즐겨찾기 읽기 실패 오류={:?}", e.kind());
                alert(owner, &tr!(cannot_open_favorites, e));
                return;
            }
        };
        if !add {
            trace!("즐겨찾기 목록 열기 개수={}", favorites.entries.len());
            self.next_index = None;
            self.ui.show_favorites(&favorites.entries, 0);
            self.favorites = Some(favorites);
            return;
        }
        let entry = if GetFocus() == self.ui.results.hwnd {
            let Some(person) = self.selected_person() else {
                return;
            };
            person
        } else if GetFocus() == self.ui.menu {
            Favorite::home()
        } else {
            let Some(post) = self.posts.get(self.ui.selected()) else {
                self.ui.announce(tr!(select_a_post_first), true);
                return;
            };
            Favorite::from_post(post)
        };
        if !entry.valid() {
            alert(owner, tr!(author_profile_unavailable));
            return;
        }
        match favorites.add(entry) {
            Ok(true) => {
                trace!("즐겨찾기 등록 완료");
                self.sounds.play("favorite.wav");
                self.ui
                    .announce(tr!(added_to_favorites), self.ui.voice_enabled);
            }
            Ok(false) => {
                trace!("즐겨찾기 중복 등록 생략");
                self.ui
                    .announce(tr!(already_saved_as_a_favorite), self.ui.voice_enabled);
            }
            Err(e) => {
                trace!("즐겨찾기 저장 실패 오류={:?}", e.kind());
                alert(owner, &tr!(cannot_save_favorites, e));
            }
        }
    }
    pub(super) unsafe fn favorite_key(&mut self, key: u16) -> bool {
        let Some(favorites) = self.favorites.as_mut() else {
            return false;
        };
        let list = self.ui.favorite_list.hwnd;
        let close = self.ui.favorite_close;
        let index = self.ui.favorite_index();
        match key {
            VK_TAB => {
                SetFocus(if GetFocus() == list { close } else { list });
            }
            VK_ESCAPE | VK_RETURN if key == VK_ESCAPE || GetFocus() == close => {
                self.favorites = None;
                self.ui.close_favorites();
                trace!("즐겨찾기 목록 닫기");
            }
            VK_RETURN if GetFocus() == list => {
                if let Some(entry) = favorites.entries.get(index).cloned() {
                    self.favorites = None;
                    self.ui.close_favorites();
                    trace!("즐겨찾기 타임라인 열기");
                    if entry.is_home() {
                        self.clear_search();
                        if self.ui.detail {
                            self.ui.content(None);
                        }
                        while let Some(a) = &mut self.author {
                            a.results = Default::default();
                            self.close_author();
                        }
                        SendMessageW(self.ui.menu, LB_SETCURSEL, 0, 0);
                        self.choose_menu(0);
                        SetFocus(self.ui.list);
                    } else {
                        self.suspend_search();
                        self.visit_author(entry);
                    }
                }
            }
            VK_DELETE if GetFocus() == list => {
                let Some(entry) = favorites.entries.get(index) else {
                    return true;
                };
                if MessageBoxW(
                    self.ui.favorites,
                    wide(&tr!(
                        remove_from_favorites,
                        if entry.is_home() {
                            tr!(home_timeline)
                        } else {
                            entry.name.as_str()
                        }
                    ))
                    .as_ptr(),
                    wide(tr!(remove_favorite)).as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
                {
                    match favorites.remove(index) {
                        Ok(()) => {
                            trace!("즐겨찾기 삭제 완료 남은개수={}", favorites.entries.len());
                            self.ui.show_favorites(&favorites.entries, index);
                        }
                        Err(e) => {
                            trace!("즐겨찾기 삭제 실패 오류={:?}", e.kind());
                            alert(self.ui.favorites, &tr!(cannot_remove_favorite, e));
                        }
                    }
                } else {
                    trace!("즐겨찾기 삭제 취소");
                }
                SetFocus(list);
            }
            _ => return false,
        }
        true
    }
    pub(super) unsafe fn open_memories(&mut self) {
        if self.author_url() == MEMORIES {
            self.begin_timeline(false, Some(tr!(memories)));
        } else {
            self.visit_author(Favorite {
                name: tr!(memories).into(),
                url: MEMORIES.into(),
            });
        }
    }
    pub(super) unsafe fn open_author(&mut self) {
        let Some(post) = self.posts.get(self.ui.selected()) else {
            return;
        };
        if !post.author_url.starts_with("https://www.facebook.com/") {
            alert(self.ui.main, tr!(author_profile_unavailable));
            return;
        }
        self.visit_author(Favorite::from_post(post));
    }
    pub(super) unsafe fn visit_author(&mut self, Favorite { url, name }: Favorite) {
        if self.ui.detail {
            self.ui.content(None);
        }
        if self.author_url() == url {
            SetFocus(self.ui.list);
            self.ui.say(tr!(already_on_this_timeline));
            self.resume_search();
            return;
        }
        let nested = url == MEMORIES
            || self.author_url() == MEMORIES
            || self.search.suspended()
            || self.author_url().contains("/groups/");
        if let Some(author) = self.author.as_mut().filter(|_| !nested) {
            author.filter = Default::default();
            author.url = url;
            author.name.clone_from(&name);
            self.posts.clear();
        } else {
            let Ok(web) = Web::facebook(self.ui.browser, &self.settings) else {
                alert(self.ui.main, tr!(cannot_open_author_timeline));
                self.resume_search();
                return;
            };
            // Keep the home page and the two most recent parent timelines.
            // Drop the oldest intermediate WebView rather than blocking a new search.
            if let Some(parent) = self.author.as_mut().and_then(|a| a.previous.as_mut()) {
                if let Some(oldest) = parent.previous.take() {
                    parent.previous_web = oldest.previous_web;
                    parent.posts = oldest.posts;
                    parent.position = oldest.position;
                    parent.top = oldest.top;
                    parent.left_feed = oldest.left_feed;
                }
            }
            let _ = self.web.controller.SetIsVisible(false);
            self.author = Some(AuthorTimeline {
                previous: self.author.take().map(Box::new),
                results: std::mem::take(&mut self.search),
                name: name.clone(),
                filter: Default::default(),
                url,
                previous_web: std::mem::replace(&mut self.web, web),
                posts: std::mem::take(&mut self.posts),
                position: self.ui.selected(),
                top: self.ui.timeline_top(),
                left_feed: self.left_feed,
            });
        }
        trace!("작성자 타임라인 열기");
        self.ui.relabel(&[], 0, self.preview);
        let memories = self.author_url() == MEMORIES;
        self.ui.author_section(&name, memories);
        SetFocus(self.ui.list);
        self.begin_timeline(false, memories.then_some(tr!(memories)));
    }
    pub(super) unsafe fn close_author(&mut self) {
        let Some(author) = self.author.take() else {
            return;
        };
        self.stop_loading();
        self.cancel_requests();
        self.paused = None;
        self.web = author.previous_web;
        let _ = self.web.controller.SetIsVisible(true);
        self.left_feed = author.left_feed;
        self.posts = author.posts;
        self.author = author.previous.map(|a| *a);
        self.search = author.results;
        if self.author.is_none() && self.notices.saved.is_some() {
            self.render_notices(author.position);
            self.ui.restore_top(author.top);
            SetFocus(self.ui.list);
            self.resume_search();
            return;
        }
        if let Some(a) = &self.author {
            self.ui.author_section(&a.name, a.url == MEMORIES);
        } else {
            self.ui.section(self.mine);
        }
        self.ui.fill(&self.posts, author.position, self.preview);
        self.ui.restore_top(author.top);
        SetFocus(self.ui.list);
        self.expand_selection();
        self.ui.say(tr!(back_to_previous_post));
        self.resume_search();
        trace!(
            "작성자 타임라인 닫기 복귀 대상={} 순번={}",
            self.section(),
            author.position + 1
        );
    }
    pub(super) unsafe fn discard_author(&mut self) {
        self.clear_search();
        self.mine_filter = Default::default();
        if self.author.take().is_some() {
            self.mine = false;
            self.ui.section(false);
            SendMessageW(self.ui.menu, LB_SETCURSEL, 0, 0);
        }
    }
}
