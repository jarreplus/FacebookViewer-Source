use super::*;
impl Ui {
    pub unsafe fn copy_feedback(&self, msg: &str) {
        if self.voice_enabled {
            SetWindowTextW(self.status, wide(&tr!(esc_close, msg)).as_ptr());
            NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, self.status, OBJID_CLIENT, 0);
        } else {
            SetWindowTextW(self.status, wide(msg).as_ptr());
        }
    }
    pub unsafe fn announce(&mut self, msg: &str, announce: bool) {
        if IsWindowVisible(self.search) != 0 {
            if announce {
                self.search_message(msg);
            } else {
                SetWindowTextW(self.search_status, wide(msg).as_ptr());
            }
            return;
        }
        self.message = msg.into();
        SetWindowTextW(self.status, wide(msg).as_ptr());
        if announce {
            Self::notify(self.status, msg);
        }
    }
    pub(crate) unsafe fn notify(status: HWND, msg: &str) {
        use windows::Win32::UI::Accessibility::{
            NotificationKind_Other, NotificationProcessing_ImportantMostRecent,
            UiaHostProviderFromHwnd, UiaRaiseNotificationEvent,
        };
        NotifyWinEvent(EVENT_OBJECT_LIVEREGIONCHANGED, status, OBJID_CLIENT, 0);
        let sent = UiaHostProviderFromHwnd(windows::Win32::Foundation::HWND(status)).and_then(
            |provider| {
                UiaRaiseNotificationEvent(
                    &provider,
                    NotificationKind_Other,
                    NotificationProcessing_ImportantMostRecent,
                    &msg.into(),
                    &"FacebookViewer.Status".into(),
                )
            },
        );
        trace!("접근성 알림 요청 성공={}", sent.is_ok());
    }
    // Keep status text available for F4 without raising automatic speech events.
    pub unsafe fn feedback(&self, status: HWND, msg: &str) {
        SetWindowTextW(status, wide(msg).as_ptr());
        if self.voice_enabled {
            Self::notify(status, msg);
        }
    }
    pub unsafe fn say(&mut self, msg: &str) {
        self.timeline_status(msg, self.voice_enabled);
    }
    pub unsafe fn error(&mut self, msg: &str) {
        self.timeline_status(msg, true);
    }
    pub(crate) unsafe fn timeline_status(&mut self, msg: &str, announce: bool) {
        self.message = msg.into();
        let help = if !self.voice_enabled {
            ""
        } else if self.detail {
            tr!(shift_arrows_select_ctrl_c_copy_esc)
        } else if self.notifications {
            tr!(tab_menu_enter_open_o_web_f4)
        } else if self.author_list {
            tr!(tab_close_esc_back_q_search_w)
        } else {
            tr!(tab_menu_f7_p_author_q_search)
        };
        let line = if help.is_empty() {
            msg.to_owned()
        } else {
            format!("{msg}\r\n{help}")
        };
        SetWindowTextW(self.status, wide(&line).as_ptr());
        if announce {
            NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, self.status, OBJID_CLIENT, 0);
        }
    }
}
