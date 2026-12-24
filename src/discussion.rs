use crate::timeline::ContentList;
use crate::{ui::*, App, Favorite, Favorites, Web};
use serde::Deserialize;
use std::{
    collections::HashSet,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Controls::EM_SETSEL, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const SHOW_REACTORS: u16 = 0x100;
const REACTIONS: [&str; 7] = [
    "좋아요",
    "최고예요",
    "힘내요",
    "웃겨요",
    "멋져요",
    "슬퍼요",
    "화나요",
];
const FIND: u16 = 0x101;
const SORT: u16 = 0x102;
fn order() -> [&'static str; 3] {
    [
        tr!(facebook_order),
        tr!(newest_by_displayed_time),
        tr!(most_reactions),
    ]
}
#[derive(Clone, Deserialize)]
struct Comment {
    id: String,
    parent: String,
    name: String,
    url: String,
    body: String,
    time: String,
    count: String,
    more: String,
    can_reply: bool,
    mine: bool,
    source: String,
    links: Vec<crate::feed::Link>,
    reacted: String,
    age: Option<u64>,
    score: u64,
}
impl Comment {
    fn person(&self) -> Favorite {
        Favorite {
            name: self.name.clone(),
            url: self.url.clone(),
        }
    }
    fn label(&self, parent: Option<&Comment>, expanded: bool) -> String {
        let mut fields = vec![];
        if self.mine {
            fields.push(
                if self.parent.is_empty() {
                    tr!(my_comment)
                } else {
                    tr!(my_reply)
                }
                .into(),
            );
        }
        if !self.parent.is_empty() {
            fields.push(
                parent
                    .map(|p| tr!(reply_to, p.name))
                    .unwrap_or_else(|| tr!(reply).into()),
            );
        }
        fields.extend([
            self.name.clone(),
            crate::i18n::timestamp(&self.time).into_owned(),
            self.body.split_whitespace().collect::<Vec<_>>().join(" "),
            self.count.clone(),
        ]);
        if !self.links.is_empty() {
            fields.push(tr!(links, self.links.len()));
        }
        if !self.reacted.is_empty() {
            fields.push(tr!(my_reaction, crate::i18n::reaction(&self.reacted)));
        }
        if expanded {
            fields.push(tr!(replies_expanded).into())
        } else if !self.more.is_empty() {
            fields.push(self.more.clone())
        }
        fields.retain(|s| !s.is_empty());
        fields.join(", ")
    }
}

#[derive(Deserialize)]
struct Reactor {
    name: String,
    url: String,
    kind: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Report {
    state: String,
    rows: Vec<Comment>,
    count: String,
    write: bool,
    choices: Vec<String>,
    current: String,
    added: String,
    people: Vec<Reactor>,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    List,
    Detail,
    Write,
    Picker,
    Sort,
    Find,
    People,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Load,
    Next,
    Children,
    NewComment,
    OpenRoster,
    SwitchRoster,
    Roster,
    ScrollRoster,
    MorePeople,
    CloseRoster,
    Manage,
    Edit,
    SelectEdit,
    Replace,
    SaveEdit,
    Edited,
    Delete,
    ConfirmDelete,
    Deleted,
    Hover,
    Picker,
    Aim,
    React,
    Reacted,
    Dismiss,
    More,
    Expand,
    Prepare,
    Insert,
    Submit,
    Sent,
}
impl Op {
    fn wire(self) -> &'static str {
        match self {
            Self::Load => "read",
            Self::Next => "read",
            Self::Children => "read",
            Self::NewComment => "read",
            Self::OpenRoster => "openRoster",
            Self::SwitchRoster => "switchRoster",
            Self::Roster => "roster",
            Self::ScrollRoster => "scrollRoster",
            Self::MorePeople => "roster",
            Self::CloseRoster => "closeRoster",
            Self::Manage => "manage",
            Self::Edit => "edit",
            Self::SelectEdit => "selectEdit",
            Self::Replace => "replace",
            Self::SaveEdit => "saveEdit",
            Self::Edited => "edited",
            Self::Delete => "delete",
            Self::ConfirmDelete => "confirmDelete",
            Self::Deleted => "deleted",
            Self::Hover => "hover",
            Self::Picker => "picker",
            Self::Aim => "aim",
            Self::React => "react",
            Self::Reacted => "reacted",
            Self::Dismiss => "dismiss",
            Self::More => "more",
            Self::Expand => "expand",
            Self::Prepare => "prepare",
            Self::Insert => "insert",
            Self::Submit => "submit",
            Self::Sent => "sent",
        }
    }
    fn writes(self) -> bool {
        matches!(
            self,
            Self::Submit | Self::React | Self::SaveEdit | Self::ConfirmDelete
        )
    }
}
struct Job {
    op: Op,
    start: Instant,
    tried_menu: bool,
    rx: Option<Receiver<Option<Report>>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Management {
    Edit,
    Delete,
}

pub struct Discussion {
    notice: Option<(String, String)>,
    post: crate::Post,
    own: String,
    management: Option<Management>,
    original: String,
    web: Option<Web>,
    previous: HWND,
    url: String,
    author: String,
    entry: u16,
    view: View,
    rows: Vec<Comment>,
    visible: Vec<usize>,
    expanded: HashSet<String>,
    write: bool,
    job: Option<Job>,
    target: String,
    current: String,
    choices: Vec<String>,
    value: String,
    // A timeout after a mutation is not proof of failure. Never resubmit on a timer.
    uncertain: bool,
    mutation: Option<u64>,
    web_open: bool,
    people: Vec<Reactor>,
    tab: usize,
    sort: usize,
    query: String,
}

#[derive(Clone, Copy)]
pub struct Dialog {
    pub window: HWND,
    pub browser: HWND,
    pub chat: HWND,
    generate: HWND,
    label: HWND,
    list: ContentList,
    reader: HWND,
    input_label: HWND,
    input: HWND,
    picker: ContentList,
    filter: HWND,
    find: HWND,
    people: ContentList,
    people_label: HWND,
    status: HWND,
    new: HWND,
    reply: HWND,
    react: HWND,
    expand: HWND,
    edit: HWND,
    delete: HWND,
    web: HWND,
    accept: HWND,
    close: HWND,
}

unsafe fn set(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
pub(crate) unsafe fn text(h: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
pub(crate) unsafe fn confirm(owner: HWND, msg: &str) -> bool {
    MessageBoxW(
        owner,
        wide(msg).as_ptr(),
        wide("Facebook Viewer").as_ptr(),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
    ) == IDYES
}
mod controls;
mod dialog;
mod drafts;
mod editor;
mod reactions;
mod request;
mod results;
impl Discussion {
    unsafe fn ensure_web(
        &mut self,
        d: Dialog,
        settings: &std::path::Path,
    ) -> Result<(), &'static str> {
        if self.web.is_none() {
            self.web = Some(open_post(d, settings, &self.url)?);
        }
        Ok(())
    }
    unsafe fn availability(&self, d: Dialog) {
        let row = self.selected(d);
        let mine = row.is_some_and(|r| r.mine);
        EnableWindow(d.react, row.is_some() as i32);
        EnableWindow(d.reply, row.is_some_and(|r| r.can_reply) as i32);
        EnableWindow(d.expand, row.is_some() as i32);
        for b in [d.edit, d.delete] {
            EnableWindow(b, mine as i32);
        }
    }
    fn begin(&mut self, op: Op) {
        self.job = Some(Job {
            op,
            start: Instant::now(),
            tried_menu: false,
            rx: None,
        });
    }
    fn selected(&self, d: Dialog) -> Option<&Comment> {
        self.visible
            .get(unsafe { d.list.index() })
            .and_then(|i| self.rows.get(*i))
    }
    fn who(&self) -> String {
        self.rows
            .iter()
            .find(|r| r.id == self.target)
            .map(|r| tr!(comment_by, r.name))
            .unwrap_or_else(|| tr!(post_by, self.author))
    }
    unsafe fn fill(&mut self, d: Dialog, keep: &str) {
        let old = d.list.index();
        let top = d.list.top();
        d.list.clear();
        self.visible.clear();
        let mut selected = None;
        let by_id: std::collections::HashMap<_, _> =
            self.rows.iter().map(|row| (row.id.as_str(), row)).collect();
        let parents: HashSet<_> = self
            .rows
            .iter()
            .filter(|row| !row.parent.is_empty())
            .map(|row| row.parent.as_str())
            .collect();
        for i in self.ordered() {
            let row = &self.rows[i];
            if !row.parent.is_empty() && !self.expanded.contains(&row.parent) {
                continue;
            }
            let parent = by_id.get(row.parent.as_str()).copied();
            let expanded = self.expanded.contains(&row.id);
            let mut name = row.label(parent, expanded);
            if !expanded && row.more.is_empty() && parents.contains(row.id.as_str()) {
                name.push_str(tr!(replies_collapsed));
            }
            if d.list.push(&name) {
                if row.id == keep {
                    selected = Some(self.visible.len());
                }
                self.visible.push(i);
            }
        }
        if !self.visible.is_empty() {
            d.list.restore_top(top);
            d.list.select(selected.unwrap_or(if old == usize::MAX {
                0
            } else {
                old.min(self.visible.len() - 1)
            }));
        }
        // Programmatic selection does not post a selection notification.
        self.availability(d);
    }
    unsafe fn show_list(&mut self, ui: &Ui) {
        let d = ui.discussion;
        self.view = View::List;
        self.management = None;
        self.original.clear();
        self.availability(d);
        d.mode(self.view, &tr!(comments_on_s_post, self.author), self.write);
    }
    unsafe fn list(&mut self, ui: &Ui) {
        self.show_list(ui);
        ui.feedback(ui.discussion.status, tr!(enter_read_r_react_shift_r_people));
    }
    unsafe fn back(&mut self, ui: &Ui) -> bool {
        let d = ui.discussion;
        if self.job.is_some() {
            if self.uncertain {
                ui.feedback(d.status, tr!(checking_result));
                return false;
            }
            let stage = self.job.take().unwrap().op;
            if matches!(
                stage,
                Op::Roster
                    | Op::OpenRoster
                    | Op::SwitchRoster
                    | Op::ScrollRoster
                    | Op::MorePeople
                    | Op::CloseRoster
            ) {
                return self.leave_people(ui);
            }
            if stage == Op::Dismiss {
                return true;
            }
            if self.view == View::Write {
                EnableWindow(d.input, 1);
                EnableWindow(d.accept, 1);
                SetFocus(d.input);
                ui.feedback(d.status, tr!(posting_canceled));
                return false;
            }
            if self.entry == VK_C && !self.rows.is_empty() {
                if matches!(stage, Op::Picker | Op::Hover | Op::Aim | Op::React) {
                    self.begin(Op::Dismiss);
                }
                self.list(ui);
                return false;
            }
            return true;
        }
        if self.view == View::Write {
            if text(d.input).replace("\r\n", "\n").trim() != self.original.trim()
                && !confirm(d.window, tr!(discard_draft_and_return))
            {
                return false;
            }
            set(d.input, "");
            self.value.clear();
            self.uncertain = false;
        }
        if self.view == View::People {
            return self.leave_people(ui);
        }
        if self.entry != VK_C || self.view == View::List {
            return true;
        }
        self.list(ui);
        false
    }
    fn ordered(&self) -> Vec<usize> {
        let mut roots: Vec<_> = (0..self.rows.len())
            .filter(|&i| self.rows[i].parent.is_empty())
            .collect();
        match self.sort {
            1 => roots.sort_by_key(|&i| self.rows[i].age.unwrap_or(u64::MAX)),
            2 => roots.sort_by_key(|&i| std::cmp::Reverse(self.rows[i].score)),
            _ => {}
        }
        let mut children = std::collections::HashMap::<&str, Vec<usize>>::new();
        for (i, row) in self.rows.iter().enumerate() {
            if !row.parent.is_empty() {
                children.entry(&row.parent).or_default().push(i);
            }
        }
        let mut order = Vec::with_capacity(self.rows.len());
        for i in roots {
            order.push(i);
            if let Some(group) = children.get(self.rows[i].id.as_str()) {
                order.extend_from_slice(group);
            }
        }
        order
    }
    unsafe fn find_next(&mut self, ui: &Ui, backward: bool) {
        let d = ui.discussion;
        let needle = self.query.to_lowercase();
        let start = self.visible.get(d.list.index()).copied().unwrap_or(0);
        let sequence = self.ordered();
        let pos = sequence.iter().position(|i| *i == start).unwrap_or(0);
        for offset in 1..=sequence.len() {
            let i = sequence[(pos
                + if backward {
                    sequence.len() - offset
                } else {
                    offset
                })
                % sequence.len()];
            let r = &self.rows[i];
            if r.name.to_lowercase().contains(&needle) || r.body.to_lowercase().contains(&needle) {
                let id = r.id.clone();
                if !r.parent.is_empty() {
                    self.expanded.insert(r.parent.clone());
                }
                self.fill(d, &id);
                SetFocus(d.list.hwnd);
                ui.feedback(d.status, &tr!(label_match_at_item, d.list.index() + 1));
                return;
            }
        }
        d.error(tr!(no_matches_in_loaded_comments_or_replies));
    }
    unsafe fn refresh(&mut self, ui: &Ui) {
        let d = ui.discussion;
        let Some(web) = self.web.as_ref() else {
            return;
        };
        if web
            .view
            .Navigate(&windows::core::HSTRING::from(&self.url))
            .is_ok()
        {
            self.begin(Op::Load);
            ui.feedback(d.status, tr!(label_refreshing_comments));
        } else {
            d.error(tr!(cannot_refresh));
        }
    }
}

unsafe fn open_post(d: Dialog, settings: &std::path::Path, url: &str) -> Result<Web, &'static str> {
    if !url.starts_with("https://www.facebook.com/") {
        return Err(tr!(no_verified_link_check_with_f6));
    }
    let web = Web::facebook(d.browser, settings).map_err(|_| tr!(cannot_prepare_facebook))?;
    web.navigate(false, url)
        .map_err(|_| tr!(cannot_open_original))?;
    Ok(web)
}

impl App {
    pub unsafe fn start_discussion(&mut self, entry: u16) {
        self.start_thread(entry, None);
    }
    pub(super) unsafe fn start_notice_discussion(
        &mut self,
        web: Web,
        target: String,
        parent: String,
    ) {
        self.start_thread(VK_C, Some((web, target, parent)));
    }
    unsafe fn start_thread(&mut self, entry: u16, notice: Option<(Web, String, String)>) {
        if self.discussion.is_some() {
            return;
        }
        let index = if notice.is_some() {
            0
        } else {
            self.ui.selected()
        };
        let Some(post) = self.posts.get(index) else {
            return;
        };
        let d = self.ui.discussion;
        let previous = GetFocus();
        let mut wanted = None;
        let web = if let Some((web, id, parent)) = notice {
            wanted = Some((id, parent));
            Some(web)
        } else if matches!(entry, VK_R | VK_N) {
            None
        } else {
            match open_post(d, &self.settings, &post.url) {
                Ok(web) => Some(web),
                Err(msg) => return alert(self.ui.main, msg),
            }
        };
        let own = self
            .profile
            .as_ref()
            .and_then(|p| p.url())
            .unwrap_or_default();
        let mut s = Discussion {
            notice: wanted,
            post: post.clone(),
            own,
            management: None,
            original: String::new(),
            web,
            previous,
            url: post.url.clone(),
            author: post.author.clone(),
            entry,
            view: View::List,
            rows: vec![],
            visible: vec![],
            expanded: HashSet::new(),
            write: false,
            job: None,
            target: String::new(),
            current: String::new(),
            choices: vec![],
            value: String::new(),
            uncertain: false,
            mutation: None,
            web_open: false,
            people: vec![],
            tab: 0,
            sort: 0,
            query: String::new(),
        };
        self.next_index = None;
        d.list.clear();
        s.availability(d);
        // Prepare the correct pane while hidden, so no stale comment list receives focus.
        match entry {
            VK_N => s.compose(&self.ui, String::new()),
            VK_R => s.choose_reaction(&self.ui, post.reacted.clone()),
            SHOW_REACTORS => {
                s.view = View::People;
                SendMessageW(d.filter, CB_RESETCONTENT, 0, 0);
                d.people.clear();
                d.mode(s.view, tr!(people_who_reacted_to_the_post), false);
                s.begin(Op::OpenRoster);
                self.ui.feedback(d.status, tr!(loading_people));
            }
            _ => {
                s.begin(Op::Load);
                if s.notice.is_none() {
                    self.play("loading.wav");
                }
                d.mode(View::List, &tr!(post_by, s.author), false);
                self.ui.feedback(d.status, tr!(loading_post_and_comments));
            }
        }
        EnableWindow(self.ui.main, 0);
        ShowWindow(d.window, SW_SHOW);
        SetForegroundWindow(d.window);
        SetFocus(d.field(s.view));
        trace!("게시물 상호작용 창 열기");
        self.discussion = Some(s);
    }
    unsafe fn end_discussion(&mut self, s: Discussion) {
        let d = self.ui.discussion;
        set(d.input, "");
        set(d.reader, "");
        set(d.find, "");
        d.people.clear();
        EnableWindow(d.input, 1);
        EnableWindow(d.accept, 1);
        d.list.clear();
        ShowWindow(d.browser, SW_HIDE);
        EnableWindow(self.ui.main, 1);
        ShowWindow(d.window, SW_HIDE);
        SetForegroundWindow(self.ui.main);
        self.ui.restore(s.previous);
        trace!("게시물 상호작용 창 닫기");
    }
    pub unsafe fn return_discussion(&mut self, changed: bool) {
        let d = self.ui.discussion;
        let Some(s) = self.discussion.as_mut() else {
            return;
        };
        if changed {
            EnableWindow(d.window, 1);
            if s.view == View::Write && GetWindowTextLengthW(d.input) > 0 {
                set(d.reader, &text(d.input));
                set(d.input, "");
                s.web_open = false;
                s.web = None;
                s.entry = VK_N;
                s.view = View::Detail;
                d.mode(
                    s.view,
                    tr!(account_changed_or_unknown_copy_draft_then),
                    false,
                );
                SetForegroundWindow(d.window);
                SetFocus(d.reader);
                return;
            }
            let session = self.discussion.take().unwrap();
            self.end_discussion(session);
            SetFocus(self.ui.list);
            return;
        }
        s.web_open = false;
        ShowWindow(d.browser, SW_HIDE);
        EnableWindow(d.window, 1);
        SetForegroundWindow(d.window);
        SetFocus(d.field(s.view));
        self.ui.feedback(
            d.status,
            if s.view == View::Write {
                tr!(back_to_draft)
            } else {
                tr!(comments_press_f5_to_refresh)
            },
        );
    }
}
