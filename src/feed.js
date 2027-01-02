(scroll, mine, retry, preview, target, profileUrl, applyFilter, original, accountOnly, background, redirected) => {
  const one = (node, sel) => node.querySelector(sel);
  const all = (node, sel) => Array.from(node.querySelectorAll(sel));
  const text = node => (node?.innerText || node?.getAttribute('aria-label') || '').trim();
  let profile = null;
  const result = (state, posts = [], wait = "") => ({ state, posts, profile, wait });
  const waiting = reason => result("wait", [], reason);
  if (location.origin !== 'https://www.facebook.com') return waiting('origin');
  if (one(document, 'input[type=password],form[action*="/login"]')) return result('browser');
  if (/^\/(login|checkpoint|two_step_verification|recover|auth_platform)/.test(location.pathname))
    return result('browser');
  const message = '[data-ad-preview="message"],[data-ad-comet-preview="message"],[data-ad-rendering-role="story_message"]';
  // A reshared memory has its own date and message below the sharing note.
  // Keep the outer post identity for comments, editing and reactions.
  function sharedMemory(card) {
    // The permalink fallback may be a page containing other stories.
    // Never pair its first post with a memory from the suggested feed.
    if (card.matches('main,[role=main]')) return null;
    const eligible = n => n.getClientRects().length && !n.closest(
      'form,[aria-hidden=true],[role=article][aria-label*="댓글"],[role=article][aria-label*="comment" i],[role=article][aria-label*="评论"],[role=article][aria-label*="コメント"]');
    const marker = all(card,'a[href*="/onthisday"],a[href*="/memories"]').find(a =>
      a.origin === location.origin && /^\/(?:onthisday|memories)\/?$/.test(a.pathname) &&
      !a.closest(message) && eligible(a));
    if (!marker) return null;
    const after = (a,b) => !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    const stamp = all(card,'a[href]').find(a => {
      if (!after(marker,a) || !eligible(a) || a.origin !== location.origin) return false;
      const params = new URLSearchParams(a.search);
      return !params.has('comment_id') && (params.has('story_fbid') || params.has('fbid') ||
        /\/(?:posts|permalink|videos)\//.test(a.pathname));
    });
    if (!stamp) return null;
    const date = stamp.getAttribute('aria-label') || text(stamp);
    const year = Number(date.match(/(?:^|[^0-9])(20[0-9]{2})(?![0-9])/)?.[1]);
    const age = new Date().getFullYear() - year;
    const ago = year >= 2004 && age > 0 ? new Intl.RelativeTimeFormat(viewerLabels.locale).format(-age,'year') : '';
    const label = [viewerLabels.memory,ago,date].filter(Boolean).join(', ');
    const inner = all(card,message).find(n => after(stamp,n) && eligible(n));
    return {marker,stamp,inner,label};
  }
  function readMessage(node,owner,expand) {
    if (!node) return {content:'',partial:false};
    const controls = all(node,'[role=button],button').filter(b => b.getClientRects().length && !b.closest('a'));
    const more = controls.find(b=>/^(더 보기|查看更多|展开|もっと見る|さらに表示|see more)$/i.test(text(b)));
    let content = text(node);
    const state = owner.dataset;
    if (more && expand && (!state.viewerAttempt || (retry && !state.viewerRetried))) {
      if (retry) state.viewerRetried = '1';
      state.viewerAttempt = String(content.length);
      more.click();
      return {waiting:true};
    }
    const partial = !!more || content.length <= Number(state.viewerAttempt || -1);
    for (const button of controls) {
      const label = text(button);
      if (/^(적게 보기|더 보기|收起|表示を減らす|一部を表示|see less|查看更多|展开|もっと見る|さらに表示|see more)$/i.test(label) && content.endsWith(label))
        content = content.slice(0,-label.length).trimEnd();
    }
    return {content,partial};
  }
  function readStory(card,body,owner,expand) {
    const memory = sharedMemory(card);
    const intro = memory && body && (memory.marker.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING) ? null : body;
    const note = readMessage(intro,owner,expand);
    if (note.waiting || !memory) return note;
    const embedded = readMessage(memory.inner,memory.stamp,expand);
    if (embedded.waiting) return embedded;
    return {content:[note.content,memory.label,embedded.content].filter(Boolean).join('\n\n'),
      partial:note.partial || embedded.partial, embedded:memory.inner};
  }
  if (original) {
    const url = new URL(original.url);
    const current = new URL(location.href);
    if (url.origin !== current.origin || url.pathname.replace(/\/$/,'') !== current.pathname.replace(/\/$/,'') ||
        [...url.searchParams].some(([k,v]) => current.searchParams.get(k) !== v)) return result('wait');
    const visible = n => n.getClientRects().length && !n.closest('form,[role=article][aria-label*="댓글"],[role=article][aria-label*="comment" i],[role=article][aria-label*="コメント"],[role=article][aria-label*="评论"]');
    const roots = all(document,'[role=dialog]').filter(d => visible(d) && one(d,message));
    const byAuthor = a => original.authorUrl ? profileUrl(a) === original.authorUrl : text(a) === original.author;
    const candidates = original.notice ? roots.filter(d => !roots.some(other => d !== other && d.contains(other))) : roots.filter(d => all(d,'a[href]').some(byAuthor));
    if (original.notice && candidates.length > 1) return result('wait');
    const root = candidates.find(d => one(d,'form [contenteditable=true],a[href*="comment_id="]')) ||
      candidates[0] || (!roots.length && one(document,'[role=main],main'));
    if (!root) return result('wait');
    const bodies = all(root,message).filter(n => visible(n) && !n.parentElement.closest(message));
    if (!bodies.length) return result('wait');
    // Only the first story of the exact permalink can be the requested post.
    const body = bodies[0];
    const headers = all(root,'h2 a,h3 a,h4 a,[role=heading] a,[data-ad-rendering-role="profile_name"] a')
      .filter(a => visible(a) && (a.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING));
    if (original.notice) {
      // A notification supplies the permalink, not necessarily the post author.
      const author = headers.find(a => profileUrl(a) && text(a));
      if (!author || body.closest('[role=feed]') && !body.closest('[role=dialog]')) return result('wait');
      original.author = text(author);
      original.authorUrl = profileUrl(author);
    }
    if (!headers.some(byAuthor))
      return result('wait');
    const scope = body.closest('[aria-posinset],[role=article]');
    const story = readStory(scope && root.contains(scope) ? scope : root,body,body,true);
    if (story.waiting || story.partial || !story.content) return waiting('expand');
    return result('ok',[{card:original.card, author:original.author, author_url:original.authorUrl,
      time:'', body:story.content, url:original.url, partial:false, links:postLinks(body,body,url,story.embedded)}]);
  }
  const home = ['/', '/home.php'].includes(location.pathname);
  const group = target?.startsWith(location.origin + '/groups/');
  const memories = target === location.origin + '/onthisday';
  if (memories && !/^\/(onthisday|memories)\/?$/.test(location.pathname)) return waiting('address');
  const current = memories ? target : group ? location.origin + location.pathname.replace(/\/$/, '') : profileUrl(location);
  if (target && current.toLowerCase() !== target.toLowerCase()) {
    const numeric = url => url.match(/(?:profile\.php\?id=|\/(?:people|pages)\/[^/]+\/|^https:\/\/www\.facebook\.com\/)(\d+)\/?$/)?.[1];
    const id = numeric(target);
    const sameId = id && id === numeric(current);
    const alias = redirected && current && profileUrl(new URL(redirected)) === current;
    if (group || !current || !(sameId || alias)) return waiting('address');
    const tabs = all(document,'[role=tab]').some(n=>n.getClientRects().length &&
      !n.closest('[role=dialog],[role=feed],[role=article]') &&
      /^(게시물|정보|posts|about|帖子|简介|关于|投稿|基本データ|基本情報)$/i.test(text(n)));
    if (!tabs) return waiting('profile');
  }
  const timeline = mine || !!target;
  if (!timeline && !home) return waiting('home');
  const main = one(document,'[role=main],main');
  if (timeline && (!main || home)) return waiting('root');
  if (mine && !target &&
      !all(main,'a,[role=button],button').some(n=>/^(프로필 편집|프로필 수정|编辑个人主页|编辑个人资料|プロフィールを編集|edit profile)$/i.test(text(n))))
    return waiting('owner');
  if (timeline && applyFilter) {
    const status = applyFilter(main);
    if (status !== 'ok') return result(status, [], 'filter');
  } else if (window.__viewerPostFilter) return waiting('filter');
  // The first shortcut is the viewer's own profile, not the author of a story.
  const shortcuts = one(document, '[role=navigation][aria-label="바로가기"],[role=navigation][aria-label="바로 가기"],[role=navigation]:is([aria-label="Shortcuts" i],[aria-label="快捷方式"],[aria-label="ショートカット"])');
  const own = shortcuts && one(shortcuts, 'a[href]');
  const url = target ? null : mine ? new URL(location.href) : own && new URL(own.href);
  if (url?.origin === location.origin) {
    const id = url.searchParams.get('id');
    const path = url.pathname.replace(/\/$/, '');
    const key = path === '/profile.php' && /^\d+$/.test(id) ? 'id:' + id :
      /^\/[a-z0-9.]+$/i.test(path) && !/^\/(me|friends|groups|watch|marketplace|gaming|feeds|profile\.php)$/i.test(path)
        ? 'path:' + path.toLowerCase() : '';
    if (key) {
      // On /me/ the shortcuts may be absent. Rust only reuses a name for the same key.
      const name = mine ? '' : own.innerText.trim().split('\n')[0].trim();
      if (mine || (name && one(own,'img,svg image'))) profile = {key, name};
    }
  }
  if (accountOnly) return result(profile ? 'ok' : 'wait');
  const feed = memories ? main : timeline ? (one(main,'[role=feed]') || main) : one(document, '[role=feed]');
  if (!feed) return waiting('feed');
  if (background) background(feed);
  if (scroll) {
    // A single expanded post can be many screens tall. Move past its text
    // while keeping the bottom of the last visible, processed card in view.
    const visible = all(feed, '[data-viewer-id]').map(n => n.getBoundingClientRect())
      .filter(r => r.top < innerHeight && r.bottom > 0);
    const end = visible.reduce((max, r) => Math.max(max, r.bottom), 0);
    window.scrollBy(0, Math.max(innerHeight * .95, end - innerHeight * .2, 450));
    return waiting('scroll');
  }
  const cards = new Set();
  for (const node of all(feed, '[role=article],[aria-posinset],' + message + ',h2 a,h3 a,h4 a')) {
    if (timeline) {
      let article = node.closest('[role=article],[aria-posinset]');
      if (!article && node.matches(message)) {
        for (let parent=node.parentElement; parent && parent!==feed; parent=parent.parentElement) {
          if (one(parent,'h2 a,h3 a,h4 a,[role=heading] a')) { article=parent; break; }
        }
      }
      if (article && feed.contains(article) && !article.parentElement.closest('[role=article],[aria-posinset]'))
        cards.add(article);
      continue;
    }
    let card = node.closest('[aria-posinset]');
    if (!card || !feed.contains(card)) {
      card = node;
      while (card.parentElement !== feed && card.parentElement) card = card.parentElement;
      if (all(card, '[role=article]').length > 1)
        card = node.closest('[role=article]') || card;
    }
    if (card !== feed && !card.parentElement?.closest('[role=article]') &&
        !Array.from(cards).some(c => c.contains(card))) cards.add(card);
  }
  const relative = memories && new Intl.RelativeTimeFormat(viewerLabels.locale);
  const posts = [];
  // Some stories consist of a Facebook activity sentence in the heading
  // and a small attachment. Do not read the entire card (comments, controls).
  function activityText(card, heading, author) {
    const region = heading.closest('[data-ad-rendering-role="profile_name"]');
    if (!region || !card.contains(region) || !region.getClientRects().length) return '';
    const clean = n => text(n).replace(/\s+/g,' ').trim();
    const sentence = clean(region);
    const name = author.replace(/\s+/g,' ').trim();
    if (!sentence.startsWith(name)) return '';
    const tail = sentence.slice(name.length).trim();
    if (!/^(?:님(?:이|은|의|과|께서)\s*\S|is |was |checked in |shared |updated )/i.test(tail)) return '';
    const lines = [sentence];
    for (const title of all(card,'a [data-ad-rendering-role="title"]')) {
      if (!title.getClientRects().length || title.closest('[role=button]') ||
          title.closest('[role=article]') !== heading.closest('[role=article]')) continue;
      const label = clean(title);
      if (label && !lines.some(line => line.includes(label))) lines.push(label);
    }
    return lines.join('\n');
  }
  function postLinks(card, body, permalink, embedded) {
    const unique = new Map();
    function add(raw, label, inBody) {
      try {
        let u = new URL(raw);
        if (/^(l|lm|www)\.facebook\.com$/.test(u.hostname) && u.pathname === '/l.php')
          u = new URL(u.searchParams.get('u'));
        if (!['http:','https:'].includes(u.protocol) || u.username || u.password) return;
        if (/(^|\.)facebook\.com$/.test(u.hostname)) {
          if (!inBody || u.href === permalink?.href || u.pathname.startsWith('/hashtag/')) return;
        }
        if (unique.has(u.href)) return;
        const name = label.replace(/\s+/g,' ').trim().slice(0,90);
        unique.set(u.href, {url:u.href, title: name && !/^https?:/i.test(name)
          ? name + ' — ' + u.host : u.href.slice(0,160)});
      } catch { /* Ignore broken links without dropping the post. */ }
    }
    // Visit plain text and anchors in reading order. Exclude author and comment controls.
    for (const region of new Set([body,embedded].filter(Boolean))) {
      const walker=document.createTreeWalker(region,NodeFilter.SHOW_ELEMENT|NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const n=walker.currentNode;
        if (n.nodeType===1 && n.matches('a[href]') && n.getClientRects().length && !n.getAttribute('href').startsWith('#'))
          add(n.href,text(n),true);
        if (n.nodeType===3 && !n.parentElement.closest('a,button,[role=button],script,style,[aria-hidden=true]') && n.parentElement.getClientRects().length)
          for (const raw of n.data.match(/https?:\/\/[^\s<>"'…]+/gi)||[]) {
            let value=raw.replace(/[.,!?:;。]+$/,'');
            if (value.endsWith(')') && !value.includes('(')) value=value.slice(0,-1);
            add(value,'',true);
          }
      }
    }
    for (const a of all(card,'a[href]')) {
      if (body?.contains(a) || !a.getClientRects().length || a.closest('h2,h3,h4,[role=heading]')) continue;
      const article = a.closest('[role=article]');
      if (article && article !== card && !article.contains(body) && article.parentElement.closest('[role=article]')) continue;
      if (body && !(body.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING)) continue;
      add(a.href,text(a),false);
    }
    return [...unique.values()];
  }
  let expanding = false;
  for (const card of cards) {
    if (!card.getClientRects().length) continue;
    const heading = one(card,'h2 a,h3 a,h4 a,[role=heading] a');
    const body = one(card,message);
    const links = all(card,'a[href]').filter(a => !body?.contains(a));
    const header = links.filter(a => !body || (a.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING));
    const title = heading?.pathname?.startsWith('/groups/') && !profileUrl(heading)
      ? header.find(a => a.pathname.includes('/user/') && text(a) && profileUrl(a) &&
          a.closest('[role=article]') === heading.closest('[role=article]')) || heading
      : heading;
    const author = text(title);
    if (!author) continue;
    const id = card.dataset.viewerId ||= crypto.randomUUID();
    if (retry && retry !== id) continue;
    const ad = /^(광고|赞助内容|赞助|広告|スポンサー|sponsored|paid partnership)$/i;
    if (header.some(a => ad.test(text(a)) || ad.test(a.getAttribute('aria-label')||'') ||
        a.pathname.startsWith('/ads/about')) ||
        one(card,'[role=grid][aria-label="릴스"],[role=grid][aria-label="Reels"]') ||
        /^(릴스|Reels|알 수도 있는 사람|你可能认识的人|知り合いかも|リール|短视频|People you may know)$/i.test(author)) continue;
    // Facebook also uses group and photo URLs for the timestamp link.
    const permalink = header.find(a => {
      if (a.origin !== 'https://www.facebook.com') return false;
      const path = a.pathname;
      if (/\/posts\/[^/]+|\/permalink\/[^/]+|^\/reel\//.test(path)) return true;
      const params = new URLSearchParams(a.search);
      if (/^\/(story|permalink)\.php$/.test(path)) return !!params.get('story_fbid');
      if (/^\/groups\/[^/]+\/?$/.test(path)) return !!params.get('multi_permalinks');
      if (!a.getAttribute('aria-label') || a.closest('h2,h3,h4,[role=heading]')) return false;
      return (/^\/photo(?:\.php)?\/?$/.test(path) && !!params.get('fbid')) ||
        (/^\/watch\/?$/.test(path) && !!params.get('v')) || /\/videos\/\d+/.test(path);
    });
    if (permalink?.pathname.startsWith('/reel/')) continue;
    const url = permalink && new URL(permalink.href);
    if (url) {
      url.hash = '';
      for (const k of [...url.searchParams.keys()])
        if (!['story_fbid','id','multi_permalinks','fbid','set','v'].includes(k)) url.searchParams.delete(k);
    }
    let time = text(one(card,'time,abbr')) || permalink?.getAttribute('aria-label') || text(permalink);
    if (memories) {
      // Date labels belong to individual posts. A section can span several
      // posts and its heading may already have scrolled out of the DOM.
      const year = Number(time.match(/(?:^|[^0-9])(20[0-9]{2})(?![0-9])/)?.[1]);
      const age = new Date().getFullYear() - year;
      if (year >= 2004 && age > 0 && !/년 전|years? ago|年前/i.test(time))
        time = relative.format(-age,'year') + ', ' + time;
    }
    const story = readStory(card,body,card,!preview);
    if (story.waiting) { expanding=true; continue; }
    let {content,partial} = story;
    const photos = all(card,'img[alt]').filter(i => i.width >= 120 && !i.closest('h2,h3,h4,[role=button]'));
    if (!content && !body && permalink && title === heading) content = activityText(card,heading,author);
    const destinations = postLinks(card,body,permalink,story.embedded);
    const parts = [content, ...new Set(photos.map(i=>i.alt.trim() || viewerLabels.photo))];
    if (!parts.some(Boolean) && destinations.length) parts.push(destinations[0].title);
    if (!parts.some(Boolean) && one(card,'video')) parts.push(viewerLabels.video);
    if (!parts.some(Boolean)) {
      if (!permalink) continue;
      parts.push(viewerLabels.missing+'.');
      partial = true;
    }
    const actions = all(card,'[role=button][aria-label]').map(b=>b.getAttribute('aria-label'));
    const comments = actions.find(s=>/게시물에 댓글 남기기|评论此帖|投稿にコメント|comment on/i.test(s))?.match(/댓글 [\d,.천만]+개|[\d,]+ comments?/i)?.[0] || '';
    const primary = all(card,'[role=button][aria-label],button[aria-label]').filter(n=>
      !n.closest('form,[role=article][aria-label*="댓글"],[role=article][aria-label*="comment" i],[role=article][aria-label*="返信"],[role=article][aria-label*="评论"]') &&
      viewerReactions.postAction(n.getAttribute('aria-label')));
    const reacted = primary.length===1 ? viewerReactions.selected(primary[0],false) : '';
    posts.push({card:id, author, comments, reacted, author_url:profileUrl(title), links:destinations, time:time||'', body:parts.filter(Boolean).join('\n'),
      partial:!!partial, url:url?.origin === 'https://www.facebook.com' ? url.href : ''});
  }
  if (expanding) return waiting('expand');
  return result(posts.length ? 'ok' : 'empty', posts);
}
