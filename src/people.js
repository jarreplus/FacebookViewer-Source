(query, more, profileUrl, kind, {scrollMore}, order, filter) => {
  if (location.origin !== 'https://www.facebook.com') return null;
  if (document.querySelector('input[type=password],form[action*="/login"]') ||
      /^\/(login|checkpoint|two_step_verification|recover|auth_platform)/.test(location.pathname))
    return {state:'login', people:[]};
  const main = document.querySelector('[role=main],main');
  const visible = n => n.getClientRects().length && !n.closest('[aria-hidden=true]');
  const clean = text => (text || '').replace(/\s+/g,' ').trim();
  function groupUrl(link) {
    if (link.origin !== location.origin || !/^\/groups\/[a-z0-9._-]+\/?$/i.test(link.pathname) ||
        /^\/groups\/(joins|feed|discover|create|search|notifications|membership)\/?$/i.test(link.pathname)) return '';
    return location.origin + link.pathname.replace(/\/$/, '');
  }
  // Directory rows are scoped to the relevant pane, never the adjacent profile.
  if (query === null) {
    const groups = ['joined','managed'].includes(kind);
    const match = {
      friends:/所有好友|すべての友達|all friends|모든 친구|전체 친구/i,
      managed:/관리 중인 그룹|groups you manage|你管理的小组|管理しているグループ/i,
      received:/친구 요청|friend requests|好友请求|友達リクエスト/i,
      suggested:/추천|suggestions|推荐|知り合いかも/i
    };
    const path = {friends:'friends/list',sent:'friends/requests',received:'friends/requests',
      suggested:'friends/suggestions',joined:'groups/joins',managed:'groups/joins'}[kind];
    if (location.pathname.replace(/\/$/,'') !== '/'+path) return null;
    const nav = [...document.querySelectorAll('[role=navigation],nav')].find(n =>
      visible(n) && match[kind==='sent'?'received':kind]?.test(n.innerText));
    let panel = kind==='joined'?main:nav;
    if (kind==='sent') {
      panel = [...document.querySelectorAll('[role=dialog]')].find(n=>visible(n) && /보낸 요청|sent requests|发出的好友请求|送信済み/i.test(n.innerText));
      if(!panel && nav && !window.__viewerSentOpened){
        const open = [...nav.querySelectorAll('[role=button],button')].find(n=>visible(n) &&
          /^(전송한 요청 보기|보낸 요청 보기|view sent requests|查看已发送的请求|送信済みリクエストを表示)$/i.test(clean(n.innerText)));
        if(open){window.__viewerSentOpened=true;open.click();}
      }
    }
    if (!panel) {
      if(kind==='managed' && main && document.querySelector('a[href*="/groups/joins"]') &&
         /가입한 그룹|groups you.ve joined|已加入的小组|参加中のグループ/i.test(document.body.innerText)) return {state:'empty',people:[]};
      return null;
    }
    const buttons = el => [...el.querySelectorAll('[role=button],button')].filter(visible);
    if(kind==='managed' && !window.__viewerManaged){
      const more=buttons(panel).find(b=>/관리 중인 그룹 더 보기|see more groups you manage|显示更多你管理的小组|管理しているグループをもっと見る/i.test(b.getAttribute('aria-label')||clean(b.innerText)));
      if(more){window.__viewerManaged=true;more.click();return null;}
    }
    if(kind==='friends' && filter){
      const input=[...panel.querySelectorAll('input')].find(n=>visible(n) && /친구 검색|search friends|搜索好友|友達を検索/i.test(n.placeholder+' '+n.getAttribute('aria-label')));
      if(!input) return null;
      if(!window.__viewerFilter){
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,filter);
        input.dispatchEvent(new Event('input',{bubbles:true}));
        window.__viewerFilter=Date.now();
        return null;
      }
      if(input.value!==filter || Date.now()-window.__viewerFilter<900 || panel.querySelector('[role=progressbar]'))return null;
    }
    if(kind==='joined' && order){
      const options=[/^기본|^Default|^默认|^デフォルト/i,/가나다순|alphabetical|按名称|名前順/i,/방문순|visited|访问|アクセス/i,/최근 가입순|newest|recently joined|最近加入|新しく参加/i,/오래된 가입순|oldest|最早加入|古い/i];
      if(!window.__viewerSort){
        const sort=buttons(panel).find(b=>/^(정렬|sort|排序|並べ替え)/i.test(clean(b.innerText)||b.getAttribute('aria-label')));
        if(!sort)return null;
        sort.click();window.__viewerSort={};return null;
      }
      if(!window.__viewerSort.at){
        const rows=[...document.querySelectorAll('[role=menuitemradio]')].filter(visible);
        if(!rows.length)return null;
        const selected=rows.find(n=>options[order].test(clean(n.innerText)));
        if(!selected)return {state:'sort-error',people:[]};
        selected.click();window.__viewerSort.at=Date.now();return null;
      }
      if(Date.now()-window.__viewerSort.at<900 || panel.querySelector('[role=progressbar]'))return null;
    }
    const people = [], seen = new Set();
    let last;
    let inside = kind!=='managed';
    for (const link of panel.querySelectorAll('h1,h2,h3,[role=heading],a[href]')) {
      if (!visible(link)) continue;
      const name = (link.innerText||'').split(/\r?\n/).map(clean)
        .filter(x=>x && !/^(온라인|현재 활동 중|active now|在线|オンライン)$/i.test(x))[0]||'';
      if (!link.matches('a[href]')){
        if(kind==='managed' && match.managed.test(name)) inside=true;
        if(kind==='managed' && /가입한 그룹|groups you.ve joined|已加入的小组|参加中のグループ/i.test(name)) break;
        continue;
      }
      if (!inside || !name || link.closest('[role=button],button') ||
          /^(그룹 보기|view group|查看小组|グループを見る)$/i.test(name)) continue;
      const url = groups ? groupUrl(link) : profileUrl(link);
      if (!url || seen.has(url)) continue;
      const card=link.closest('[role=listitem],li') || link.parentElement?.parentElement;
      const detail = (card?.innerText||'').split('\n').map(clean).find(x=>x!==name &&
        /함께 아는 친구|mutual friend|共同好友|共通の友達|마지막 활동|last active|^(?:비공개 그룹|공개 그룹|private group|public group|\d+\s*(?:분|시간|일|주)\s*전)$/i.test(x));
      seen.add(url);
      people.push({person:{name:name.split(/마지막 활동:|Last active:/i)[0].trim(),url},info:detail||''});
      last = link;
    }
    const probe = last ? scrollMore(last, panel, !!more, kind==='joined'?'document':'bounded') : undefined;
    if (more && last && !probe.triggered && !probe.at_end) last.scrollIntoView({block:'end'});
    if (people.length) return {state:'ok',people,probe};
    if (/결과가 없|찾을 수 없습니다|no results|没有结果|結果がありません|친구가 없습니다|친구가 없어요|没有好友|友達がいません|no friends|don.t have any friends|요청이 없습니다|요청이 없어요|no (new |sent |friend )?requests|没有.*请求|リクエストはありません|그룹이 없습니다|no groups/i.test(panel.innerText))
      return {state:'empty',people};
    return null;
  }
  if (location.pathname.replace(/\/$/, '') !== '/search/' + kind ||
      new URL(location.href).searchParams.get('q') !== query) return null;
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
  const resultUrl = kind==='groups'?groupUrl:profileUrl;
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
  const probe = cards.length ? scrollMore(cards.at(-1), main, !!more, 'document') : undefined;
  if (more && cards.length && !probe.triggered && !probe.at_end) cards.at(-1).scrollIntoView({block:'end'});
  if (people.length) return {state:'ok', people, probe};
  if (!cards.length && /결과가 없|검색 결과 없음|결과를 찾을 수 없|没有结果|未找到结果|結果がありません|no results|couldn.t find any results/i.test(main.innerText))
    return {state:'empty',people};
  return null;
}
