(query, more, profileUrl, kind) => {
  if (location.origin !== 'https://www.facebook.com') return null;
  if (document.querySelector('input[type=password],form[action*="/login"]') ||
      /^\/(login|checkpoint|two_step_verification|recover|auth_platform)/.test(location.pathname))
    return {state:'login', people:[]};
  // A null query selects Facebook's own friends list, independently of the edit field.
  if (query === null) {
    if (!/^\/friends\/list\/?$/.test(location.pathname)) return null;
    const panel = [...document.querySelectorAll('[role=navigation],nav')].find(n =>
      n.getClientRects().length && /모든 친구|전체 친구|所有好友|すべての友達|all friends/i.test(n.innerText));
    if (!panel) return null;
    const people = [], seen = new Set();
    let last;
    // Each friend has both a photo and a name link. Ignore the photo and menu.
    for (const link of panel.querySelectorAll('a[href]')) {
      const name = link.innerText?.replace(/\s+/g,' ').trim();
      if (!name || !link.getClientRects().length || link.closest('[role=button],button')) continue;
      const url = profileUrl(link);
      if (!url || seen.has(url)) continue;
      seen.add(url);
      people.push({person:{name,url},info:''});
      last = link;
    }
    if (more && last) {
      // The loading indicator sits below the final name in a separate scroll pane.
      let pane = last.parentElement;
      while (pane && pane !== panel &&
             !(pane.scrollHeight > pane.clientHeight && /auto|scroll/.test(getComputedStyle(pane).overflowY)))
        pane = pane.parentElement;
      if (pane && pane.scrollHeight > pane.clientHeight) pane.scrollTop = pane.scrollHeight;
      else last.scrollIntoView({block:'end'});
    }
    if (people.length) return {state:'ok',people};
    if (/친구가 없습니다|친구가 없어요|没有好友|友達がいません|no friends|don.t have any friends/i.test(panel.innerText))
      return {state:'empty',people};
    return null;
  }
  if (location.pathname.replace(/\/$/, '') !== '/search/' + kind ||
      new URL(location.href).searchParams.get('q') !== query) return null;
  const main = document.querySelector('[role=main],main');
  if (!main) return null;
  // Keep Facebook's order within each feed. Only prioritize explicitly labelled
  // friend sections, never a mention of mutual friends in an individual card.
  const feeds = [...main.querySelectorAll('[role=feed]')];
  const isFriends = feed => {
    const id = feed.getAttribute('aria-labelledby');
    const title = feed.getAttribute('aria-label') || document.getElementById(id)?.innerText ||
      feed.closest('[role=region],section')?.getAttribute('aria-label') || '';
    return /^(내 친구|친구|好友|友達|friends|your friends)$/i.test(title.trim());
  };
  function resultUrl(link) {
    if (kind !== 'groups') return profileUrl(link);
    if (link.origin !== location.origin || !/^\/groups\/[a-z0-9._-]+\/?$/i.test(link.pathname)) return '';
    return location.origin + link.pathname.replace(/\/$/, '');
  }
  const cards = feeds.sort((a,b) => Number(isFriends(b))-Number(isFriends(a)))
    .flatMap(f => [...f.querySelectorAll('[role=article]')]);
  const people = [];
  const seen = new Set();
  for (const card of cards) {
    if (!card.getClientRects().length) continue;
    const link = [...card.querySelectorAll('a[href]')].find(a =>
      a.innerText?.trim() && resultUrl(a) && !a.closest('[role=button],button'));
    if (!link) continue;
    const url = resultUrl(link);
    if (seen.has(url)) continue;
    seen.add(url);
    const name = link.innerText.replace(/\s+/g,' ').trim();
    const buttons = new Set([...card.querySelectorAll('button,[role=button]')]
      .map(b => b.innerText?.trim()));
    const details = card.innerText.split('\n').map(s => s.trim())
      .filter(s => s && s !== name && !buttons.has(s));
    if (kind === 'pages') details.unshift(viewerLabels.page);
    else if (kind === 'groups') details.unshift(viewerLabels.group);
    else if (isFriends(card.closest('[role=feed]')) || [...buttons].some(s=>/^(친구|好友|友達|friends)$/i.test(s)))
      details.unshift(viewerLabels.friend);
    const info = [...new Set(details)].slice(0,3).join(', ').slice(0,180);
    people.push({person:{name,url},info});
  }
  if (more && cards.length) cards.at(-1).scrollIntoView({block:'end'});
  if (people.length) return {state:'ok', people};
  if (!cards.length && /결과가 없|검색 결과 없음|결과를 찾을 수 없|没有结果|未找到结果|結果がありません|no results|couldn.t find any results/i.test(main.innerText))
    return {state:'empty',people};
  return null;
}
