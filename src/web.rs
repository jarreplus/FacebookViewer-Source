use crate::feed::Post;
use std::{path::Path, sync::mpsc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::Foundation::{HWND, RECT},
};

#[derive(serde::Deserialize)]
pub struct Snapshot {
    pub state: String,
    #[serde(default)]
    pub wait: String,
    pub posts: Vec<Post>,
    pub profile: Option<crate::scrap::Profile>,
}

pub(crate) const FACEBOOK: &str = concat!(
    "(",
    include_str!("facebook.js"),
    ")(",
    include_str!("profile_url.js"),
    ")"
);
mod media;
#[derive(Default)]
struct Redirect {
    id: u64,
    source: String,
    destination: String,
}
pub struct Web {
    redirect: std::rc::Rc<std::cell::RefCell<Redirect>>,
    media: media::Media,
    pub controller: ICoreWebView2Controller,
    pub view: ICoreWebView2,
}

impl Web {
    // Compare the active page across an interactive visit without retaining its URL.
    pub(crate) unsafe fn page_key(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let mut source = windows::core::PWSTR::null();
        self.view.Source(&mut source).ok()?;
        let mut hash = std::hash::DefaultHasher::new();
        take_pwstr(source).hash(&mut hash);
        Some(hash.finish())
    }
    pub unsafe fn facebook(
        parent: windows_sys::Win32::Foundation::HWND,
        settings: &Path,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let web = Self::new(HWND(parent), &settings.with_file_name("Browser"))?;
        // A numeric profile can redirect to a username. Only trust a redirect
        // recorded by WebView2 in the very same top-level navigation.
        let redirect = web.redirect.clone();
        let mut token = 0;
        web.view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut id = 0;
                    let mut redirected = Default::default();
                    let mut uri = windows::core::PWSTR::null();
                    a.NavigationId(&mut id)?;
                    a.IsRedirected(&mut redirected)?;
                    a.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    let mut state = redirect.borrow_mut();
                    if !redirected.as_bool() {
                        *state = Redirect {
                            id,
                            source: uri,
                            destination: String::new(),
                        };
                    } else if state.id == id {
                        if uri.starts_with("https://www.facebook.com/") {
                            state.destination = uri;
                        } else {
                            *state = Default::default();
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(web)
    }
    pub unsafe fn new(
        parent: HWND,
        profile: &Path,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        Self::create(parent, profile, false)
    }
    pub(crate) unsafe fn private(
        parent: HWND,
        profile: &Path,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        Self::create(parent, profile, true)
    }
    unsafe fn create(
        parent: HWND,
        profile: &Path,
        private: bool,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let path = HSTRING::from(profile.as_os_str());
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &handler)
                    .map_err(Error::from)
            }),
            Box::new(move |result, env| {
                result?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let env = rx.try_recv()?.ok_or(tr!(webview2_environment_missing))?;
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                if private {
                    let env = env.cast::<ICoreWebView2Environment10>()?;
                    let options = env.CreateCoreWebView2ControllerOptions()?;
                    options.SetIsInPrivateModeEnabled(true)?;
                    return env
                        .CreateCoreWebView2ControllerWithOptions(parent, &options, &handler)
                        .map_err(Error::from);
                }
                env.CreateCoreWebView2Controller(parent, &handler)
                    .map_err(Error::from)
            }),
            Box::new(move |result, c| {
                result?;
                let _ = tx.send(c);
                Ok(())
            }),
        )?;
        let controller = rx.try_recv()?.ok_or(tr!(webview2_controller_missing))?;
        let view = controller.CoreWebView2()?;
        let failed = ProcessFailedEventHandler::create(Box::new(|_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(-1);
            let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON(-1);
            let mut exit = None;
            if let Some(args) = args {
                let _ = args.ProcessFailedKind(&mut kind);
                if let Ok(details) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                    let mut code = 0;
                    let _ = details.Reason(&mut reason);
                    if details.ExitCode(&mut code).is_ok() {
                        exit = Some(code);
                    }
                }
            }
            trace!(
                "오류 WebView2 프로세스 장애 종류={} 원인={} 종료코드={exit:?}",
                kind.0,
                reason.0
            );
            Ok(())
        }));
        let mut token = 0;
        if let Err(e) = view.add_ProcessFailed(&failed, &mut token) {
            trace!("WebView2 장애 감시 등록 실패 코드={:?}", e.code());
        }
        let web = Self {
            redirect: Default::default(),
            controller,
            view,
            media: Default::default(),
        };
        web.resize(1120, 850);
        web.controller.SetIsVisible(true)?;
        Ok(web)
    }
    pub unsafe fn navigate(&self, mine: bool, author: &str) -> windows::core::Result<()> {
        if !author.is_empty() {
            self.view.Navigate(&HSTRING::from(author))
        } else if mine {
            self.view
                .Navigate(windows::core::w!("https://www.facebook.com/me/"))
        } else {
            self.view
                .Navigate(windows::core::w!("https://www.facebook.com/"))
        }
    }
    pub unsafe fn resize(&self, right: i32, bottom: i32) {
        let _ = self.controller.SetBounds(RECT {
            left: 0,
            top: 0,
            right,
            bottom,
        });
    }
    pub(crate) unsafe fn visible(&self, on: bool) {
        let _ = self.controller.SetIsVisible(on);
    }
    pub unsafe fn focus(&self) {
        let _ = self
            .controller
            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
    pub unsafe fn logout_step(
        &self,
        step: &str,
    ) -> windows::core::Result<mpsc::Receiver<Option<bool>>> {
        let script = format!("{}({})", include_str!("logout.js"), serde_json::json!(step));
        self.read_page(script)
    }

    pub(super) unsafe fn request<T: serde::de::DeserializeOwned + Send + 'static>(
        &self,
        script: String,
        wake: Option<isize>,
    ) -> windows::core::Result<mpsc::Receiver<Option<T>>> {
        let sent = std::time::Instant::now();
        let (tx, rx) = mpsc::channel();
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
            let parsed = result.ok().and_then(|_| serde_json::from_str(&json).ok());
            if tx.send(parsed).is_ok() {
                if let Some(window) = wake {
                    trace!("타임라인 웹 응답 소요_ms={}", sent.elapsed().as_millis());
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        window as _,
                        crate::ui::FEED_READY,
                        0,
                        0,
                    );
                }
            }
            Ok(())
        }));
        self.view.ExecuteScript(&HSTRING::from(script), &handler)?;
        Ok(rx)
    }
    pub unsafe fn clear_cookies(&self) -> windows::core::Result<mpsc::Receiver<bool>> {
        self.clear_data(COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES)
    }
    pub unsafe fn clear_cache(&self) -> windows::core::Result<mpsc::Receiver<bool>> {
        self.clear_data(COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE)
    }
    unsafe fn clear_data(
        &self,
        kind: COREWEBVIEW2_BROWSING_DATA_KINDS,
    ) -> windows::core::Result<mpsc::Receiver<bool>> {
        let profile: ICoreWebView2Profile2 =
            self.view.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        let (tx, rx) = mpsc::channel();
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
            let _ = tx.send(result.is_ok());
            Ok(())
        }));
        profile.ClearBrowsingData(kind, &handler)?;
        Ok(rx)
    }
    pub unsafe fn people(
        &self,
        query: Option<&str>,
        kind: &str,
        order: usize,
        filter: &str,
        more: bool,
    ) -> windows::core::Result<mpsc::Receiver<Option<crate::search::Results>>> {
        let script = format!(
            "({})({}, {}, {}, {}, {}, {}, {})",
            crate::i18n::script(include_str!("people.js")),
            serde_json::json!(query),
            more,
            include_str!("profile_url.js"),
            serde_json::json!(kind),
            FACEBOOK,
            order,
            serde_json::json!(filter)
        );
        self.read_page(script)
    }
    pub fn snapshot_script(
        &self,
        scroll: bool,
        mine: bool,
        retry: &str,
        preview: bool,
        author: &str,
        filter: crate::filter::Filter,
    ) -> String {
        let apply_filter = if filter.active() {
            format!(
                "main => ({}) (main, {})",
                include_str!("filter.js"),
                serde_json::json!(filter.values())
            )
        } else {
            "null".to_string()
        };
        let navigation = self.redirect.borrow();
        let redirected = if !author.is_empty()
            && navigation.source.trim_end_matches('/') == author.trim_end_matches('/')
        {
            navigation.destination.as_str()
        } else {
            ""
        };
        let redirected = serde_json::json!(redirected);
        format!(
            "({})({}, {}, {}, {}, {}, {}, {},null,false,{},{redirected})",
            crate::i18n::script(include_str!("feed.js")),
            scroll,
            mine,
            serde_json::json!(retry),
            preview,
            serde_json::json!(author),
            include_str!("profile_url.js"),
            apply_filter,
            if self.media.reading() {
                include_str!("web/pause_video.js")
            } else {
                "null"
            }
        )
    }
    pub unsafe fn article(
        &self,
    ) -> windows::core::Result<mpsc::Receiver<Option<crate::links::Article>>> {
        self.read_page(format!(
            "({})({})",
            include_str!("article.js"),
            include_str!("article_data.js")
        ))
    }

    pub unsafe fn load_article(&self, url: &str) -> windows::core::Result<mpsc::Receiver<bool>> {
        self.controller.SetIsVisible(false)?;
        let settings = self.view.Settings()?;
        settings.SetIsScriptEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        self.view.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
        let mut token = 0;
        self.view.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetCancel(true)?;
                    a.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        self.view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        self.view
            .cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(a) = args {
                        a.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        self.view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    let mut uri = windows::core::PWSTR::null();
                    a.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    if !uri.starts_with("https://") && !uri.starts_with("http://") {
                        a.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let (tx, rx) = mpsc::channel();
        self.view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let mut success = Default::default();
                let mut code = 0;
                if let Some(a) = args {
                    let _ = a.IsSuccess(&mut success);
                    if let Ok(m) = a.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                        let _ = m.HttpStatusCode(&mut code);
                    }
                }
                let _ = tx.send(success.as_bool() && (200..300).contains(&code));
                Ok(())
            })),
            &mut token,
        )?;
        self.view.Navigate(&HSTRING::from(url))?;
        Ok(rx)
    }
    pub(crate) unsafe fn read_page<T: serde::de::DeserializeOwned + Send + 'static>(
        &self,
        script: String,
    ) -> windows::core::Result<mpsc::Receiver<Option<T>>> {
        self.request(script, None)
    }
}
impl Drop for Web {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
