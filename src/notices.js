(scroll, {scrollMore}) => {
  const page = 'https://www.facebook.com/notifications/';
  if (location.origin !== 'https://www.facebook.com' || !/^\/notifications\/?$/.test(location.pathname)) return {};
  // Only follow Facebook page links. Never click inline actions such as Accept.
  const memoriesPage = u => /^\/(?:onthisday|memories)\/?$/i.test(u.pathname);
  const safe = u => u.origin === location.origin && !u.username && !u.password &&
    (memoriesPage(u) || /^\/(?:[\w.]+\/posts\/[\w.]+|story\.php|permalink\.php|photo(?:\.php)?|watch|reel|videos|groups|events|friends|profile\.php|marketplace|pages|gaming|memories|notifications|stories|[\w.]+\/videos)(?:\/|$)/i.test(u.pathname)) &&
    !/(?:^|[/?&])(?:action|logout|login|accept|decline|confirm|delete|join|leave|unsubscribe|redirect|next|cancel|remove)(?:[/?=&.]|$)/i.test(decodeURIComponent(u.pathname+u.search));
  const items = [...document.querySelectorAll('[role=list] [role=listitem]')].filter(n=>n.getClientRects().length);
  const rows = [], seen = new Set();
  for (const item of items) {
    const link = item.querySelector('a[href*="notif_id="],a[aria-labelledby][href],[role=link][aria-labelledby]') || item;
    if (link.closest('[role=listitem]')!==item) continue;
    const u=new URL(link.href||page), params=u.searchParams;
    const stamp=link.querySelector('abbr,time');
    const time=stamp?.innerText.trim() || '';
    const copy=link.cloneNode(true);
    for(const n of copy.querySelectorAll('abbr,time,[role=button],button,[aria-hidden=true]')) n.remove();
    const parts=link.innerText.split(/\n+/).map(v=>v.trim()).filter(Boolean);
    const unread=/^(읽지 않음|읽지 않은 알림|未读|未読|Unread)$/i.test(parts[0]);
    const read=/^(읽음|已读|既読|Read)$/i.test(parts[0]);
    const text=copy.textContent.trim().replace(/^(읽지 않음|읽지 않은 알림|未读|未読|Unread|읽음|已读|既読|Read)\s*/i, m=>unread||read? '':m).replace(/\s+/g,' ').trim();
    if(!text || (!stamp&&!params.has('notif_id'))) continue;
    const id=params.get('notif_id') || link.href || text;
    if(seen.has(id)) continue;
    seen.add(id);
    let url=page;
    try { if (safe(u)) url=u.href; } catch {}
    const path=u.pathname.replace(/\/$/,'');
    const memories = url !== page && memoriesPage(u);
    const story=/^\/(?:[\w.]+|groups\/[\w.]+)\/(?:posts|permalink)\/[\w.]+$/.test(path) ||
      (/^\/(?:permalink|story)\.php$/.test(path) && params.has('story_fbid') && params.has('id'));
    let post='',parent='',target='';
    if (story && url!==page) {
      const base=new URL(u.origin+u.pathname);
      if(path.endsWith('.php')) for(const k of ['story_fbid','id']) base.searchParams.set(k,params.get(k));
      post=base.href;
      target=params.get('comment_id')||'';
      if (params.get('reply_comment_id')) {
        parent=target;
        target=params.get('reply_comment_id');
        if(!parent) post='';
      }
    }
    rows.push({id,text,time,unread:unread?true:read||stamp&&link.hasAttribute('aria-labelledby')?false:null,url,post,target,parent,memories});
  }
  const scope = document.querySelector('[role=main],main') || document.body;
  const probe = items.length ? scrollMore(items.at(-1), scope, !!scroll, 'document') : undefined;
  if (scroll && items.length && !probe.triggered && !probe.at_end) items.at(-1).scrollIntoView({block:'center',behavior:'instant'});
  const empty=!items.length && /알림이 없습니다|아직 알림이 없|没有通知|お知らせはありません|no notifications/i.test(document.body.innerText);
  return {rows,empty,probe};
}
