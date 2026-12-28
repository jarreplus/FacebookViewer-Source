use super::*;
use windows_sys::Win32::Foundation::HWND;
const MINUTES: [u32; 5] = [0, 1, 3, 5, 10];
// Read the live Facebook header. Never open or mark notifications as read.
const BADGE: &str = r#"(()=>{
 if(location.origin!=='https://www.facebook.com'||document.querySelector('input[type=password]'))return null;
 const header=document.querySelector('[role=banner],header');
 if(!header)return null;
 const button=[...header.querySelectorAll('[role=button],button')].find(n=>n.getClientRects().length&&/^Messenger(?:$|[ ,，、])/i.test(n.getAttribute('aria-label')||''));
 const chats=button?Number(((button.getAttribute('aria-label')+' '+button.innerText).match(/\d+/)||['0'])[0]):null;
 for(const b of header.querySelectorAll('[aria-label]')){
  const label=b.getAttribute('aria-label').trim();
  if(!b.getClientRects().length || !/^(알림|Notifications?|通知|お知らせ)(?:[,，\s、:：]|$)/i.test(label))continue;
  const n=label.match(/\d+/);
  if(n)return [Number(n[0]),chats];
  if(/^(알림|Notifications?|通知|お知らせ)$/i.test(label)){
   const value=b.innerText?.trim().match(/^(\d+)\+?$/);
   return [value?Number(value[1]):0,chats];
  }
 }
 return null;
})()"#;

#[derive(serde::Serialize, serde::Deserialize, Copy, Clone)]
#[serde(default)]
pub struct Options {
    minutes: u32,
    startup: bool,
    pub(super) sound: bool,
    pub(super) voice: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            minutes: 3,
            startup: true,
            sound: true,
            voice: true,
        }
    }
}
type Counts = (u32, Option<u32>);
pub struct Watcher {
    chats: Option<u32>,
    pub options: Options,
    next: Instant,
    last: Option<u32>,
    pending: Option<(Instant, Receiver<Option<Counts>>)>,
    manual: bool,
    first: bool,
    retry_zero: bool,
    failures: u8,
}
impl Watcher {
    pub fn new(mut options: Options) -> Self {
        if !MINUTES.contains(&options.minutes) {
            options.minutes = Options::default().minutes;
        }
        Self {
            options,
            next: Instant::now(),
            last: None,
            chats: None,
            pending: None,
            manual: false,
            first: true,
            retry_zero: true,
            failures: 0,
        }
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.options);
    }
}
pub struct Controls {
    pub interval: HWND,
    label: HWND,
    buttons: [HWND; 3],
}
impl Controls {
    pub unsafe fn new(owner: HWND, control: impl Fn(HWND, &str, &str, u32) -> HWND) -> Self {
        let label = control(owner, "Static", tr!(na_interval), WS_VISIBLE);
        let interval = control(
            owner,
            "ComboBox",
            "",
            WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        );
        for n in MINUTES {
            let s = if n == 0 {
                tr!(na_off).into()
            } else {
                tr!(na_min, n)
            };
            SendMessageW(interval, CB_ADDSTRING, 0, wide(&s).as_ptr() as isize);
        }
        let buttons = [tr!(na_start), tr!(na_sound), tr!(na_voice)].map(|t| {
            control(
                owner,
                "Button",
                t,
                WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            )
        });
        Self {
            interval,
            label,
            buttons,
        }
    }
    pub unsafe fn layout(&self, y: i32) -> i32 {
        MoveWindow(self.label, 18, y + 4, 198, 24, 1);
        MoveWindow(self.interval, 220, y, 182, 175, 1);
        for (i, b) in self.buttons.iter().enumerate() {
            MoveWindow(*b, 18, y + 34 + 37 * i as i32, 384, 32, 1);
        }
        y + 34 + 37 * self.buttons.len() as i32
    }
    pub unsafe fn show(&self, options: Options) {
        SendMessageW(
            self.interval,
            CB_SETCURSEL,
            MINUTES
                .iter()
                .position(|v| *v == options.minutes)
                .unwrap_or(0),
            0,
        );
        for (b, on) in self
            .buttons
            .into_iter()
            .zip([options.startup, options.sound, options.voice])
        {
            SendMessageW(b, BM_SETCHECK, on as usize, 0);
        }
    }
    pub fn is_button(&self, h: isize) -> bool {
        self.buttons.contains(&(h as HWND))
    }
}
impl App {
    pub(super) unsafe fn update_alerts(&mut self) {
        let c = &self.ui.alerts;
        let [startup, sound, voice] = c.buttons.map(|b| SendMessageW(b, BM_GETCHECK, 0, 0) != 0);
        let Some(&minutes) = MINUTES.get(SendMessageW(c.interval, CB_GETCURSEL, 0, 0) as usize)
        else {
            return;
        };
        let options = Options {
            minutes,
            startup,
            sound,
            voice,
        };
        if settings::update(&self.settings, |s| s.alerts = options).is_err() {
            c.show(self.watcher.options);
            alert(self.ui.settings, tr!(na_failed));
            return;
        }
        let w = &mut self.watcher;
        if w.options.minutes != minutes {
            w.next = Instant::now();
            w.last = None;
            w.chats = None;
            w.pending = None;
            w.failures = 0;
        }
        w.options = options;
        trace!("알림 설정 주기분={minutes} 시작종={startup} 효과음={sound} 음성={voice}");
    }
    pub(super) unsafe fn read_badge(&mut self) {
        self.watcher.manual = true;
        self.watcher.next = Instant::now();
        self.poll_badge();
    }
    pub(super) unsafe fn poll_badge(&mut self) {
        let w = &mut self.watcher;
        if self.login || self.profile.is_none() || self.account_check.is_some() {
            if w.manual {
                w.manual = false;
                self.ui.error(tr!(na_unknown));
            }
            return;
        }
        let manual = w.manual;
        let o = w.options;
        let Some((start, rx)) = w.pending.take() else {
            if !manual && (w.next > Instant::now() || (o.minutes == 0 && (!w.first || !o.startup)))
            {
                return;
            }
            let page = self.author.as_ref().map_or(&self.web, |a| &a.previous_web);
            if let Ok(rx) = page.read_page(BADGE.to_owned()) {
                w.pending = Some((Instant::now(), rx));
                return;
            }
            w.manual = false;
            w.next = Instant::now() + Duration::from_secs(60);
            trace!("알림 수 조회 시작 실패");
            if manual {
                self.ui.error(tr!(na_unknown));
            }
            return;
        };
        let value = match rx.try_recv() {
            Ok(v) => v,
            Err(std::sync::mpsc::TryRecvError::Empty)
                if start.elapsed() < Duration::from_secs(5) =>
            {
                w.pending = Some((start, rx));
                return;
            }
            _ => None,
        };
        w.manual = false;
        let Some((count, chats)) = value else {
            w.failures = w.failures.saturating_add(1);
            w.next = Instant::now()
                + Duration::from_secs(if w.failures < 4 {
                    2
                } else {
                    60 * o.minutes.max(1) as u64
                });
            if w.failures >= 4 {
                w.first = false;
            }
            trace!(
                "알림 수 확인 불가 연속={} 경과ms={}",
                w.failures,
                start.elapsed().as_millis()
            );
            if manual {
                self.ui.error(tr!(na_unknown));
            }
            return;
        };
        if count == 0 && w.first && w.retry_zero && !manual && o.startup {
            w.retry_zero = false;
            w.next = Instant::now() + Duration::from_secs(2);
            return;
        }
        let first = w.first;
        w.first = false;
        w.failures = 0;
        w.next = Instant::now() + Duration::from_secs(60 * o.minutes as u64);
        let increased = w.last.replace(count).is_some_and(|old| count > old) && o.minutes > 0;
        let new_chat =
            chats.is_some_and(|v| w.chats.replace(v).is_some_and(|old| v > old)) && o.minutes > 0;
        let ring = (first && (count > 0 || chats.unwrap_or_default() > 0) && o.startup)
            || ((increased || new_chat) && o.sound);
        trace!("알림 수 확인 수={count} 시작={first} 증가={increased} 수동={manual} 종요청={ring} 경과ms={}",start.elapsed().as_millis());
        if ring && (!new_chat || increased || first) {
            self.play("notification.wav");
        }
        if new_chat && o.sound {
            self.play("message-in.wav");
        }
        if manual {
            alert(self.ui.main, &tr!(na_unread, count));
        } else if (increased || new_chat) && o.voice && self.ui.voice_enabled {
            let mut msg = if increased {
                tr!(na_new, count)
            } else {
                String::new()
            };
            if new_chat {
                msg.push_str(tr!(ms_new));
            }
            self.ui.announce(&msg, true);
        }
    }
}
