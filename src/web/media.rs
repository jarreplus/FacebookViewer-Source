use super::*;
use std::{cell::Cell, rc::Rc};

// The WebView is reused by F6. Limit interception to attachment hosts and
// resource types, never Facebook HTML, scripts, GraphQL or login challenges.
#[derive(Default)]
pub(crate) struct Media {
    registered: Cell<bool>,
    active: Rc<Cell<bool>>,
    images: Rc<Cell<u32>>,
    videos: Rc<Cell<u32>>,
}

impl Media {
    pub(super) fn reading(&self) -> bool {
        self.active.get()
    }
}

impl Web {
    unsafe fn install_media_filter(&self) -> windows::core::Result<()> {
        let media = &self.media;
        if media.registered.get() {
            return Ok(());
        }
        let env = self.view.cast::<ICoreWebView2_2>()?.Environment()?;
        let active = media.active.clone();
        let images = media.images.clone();
        let videos = media.videos.clone();
        let mut token = 0;
        self.view.AddWebResourceRequestedFilter(
            windows::core::w!("https://scontent*.fbcdn.net/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        )?;
        self.view.AddWebResourceRequestedFilter(
            windows::core::w!("https://*.fbcdn.net/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
        )?;
        self.view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                if !active.get() {
                    return Ok(());
                }
                let (Some(view), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                let mut source = windows::core::PWSTR::null();
                view.Source(&mut source)?;
                let source = take_pwstr(source);
                let Some(path) = source.strip_prefix("https://www.facebook.com/") else {
                    return Ok(());
                };
                if [
                    "login",
                    "checkpoint",
                    "recover",
                    "two_step_verification",
                    "auth_platform",
                ]
                .iter()
                .any(|p| path.starts_with(p))
                {
                    return Ok(());
                }
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                args.ResourceContext(&mut context)?;
                let count = match context {
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => &images,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => &videos,
                    _ => return Ok(()),
                };
                // Empty image responses make Facebook retry the same URL.
                let response = if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
                    const PIXEL: &[u8] =
                        br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;
                    let raw = windows_sys::Win32::UI::Shell::SHCreateMemStream(
                        PIXEL.as_ptr(),
                        PIXEL.len() as u32,
                    );
                    if raw.is_null() {
                        return Ok(());
                    }
                    // SHCreateMemStream transfers one owned COM reference.
                    let stream = windows::Win32::System::Com::IStream::from_raw(raw);
                    env.CreateWebResourceResponse(
                        &stream,
                        200,
                        windows::core::w!("OK"),
                        windows::core::w!("Content-Type: image/svg+xml\r\nCache-Control: no-store"),
                    )?
                } else {
                    env.CreateWebResourceResponse(
                        None,
                        204,
                        windows::core::w!("No Content"),
                        windows::core::w!("Cache-Control: no-store"),
                    )?
                };
                args.SetResponse(&response)?;
                count.set(count.get().saturating_add(1));
                Ok(())
            })),
            &mut token,
        )?;
        media.registered.set(true);
        Ok(())
    }
    pub(crate) unsafe fn start_reading(&self) {
        if let Err(err) = self.install_media_filter() {
            trace!("미디어 필터 사용 불가 코드={:?}", err.code());
            return;
        }
        self.media.images.set(0);
        self.media.videos.set(0);
        self.media.active.set(true);
    }
    pub(crate) fn media_counts(&self) -> (u32, u32) {
        (self.media.images.get(), self.media.videos.get())
    }
    pub(crate) unsafe fn pause_video(&self) {
        let _ = self.read_page::<bool>(format!("({})(document)", include_str!("pause_video.js")));
    }
    pub(crate) unsafe fn show_media(&self) {
        if !self.media.active.replace(false) {
            return;
        }
        // Re-request missing attachments in place without discarding comments,
        // scroll position or drafts by reloading the document.
        let _ = self.read_page::<bool>(include_str!("show_media.js").into());
    }
}
