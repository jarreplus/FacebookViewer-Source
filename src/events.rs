use super::*;
pub(super) unsafe fn dispatch(app: &mut App) -> bool {
    let mut msg = MSG::default();
    loop {
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => {
                trace!(
                    "Windows 메시지 처리 실패 코드={:?}",
                    std::io::Error::last_os_error().raw_os_error()
                );
                return false;
            }
            0 => break,
            _ => {}
        }
        let main = app.ui.main;
        if app.library_event(&msg) || app.messenger_event(&msg) {
            continue;
        }
        if app.translation_message(&msg) || app.post_tool_message(&msg) {
            continue;
        }
        if app.info_message(&msg)
            || (app.info.is_none() && app.account_check.is_none() && app.information_key(&msg))
        {
            continue;
        }
        // A held Escape must not close a second window after focus moves.
        if repeated(&msg)
            && matches!(msg.wParam as u16, VK_ESCAPE | VK_F4 | VK_F5 | VK_F6)
            && [
                main,
                app.ui.settings,
                app.ui.search,
                app.ui.favorites,
                app.ui.links.window,
                app.ui.compose.window,
                app.ui.filter.window,
                app.ui.discussion.window,
            ]
            .into_iter()
            .any(|h| msg.hwnd == h || IsChild(h, msg.hwnd) != 0)
        {
            continue;
        }
        // A callback wakes only the receiver belonging to the current load.
        // Dispatch new requests on the regular timer, never from the callback.
        if msg.hwnd == main && msg.message == FEED_READY {
            if app.busy
                && app.response.is_some()
                && app.pending.is_none()
                && !app.timeline_blocked()
            {
                app.poll_timeline();
            }
            continue;
        }
        if (app.removal.is_some() || IsWindowEnabled(main) == 0)
            && (msg.hwnd == main || IsChild(main, msg.hwnd) != 0)
            && matches!(
                msg.message,
                BACK | OPEN | SELECT | DISMISS | WM_KEYDOWN | WM_LBUTTONDOWN
            )
        {
            continue;
        }
        if app.cache.is_some() {
            if msg.message == WM_TIMER && msg.hwnd == main && msg.wParam == 1 {
                if app.poll_cache() {
                    break;
                }
                continue;
            }
            if msg.message == BACK && msg.hwnd == main {
                if let Some(job) = app.cache.as_mut() {
                    job.closing = true;
                }
                ShowWindow(app.ui.settings, SW_HIDE);
                ShowWindow(main, SW_HIDE);
                continue;
            }
            if (msg.hwnd == app.ui.settings || IsChild(app.ui.settings, msg.hwnd) != 0)
                && matches!(msg.message, DISMISS | BACK | WM_KEYDOWN | WM_LBUTTONDOWN)
            {
                continue;
            }
        }
        let browser = app.ui.browser;
        let compose = app.ui.compose.window;
        if (msg.hwnd == compose || IsChild(compose, msg.hwnd) != 0) && app.compose_message(&msg) {
            continue;
        }
        let discussion = app.ui.discussion;
        if (msg.hwnd == discussion.window
            || msg.hwnd == discussion.chat
            || msg.hwnd == discussion.browser
            || IsChild(discussion.window, msg.hwnd) != 0)
            && app.discussion_message(&msg)
        {
            continue;
        }
        if (msg.hwnd == app.ui.links.window || IsChild(app.ui.links.window, msg.hwnd) != 0)
            && app.link_message(&msg)
        {
            continue;
        }
        if (msg.hwnd == app.ui.filter.window || IsChild(app.ui.filter.window, msg.hwnd) != 0)
            && app.filter_message(&msg)
        {
            continue;
        }
        if msg.hwnd == app.ui.search || IsChild(app.ui.search, msg.hwnd) != 0 {
            match msg.message {
                RESTORE if GetFocus() == app.ui.search => {
                    SetFocus(app.search_focus());
                    continue;
                }
                BACK => {
                    app.search_back();
                    continue;
                }
                DISMISS
                    if msg.lParam == app.ui.friends as isize
                        || msg.lParam == app.ui.pages as isize
                        || msg.lParam == app.ui.groups as isize
                        || msg.lParam == app.ui.search_submit as isize =>
                {
                    app.submit_search(msg.lParam as _);
                    continue;
                }
                DISMISS
                    if msg.lParam == app.ui.info_button as isize
                        || msg.lParam == app.ui.result_web as isize =>
                {
                    app.result_info(msg.lParam == app.ui.result_web as isize);
                    continue;
                }
                DISMISS if msg.lParam == app.ui.result_message as isize => {
                    app.result_message();
                    continue;
                }
                DISMISS if msg.lParam == app.ui.search_close as isize => {
                    app.search_back();
                    continue;
                }
                OPEN if msg.lParam == app.ui.results.hwnd as isize => {
                    app.search_key(VK_RETURN, false);
                    continue;
                }
                WM_KEYDOWN if app.search_key(msg.wParam as u16, crate::ui::repeated(&msg)) => {
                    continue
                }
                _ => {}
            }
        }
        if msg.hwnd == app.ui.favorites || IsChild(app.ui.favorites, msg.hwnd) != 0 {
            match msg.message {
                RESTORE if GetFocus() == app.ui.favorites => {
                    SetFocus(app.ui.favorite_list.hwnd);
                    continue;
                }
                BACK | DISMISS => {
                    app.favorite_key(VK_ESCAPE);
                    continue;
                }
                OPEN => {
                    app.favorite_key(VK_RETURN);
                    continue;
                }
                WM_KEYDOWN => {
                    let k = msg.wParam as u16;
                    if matches!(k, VK_DELETE | VK_RETURN) && crate::ui::repeated(&msg) {
                        continue;
                    }
                    if app.favorite_key(k) {
                        if k == VK_ESCAPE {
                            app.play_back();
                        }
                        continue;
                    }
                }
                _ => {}
            }
        }
        if msg.hwnd == app.ui.settings || IsChild(app.ui.settings, msg.hwnd) != 0 {
            if msg.message == SELECT && msg.lParam == app.ui.alerts.interval as isize {
                app.update_alerts();
                continue;
            }
            if msg.message == SELECT && msg.lParam == app.ui.translator.target as isize {
                app.translation_changed();
                continue;
            }
            if msg.message == SELECT && msg.lParam == app.ui.language as isize {
                app.language_changed();
                continue;
            }
            if msg.message == WM_KEYDOWN
                && [
                    app.ui.language,
                    app.ui.alerts.interval,
                    app.ui.translator.target,
                ]
                .contains(&msg.hwnd)
                && matches!(msg.wParam as u16, VK_RETURN | VK_ESCAPE)
                && SendMessageW(msg.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0
            {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if msg.wParam as u16 == VK_RETURN {
                    // The combo posts SELECT when it accepts the highlighted language.
                    // Close after that notification has been processed.
                    PostMessageW(app.ui.settings, BACK, 0, 0);
                }
                continue;
            }
            match msg.message {
                BACK => {
                    app.preferences(false);
                    if msg.wParam == VK_ESCAPE as usize {
                        app.play_back();
                    }
                    continue;
                }
                DISMISS => {
                    app.setting(msg.lParam);
                    continue;
                }
                WM_KEYDOWN => match msg.wParam as u16 {
                    VK_ESCAPE => {
                        // Let pending checkbox notifications update sound before closing.
                        PostMessageW(app.ui.settings, BACK, VK_ESCAPE as usize, 0);
                        continue;
                    }
                    VK_TAB => {
                        tab(app.ui.settings, GetFocus());
                        continue;
                    }
                    VK_RETURN => {
                        if !crate::ui::repeated(&msg) {
                            // Space changes a checkbox. Enter must not toggle it again.
                            let focus = GetFocus();
                            if [app.ui.sound_folder, app.ui.clear_cache, app.ui.logout]
                                .contains(&focus)
                            {
                                SendMessageW(focus, BM_CLICK, 0, 0);
                            } else {
                                PostMessageW(app.ui.settings, BACK, 0, 0);
                            }
                        }
                        continue;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        match msg.message {
            WM_TIMER if msg.hwnd == main && msg.wParam == 1 => {
                app.tick();

                continue;
            }
            RESTORE if msg.hwnd == main => {
                if GetFocus() == main {
                    SetFocus(if app.ui.helping {
                        app.ui.help
                    } else if app.ui.detail {
                        app.ui.edit
                    } else {
                        app.ui.list
                    });
                }
                continue;
            }
            DISMISS if msg.hwnd == main && app.ui.post_actions.contains(&(msg.lParam as _)) => {
                if app.ui.detail && !app.ui.helping {
                    if let Some(i) = app
                        .ui
                        .post_actions
                        .iter()
                        .position(|b| *b as isize == msg.lParam)
                    {
                        if let Some(&key) = [VK_R, VK_C, VK_N, discussion::SHOW_REACTORS].get(i) {
                            app.start_discussion(key);
                        } else if i == 4 {
                            app.start_removal();
                        }
                    }
                }
                continue;
            }
            DISMISS if msg.hwnd == main && msg.lParam == app.ui.author as isize => {
                if app.ui.detail && !app.ui.helping {
                    app.open_author();
                }
                continue;
            }
            DISMISS if msg.hwnd == main && msg.lParam == app.ui.close as isize => {
                app.close_reading();
                continue;
            }
            BACK if msg.hwnd == main => {
                trace!("앱 종료 요청 로딩중={}", app.busy);
                ShowWindow(main, SW_HIDE);
                app.start_cache(true);
                if app.cache.is_none() {
                    break;
                }
                continue;
            }
            BACK if msg.hwnd == browser => {
                if matches!(app.logout, Some(Logout::Clearing(_))) {
                    continue;
                }
                if app.logout.take().is_some() {
                    trace!("로그아웃 확인 중단");
                    EnableWindow(app.ui.main, 1);
                    app.ui.say(tr!(logout_check_canceled_cookies_kept));
                }
                if !app.login {
                    ShowWindow(browser, SW_HIDE);
                    EnableWindow(main, 0);
                    app.check_account();
                    continue;
                }
                app.hide_browser();
                if app.login {
                    trace!("로그인 창 닫기 인증 미확인");
                    app.login = false;
                    app.finish();
                    app.ui.error(tr!(login_required_f5_retry));
                }
                continue;
            }
            RESIZE if msg.hwnd == main => {
                app.ui.layout();
                continue;
            }
            RESIZE if msg.hwnd == browser => {
                let (w, h) = bounds(browser);
                if w > 0 && h > 0 {
                    app.web.resize(w, h);
                }
                continue;
            }
            SELECT if msg.hwnd == main && msg.lParam == app.ui.list as isize => {
                if app.ui.notifications {
                    continue;
                }
                app.expand_selection();
                if app.next_index.is_some_and(|n| app.ui.selected() + 1 != n) {
                    app.next_index = None;
                }
                trace!(
                    "목록 선택 대상={} 순번={}",
                    app.section(),
                    app.ui.selected() + 1
                );
                continue;
            }
            SELECT if msg.hwnd == main && msg.lParam == app.ui.menu as isize => {
                if app.author.is_none() {
                    app.choose_menu(SendMessageW(app.ui.menu, LB_GETCURSEL, 0, 0));
                }
                continue;
            }
            OPEN if msg.hwnd == main => {
                app.key(VK_RETURN);
                continue;
            }
            WM_KEYDOWN
                if ((msg.hwnd == app.ui.list
                    && matches!(
                        msg.wParam as u16,
                        VK_A | VK_S | VK_D | VK_OEM_PERIOD | VK_DECIMAL
                    ))
                    || ((msg.hwnd == main || IsChild(main, msg.hwnd) != 0)
                        && matches!(
                            msg.wParam as u16,
                            VK_R | VK_N
                                | VK_BACK
                                | VK_RETURN
                                | VK_F1
                                | VK_F3
                                | VK_DELETE
                                | VK_C
                                | VK_L
                                | VK_O
                                | VK_F2
                                | VK_F7
                                | VK_P
                                | VK_W
                                | VK_E
                                | VK_Q
                        )))
                    && crate::ui::repeated(&msg) =>
            {
                continue
            }
            WM_KEYDOWN
                if msg.hwnd == app.ui.list
                    && msg.wParam == VK_DOWN as usize
                    && app.down(crate::ui::repeated(&msg)) =>
            {
                continue
            }
            WM_KEYDOWN
                if (msg.hwnd == main || IsChild(main, msg.hwnd) != 0)
                    && app.key(msg.wParam as u16) =>
            {
                continue
            }
            _ => {}
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    true
}
