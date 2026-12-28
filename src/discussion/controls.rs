use super::*;
impl App {
    pub(crate) unsafe fn discussion_info(&self, focus: HWND) -> Option<Favorite> {
        let s = self.discussion.as_ref()?;
        let d = self.ui.discussion;
        if s.job.as_ref().is_some_and(|job| !job.op.is_paging()) {
            return None;
        }
        match s.view {
            View::List if focus == d.list.hwnd => s.selected(d).map(Comment::person),
            View::Detail if focus == d.reader => s.selected(d).map(Comment::person),
            View::People if focus == d.people.hwnd => {
                s.people.get(d.people.index()).map(Reactor::person)
            }
            _ => None,
        }
    }
    pub unsafe fn discussion_message(&mut self, msg: &MSG) -> bool {
        let d = self.ui.discussion;
        let Some(s) = self.discussion.as_mut() else {
            return false;
        };
        if msg.hwnd == d.chat {
            match msg.message {
                BACK if self.ai.is_some() => self.finish_ai(None, None),
                RESIZE => {
                    if let Some(ai) = &self.ai {
                        ai.resize(d.chat);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if msg.hwnd == d.browser {
            match msg.message {
                RESIZE => {
                    let (w, h) = bounds(d.browser);
                    if let Some(web) = &s.web {
                        web.resize(w, h);
                    }
                }
                BACK => {
                    ShowWindow(d.browser, SW_HIDE);
                    self.check_account();
                }
                _ => return false,
            }
            return true;
        }
        if s.web_open {
            return false;
        }
        let focus = GetFocus();
        let list = s.view == View::List;
        if self.ai.is_some() {
            match msg.message {
                BACK | DISMISS => {
                    if msg.message == BACK || [d.close, d.generate].contains(&(msg.lParam as HWND))
                    {
                        self.finish_ai(None, None);
                    }
                    return true;
                }
                WM_KEYDOWN => {
                    if msg.wParam as u16 == VK_ESCAPE
                        || (msg.wParam as u16 == VK_RETURN && focus == d.generate)
                    {
                        self.finish_ai(None, None);
                    }
                    return true;
                }
                _ => return false,
            }
        }
        let key = match msg.message {
            RESTORE if focus == d.window => {
                SetFocus(d.field(s.view));
                return true;
            }
            BACK => VK_ESCAPE,
            SELECT if msg.lParam == d.list.hwnd as isize => {
                s.availability(d);
                return true;
            }
            OPEN => VK_RETURN,
            DISMISS => {
                let h = msg.lParam as HWND;
                if h == d.generate {
                    if s.view == View::Write
                        && s.management.is_none()
                        && s.job.is_none()
                        && !s.uncertain
                    {
                        let reply = if s.target.is_empty() {
                            None
                        } else {
                            let Some(row) = s.rows.iter().find(|r| r.id == s.target) else {
                                d.error(tr!(comment_to_reply_to_not_found));
                                return true;
                            };
                            Some(row.body.as_str())
                        };
                        let job = crate::ai::Draft::new(&self.settings, &s.post, d.chat, reply);
                        self.start_ai(job);
                    }
                    return true;
                }
                if h == d.new {
                    VK_N
                } else if h == d.reply {
                    VK_B
                } else if h == d.react {
                    VK_R
                } else if h == d.expand {
                    VK_RIGHT
                } else if h == d.edit {
                    VK_F2
                } else if h == d.delete {
                    VK_DELETE
                } else if h == d.web {
                    VK_F6
                } else if h == d.close {
                    VK_ESCAPE
                } else if h == d.accept {
                    VK_RETURN
                } else {
                    return false;
                }
            }
            WM_KEYDOWN => {
                let k = msg.wParam as u16;
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                if GetKeyState(VK_MENU as i32) < 0 {
                    return false;
                }
                if k == VK_T
                    && !ctrl
                    && GetKeyState(VK_SHIFT as i32) >= 0
                    && ((list && focus == d.list.hwnd)
                        || (s.view == View::Detail && focus == d.reader))
                {
                    if !crate::ui::repeated(msg) && s.job.as_ref().is_none_or(|j| j.op.is_paging())
                    {
                        if let Some(row) = s.selected(d) {
                            let body = row.body.clone();
                            self.translate_comment(body);
                        }
                    }
                    return true;
                }
                // Reuse Escape's navigation and repeat guard only in reading views.
                // A read-only draft preserved after an account change must stay open.
                let k = if k == VK_BACK
                    && !ctrl
                    && GetKeyState(VK_SHIFT as i32) >= 0
                    && s.entry == VK_C
                    && matches!(s.view, View::List | View::Detail)
                {
                    VK_ESCAPE
                } else {
                    k
                };
                if k == VK_F4 {
                    alert(d.window, &text(d.status));
                    return true;
                }
                if (focus == d.filter || s.view == View::Picker)
                    && s.job.as_ref().is_some_and(|j| !j.op.is_paging())
                    && k != VK_ESCAPE
                {
                    return true;
                }
                if focus == d.filter
                    && SendMessageW(d.filter, CB_GETDROPPEDSTATE, 0, 0) != 0
                    && matches!(k, VK_ESCAPE | VK_RETURN)
                {
                    return false;
                }
                if focus == d.filter
                    && matches!(k, VK_RETURN | VK_TAB)
                    && GetKeyState(VK_SHIFT as i32) >= 0
                {
                    if s.job.is_none() || s.job.as_ref().is_some_and(|j| j.op.is_paging()) {
                        let tab = SendMessageW(d.filter, CB_GETCURSEL, 0, 0) as usize;
                        if tab != s.tab {
                            s.cancel_paging();
                            s.people_pager.reset();
                            s.tab = tab;
                            s.begin(Op::SwitchRoster);
                            self.ui.feedback(d.status, tr!(changing_reaction_category));
                        } else {
                            SetFocus(d.people.hwnd);
                        }
                    }
                    return true;
                }
                if k == VK_TAB {
                    if focus == d.filter {
                        SendMessageW(d.filter, CB_SETCURSEL, s.tab, 0);
                    }
                    crate::ui::tab(d.window, focus);
                    return true;
                }
                if focus == d.find && !matches!(k, VK_ESCAPE | VK_RETURN) {
                    if ctrl && k == VK_A {
                        SendMessageW(focus, EM_SETSEL, 0, -1);
                        return true;
                    }
                    return false;
                }
                if ctrl && k == VK_A && (focus == d.reader || focus == d.input) {
                    SendMessageW(focus, EM_SETSEL, 0, -1);
                    return true;
                }
                if k != VK_ESCAPE
                    && k != VK_F6
                    && !(k == VK_DELETE
                        && s.view == View::Detail
                        && focus == d.reader
                        && s.web.is_some())
                    && (focus == d.input || focus == d.reader)
                    && !(focus == d.input && ctrl && k == VK_RETURN)
                {
                    return false;
                }
                if ctrl && k != VK_RETURN && !(list && matches!(k, VK_S | VK_F)) {
                    return false;
                }
                if crate::ui::repeated(msg)
                    && matches!(
                        k,
                        VK_ESCAPE
                            | VK_RETURN
                            | VK_F2
                            | VK_DELETE
                            | VK_R
                            | VK_B
                            | VK_N
                            | VK_RIGHT
                            | VK_F5
                            | VK_P
                            | VK_W
                            | VK_S
                            | VK_A
                            | VK_L
                            | VK_F
                    )
                {
                    return true;
                }
                if k == VK_RETURN && focus != d.field(s.view) {
                    SendMessageW(focus, BM_CLICK, 0, 0);
                    return true;
                }
                match k {
                    VK_F if ctrl && list => FIND,
                    VK_S if ctrl && list => SORT,
                    VK_R if list && GetKeyState(VK_SHIFT as i32) < 0 => SHOW_REACTORS,
                    _ => k,
                }
            }
            _ => return false,
        };
        if key == VK_ESCAPE {
            let previous = s.view;
            let close = s.back(&self.ui);
            let navigated = close || previous != s.view;
            if close {
                let s = self.discussion.take().unwrap();
                self.end_discussion(s);
            }
            if navigated
                && msg.message == WM_KEYDOWN
                && matches!(msg.wParam as u16, VK_ESCAPE | VK_BACK)
            {
                self.play_back();
            }
            return true;
        }
        if s.job.as_ref().is_some_and(|j| !j.op.is_paging()) {
            return matches!(
                key,
                VK_RETURN
                    | FIND
                    | SORT
                    | SHOW_REACTORS
                    | VK_L
                    | VK_A
                    | VK_S
                    | VK_DELETE
                    | VK_F2
                    | VK_N
                    | VK_R
                    | VK_B
                    | VK_RIGHT
                    | VK_LEFT
                    | VK_F5
                    | VK_F6
                    | VK_P
                    | VK_F7
                    | VK_W
                    | VK_DOWN
            );
        }
        if s.job.as_ref().is_some_and(|j| j.op.is_paging())
            && matches!(
                key,
                VK_F5
                    | VK_F6
                    | VK_N
                    | VK_B
                    | VK_R
                    | VK_F2
                    | VK_DELETE
                    | SHOW_REACTORS
                    | VK_P
                    | VK_F7
                    | VK_RIGHT
            )
        {
            s.cancel_paging();
        }
        if key == VK_DELETE && s.view == View::Detail && s.web.is_some() {
            if let Some(row) = s.selected(d).cloned() {
                s.modify(&self.ui, row, true);
            }
            return true;
        }
        if key == VK_F6 && (list || s.view == View::Write) {
            if let Err(msg) = s.ensure_web(d, &self.settings) {
                d.error(msg);
                return true;
            }
            let Some(web) = &s.web else {
                return true;
            };
            s.web_open = true;
            EnableWindow(d.window, 0);
            ShowWindow(d.browser, SW_SHOW);
            SetForegroundWindow(d.browser);
            let (w, h) = bounds(d.browser);
            web.resize(w, h);
            use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
            let _ = web
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            if list {
                let id = s.selected(d).map_or("", |r| r.id.as_str());
                let request = serde_json::json!({"op":"focus","url":s.url,"id":id});
                let script = format!(
                    "({})({}, {})",
                    crate::i18n::script(include_str!("../discussion.js")),
                    request,
                    crate::web::FACEBOOK
                );
                let _ = web.read_page::<Report>(script);
            }
            return true;
        }
        if !list {
            match (s.view, key) {
                (View::Find, VK_RETURN) => {
                    s.query = text(d.find).trim().to_string();
                    if s.query.is_empty() {
                        SetFocus(d.find);
                        d.error(tr!(enter_a_search_term));
                        return true;
                    }
                    s.list(&self.ui);
                    s.find_next(&self.ui, false);
                }
                (View::Sort, VK_RETURN) => {
                    let keep = s.selected(d).map(|r| r.id.clone()).unwrap_or_default();
                    s.sort = d.picker.index().min(2);
                    s.fill(d, &keep);
                    s.list(&self.ui);
                    self.ui.feedback(
                        d.status,
                        &tr!(sort_loaded_top_level_comments, order()[s.sort]),
                    );
                }
                (View::People, VK_DOWN) if focus == d.people.hwnd => {
                    let modifiers = [VK_CONTROL, VK_SHIFT, VK_MENU]
                        .iter()
                        .any(|&m| GetKeyState(m as i32) < 0);
                    match s.people_pager.on_down(
                        d.people.index(),
                        s.people.len(),
                        crate::ui::repeated(msg),
                        modifiers,
                    ) {
                        crate::pager::Trigger::Start => s.begin_paging(Op::ScrollRoster, false),
                        crate::pager::Trigger::Busy | crate::pager::Trigger::Exhausted => {}
                        crate::pager::Trigger::Ignore => return false,
                    }
                }
                (View::People, VK_RETURN | VK_W | VK_P | VK_F7) if focus == d.people.hwnd => {
                    if let Some(person) = s.people.get(d.people.index()).map(Reactor::person) {
                        if key != VK_W {
                            s.cancel_paging();
                        }
                        self.discussion_person(person, key);
                    }
                }
                (View::Picker, VK_RETURN) => {
                    let Some(value) = s.choices.get(d.picker.index()) else {
                        return true;
                    };
                    s.value = if value == tr!(remove_reaction) {
                        String::new()
                    } else {
                        value.clone()
                    };
                    if let Err(msg) = s.ensure_web(d, &self.settings) {
                        d.error(msg);
                        return true;
                    }
                    let key = crate::action_key("reaction", &s.url, &s.target, &s.value);
                    if self.unconfirmed.contains(&key)
                        && !confirm(
                            d.window,
                            tr!(previous_reaction_unconfirmed_check_facebook_apply_again),
                        )
                    {
                        return true;
                    }
                    s.mutation = Some(key);
                    s.begin(Op::Hover);
                    self.ui.feedback(d.status, tr!(applying_reaction));
                }
                (View::Write, VK_RETURN) => {
                    if s.uncertain {
                        d.error(tr!(check_the_result_online_first));
                        return true;
                    }
                    s.value = text(d.input).replace("\r\n", "\n").trim().to_owned();
                    if s.value.is_empty() {
                        SetFocus(d.input);
                        d.error(tr!(enter_text));
                        return true;
                    }
                    if s.management == Some(Management::Edit) && s.original.trim() == s.value {
                        d.error(tr!(no_changes));
                        return true;
                    }
                    if let Err(msg) = s.ensure_web(d, &self.settings) {
                        d.error(msg);
                        return true;
                    }
                    let kind = if s.management == Some(Management::Edit) {
                        "edit"
                    } else {
                        "comment"
                    };
                    let key = crate::action_key(kind, &s.url, &s.target, &s.value);
                    if self.unconfirmed.contains(&key)
                        && !confirm(
                            d.window,
                            tr!(previous_result_unknown_send_again_despite_possible),
                        )
                    {
                        SetFocus(d.input);
                        return true;
                    }
                    s.mutation = Some(key);
                    EnableWindow(d.input, 0);
                    EnableWindow(d.accept, 0);
                    SetFocus(d.close);
                    if s.management == Some(Management::Edit) {
                        s.begin(Op::Manage);
                        self.ui.feedback(d.status, tr!(saving_changes));
                    } else {
                        s.begin(if s.entry == VK_N {
                            Op::NewComment
                        } else {
                            Op::Prepare
                        });
                        self.ui.feedback(d.status, tr!(posting));
                    }
                }
                _ => return false,
            }
            return true;
        }
        match key {
            SORT => {
                d.picker.clear();
                for option in order() {
                    d.picker.push(option);
                }
                d.picker.select(s.sort);
                s.view = View::Sort;
                d.mode(s.view, tr!(sort_loaded_comments), false);
                self.ui
                    .feedback(d.status, tr!(only_top_level_comments_move_use_arrows));
                return true;
            }
            FIND | VK_F3 => {
                if key == VK_F3 && !s.query.is_empty() {
                    s.find_next(&self.ui, GetKeyState(VK_SHIFT as i32) < 0);
                } else {
                    s.view = View::Find;
                    set(d.find, &s.query);
                    d.mode(s.view, tr!(find_author_or_text_in_comments_and), false);
                    SendMessageW(d.find, EM_SETSEL, 0, -1);
                    self.ui
                        .feedback(d.status, tr!(enter_to_find_f3_next_shift_f3));
                }
                return true;
            }
            VK_F5 => {
                s.refresh(&self.ui);
                self.play("loading.wav");
                return true;
            }
            VK_N => {
                if s.write {
                    s.compose(&self.ui, String::new());
                } else {
                    d.error(tr!(comment_box_not_found));
                }
                return true;
            }
            _ => {}
        }
        let Some(row) = s.selected(d).cloned() else {
            return false;
        };
        match key {
            SHOW_REACTORS => {
                s.target = row.id;
                s.tab = 0;
                s.people_pager.reset();
                s.begin(Op::OpenRoster);
                self.ui.feedback(d.status, tr!(loading_people));
            }
            VK_L => {
                let links: Vec<_> = row.links.into_iter().filter(|l| l.allowed()).collect();
                if links.is_empty() {
                    d.error(tr!(no_links_in_comment));
                } else {
                    self.open_links(links, d.window, false);
                }
            }
            VK_A | VK_S => {
                let separate = key == VK_S;
                let heading = format!(
                    "{} {}, {}",
                    if row.parent.is_empty() {
                        tr!(comment)
                    } else {
                        tr!(reply)
                    },
                    row.name,
                    crate::i18n::timestamp(&row.time)
                );
                let saved = crate::scrap::directory(self.profile.as_ref()).and_then(|dir| {
                    crate::scrap::save_text(
                        &dir,
                        &row.name,
                        &heading,
                        &row.body,
                        &row.source,
                        &row.links,
                        separate,
                    )
                });
                trace!("댓글 스크랩 개별={} 성공={}", separate, saved.is_ok());
                if saved.is_ok() {
                    self.ui.feedback(
                        d.status,
                        if separate {
                            tr!(saved_to_a_new_file)
                        } else {
                            tr!(added_to_scrap_txt)
                        },
                    );
                    self.play(if separate {
                        "scrap-s.wav"
                    } else {
                        "scrap-a.wav"
                    });
                } else {
                    d.error(tr!(cannot_save_comment_check_profile_and_documents));
                }
            }
            VK_F2 | VK_DELETE => s.modify(&self.ui, row, key == VK_DELETE),
            VK_RETURN => {
                s.view = View::Detail;
                set(
                    d.reader,
                    &format!(
                        "{}  {}\r\n\r\n{}",
                        row.name,
                        crate::i18n::timestamp(&row.time),
                        row.body.replace('\n', "\r\n")
                    ),
                );
                d.mode(s.view, tr!(full_comment), s.write);
                if row.mine {
                    ShowWindow(d.delete, SW_SHOW);
                }
                SendMessageW(d.reader, EM_SETSEL, 0, 0);
                self.ui
                    .feedback(d.status, tr!(ctrl_a_select_all_ctrl_c_copy));
            }
            VK_DOWN if focus == d.list.hwnd => {
                let modifiers = [VK_CONTROL, VK_SHIFT, VK_MENU]
                    .iter()
                    .any(|&m| GetKeyState(m as i32) < 0);
                match s.comments_pager.on_down(
                    d.list.index(),
                    s.visible.len(),
                    crate::ui::repeated(msg),
                    modifiers,
                ) {
                    crate::pager::Trigger::Start => s.begin_paging(Op::More, false),
                    crate::pager::Trigger::Busy | crate::pager::Trigger::Exhausted => {}
                    crate::pager::Trigger::Ignore => return false,
                }
            }
            VK_B => {
                if row.can_reply {
                    s.compose(&self.ui, row.id);
                } else {
                    d.error(tr!(cannot_reply));
                }
            }
            VK_R => {
                s.target = row.id;
                s.choose_reaction(&self.ui, row.reacted);
            }
            VK_RIGHT => {
                let parent = if row.parent.is_empty() {
                    row.id
                } else {
                    row.parent
                };
                let mut replies = s.rows.iter().filter(|r| r.parent == parent);
                if let Some(first) = replies.next().filter(|_| !s.expanded.contains(&parent)) {
                    let first = first.id.clone();
                    let count = 1 + replies.count();
                    s.expanded.insert(parent.clone());
                    s.fill(d, &first);
                    SetFocus(d.list.hwnd);
                    self.ui.feedback(d.status, &tr!(expanded_replies, count));
                } else {
                    s.target = parent;
                    s.begin(Op::Expand);
                    self.play("loading.wav");
                    self.ui.feedback(d.status, tr!(checking_replies));
                }
            }
            VK_LEFT => {
                let parent = if row.parent.is_empty() {
                    s.expanded.remove(&row.id);
                    row.id
                } else {
                    row.parent
                };
                s.fill(d, &parent);
                SetFocus(d.list.hwnd);
                self.ui.feedback(d.status, tr!(top_level_comment));
            }
            VK_P | VK_F7 | VK_W => {
                self.discussion_person(row.person(), key);
            }
            _ => return false,
        }
        true
    }
    pub(crate) unsafe fn discussion_person(&mut self, person: Favorite, key: u16) {
        let d = self.ui.discussion;
        if !person.valid() || person.is_home() {
            d.error(tr!(cannot_verify_profile_link));
        } else if key == VK_W {
            match Favorites::load(&self.settings, self.profile.as_ref())
                .and_then(|mut f| f.add(person))
            {
                Ok(true) => {
                    self.ui.feedback(d.status, tr!(added_to_favorites));
                    self.play("favorite.wav");
                }
                Ok(false) => self.ui.feedback(d.status, tr!(already_in_favorites)),
                Err(_) => d.error(tr!(cannot_add_favorite)),
            }
        } else {
            let s = self.discussion.take().unwrap();
            self.end_discussion(s);
            self.visit_author(person);
        }
    }
}
