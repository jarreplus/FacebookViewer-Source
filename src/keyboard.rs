use super::*;
impl App {
    pub(super) unsafe fn close_reading(&mut self) {
        if self.ui.helping {
            trace!("도움말 닫기");
            self.ui.show_help(false);
        } else if self.ui.detail {
            trace!("전문 닫기");
            self.ui.content(None);
        } else if self.author.is_some() {
            self.close_author();
        }
    }
    pub(super) unsafe fn key(&mut self, k: u16) -> bool {
        let focus = GetFocus();
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let plain = !ctrl && GetKeyState(VK_MENU as i32) >= 0 && GetKeyState(VK_SHIFT as i32) >= 0;
        let post_key = plain && (focus == self.ui.list || self.ui.detail);
        if focus == self.ui.list && matches!(k, VK_TAB | VK_RETURN | VK_F1 | VK_F3 | VK_F6) {
            self.next_index = None;
        }
        if k == VK_M
            && ctrl
            && GetKeyState(VK_MENU as i32) >= 0
            && GetKeyState(VK_SHIFT as i32) >= 0
            && focus == self.ui.list
            && !self.ui.detail
            && !self.ui.helping
        {
            self.open_messenger();
            return true;
        }
        if focus == self.ui.menu && matches!(k, VK_TAB | VK_RETURN) {
            let index = SendMessageW(focus, LB_GETCURSEL, 0, 0);
            if index == 5 {
                self.open_messenger();
                return true;
            }
            if matches!(index, 3 | 4) {
                self.open_directory(index == 4);
                return true;
            }
        }
        let reading = self.ui.detail || self.ui.helping;
        let reader = self.ui.reading_control();
        match k {
            VK_F1 => {
                trace!("도움말 열기");
                self.ui.show_help(true)
            }
            VK_TAB if reading => {
                let mut order = vec![reader];
                if !self.ui.helping {
                    order.push(self.ui.author);
                    order.extend(
                        self.ui
                            .post_actions
                            .into_iter()
                            .filter(|&b| IsWindowVisible(b) != 0),
                    );
                }
                order.push(self.ui.close);
                let i = order.iter().position(|&h| h == focus).unwrap_or(0);
                let step = if GetKeyState(VK_SHIFT as i32) < 0 {
                    order.len() - 1
                } else {
                    1
                };
                SetFocus(order[(i + step) % order.len()]);
            }
            VK_RETURN
                if focus == self.ui.close
                    || focus == self.ui.author
                    || self.ui.post_actions.contains(&focus) =>
            {
                SendMessageW(focus, BM_CLICK, 0, 0);
            }
            VK_ESCAPE if reading || self.author.is_some() => {
                self.close_reading();
                self.play_back();
            }
            VK_A if ctrl && reading && focus == reader => {
                SendMessageW(focus, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
            }
            VK_C | VK_INSERT if ctrl && reading && focus == reader => {
                use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
                let mut first = 0u32;
                let mut last = 0u32;
                SendMessageW(
                    focus,
                    windows_sys::Win32::UI::Controls::EM_GETSEL,
                    (&mut first as *mut u32) as usize,
                    (&mut last as *mut u32) as isize,
                );
                let message = if first == last {
                    tr!(select_text_to_copy)
                } else {
                    let seq = GetClipboardSequenceNumber();
                    SendMessageW(focus, WM_COPY, 0, 0);
                    if GetClipboardSequenceNumber() == seq {
                        tr!(copy_failed)
                    } else if first == 0 && last == GetWindowTextLengthW(focus) as u32 {
                        tr!(copied_all)
                    } else {
                        tr!(selection_copied)
                    }
                };
                trace!("복사 결과={message}");
                self.ui.copy_feedback(message);
            }
            _ if self.ui.helping => return false,
            _ if self.ui.notifications
                && !reading
                && (focus == self.ui.list || focus == self.ui.menu)
                && !matches!(k, VK_TAB | VK_F3 | VK_Q | VK_E) =>
            {
                return self.notice_key(k, plain)
            }
            VK_W if post_key
                || (plain
                    && focus == self.ui.menu
                    && SendMessageW(focus, LB_GETCURSEL, 0, 0) == 0) =>
            {
                self.favorite_action(true)
            }
            VK_E if plain => self.favorite_action(false),
            VK_Q if plain => self.open_search(),
            VK_P | VK_F7 if post_key => self.open_author(),
            VK_R if !ctrl
                && GetKeyState(VK_MENU as i32) >= 0
                && GetKeyState(VK_SHIFT as i32) < 0
                && (focus == self.ui.list || self.ui.detail) =>
            {
                self.start_discussion(discussion::SHOW_REACTORS)
            }
            VK_N if ctrl
                && GetKeyState(VK_MENU as i32) >= 0
                && GetKeyState(VK_SHIFT as i32) >= 0
                && !reading
                && focus == self.ui.list =>
            {
                self.start_compose()
            }
            VK_DELETE
                if post_key
                    && !self.ui.helping
                    && (focus == self.ui.list
                        || focus == self.ui.edit
                        || focus == self.ui.post_actions[4]) =>
            {
                self.start_removal()
            }
            VK_R | VK_C | VK_N if post_key => self.start_discussion(k),
            VK_L if post_key => self.show_links(false),
            VK_OEM_PERIOD | VK_DECIMAL if plain && focus == self.ui.list => self.show_links(true),
            VK_F4 if GetKeyState(VK_MENU as i32) >= 0 => {
                trace!("상태 확인");
                alert(self.ui.main, &self.ui.message)
            }
            VK_F6 if self.ui.notifications => self.open_notice_web(false),
            VK_F6 => self.show_browser(web_title()),
            VK_O if post_key => {
                if let Some(post) = self.posts.get(self.ui.selected()).cloned() {
                    self.stop_loading();
                    let opened = if post.url.starts_with("https://www.facebook.com/") {
                        self.left_feed = true;
                        let result = self
                            .web
                            .view
                            .Navigate(&windows::core::HSTRING::from(&post.url));
                        trace!("원문 열기 요청 성공={}", result.is_ok());
                        result.is_ok()
                    } else {
                        trace!("원문 주소 없음");
                        self.ui.error(tr!(no_permalink_opening_current_page));
                        false
                    };
                    self.show_browser(if opened {
                        tr!(facebook_post_alt_f4_to_return)
                    } else {
                        web_title()
                    });
                }
            }
            VK_BACK if plain && (self.ui.detail || self.author.is_some()) => {
                self.close_reading();
                self.play_back();
            }
            _ if self.ui.detail => return false,
            VK_OEM_2 | VK_DIVIDE if plain => self.open_filter(),
            VK_BACK if plain && focus == self.ui.list => {
                // Home is the root. Keep its selection and focus unchanged.
                if self.mine {
                    SendMessageW(self.ui.menu, LB_SETCURSEL, 0, 0);
                    self.play_back();
                    self.choose_menu(0);
                    SetFocus(self.ui.list);
                }
            }
            VK_TAB if self.author.is_some() => {
                SetFocus(if focus == self.ui.list {
                    self.ui.close
                } else {
                    self.ui.list
                });
            }
            VK_TAB => {
                SetFocus(if focus == self.ui.menu {
                    self.ui.list
                } else {
                    self.ui.menu
                });
            }
            VK_RETURN if focus == self.ui.menu => {
                SetFocus(self.ui.list);
            }
            VK_RETURN => {
                self.use_post(self.ui.selected(), Action::Read);
            }
            VK_F2 => {
                let saved = settings::update(&self.settings, |s| s.preview = !self.preview).is_ok();
                if saved {
                    self.preview = !self.preview;
                    if !self.preview && self.busy {
                        self.response = None;
                    }
                }
                SendMessageW(self.ui.full, BM_SETCHECK, (!self.preview) as usize, 0);
                if !self.ui.notifications {
                    self.ui
                        .relabel(&self.posts, self.ui.selected(), self.preview);
                }
                trace!("미리보기 설정={} 저장성공={saved}", self.preview);
                let mode = if self.preview {
                    tr!(preview_up_to_90_characters)
                } else {
                    tr!(full_text)
                };
                let message = if saved {
                    mode.to_owned()
                } else {
                    tr!(cannot_save_settings, mode)
                };
                self.ui.announce(&message, focus != self.ui.full);
                if !self.ui.notifications {
                    self.expand_selection();
                }
            }
            VK_F3 => self.preferences(true),
            VK_A | VK_S | VK_D if focus == self.ui.list && plain => match k {
                VK_D => self.ui.open_scrap_folder(self.profile.as_ref()),
                VK_S => self.use_post(self.ui.selected(), Action::Separate),
                _ => self.use_post(self.ui.selected(), Action::Append),
            },
            VK_F5 => {
                trace!("F5 새로 고침");
                // A fresh page may contain a post restored from the trash.
                self.removed.clear();
                self.begin(false)
            }
            _ => return false,
        }
        true
    }
}
