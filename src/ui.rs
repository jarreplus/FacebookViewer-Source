mod dialogs;
mod status;
use crate::feed::Post;
use crate::timeline::ContentList;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::NotifyWinEvent,
        Controls::{
            DRAWITEMSTRUCT, EM_SETSEL, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED,
            ODT_LISTBOX,
        },
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub(crate) fn repeated(msg: &MSG) -> bool {
    msg.message == WM_KEYDOWN && msg.lParam & (1 << 30) != 0
}

pub(crate) unsafe fn tab(window: HWND, focus: HWND) {
    let next = GetNextDlgTabItem(window, focus, (GetKeyState(VK_SHIFT as i32) < 0) as i32);
    if !next.is_null() {
        SetFocus(next);
    }
}

pub(crate) unsafe fn restore_focus(previous: HWND, fallback: HWND) {
    let target = if !previous.is_null()
        && IsWindowVisible(previous) != 0
        && IsWindowEnabled(previous) != 0
    {
        previous
    } else {
        fallback
    };
    SetFocus(target);
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub const FEED_READY: u32 = WM_APP + 28;
pub const RESIZE: u32 = WM_APP + 1;
pub const BACK: u32 = WM_APP + 2;
pub const OPEN: u32 = WM_APP + 3;
pub const SELECT: u32 = WM_APP + 4;
pub const RESTORE: u32 = WM_APP + 5;
pub const EDIT_CHANGED: u32 = WM_APP + 27;
pub const DISMISS: u32 = WM_APP + 6;

// LBS_HASSTRINGS exposes the complete item to MSAA and UI Automation.
// Some readers also monitor GDI. Keep each draw bounded and NUL-terminated,
// without discarding the rest of the label or splitting a UTF-16 pair.
unsafe fn draw_post(item: &DRAWITEMSTRUCT) {
    let selected = item.itemState & ODS_SELECTED != 0;
    let dc = item.hDC;
    let rect = &item.rcItem;
    let mut label = vec![0u16; 1];
    let mut count = 0;
    if item.itemID != u32::MAX {
        let index = item.itemID as usize;
        let len = SendMessageW(item.hwndItem, LB_GETTEXTLEN, index, 0);
        if len > 0 {
            label.resize(len as usize + 2, 0);
            let copied = SendMessageW(
                item.hwndItem,
                LB_GETTEXT,
                index,
                label.as_mut_ptr() as isize,
            );
            count = copied.clamp(0, len) as usize;
        }
    }
    let bg = SetBkColor(
        dc,
        GetSysColor(if selected {
            COLOR_HIGHLIGHT
        } else {
            COLOR_WINDOW
        }),
    );
    let fg = SetTextColor(
        dc,
        GetSysColor(if selected {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        }),
    );
    let mut start = 0;
    let mut x = rect.left + 3;
    loop {
        let mut end = (start + 512).min(count);
        if end < count && (0xd800..=0xdbff).contains(&label[end - 1]) {
            end -= 1;
        }
        let next = std::mem::replace(&mut label[end], 0);
        let part = label[start..].as_ptr();
        let size = (end - start) as i32;
        let flags = if start == 0 {
            ETO_OPAQUE | ETO_CLIPPED
        } else {
            ETO_CLIPPED
        };
        ExtTextOutW(dc, x, rect.top + 2, flags, rect, part, size as u32, null());
        if end == count {
            break;
        }
        let mut extent = SIZE::default();
        if GetTextExtentPoint32W(dc, part, size, &mut extent) == 0 {
            break;
        }
        x = x.saturating_add(extent.cx);
        label[end] = next;
        start = end;
    }
    SetTextColor(dc, fg);
    SetBkColor(dc, bg);
    if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
        DrawFocusRect(dc, rect);
    }
}

unsafe extern "system" fn proc(w: HWND, m: u32, p: usize, l: isize) -> isize {
    match m {
        WM_MEASUREITEM if l != 0 => {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType != ODT_LISTBOX {
                return DefWindowProcW(w, m, p, l);
            }
            item.itemHeight = 22;
            1
        }
        WM_DRAWITEM if l != 0 => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType != ODT_LISTBOX {
                return DefWindowProcW(w, m, p, l);
            }
            draw_post(item);
            1
        }
        WM_SETFOCUS => {
            PostMessageW(w, RESTORE, 0, 0);
            0
        }
        WM_COMMAND
            if (p >> 16) == EN_CHANGE as usize && (p & 0xffff) == crate::compose::BODY_ID =>
        {
            PostMessageW(w, EDIT_CHANGED, 0, l);
            0
        }
        WM_COMMAND if (p >> 16) == BN_CLICKED as usize && l != 0 => {
            PostMessageW(w, DISMISS, 0, l);
            0
        }
        WM_COMMAND if (p >> 16) == LBN_SELCHANGE as usize => {
            PostMessageW(w, SELECT, 0, l);
            0
        }
        WM_CLOSE => {
            PostMessageW(w, BACK, 0, 0);
            0
        }
        WM_SIZE => {
            PostMessageW(w, RESIZE, 0, 0);
            0
        }
        WM_COMMAND if (p >> 16) == LBN_DBLCLK as usize => {
            PostMessageW(w, OPEN, 0, 0);
            0
        }
        _ => DefWindowProcW(w, m, p, l),
    }
}

pub unsafe fn bounds(w: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(w, &mut r);
    (r.right, r.bottom)
}
pub unsafe fn alert(w: HWND, msg: &str) {
    MessageBoxW(
        w,
        wide(msg).as_ptr(),
        wide("Facebook Viewer").as_ptr(),
        MB_OK,
    );
}

pub struct Ui {
    pub discussion: crate::discussion::Dialog,
    pub post_actions: [HWND; 5],
    pub links: crate::links::Dialog,
    pub compose: crate::compose::Dialog,
    pub filter: crate::filter::Dialog,
    pub info: crate::info::Dialog,
    pub category: HWND,
    pub order: HWND,
    pub order_label: HWND,
    pub category_label: HWND,
    pub prompt: HWND,
    pub info_button: HWND,
    pub result_web: HWND,
    pub result_message: HWND,
    pub search: HWND,
    pub query: HWND,
    pub friends: HWND,
    pub search_submit: HWND,
    pub pages: HWND,
    pub groups: HWND,
    pub result_label: HWND,
    pub results: ContentList,
    pub search_close: HWND,
    pub search_status: HWND,
    search_previous: HWND,
    pub library: crate::library::Dialog,
    pub messenger: crate::messenger::Dialog,
    pub favorites: HWND,
    pub favorite_list: ContentList,
    pub favorite_close: HWND,
    favorite_label: HWND,
    favorite_previous: HWND,
    pub translator: crate::translation::Dialog,
    pub finder: crate::post_tools::Finder,
    pub settings: HWND,
    pub alerts: crate::watcher::Controls,
    pub sound: HWND,
    pub sound_folder: HWND,
    pub voice: HWND,
    pub voice_enabled: bool,
    pub full: HWND,
    pub clear_cache: HWND,
    pub language: HWND,
    pub diagnostics: HWND,
    pub auto_a: HWND,
    pub auto_s: HWND,
    pub logout: HWND,
    pub done: HWND,
    pub main: HWND,
    pub browser: HWND,
    pub menu: HWND,
    pub list: HWND,
    pub(crate) timeline: ContentList,
    pub notifications: bool,
    pub edit: HWND,
    pub help: HWND,
    pub close: HWND,
    pub author: HWND,
    author_list: bool,
    help_title: HWND,
    pub helping: bool,
    previous: HWND,
    labels: [HWND; 4],
    status: HWND,
    pub detail: bool,
    pub message: String,
}
impl Ui {
    pub unsafe fn new(voice_enabled: bool, language: crate::i18n::Language) -> Self {
        let instance = GetModuleHandleW(null());
        let class = wide("FacebookViewerWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let window = |title: &str| {
            CreateWindowExW(
                0,
                class.as_ptr(),
                wide(title).as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1120,
                800,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        let main = window(tr!(facebook_viewer_home));
        let browser = window(tr!(facebook_web));
        let make_dialog = |title: &str, width, height, owner| {
            CreateWindowExW(
                WS_EX_DLGMODALFRAME,
                class.as_ptr(),
                wide(title).as_ptr(),
                WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                width,
                height,
                owner,
                null_mut(),
                instance,
                null(),
            )
        };
        let dialog = |title: &str, w, h| make_dialog(title, w, h, main);
        let control = |owner, c: &str, name: &str, flags: u32| {
            let h = CreateWindowExW(
                0,
                wide(c).as_ptr(),
                wide(name).as_ptr(),
                WS_CHILD | flags,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                instance,
                null(),
            );
            SendMessageW(h, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 0);
            h
        };
        let discussion = crate::discussion::Dialog::new(
            dialog(tr!(comments_and_reactions), 780, 550),
            dialog(tr!(facebook_post_alt_f4_for_comments), 1040, 760),
            dialog(tr!(chatgpt_sign_in_or_verify_then_open), 1040, 760),
            control,
        );
        let links = crate::links::Dialog::new(dialog(tr!(post_links), 740, 490), control);
        let compose =
            crate::compose::Dialog::new(dialog(tr!(label_create_post), 720, 480), control);
        let filter = crate::filter::Dialog::new(dialog(tr!(post_filter), 510, 414), control);
        let info = crate::info::Dialog::new(
            dialog(tr!(info_title), 700, 465),
            dialog(crate::web_title(), 1050, 760),
            control,
        );
        let search = dialog("", 730, 500);
        let category_label = control(search, "Static", tr!(dir_kind), 0);
        let categories = control(
            search,
            "ComboBox",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        MoveWindow(category_label, 16, 10, 240, 22, 1);
        MoveWindow(categories, 16, 35, 254, 200, 1);
        let order_label = control(search, "Static", tr!(dir_order), 0);
        let order = control(
            search,
            "ComboBox",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        MoveWindow(order_label, 280, 10, 186, 22, 1);
        MoveWindow(order, 280, 35, 186, 190, 1);
        for name in [
            tr!(dir_default),
            tr!(dir_alpha),
            tr!(dir_visit),
            tr!(dir_new),
            tr!(dir_old),
        ] {
            SendMessageW(order, CB_ADDSTRING, 0, wide(name).as_ptr() as _);
        }
        let prompt = control(search, "Static", tr!(search), WS_VISIBLE);
        let query = control(
            search,
            "Edit",
            "",
            WS_TABSTOP | WS_BORDER | WS_VISIBLE | ES_AUTOHSCROLL as u32,
        );
        SendMessageW(
            query,
            windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT,
            160,
            0,
        );
        let friends = control(
            search,
            "Button",
            tr!(friends_list),
            WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        );
        let search_submit = control(
            search,
            "Button",
            tr!(search),
            WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        );
        let category = |label| {
            control(
                search,
                "Button",
                label,
                WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
            )
        };
        let pages = category(tr!(search_pages));
        let groups = category(tr!(search_groups));
        let result_label = control(search, "Static", tr!(people_results), WS_VISIBLE);
        let results = ContentList::new(search, "Results", tr!(people_results), || {
            control(
                search,
                "ListBox",
                "",
                WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WS_BORDER
                    | LBS_NOTIFY as u32
                    | LBS_NOINTEGRALHEIGHT as u32,
            )
        });
        let info_button = category(tr!(info_button));
        let result_web = category(tr!(web_f6));
        let result_message = category(tr!(ms_message_button));
        MoveWindow(result_message, 358, 410, 202, 32, 1);
        MoveWindow(info_button, 16, 410, 150, 32, 1);
        MoveWindow(result_web, 180, 410, 165, 32, 1);
        let search_status = control(search, "Static", "", WS_VISIBLE);
        let search_close = control(
            search,
            "Button",
            tr!(close),
            WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        );
        MoveWindow(prompt, 16, 10, 660, 22, 1);
        MoveWindow(query, 16, 35, 260, 30, 1);
        for (i, button) in [friends, search_submit, pages, groups].iter().enumerate() {
            MoveWindow(*button, 284 + 103 * i as i32, 35, 98, 30, 1);
        }
        MoveWindow(result_label, 16, 76, 660, 22, 1);
        MoveWindow(results.hwnd, 16, 100, 674, 255, 1);
        MoveWindow(search_status, 16, 365, 674, 36, 1);
        MoveWindow(search_close, 574, 410, 116, 32, 1);
        let finder = crate::post_tools::Finder::new(dialog(tr!(pt_find), 520, 208), control);
        let settings = dialog(tr!(facebook_viewer_settings), 440, 1);
        let favorites = dialog(tr!(favorite_timelines), 500, 420);
        let favorite_label = control(favorites, "Static", tr!(favorites), WS_VISIBLE);
        let favorite_list =
            ContentList::new(favorites, "Favorites", tr!(favorite_timelines), || {
                control(
                    favorites,
                    "ListBox",
                    "",
                    WS_VISIBLE
                        | WS_TABSTOP
                        | WS_VSCROLL
                        | WS_BORDER
                        | LBS_NOTIFY as u32
                        | LBS_NOINTEGRALHEIGHT as u32,
                )
            });
        let hints = control(
            favorites,
            "Static",
            tr!(enter_open_timeline_delete_remove_esc_close),
            WS_VISIBLE,
        );
        let favorite_close = control(
            favorites,
            "Button",
            tr!(close),
            WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
        );
        MoveWindow(favorite_label, 16, 12, 448, 22, 1);
        MoveWindow(favorite_list.hwnd, 16, 38, 448, 242, 1);
        MoveWindow(hints, 16, 290, 448, 24, 1);
        MoveWindow(favorite_close, 348, 326, 116, 32, 1);
        let option = |name, style: i32| {
            control(
                settings,
                "Button",
                name,
                WS_VISIBLE | WS_TABSTOP | style as u32,
            )
        };
        let sound = option(tr!(sounds), BS_AUTOCHECKBOX);
        let sound_folder = option(tr!(sound_folder), BS_PUSHBUTTON);
        let voice = option(tr!(spoken_announcements), BS_AUTOCHECKBOX);
        let alerts = crate::watcher::Controls::new(settings, control);
        let full = option(tr!(load_full_text_off_for_90_character), BS_AUTOCHECKBOX);
        let auto_a = option(tr!(auto_save_a_append_to_scrap_txt), BS_AUTOCHECKBOX);
        let auto_s = option(tr!(auto_save_s_new_file_per_post), BS_AUTOCHECKBOX);

        let clear_cache = option(tr!(clear_cache), BS_PUSHBUTTON);
        let language_label = control(settings, "Static", tr!(language), WS_VISIBLE);
        let language_box = control(
            settings,
            "ComboBox",
            "",
            WS_TABSTOP | WS_VISIBLE | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        for (index, (value, label)) in crate::i18n::OPTIONS.iter().enumerate() {
            SendMessageW(language_box, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
            if language == *value {
                SendMessageW(language_box, CB_SETCURSEL, index, 0);
            }
        }
        let translator = crate::translation::Dialog::new(
            dialog(tr!(gt_translate), 760, 500),
            dialog(tr!(gt_translate), 1120, 850),
            settings,
            control,
        );
        // Add new settings above this footer. Creation order also defines Tab order.
        let diagnostics = option(tr!(diagnostic_logging), BS_AUTOCHECKBOX);
        let logout = option(tr!(log_out_of_facebook), BS_PUSHBUTTON);
        let done = option(tr!(close), BS_PUSHBUTTON);
        let mut y = 10;
        let rows = |y: &mut i32, buttons: &[HWND]| {
            for b in buttons {
                MoveWindow(*b, 18, *y, 384, 32, 1);
                *y += 37;
            }
        };
        rows(&mut y, &[sound, sound_folder, voice]);
        y = alerts.layout(y);
        rows(&mut y, &[full, auto_a, auto_s, clear_cache]);
        MoveWindow(language_label, 18, y, 384, 24, 1);
        MoveWindow(language_box, 18, y + 25, 384, 190, 1);
        y += 57;
        translator.layout(y);
        y += 57;
        rows(&mut y, &[diagnostics, logout, done]);
        SetWindowPos(
            settings,
            null_mut(),
            0,
            0,
            440,
            y + 55,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let child = |c, name, flags| control(main, c, name, flags);
        let label = |s| child("Static", s, WS_VISIBLE);
        let listbox = |style: i32| {
            child(
                "ListBox",
                "",
                WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WS_BORDER
                    | (style | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            )
        };
        let heading = label(tr!(label_facebook_viewer_home));
        let m = label(tr!(menu));
        let menu = listbox(0);
        let t = label(tr!(timeline));
        let timeline = ContentList::new(main, "Timeline", tr!(home_timeline), || {
            listbox(LBS_OWNERDRAWFIXED | LBS_HASSTRINGS)
        });
        let list = timeline.hwnd;
        let d = child("Static", tr!(full_post), 0);
        let reader = || {
            child(
                "Edit",
                "",
                WS_VSCROLL
                    | WS_BORDER
                    | WS_TABSTOP
                    | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32,
            )
        };
        let edit = reader();
        let help_title = child("Static", tr!(help), 0);
        let help = reader();
        let author = child(
            "Button",
            tr!(author_timeline),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
        );
        let post_actions = [
            tr!(label_react_r),
            tr!(comments_c),
            tr!(comment_n),
            tr!(who_reacted_shift_r),
            tr!(delete_my_post_delete),
        ]
        .map(|name| child("Button", name, WS_TABSTOP | BS_PUSHBUTTON as u32));
        let close = child("Button", tr!(close), WS_TABSTOP | BS_PUSHBUTTON as u32);
        let instructions = crate::i18n::help_text()
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        SetWindowTextW(help, wide(&instructions).as_ptr());
        let status = label(tr!(starting));

        SendMessageW(menu, LB_ADDSTRING, 0, wide(tr!(home)).as_ptr() as _);
        SendMessageW(menu, LB_ADDSTRING, 0, wide(tr!(my_timeline)).as_ptr() as _);
        SendMessageW(
            menu,
            LB_ADDSTRING,
            0,
            wide(tr!(notifications)).as_ptr() as _,
        );
        for label in [tr!(dir_friends), tr!(dir_groups), tr!(ms_title)] {
            SendMessageW(menu, LB_ADDSTRING, 0, wide(label).as_ptr() as _);
        }
        SendMessageW(menu, LB_SETCURSEL, 0, 0);
        Self {
            discussion,
            post_actions,
            links,
            compose,
            filter,
            info,
            category: categories,
            order,
            order_label,
            category_label,
            prompt,
            info_button,
            result_web,
            result_message,
            search,
            query,
            friends,
            search_submit,
            pages,
            groups,
            result_label,
            results,
            search_close,
            search_status,
            search_previous: list,
            favorites,
            library: crate::library::Dialog::new(
                make_dialog(tr!(pt_saved), 720, 520, null_mut()),
                control,
            ),
            messenger: crate::messenger::Dialog::new(
                make_dialog(tr!(ms_title), 720, 510, null_mut()),
                control,
            ),
            favorite_list,
            favorite_close,
            favorite_label,
            favorite_previous: list,
            translator,
            finder,
            alerts,
            settings,
            sound,
            sound_folder,
            voice,
            voice_enabled,
            full,
            clear_cache,
            language: language_box,
            diagnostics,
            auto_a,
            auto_s,
            logout,
            done,
            main,
            browser,
            menu,
            list,
            timeline,
            notifications: false,
            edit,
            help,
            close,
            author,
            author_list: false,
            help_title,
            helping: false,
            previous: list,
            labels: [heading, m, t, d],
            status,
            detail: false,
            message: String::new(),
        }
    }
    pub unsafe fn layout(&self) {
        let (w, h) = bounds(self.main);
        let pad = 16;
        let side = (w / 6).clamp(70, 175);
        let put = |c, x, y, a: i32, b: i32| {
            MoveWindow(c, x, y, a.max(1), b.max(1), 1);
        };
        let [head, m, t, d] = self.labels;
        put(head, pad, 12, w - 32, 24);
        put(m, pad, 46, side, 22);
        let left = if self.author_list { pad } else { side + 32 };
        put(t, left, 46, w - left - pad, 22);
        put(self.menu, pad, 70, side, h - 145);
        put(
            self.list,
            left,
            70,
            w - left - pad,
            h - if self.author_list { 182 } else { 145 },
        );
        put(self.author, pad, h - 143, w - 32, 32);
        let step = ((w - 32) / (self.post_actions.len() as i32 + 1)).max(1);
        for (i, b) in self.post_actions.iter().enumerate() {
            put(*b, pad + i as i32 * step, h - 105, step - 6, 32);
        }
        put(d, pad, 46, w - 32, 22);
        put(self.edit, pad, 70, w - 32, h - 220);
        put(self.help_title, pad, 46, w - 32, 22);
        put(self.help, pad, 70, w - 32, h - 182);
        put(
            self.close,
            w - pad - step.min(116),
            h - 105,
            step.min(116),
            32,
        );
        put(self.status, pad, h - 64, w - 32, 60);
    }
    unsafe fn controls(&self) {
        let [_, m, t, d] = self.labels;
        let list = !self.helping && !self.detail;
        for b in self.post_actions {
            ShowWindow(
                b,
                if self.detail && !self.helping && IsWindowEnabled(b) != 0 {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
        for (hwnd, visible) in [
            (m, list && !self.author_list),
            (self.menu, list && !self.author_list),
            (t, list),
            (self.list, list),
            (d, self.detail && !self.helping),
            (self.edit, self.detail && !self.helping),
            (self.author, self.detail && !self.helping),
            (self.help_title, self.helping),
            (self.help, self.helping),
            (self.close, !list || self.author_list),
        ] {
            ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
    pub fn reading_control(&self) -> HWND {
        if self.helping {
            self.help
        } else if self.detail {
            self.edit
        } else {
            self.list
        }
    }
    pub unsafe fn restore(&self, previous: HWND) {
        restore_focus(previous, self.reading_control());
    }
    pub unsafe fn show_help(&mut self, open: bool) {
        if self.helping == open {
            return;
        }
        self.helping = open;
        if open {
            self.previous = GetFocus();
            if !self.post_actions.contains(&self.previous)
                && ![self.list, self.menu, self.edit, self.author, self.close]
                    .contains(&self.previous)
            {
                self.previous = self.list;
            }
        }
        self.controls();
        if open {
            SetWindowTextW(
                self.status,
                wide(if self.voice_enabled {
                    tr!(arrows_read_ctrl_a_select_all_ctrl)
                } else {
                    ""
                })
                .as_ptr(),
            );
            SetFocus(self.help);
            SendMessageW(self.help, EM_SETSEL, 0, 0);
            SendMessageW(
                self.help,
                windows_sys::Win32::UI::Controls::EM_SCROLLCARET,
                0,
                0,
            );
        } else {
            self.restore(self.previous);
            self.timeline_status(&self.message.clone(), false);
        }
    }
    pub unsafe fn timeline_top(&self) -> usize {
        self.timeline.top()
    }
    pub unsafe fn restore_top(&self, index: usize) {
        self.timeline.restore_top(index);
    }
    pub unsafe fn selected(&self) -> usize {
        if self.notifications && self.detail {
            return 0;
        }
        let index = self.timeline.index();
        if index == usize::MAX {
            0
        } else {
            index
        }
    }
    pub unsafe fn select_next(&self, index: usize) {
        self.timeline.select(index);
        if !self.timeline.managed() && self.timeline.index() == index {
            NotifyWinEvent(
                EVENT_OBJECT_SELECTION,
                self.list,
                OBJID_CLIENT,
                index as i32 + 1,
            );
        }
    }
    pub unsafe fn extend(&self, posts: &[Post], preview: bool) {
        for p in posts {
            self.timeline.push(&p.label(preview));
        }
    }
    pub unsafe fn update_post(&self, posts: &[Post], index: usize, preview: bool) {
        if self.notifications {
            return;
        }
        if let Some(p) = posts.get(index) {
            if !self.timeline.replace(index, &p.label(preview)) {
                let top = self.timeline_top();
                self.relabel(posts, self.selected(), preview);
                self.restore_top(top);
            }
        }
    }
    pub unsafe fn relabel(&self, posts: &[Post], pos: usize, preview: bool) {
        if !self.timeline.managed() {
            SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        }
        self.timeline.clear();
        self.extend(posts, preview);
        self.timeline.select(pos);
        if !self.timeline.managed() {
            SendMessageW(self.list, WM_SETREDRAW, 1, 0);
            InvalidateRect(self.list, null(), 1);
        }
    }
    pub unsafe fn fill(&self, posts: &[Post], pos: usize, preview: bool) {
        self.relabel(posts, pos, preview);
        if !posts.is_empty() && !self.timeline.managed() {
            NotifyWinEvent(
                EVENT_OBJECT_SELECTION,
                self.list,
                OBJID_CLIENT,
                pos as i32 + 1,
            );
        }
    }
    pub unsafe fn action_labels(&self, p: &Post) {
        let react = if p.reacted.is_empty() {
            tr!(label_react_r).to_owned()
        } else {
            tr!(react_r_current, crate::i18n::reaction(&p.reacted))
        };
        let comments = if p.comments.is_empty() {
            tr!(comments_c).to_owned()
        } else {
            tr!(view_c, p.comments)
        };
        SetWindowTextW(self.post_actions[0], wide(&react).as_ptr());
        SetWindowTextW(self.post_actions[1], wide(&comments).as_ptr());
    }
    pub unsafe fn content(&mut self, post: Option<&Post>) {
        self.detail = post.is_some();
        self.controls();
        if let Some(p) = post {
            self.action_labels(p);
            let name = p.author.replace('&', "&&");
            SetWindowTextW(self.author, wide(&tr!(view_s_timeline, name)).as_ptr());
            SetWindowTextW(
                self.edit,
                wide(&p.detail().replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr(),
            );
            SetFocus(self.edit);
            SendMessageW(self.edit, EM_SETSEL, 0, 0);
            self.say(tr!(full_post));
        } else {
            SetWindowTextW(self.edit, wide("").as_ptr());
            SetFocus(self.list);
            self.say(if self.notifications {
                tr!(notifications_list)
            } else {
                tr!(posts)
            });
        }
    }
    pub unsafe fn author_section(&mut self, name: &str, memories: bool) {
        self.notifications = false;
        self.author_list = true;
        let title = if memories {
            tr!(memories).to_string()
        } else {
            tr!(label_s_timeline, name)
        };
        self.timeline.name(&title);
        SetWindowTextW(
            self.labels[0],
            wide(if memories {
                tr!(memories)
            } else {
                tr!(facebook_viewer_author)
            })
            .as_ptr(),
        );
        SetWindowTextW(self.labels[2], wide(&title.replace('&', "&&")).as_ptr());
        SetWindowTextW(
            self.main,
            wide(&format!("Facebook Viewer — {title}")).as_ptr(),
        );
        self.controls();
        self.layout();
    }
    pub unsafe fn section(&mut self, mine: bool) {
        self.section_title(
            if mine { tr!(my_timeline) } else { tr!(home) },
            if mine {
                tr!(my_posts)
            } else {
                tr!(home_timeline)
            },
            false,
        );
    }
    pub unsafe fn section_title(&mut self, name: &str, list: &str, notifications: bool) {
        self.notifications = notifications;
        self.author_list = false;
        self.controls();
        self.layout();
        self.timeline.name(list);
        SetWindowTextW(
            self.labels[0],
            wide(&format!("Facebook Viewer    /    {name}")).as_ptr(),
        );
        SetWindowTextW(self.labels[2], wide(list).as_ptr());
        SetWindowTextW(
            self.main,
            wide(&format!("Facebook Viewer — {name}")).as_ptr(),
        );
    }
    pub unsafe fn open_scrap_folder(&self, profile: Option<&crate::scrap::Profile>) {
        let dir = match crate::scrap::directory(profile) {
            Ok(dir) => dir,
            Err(e) => {
                trace!("스크랩 폴더 준비 실패 오류={:?}", e.kind());
                return alert(self.main, &tr!(cannot_prepare_save_folder, e));
            }
        };
        Self::open_folder(self.main, &dir, "스크랩");
    }
    pub(crate) unsafe fn open_folder(owner: HWND, dir: &std::path::Path, kind: &str) {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let result = ShellExecuteW(
            owner,
            wide("open").as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as usize;
        if result <= 32 {
            trace!("{kind} 폴더 열기 실패 코드={result}");
            alert(owner, tr!(cannot_open_folder_in_explorer));
        } else {
            trace!("{kind} 폴더 열기 요청 성공");
        }
    }
}
