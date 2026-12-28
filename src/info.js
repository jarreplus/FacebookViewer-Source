(target) => {
  if (location.origin !== 'https://www.facebook.com' || document.querySelector('input[type=password]')) return null;
  const root = document.querySelector('[role=main],main');
  if (!root) return null;
  const clean = s => (s || '').replace(/\s+/g,' ').trim();
  const visible = n => n.getClientRects().length && !n.closest('[role=feed],[role=article],article,[aria-hidden=true]');
  const name = clean(target.name);
  // Numeric profile links can redirect to a vanity URL. Check the profile heading
  // or the page title, never a mention in the feed or a suggested profile.
  const heading = [...document.querySelectorAll('h1,[role=heading][aria-level="1"]')].some(n=>
    visible(n) && !n.closest('[role=dialog],nav,[role=navigation]') && clean(n.innerText).split(' (')[0]===name);
  const title=clean(document.title).replace(/^\(\d+\)\s*/, '').replace(/\s*[|·–-]\s*Facebook$/i,'');
  const dest = new URL(target.url);
  const base = location.pathname.replace(/\/(about|info)(\/.*)?$/,'').replace(/\/$/,'');
  const same = base.toLowerCase()===dest.pathname.toLowerCase() &&
    (base!=='/profile.php'||new URL(location.href).searchParams.get('id')===dest.searchParams.get('id'));
  const alias=/^\/[a-z0-9.]+\/?$/i.test(location.pathname) && (dest.pathname==='/profile.php'&&dest.searchParams.has('id')||/^\/people\//.test(dest.pathname)) && [...document.querySelectorAll('[role=tab]')].some(n=>visible(n) && /^(정보|about|简介|关于|基本データ|基本情報)$/i.test(clean(n.innerText))) &&
    [...document.querySelectorAll('svg image, img, [role=img], [role=button][aria-label], a[aria-label]')].some(n=>{
      if(!visible(n)||n.closest('[role=dialog],[role=complementary],aside,li,[role=listitem]'))return false;
      const tabs=document.querySelector('[role=tablist]');
      if(!tabs || !(n.compareDocumentPosition(tabs)&Node.DOCUMENT_POSITION_FOLLOWING))return false;
      const alt=clean(n.getAttribute('aria-label')||n.getAttribute('alt'));
      return alt===name || alt.endsWith(': '+name) || alt.endsWith(', '+name) || (alt.endsWith(name)&&/프로필|profile|사진|photo/i.test(alt)) || alt===name+'님의 프로필 사진' ||
        alt===name+'의 프로필 사진'||alt===name+"'s profile picture";
    });
  if(!same && !heading && title!==name && !alias && window.__viewerVerifiedPath!==base) return {state:'identity'};
  if(same||heading||title===name||alias)window.__viewerVerifiedPath=base;
  window.__viewerInfoStart ??= Date.now();
  const tab = [...root.querySelectorAll('[role=tab]')].find(n=>visible(n) && /^(정보|about|简介|关于|基本データ|基本情報|グループについて)$/i.test(clean(n.innerText)));
  if (tab && tab.getAttribute('aria-selected')!=='true' && !window.__viewerAboutOpened) {
    window.__viewerAboutOpened=Date.now();
    tab.click();
    return null;
  }
  const age=Date.now()-(window.__viewerAboutOpened||window.__viewerInfoStart);
  if (age<1000 || (age<4000 && (!tab || tab.getAttribute('aria-selected')!=='true' || root.querySelector('[role=progressbar]'))))return null;
  const panel = [...root.querySelectorAll('[role=tabpanel]')].find(visible);
  const lines = new Set();
  const skip = /^(정보|소개|더 보기|모두 보기|게시물|사진|동영상|릴스|토론|옵션|검색|공유|메시지 보내기|글쓰기\.{0,3}|about|posts|photos|videos|reels|see all|see more|search|share|message|基本データ|帖子|更多)$/i;
  function collect(el) {
    for (const line of (el.innerText||'').split(/\n/).map(clean)) {
      if(line && line!==name && !skip.test(line) && lines.size<65) lines.add(line);
    }
  }
  for(const b of root.querySelectorAll('[role=button],button')) {
    if(visible(b) && /^(친구|친구 추가|요청 취소|가입함|그룹 가입|팔로잉|팔로우|friends|add friend|cancel request|joined|join group|following|好友|加为好友|已加入|友達|参加済み)$/i.test(clean(b.innerText))) collect(b);
  }
  const area = panel || root;
  for (const n of area.querySelectorAll('h2,h3,[role=heading],[dir=auto],li')) {
    if(!visible(n) || n.closest('[role=tablist],nav,[role=navigation],form,[role=menu]') ||
      n.querySelector('[role=feed],[role=article],article,[role=tablist],form,[contenteditable=true]')) continue;
    if (!panel && !tab?.matches('[aria-selected=true]') &&
        !/친구\s*[\d,.]|팔로워|공개 그룹|멤버\s*[\d,.]|friends|followers|members|public group|private group|成员|好友|メンバー|友達/i.test(n.innerText)) continue;
    if (n.querySelector('[dir=auto]')) continue;
    collect(n);
  }
  if(lines.size<2 && age<4200)return null;
  return {state:'ready',body:[...lines].join('\r\n')};
}
