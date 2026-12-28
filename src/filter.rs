use crate::{
    ui::{wide, BACK, DISMISS, RESTORE, SELECT},
    App,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::SystemInformation::GetLocalTime,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const OPTIONS: [&[&str]; 3] = [
    &["모든 사람", "나", "기타"],
    &["모든 게시물", "전체 공개", "친구만", "나만 보기"],
    &["모든 게시물", "내가 태그된 게시물만 표시"],
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Filter {
    year: usize,
    month: usize,
    day: usize,
    extra: [usize; 3],
}

impl Filter {
    pub fn active(self) -> bool {
        self != Self::default()
    }
    pub fn values(self) -> [String; 6] {
        let date = |value: usize, suffix: &str| {
            if value == 0 {
                String::new()
            } else {
                format!("{value}{suffix}")
            }
        };
        let option = |i: usize| {
            if self.extra[i] == 0 {
                String::new()
            } else {
                OPTIONS[i][self.extra[i]].to_string()
            }
        };
        [
            date(self.year, "년"),
            date(self.month, "월"),
            date(self.day, "일"),
            option(0),
            option(1),
            option(2),
        ]
    }
    pub fn description(self) -> String {
        let mut parts = self.values();
        for (i, x) in parts.iter_mut().enumerate() {
            if !x.is_empty() {
                *x = match i {
                    0 => tr!(calendar_year, self.year),
                    1 => tr!(label_month, self.month),
                    2 => tr!(label_day, self.day),
                    _ => display(x).to_string(),
                };
            }
        }
        parts
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn display(s: &str) -> &str {
    match s {
        "모든 사람" => tr!(everyone),
        "나" => tr!(me),
        "기타" => tr!(others),
        "모든 게시물" => tr!(all_posts),
        "전체 공개" => tr!(public),
        "친구만" => tr!(friends),
        "나만 보기" => tr!(only_me),
        "내가 태그된 게시물만 표시" => tr!(only_posts_i_m_tagged_in),
        _ => s,
    }
}
pub struct Dialog {
    pub window: HWND,
    labels: [HWND; 6],
    fields: [HWND; 6],
    buttons: [HWND; 3],
    current_year: usize,
    previous: HWND,
}

unsafe fn add(combo: HWND, text: &str) {
    SendMessageW(combo, CB_ADDSTRING, 0, wide(text).as_ptr() as isize);
}
unsafe fn index(combo: HWND) -> usize {
    SendMessageW(combo, CB_GETCURSEL, 0, 0).max(0) as usize
}
unsafe fn select(combo: HWND, i: usize) {
    SendMessageW(combo, CB_SETCURSEL, i, 0);
}

impl Dialog {
    pub unsafe fn new(window: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let mut labels = [std::ptr::null_mut(); 6];
        let mut fields = labels;
        for (i, title) in [
            tr!(label_year),
            tr!(month),
            tr!(day),
            tr!(posted_by),
            tr!(audience),
            tr!(tagged_posts),
        ]
        .iter()
        .enumerate()
        {
            let y = 18 + i as i32 * 48;
            labels[i] = control(window, "Static", title, WS_VISIBLE);
            fields[i] = control(
                window,
                "ComboBox",
                "",
                WS_TABSTOP | WS_VISIBLE | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            );
            MoveWindow(labels[i], 18, y + 3, 132, 26, 1);
            MoveWindow(fields[i], 154, y, 310, 300, 1);
        }
        let buttons = [tr!(apply), tr!(reset_filter), tr!(cancel)].map(|title| {
            control(
                window,
                "Button",
                title,
                WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
            )
        });
        let mut time = Default::default();
        GetLocalTime(&mut time);
        let current_year = time.wYear as usize;
        add(fields[0], tr!(any));
        for year in (1980..=current_year).rev() {
            add(fields[0], &tr!(calendar_year, year));
        }
        add(fields[1], tr!(any));
        for month in 1..=12 {
            add(fields[1], &tr!(label_month, month));
        }
        for (field, options) in fields[3..].iter().zip(OPTIONS) {
            for s in options {
                add(*field, display(s));
            }
        }
        Self {
            window,
            labels,
            fields,
            buttons,
            current_year,
            previous: std::ptr::null_mut(),
        }
    }
    unsafe fn year(&self) -> usize {
        match index(self.fields[0]) {
            0 => 0,
            n => self.current_year + 1 - n,
        }
    }
    unsafe fn update_dates(&self, day: usize) {
        let year = self.year();
        let month = self.fields[1];
        if year == 0 {
            select(month, 0);
        }
        EnableWindow(month, (year != 0) as i32);
        let days = match index(month) {
            0 => 0,
            2 if year.is_multiple_of(4)
                && (!year.is_multiple_of(100) || year.is_multiple_of(400)) =>
            {
                29
            }
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let field = self.fields[2];
        EnableWindow(field, (days > 0) as i32);
        SendMessageW(field, CB_RESETCONTENT, 0, 0);
        add(field, tr!(any));
        for n in 1..=days {
            add(field, &tr!(label_day, n));
        }
        select(field, day.min(days));
    }
    unsafe fn show(&mut self, main: HWND, own: bool, filter: Filter) {
        self.previous = GetFocus();
        select(
            self.fields[0],
            if filter.year == 0 {
                0
            } else {
                self.current_year + 1 - filter.year
            },
        );
        select(self.fields[1], filter.month);
        self.update_dates(filter.day);
        for (i, choice) in filter.extra.iter().enumerate() {
            for h in [self.fields[i + 3], self.labels[i + 3]] {
                ShowWindow(h, if own { SW_SHOW } else { SW_HIDE });
            }
            select(self.fields[i + 3], *choice);
        }
        let y = if own { 310 } else { 166 };
        for (i, &button) in self.buttons.iter().enumerate() {
            MoveWindow(button, 18 + i as i32 * 152, y, 140, 34, 1);
        }
        SetWindowPos(
            self.window,
            std::ptr::null_mut(),
            0,
            0,
            510,
            y + 104,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        EnableWindow(main, 0);
        ShowWindow(self.window, SW_SHOW);
        SetFocus(self.fields[0]);
    }
    unsafe fn read(&self) -> Filter {
        Filter {
            year: self.year(),
            month: index(self.fields[1]),
            day: index(self.fields[2]),
            extra: std::array::from_fn(|i| index(self.fields[i + 3])),
        }
    }
}

impl App {
    pub fn current_filter(&self) -> Filter {
        if let Some(a) = &self.author {
            a.filter
        } else if self.mine {
            self.mine_filter
        } else {
            Filter::default()
        }
    }
    pub unsafe fn open_filter(&mut self) {
        if self.author_url() == crate::MEMORIES {
            self.ui.announce(tr!(mem_no_filter), true);
            return;
        }
        if self
            .author_url()
            .starts_with("https://www.facebook.com/groups/")
        {
            self.ui.announce(tr!(no_filter_for_groups), true);
            return;
        }
        if self.author.is_none() && !self.mine {
            self.ui.announce(tr!(no_filter_on_home), true);
            return;
        }
        self.next_index = None;
        self.ui
            .filter
            .show(self.ui.main, self.author.is_none(), self.current_filter());
    }
    pub unsafe fn filter_message(&mut self, msg: &MSG) -> bool {
        let d = &self.ui.filter;
        let focus = GetFocus();
        let [apply, reset, cancel] = d.buttons;
        let button = match msg.message {
            BACK => cancel,
            DISMISS => msg.lParam as HWND,
            SELECT => {
                if d.fields[..2].contains(&(msg.lParam as HWND)) {
                    d.update_dates(index(d.fields[2]));
                }
                return true;
            }
            RESTORE if focus == d.window => {
                SetFocus(d.fields[0]);
                return true;
            }
            WM_KEYDOWN => {
                let key = msg.wParam as u16;
                if d.fields.contains(&focus)
                    && SendMessageW(focus, CB_GETDROPPEDSTATE, 0, 0) != 0
                    && matches!(key, VK_ESCAPE | VK_RETURN)
                {
                    return false;
                }
                match key {
                    VK_TAB => {
                        crate::ui::tab(d.window, focus);
                        return true;
                    }
                    VK_ESCAPE => cancel,
                    VK_RETURN if crate::ui::repeated(msg) => return true,
                    VK_RETURN if d.buttons.contains(&focus) => focus,
                    VK_RETURN => apply,
                    _ => return false,
                }
            }
            _ => return false,
        };
        if !d.buttons.contains(&button) {
            return false;
        }
        EnableWindow(self.ui.main, 1);
        ShowWindow(d.window, SW_HIDE);
        SetForegroundWindow(self.ui.main);
        if button == cancel {
            self.ui.restore(d.previous);
            if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE {
                self.play_back();
            }
            return true;
        }
        let filter = if button == reset {
            Filter::default()
        } else {
            d.read()
        };
        if let Some(author) = &mut self.author {
            author.filter = filter;
        } else if self.mine {
            self.mine_filter = filter;
        } else {
            return true;
        }
        trace!(
            "게시물 필터 변경 대상={} 사용={}",
            self.section(),
            filter.active()
        );
        self.posts.clear();
        self.ui.relabel(&[], 0, self.preview);
        SetFocus(self.ui.list);
        self.begin(false);
        true
    }
}
