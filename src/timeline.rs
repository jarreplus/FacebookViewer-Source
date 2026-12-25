//! The WPF island owns only presentation. The Rust UI thread owns all data and commands.
use std::cell::OnceCell;
use windows::core::{w, HSTRING};
use windows::Win32::System::ClrHosting::*;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

// The managed delegate remains rooted for the lifetime of the HwndSource.
// Calls are synchronous and text pointers are valid only for the duration of a call.
type Command = unsafe extern "system" fn(i32, i32, *const u16) -> i32;
#[repr(C)]
#[derive(Default)]
struct Bridge {
    hwnd: HWND,
    command: Option<Command>,
}
thread_local! {
    static RUNTIME: OnceCell<Option<ICLRRuntimeHost>>=const {OnceCell::new()};
}
unsafe fn start_host() -> Option<ICLRRuntimeHost> {
    let meta: ICLRMetaHost = CLRCreateInstance(&CLSID_CLRMetaHost).ok()?;
    let runtime: ICLRRuntimeInfo = meta.GetRuntime(w!("v4.0.30319")).ok()?;
    let host: ICLRRuntimeHost = runtime.GetInterface(&CLRRuntimeHost).ok()?;
    host.Start().ok()?;
    Some(host)
}
#[derive(Clone, Copy)]
pub struct ContentList {
    pub hwnd: HWND,
    command: Option<Command>,
}
impl ContentList {
    pub unsafe fn new(parent: HWND, id: &str, name: &str, fallback: impl FnOnce() -> HWND) -> Self {
        let list = Self::create(parent, id).unwrap_or_else(|| Self {
            hwnd: fallback(),
            command: None,
        });
        list.name(name);
        trace!("목록 종류={id} WPF 사용={}", list.managed());
        list
    }
    pub fn managed(self) -> bool {
        self.command.is_some()
    }
    unsafe fn create(parent: HWND, id: &str) -> Option<Self> {
        let dll = std::env::current_exe()
            .ok()?
            .with_file_name("ViewerTimeline.dll");
        if !dll.is_file() {
            return None;
        }
        let host = RUNTIME.with(|cell| cell.get_or_init(|| start_host()).clone())?;
        let mut bridge = Bridge::default();
        let args = format!(
            "{} {} {id}",
            parent as isize,
            (&mut bridge as *mut Bridge) as isize
        );
        let result = host.ExecuteInDefaultAppDomain(
            &HSTRING::from(dll.as_os_str()),
            w!("ViewerTimeline.Host"),
            w!("CreateList"),
            &HSTRING::from(args),
        );
        if !matches!(result, Ok(0)) || bridge.hwnd.is_null() {
            trace!(
                "WPF 목록 초기화 실패 코드={:?}",
                result.map_err(|e| e.code())
            );
            return None;
        }
        Some(Self {
            hwnd: bridge.hwnd,
            command: Some(bridge.command?),
        })
    }
    unsafe fn call(&self, op: i32, index: usize, text: Option<&str>) -> i32 {
        let buf = text.map(crate::ui::wide);
        let ptr = buf.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        if let Some(command) = self.command {
            let result = command(op, index as i32, ptr);
            if result == -2 {
                trace!("WPF 목록 처리 실패 동작={op}");
            }
            return result;
        }
        let message = match op {
            0 => LB_GETCURSEL,
            1 => LB_RESETCONTENT,
            2 => LB_ADDSTRING,
            3 => LB_SETCURSEL,
            4 => LB_GETTOPINDEX,
            5 => LB_SETTOPINDEX,
            _ => return 0,
        };
        SendMessageW(self.hwnd, message, index, ptr as isize) as i32
    }
    pub unsafe fn index(self) -> usize {
        usize::try_from(self.call(0, 0, None)).unwrap_or(usize::MAX)
    }
    pub unsafe fn clear(self) {
        self.call(1, 0, None);
    }
    pub unsafe fn push(self, label: &str) -> bool {
        self.call(2, 0, Some(label)) >= 0
    }
    pub unsafe fn replace(self, index: usize, label: &str) -> bool {
        self.managed() && self.call(7, index, Some(label)) == 7
    }
    pub unsafe fn select(self, index: usize) {
        self.call(3, index, None);
    }
    pub unsafe fn select_and_notify(self, index: usize) {
        self.select(index);
        if !self.managed() && self.index() == index {
            windows_sys::Win32::UI::Accessibility::NotifyWinEvent(
                EVENT_OBJECT_SELECTION,
                self.hwnd,
                OBJID_CLIENT,
                index as i32 + 1,
            );
        }
    }
    pub unsafe fn top(self) -> usize {
        self.call(4, 0, None).max(0) as usize
    }
    pub unsafe fn restore_top(self, index: usize) {
        self.call(5, index, None);
    }
    pub unsafe fn name(self, name: &str) {
        self.call(6, 0, Some(name));
    }
}
