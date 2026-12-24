use super::*;
impl Ui {
    pub unsafe fn show_search(&mut self, results: bool) {
        if IsWindowVisible(self.search) == 0 {
            self.search_previous = GetFocus();
            EnableWindow(self.main, 0);
            ShowWindow(self.search, SW_SHOW);
        }
        SetForegroundWindow(self.search);
        if results {
            SetFocus(self.results.hwnd);
        } else {
            SetFocus(self.query);
            SendMessageW(self.query, EM_SETSEL, 0, -1);
        }
    }
    pub unsafe fn hide_search(&self) {
        EnableWindow(self.main, 1);
        ShowWindow(self.search, SW_HIDE);
        SetForegroundWindow(self.main);
        self.restore(self.search_previous);
    }
    pub unsafe fn search_message(&self, msg: &str) {
        SetWindowTextW(self.search_status, wide(msg).as_ptr());
        Self::notify(self.search_status, msg);
    }
    pub(super) unsafe fn favorite_owner(&self) -> HWND {
        if IsWindowVisible(self.search) != 0 {
            self.search
        } else {
            self.main
        }
    }
    pub unsafe fn favorite_index(&self) -> usize {
        self.favorite_list.index()
    }
    pub unsafe fn show_favorites(&mut self, entries: &[crate::favorites::Favorite], index: usize) {
        let opening = IsWindowVisible(self.favorites) == 0;
        if opening {
            self.favorite_previous = GetFocus();
        }
        let label = if entries.is_empty() {
            tr!(no_favorites_press_w_on_a_post).to_owned()
        } else {
            tr!(label_favorites, entries.len())
        };
        SetWindowTextW(self.favorite_label, wide(&label).as_ptr());
        let list = self.favorite_list;
        list.clear();
        list.name(&label);
        for entry in entries {
            list.push(if entry.is_home() {
                tr!(home_timeline)
            } else {
                &entry.name
            });
        }
        let pos = index.min(entries.len().saturating_sub(1));
        if !entries.is_empty() {
            list.select(pos);
        }
        if opening {
            EnableWindow(self.favorite_owner(), 0);
            ShowWindow(self.favorites, SW_SHOW);
        }
        SetFocus(list.hwnd);
        if !opening {
            if entries.is_empty() {
                if !self.voice_enabled {
                    return;
                }
                NotifyWinEvent(
                    EVENT_OBJECT_LIVEREGIONCHANGED,
                    self.favorite_label,
                    OBJID_CLIENT,
                    0,
                );
            } else if !list.managed() {
                NotifyWinEvent(
                    EVENT_OBJECT_SELECTION,
                    list.hwnd,
                    OBJID_CLIENT,
                    pos as i32 + 1,
                );
            }
        }
    }
    pub unsafe fn close_favorites(&self) {
        EnableWindow(self.favorite_owner(), 1);
        ShowWindow(self.favorites, SW_HIDE);
        self.favorite_list.clear();
        SetForegroundWindow(self.favorite_owner());
        restore_focus(
            self.favorite_previous,
            if self.favorite_owner() == self.main {
                self.reading_control()
            } else {
                self.query
            },
        );
    }
    pub unsafe fn auto_checks(&self, auto: crate::scrap::AutoScrap) {
        SendMessageW(self.auto_a, BM_SETCHECK, auto.append as usize, 0);
        SendMessageW(self.auto_s, BM_SETCHECK, auto.separate as usize, 0);
    }
    pub unsafe fn preferences(&mut self, open: bool, sound: bool, preview: bool) {
        if open {
            self.previous = GetFocus();
            SendMessageW(self.sound, BM_SETCHECK, sound as usize, 0);
            SendMessageW(self.voice, BM_SETCHECK, self.voice_enabled as usize, 0);
            SendMessageW(self.full, BM_SETCHECK, (!preview) as usize, 0);
            SendMessageW(
                self.diagnostics,
                BM_SETCHECK,
                crate::diagnostics::enabled() as usize,
                0,
            );
            EnableWindow(self.main, 0);
            ShowWindow(self.settings, SW_SHOW);
            SetFocus(self.sound);
        } else {
            EnableWindow(self.main, 1);
            ShowWindow(self.settings, SW_HIDE);
            SetForegroundWindow(self.main);
            self.restore(self.previous);
        }
    }
}
