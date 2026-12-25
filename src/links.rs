use crate::timeline::ContentList;
use crate::{scrap, ui::*, Action, App, Link, Web, LOAD_TIMEOUT};
use std::{
    ptr::null,
    sync::mpsc::{Receiver, TryRecvError},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::EM_SETSEL, Input::KeyboardAndMouse::*, Shell::ShellExecuteW,
        WindowsAndMessaging::*,
    },
};

#[derive(serde::Deserialize)]
pub struct Article {
    source: String,
    title: String,
    body: String,
}

struct Fetch {
    web: Web,
    start: Instant,
    navigation: Receiver<bool>,
    text: Option<Receiver<Option<Article>>>,
    action: Action,
}

impl Fetch {
    fn poll(&mut self) -> Result<Option<Article>, ()> {
        if self.start.elapsed() >= LOAD_TIMEOUT {
            return Err(());
        }
        if let Some(rx) = &self.text {
            return match rx.try_recv() {
                Ok(Some(article)) => Ok(Some(article)),
                Err(TryRecvError::Empty) => Ok(None),
                _ => Err(()),
            };
        }
        match self.navigation.try_recv() {
            Ok(true) => self.text = Some(unsafe { self.web.article() }.map_err(|_| ())?),
            Err(TryRecvError::Empty) => (),
            _ => return Err(()),
        }
        Ok(None)
    }
}

pub struct Session {
    previous: HWND,
    quick: bool,
    items: Vec<Link>,
    fetch: Option<Fetch>,
    reading: Option<Article>,
}

#[derive(Clone, Copy)]
pub struct Dialog {
    pub window: HWND,
    label: HWND,
    list: ContentList,
    edit: HWND,
    status: HWND,
    buttons: [HWND; 4],
}
fn hint() -> &'static str {
    tr!(enter_open_s_save_a_append_d)
}
impl Dialog {
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let label = control(window, "Static", tr!(post_links), WS_VISIBLE);
        let flags = WS_TABSTOP | WS_VSCROLL | WS_BORDER;
        let list = ContentList::new(window, "Links", tr!(post_links), || {
            control(
                window,
                "ListBox",
                "",
                flags | WS_VISIBLE | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            )
        });
        let edit = control(
            window,
            "Edit",
            "",
            flags | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY | ES_NOHIDESEL) as u32,
        );
        let status = control(window, "Static", "", WS_VISIBLE);
        let buttons = [tr!(open), tr!(save_s), tr!(read_text_d), tr!(close)]
            .map(|name| control(window, "Button", name, WS_TABSTOP | WS_VISIBLE));
        MoveWindow(label, 12, 10, 690, 22, 1);
        for field in [list.hwnd, edit] {
            MoveWindow(field, 12, 34, 692, 314, 1);
        }
        MoveWindow(status, 12, 356, 692, 42, 1);
        for (i, b) in buttons.iter().enumerate() {
            MoveWindow(*b, 12 + 176 * i as i32, 402, 164, 30, 1);
        }
        Self {
            window,
            label,
            list,
            edit,
            status,
            buttons,
        }
    }
    unsafe fn mode(&self, reading: bool, busy: bool) {
        SetWindowTextW(
            self.label,
            wide(if reading {
                tr!(article_text)
            } else {
                tr!(post_links)
            })
            .as_ptr(),
        );
        for b in [
            self.list.hwnd,
            self.buttons[0],
            self.buttons[1],
            self.buttons[2],
        ] {
            EnableWindow(b, (!busy) as i32);
            ShowWindow(b, if reading { SW_HIDE } else { SW_SHOW });
        }
        ShowWindow(self.edit, if reading { SW_SHOW } else { SW_HIDE });
        SetFocus(if reading {
            self.edit
        } else if busy {
            self.buttons[3]
        } else {
            self.list.hwnd
        });
    }
}

impl App {
    pub unsafe fn show_links(&mut self, quick: bool) {
        let Some(post) = self.posts.get(self.ui.selected()) else {
            return;
        };
        let items: Vec<_> = post.links.iter().filter(|l| l.allowed()).cloned().collect();
        if items.is_empty() {
            return alert(self.ui.main, tr!(no_available_links_in_this_post));
        }
        self.open_links(items, self.ui.main, quick);
    }
    pub unsafe fn open_links(&mut self, items: Vec<crate::feed::Link>, owner: HWND, quick: bool) {
        trace!("링크 목록 개수={}", items.len());
        SetWindowTextW(
            self.ui.links.window,
            wide(if owner == self.ui.main {
                tr!(post_links)
            } else {
                tr!(comment_links)
            })
            .as_ptr(),
        );
        let d = self.ui.links;
        d.list.clear();
        d.list.name(if owner == self.ui.main {
            tr!(post_links)
        } else {
            tr!(comment_links)
        });
        for link in &items {
            d.list.push(&link.title);
        }
        d.list.select(0);
        self.links = Some(Session {
            previous: GetFocus(),
            quick,
            items,
            fetch: None,
            reading: None,
        });
        EnableWindow(owner, 0);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        if quick {
            self.article_action(Action::Read);
        } else {
            d.mode(false, false);
            self.ui.feedback(d.status, hint());
        }
    }
    unsafe fn leave_links(&mut self, back: bool) {
        let d = self.ui.links;
        let Some(s) = self.links.as_mut() else {
            return;
        };
        let reading = s.reading.take().is_some();
        let canceled = s.fetch.take().is_some();
        if canceled {
            trace!("링크 본문 요청 취소");
        }
        SetWindowTextW(d.edit, wide("").as_ptr());
        if (reading || canceled) && back && !s.quick {
            d.mode(false, false);
            self.ui.feedback(
                d.status,
                if canceled {
                    tr!(loading_canceled)
                } else {
                    hint()
                },
            );
            return;
        }
        let previous = s.previous;
        self.links = None;
        d.list.clear();
        let owner = if self.discussion.is_some() {
            self.ui.discussion.window
        } else {
            self.ui.main
        };
        EnableWindow(owner, 1);
        ShowWindow(d.window, SW_HIDE);
        SetForegroundWindow(owner);
        restore_focus(
            previous,
            if owner == self.ui.main {
                self.ui.reading_control()
            } else {
                owner
            },
        );
    }
    pub unsafe fn link_message(&mut self, msg: &MSG) -> bool {
        let d = self.ui.links;
        let Some(s) = self.links.as_ref() else {
            return false;
        };
        let [open, save, read, close] = d.buttons;
        let focus = GetFocus();
        let reading = s.reading.is_some();
        let busy = s.fetch.is_some();
        let button = match msg.message {
            BACK => {
                self.leave_links(false);
                return true;
            }
            OPEN => open,
            DISMISS => msg.lParam as HWND,
            RESTORE if focus == d.window => {
                d.mode(reading, busy);
                return true;
            }
            WM_KEYDOWN => {
                let key = msg.wParam as u16;
                if GetKeyState(VK_CONTROL as i32) < 0 {
                    if reading && focus == d.edit && key == VK_A {
                        SendMessageW(d.edit, EM_SETSEL, 0, -1);
                        return true;
                    }
                    return false;
                }
                if GetKeyState(VK_MENU as i32) < 0 {
                    return false;
                }
                if crate::ui::repeated(msg)
                    && matches!(key, VK_RETURN | VK_ESCAPE | VK_BACK | VK_S | VK_A | VK_D)
                {
                    return true;
                }
                match key {
                    VK_ESCAPE | VK_BACK
                        if key == VK_ESCAPE || GetKeyState(VK_SHIFT as i32) >= 0 =>
                    {
                        self.leave_links(true);
                        self.play_back();
                        return true;
                    }
                    VK_TAB => {
                        crate::ui::tab(d.window, focus);
                        return true;
                    }
                    VK_RETURN if d.buttons.contains(&focus) => focus,
                    VK_RETURN if focus == d.list.hwnd => open,
                    VK_D => read,
                    VK_S => save,
                    VK_A => {
                        if !busy {
                            self.article_action(Action::Append);
                        }
                        return true;
                    }
                    _ => return false,
                }
            }
            _ => return false,
        };
        if button == close {
            self.leave_links(true);
        } else if !busy {
            if button == save {
                self.article_action(Action::Separate);
            } else if !reading && button == read {
                self.article_action(Action::Read);
            } else if !reading && button == open {
                if let Some(link) = s.items.get(d.list.index()) {
                    let result = ShellExecuteW(
                        d.window,
                        wide("open").as_ptr(),
                        wide(&link.url).as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                    trace!("외부 링크 열기 요청 성공={}", result as usize > 32);
                    if result as usize <= 32 {
                        alert(d.window, tr!(cannot_open_link_in_default_browser));
                    }
                }
            }
        }
        true
    }

    unsafe fn article_action(&mut self, action: Action) {
        let d = self.ui.links;
        let Some(s) = self.links.as_ref() else {
            return;
        };
        if s.reading.is_some() {
            return self.present_article(action);
        }
        trace!("링크 본문 요청 방식={action:?}");
        self.play("loading.wav");
        d.mode(false, true);
        self.ui.feedback(d.status, tr!(loading_article_esc_cancels));
        self.fetch_link(d.list.index(), action);
    }

    unsafe fn fetch_link(&mut self, mut index: usize, action: Action) {
        let d = self.ui.links;
        let profile = self.settings.with_file_name("Reader");
        let parent = windows::Win32::Foundation::HWND(self.ui.browser);
        let Some(s) = self.links.as_mut() else {
            return;
        };
        while let Some(link) = s.items.get(index) {
            d.list.select(index);
            let start = Instant::now();
            trace!(
                "기사 읽기 시도 순번={} 전체={} 자동={}",
                index + 1,
                s.items.len(),
                s.quick
            );
            let Ok(web) = Web::new(parent, &profile) else {
                break;
            };
            if let Ok(navigation) = web.load_article(&link.url) {
                s.fetch = Some(Fetch {
                    navigation,
                    web,
                    start,
                    action,
                    text: None,
                });
                return;
            }
            if !s.quick {
                break;
            }
            index += 1;
        }
        self.article_failed();
    }

    pub unsafe fn poll_links(&mut self) {
        let Some(s) = self.links.as_mut() else {
            return;
        };
        let Some(fetch) = s.fetch.as_mut() else {
            return;
        };
        let result = fetch.poll();
        if matches!(result, Ok(None)) {
            return;
        }
        let action = fetch.action;
        trace!(
            "링크 본문 수신 성공={} 경과={}ms",
            result.is_ok(),
            fetch.start.elapsed().as_millis()
        );
        s.fetch = None;
        if let Ok(Some(article)) = result {
            trace!("기사 본문 추출 방식={}", article.source);
            s.reading = Some(article);
            self.play("loaded.wav");
            self.present_article(action);
        } else if s.quick {
            self.fetch_link(self.ui.links.list.index().saturating_add(1), action);
        } else {
            self.article_failed();
        }
    }
    unsafe fn article_failed(&mut self) {
        if let Some(s) = self.links.as_mut() {
            s.quick = false;
        }
        self.play("loaded.wav");
        trace!("링크 본문 가져오기 실패");
        let d = self.ui.links;
        d.mode(false, false);
        self.ui.feedback(d.status, hint());
        alert(d.window, tr!(cannot_read_text_enter_opens_browser));
    }
    unsafe fn present_article(&self, action: Action) {
        let d = self.ui.links;
        let Some(s) = self.links.as_ref() else {
            return;
        };
        let Some(article) = &s.reading else {
            return;
        };
        let Some(link) = s.items.get(d.list.index()) else {
            return;
        };
        let mut status = tr!(label_ctrl_a_select_all_ctrl_c_copy);
        if !matches!(action, Action::Read) {
            let separate = matches!(action, Action::Separate);
            let saved = scrap::directory(self.profile.as_ref()).and_then(|dir| {
                scrap::save_text(
                    &dir,
                    &article.title,
                    &article.title,
                    &article.body,
                    &link.url,
                    &[],
                    separate,
                )
            });
            trace!("링크 스크랩 방식={action:?} 성공={}", saved.is_ok());
            if saved.is_ok() {
                self.play(if separate {
                    "scrap-s.wav"
                } else {
                    "scrap-a.wav"
                });
                status = if separate {
                    tr!(saved_to_a_new_file_esc_returns)
                } else {
                    tr!(added_to_scrap_txt_esc_to_return)
                };
            } else {
                alert(d.window, tr!(save_failed_check_profile_and_documents));
            }
        }
        let body = article.body.replace("\r\n", "\n").replace('\n', "\r\n");
        SetWindowTextW(
            d.edit,
            wide(&format!("{}\r\n\r\n{body}", article.title)).as_ptr(),
        );
        d.mode(true, false);
        SendMessageW(d.edit, EM_SETSEL, 0, 0);
        let destination = if s.quick {
            tr!(posts)
        } else {
            tr!(label_links)
        };
        self.ui
            .feedback(d.status, &status.replace(tr!(label_links), destination));
    }
}
