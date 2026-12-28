use super::*;
impl App {
    pub(super) unsafe fn language_changed(&mut self) {
        let options = crate::i18n::OPTIONS;
        let index = SendMessageW(self.ui.language, CB_GETCURSEL, 0, 0) as usize;
        let Some(&(selected, _)) = options.get(index) else {
            return;
        };
        if settings::update(&self.settings, |s| s.language = selected).is_err() {
            if let Ok(previous) = settings::load(&self.settings) {
                if let Some(i) = options.iter().position(|(v, _)| *v == previous.language) {
                    SendMessageW(self.ui.language, CB_SETCURSEL, i, 0);
                }
            }
            alert(self.ui.settings, tr!(language_error));
        } else {
            self.ui.say(tr!(language_saved));
        }
    }
    pub(super) unsafe fn preferences(&mut self, open: bool) {
        trace!("설정 창 표시={open}");
        if open {
            self.ui.alerts.show(self.watcher.options);
            self.ui.translator.select(self.translation.target);
            self.ui.auto_checks(self.auto);
        }
        self.ui
            .preferences(open, self.sounds.enabled(), self.preview);
    }
    pub(super) unsafe fn setting(&mut self, control: isize) {
        if control == self.ui.sound_folder as isize {
            let dir = self.sounds.directory();
            if let Err(e) = std::fs::create_dir_all(dir) {
                trace!("소리 폴더 준비 실패 오류={:?}", e.kind());
                alert(self.ui.settings, tr!(cannot_open_folder_in_explorer));
            } else {
                Ui::open_folder(self.ui.settings, dir, "소리");
            }
            return;
        }
        if self.ui.alerts.is_button(control) {
            self.update_alerts();
            return;
        }
        if control == self.ui.auto_a as isize || control == self.ui.auto_s as isize {
            let auto = scrap::AutoScrap {
                append: SendMessageW(self.ui.auto_a, BM_GETCHECK, 0, 0) != 0,
                separate: SendMessageW(self.ui.auto_s, BM_GETCHECK, 0, 0) != 0,
            };
            if let Err(e) = settings::update(&self.settings, |s| s.auto_scrap = auto) {
                self.ui.auto_checks(self.auto);
                trace!("자동 스크랩 설정 실패 오류={:?}", e.kind());
                alert(self.ui.settings, tr!(cannot_save_auto_save_preferences));
                return;
            }
            if !self.auto.enabled() && auto.enabled() && self.preview && self.busy {
                self.response = None;
            }
            self.auto = auto;
            trace!("자동 스크랩 설정 A={} S={}", auto.append, auto.separate);
        } else if control == self.ui.clear_cache as isize {
            self.start_cache(false);
            SetFocus(self.ui.clear_cache);
        } else if control == self.ui.diagnostics as isize {
            let on = SendMessageW(self.ui.diagnostics, BM_GETCHECK, 0, 0) != 0;
            if let Err(e) = diagnostics::set(on, || {
                settings::update(&self.settings, |s| s.diagnostics = on)
            }) {
                SendMessageW(
                    self.ui.diagnostics,
                    BM_SETCHECK,
                    diagnostics::enabled() as usize,
                    0,
                );
                alert(self.ui.settings, &tr!(cannot_change_logging, e));
            } else if on {
                trace!(
                    "현재 상태 대상={} 목록={} 로딩중={} 로그인대기={} 소리={} 미리보기={}",
                    self.section(),
                    self.posts.len(),
                    self.busy,
                    self.login,
                    self.sounds.enabled(),
                    self.preview
                );
            }
        } else if control == self.ui.voice as isize {
            let enabled = SendMessageW(self.ui.voice, BM_GETCHECK, 0, 0) != 0;
            if settings::update(&self.settings, |s| s.voice = enabled).is_err() {
                SendMessageW(
                    self.ui.voice,
                    BM_SETCHECK,
                    self.ui.voice_enabled as usize,
                    0,
                );
                trace!("음성 안내 설정 저장 실패");
                alert(self.ui.settings, tr!(cannot_save_speech_preferences));
            } else {
                self.ui.voice_enabled = enabled;
                self.ui.say(&self.ui.message.clone());
                trace!("음성 안내 변경 사용={enabled}");
            }
        } else if control == self.ui.sound as isize {
            let on = SendMessageW(self.ui.sound, BM_GETCHECK, 0, 0) != 0;
            if settings::update(&self.settings, |s| s.sound = on).is_ok() {
                self.sounds.set_enabled(on);
                trace!("소리 설정 변경 사용={on}");
            } else {
                SendMessageW(
                    self.ui.sound,
                    BM_SETCHECK,
                    self.sounds.enabled() as usize,
                    0,
                );
                trace!("소리 설정 저장 실패");
                alert(self.ui.settings, tr!(cannot_save_sound_preferences));
            }
        } else if control == self.ui.full as isize {
            self.key(VK_F2);
        } else if control == self.ui.done as isize {
            self.preferences(false);
        } else if control == self.ui.logout as isize {
            trace!("로그아웃 버튼 선택");
            self.sounds.play("logout.wav");
            if MessageBoxW(
                self.ui.settings,
                wide(tr!(log_out_of_facebook_clear_viewer_cookies)).as_ptr(),
                wide(tr!(log_out)).as_ptr(),
                MB_YESNO | MB_DEFBUTTON2,
            ) == IDYES
            {
                self.start_logout();
            } else {
                trace!("로그아웃 취소");
            }
        }
    }
}
