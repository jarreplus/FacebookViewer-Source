use super::*;
impl Dialog {
    pub unsafe fn new(
        window: HWND,
        browser: HWND,
        chat: HWND,
        control: impl Fn(HWND, &str, &str, u32) -> HWND,
    ) -> Self {
        let label = control(window, "Static", tr!(comments), WS_VISIBLE);
        let flags = WS_TABSTOP | WS_VSCROLL | WS_BORDER;
        let listbox = || {
            control(
                window,
                "ListBox",
                "",
                flags | (LBS_NOINTEGRALHEIGHT | LBS_NOTIFY) as u32,
            )
        };
        let list = ContentList::new(window, "Comments", tr!(comment), listbox);
        let picker = ContentList::new(window, "Options", tr!(choices), listbox);
        let filter = control(
            window,
            "ComboBox",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        let people_label = control(window, "Static", tr!(people_who_reacted), 0);
        let people = ContentList::new(window, "Reactors", tr!(people_who_reacted), listbox);
        let find = control(
            window,
            "Edit",
            "",
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        );
        MoveWindow(filter, 14, 40, 730, 290, 1);
        MoveWindow(people_label, 14, 76, 730, 22, 1);
        MoveWindow(people.hwnd, 14, 100, 730, 290, 1);
        MoveWindow(find, 14, 40, 730, 32, 1);
        let multiline = flags | (ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32;
        let reader = control(window, "Edit", "", multiline | ES_READONLY as u32);
        // Win32 edit controls inherit their accessible name from the preceding static label.
        let input_label = control(window, "Static", tr!(enter_comment), 0);
        MoveWindow(input_label, 14, 12, 730, 24, 1);
        let input = control(window, "Edit", "", multiline | ES_WANTRETURN as u32);
        let generate = control(
            window,
            "Button",
            tr!(generate_ai_reply),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
        );
        MoveWindow(generate, 14, 458, 182, 32, 1);
        let status = control(window, "Static", "", WS_VISIBLE);
        let [new, reply, react, expand, edit, delete, web, accept, close] = [
            tr!(comment_n),
            tr!(reply_b),
            tr!(react_r),
            tr!(show_replies),
            tr!(edit_f2),
            tr!(delete_del),
            tr!(web_f6),
            tr!(post),
            tr!(close),
        ]
        .map(|s| control(window, "Button", s, WS_TABSTOP));
        MoveWindow(label, 14, 12, 730, 24, 1);
        for h in [list.hwnd, picker.hwnd, reader, input] {
            MoveWindow(h, 14, 40, 730, 350, 1);
        }
        MoveWindow(status, 14, 398, 730, 54, 1);
        for (i, h) in [new, reply, react, expand, edit, delete, web, close]
            .iter()
            .enumerate()
        {
            MoveWindow(*h, 14 + i as i32 * 92, 458, 88, 32, 1);
        }
        MoveWindow(accept, 210, 458, 190, 32, 1);
        Self {
            window,
            browser,
            chat,
            generate,
            label,
            list,
            picker,
            filter,
            people,
            people_label,
            find,
            reader,
            input_label,
            input,
            status,
            new,
            reply,
            react,
            expand,
            edit,
            delete,
            web,
            accept,
            close,
        }
    }
    pub(super) unsafe fn error(self, msg: &str) {
        set(self.status, msg);
        Ui::notify(self.status, msg);
    }
    pub(super) unsafe fn mode(self, view: View, title: &str, write: bool) {
        if matches!(view, View::Picker | View::Sort | View::Find) {
            EnableWindow(self.accept, 1);
        }
        set(self.window, title);
        set(self.label, title);
        let list = view == View::List;
        if matches!(view, View::Picker | View::Sort) {
            self.picker.name(title);
        }
        for (h, show) in [
            (self.label, view != View::Write),
            (self.input_label, view == View::Write),
            (self.list.hwnd, list),
            (self.reader, view == View::Detail),
            (self.input, view == View::Write),
            (self.generate, view == View::Write),
            (self.picker.hwnd, matches!(view, View::Picker | View::Sort)),
            (self.find, view == View::Find),
            (self.filter, view == View::People),
            (self.people_label, view == View::People),
            (self.people.hwnd, view == View::People),
            (self.new, list && write),
            (self.reply, list),
            (self.react, list),
            (self.expand, list),
            (self.edit, list),
            (self.delete, list),
            (self.web, list),
            (
                self.accept,
                matches!(view, View::Write | View::Picker | View::Sort | View::Find),
            ),
            (self.close, true),
        ] {
            ShowWindow(h, if show { SW_SHOW } else { SW_HIDE });
        }
        set(
            self.accept,
            if view == View::Find {
                tr!(find)
            } else if matches!(view, View::Picker | View::Sort) {
                tr!(apply)
            } else {
                tr!(post_ctrl_enter)
            },
        );
        set(
            self.close,
            if view == View::Write {
                tr!(cancel)
            } else {
                tr!(close)
            },
        );
        SetFocus(self.field(view));
    }
    pub(super) fn field(self, view: View) -> HWND {
        match view {
            View::List => self.list.hwnd,
            View::Picker | View::Sort => self.picker.hwnd,
            View::People => self.people.hwnd,
            View::Find => self.find,
            View::Write => self.input,
            View::Detail => self.reader,
        }
    }
}
