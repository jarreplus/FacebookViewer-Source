use crate::{App, Post, Snapshot, Web};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

// Expand on the existing page first. A manual request can still succeed after
// Facebook virtualizes the original card or the viewer restores a cached list.
#[derive(Default)]
pub struct Recovery {
    page: Option<Web>,
    response: Option<Receiver<Option<Snapshot>>>,
}
impl Recovery {
    pub unsafe fn poll(
        &mut self,
        app: &App,
        original: &Post,
        start: Instant,
        manual: bool,
    ) -> Result<Option<Post>, ()> {
        let can_open = manual && original.url.starts_with("https://www.facebook.com/");
        if start.elapsed() > Duration::from_secs(if can_open { 15 } else { 6 }) {
            return Err(());
        }
        if self.page.is_none() && can_open && start.elapsed() > Duration::from_millis(1800) {
            let web = Web::facebook(app.ui.browser, &app.settings).map_err(|_| ())?;
            web.navigate(false, &original.url).map_err(|_| ())?;
            self.page = Some(web);
            self.response = None;
            trace!("전문 요청 원문 화면 재시도");
        }
        if let Some(rx) = &self.response {
            let snapshot = match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(None),
                Ok(s) => s,
                _ => None,
            };
            self.response = None;
            let Some(s) = snapshot else { return Ok(None) };

            if self.page.is_none()
                && app.author.is_none()
                && app.profile.as_ref().map(|p| &p.key) != s.profile.as_ref().map(|p| &p.key)
            {
                return Ok(None);
            }
            let Some(mut full) = s.posts.into_iter().find(|p| {
                !p.partial
                    && p.card == original.card
                    && p.author == original.author
                    && (original.url.is_empty() || original.url == p.url)
            }) else {
                return Ok(None);
            };
            if self.page.is_some() {
                // A shared post can contain a second story. Refuse a different excerpt.
                let prefix = original
                    .body
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches(['…', '.', ' ']);
                if prefix != tr!(text_unavailable)
                    && prefix != "본문을 확인하지 못했습니다"
                    && !full.body.starts_with(prefix)
                {
                    return Ok(None);
                }
                full.time.clone_from(&original.time);
                full.comments.clone_from(&original.comments);
                full.reacted.clone_from(&original.reacted);
                for link in &original.links {
                    if !full.links.iter().any(|l| l.url == link.url) {
                        full.links.push(link.clone());
                    }
                }
            }
            return Ok(Some(full));
        }
        let request = if let Some(page) = &self.page {
            let input = serde_json::json!({
                "card": original.card, "author": original.author,
                "authorUrl": original.author_url, "url": original.url
            });
            let script = format!(
                "({})(false,false,'',false,'',{},null,{})",
                crate::i18n::script(include_str!("feed.js")),
                include_str!("profile_url.js"),
                input
            );
            page.read_page(script)
        } else {
            app.web.read_page(app.web.snapshot_script(
                false,
                app.mine,
                &original.card,
                false,
                app.author_url(),
                app.current_filter(),
            ))
        };
        self.response = Some(request.map_err(|_| ())?);
        Ok(None)
    }
}
