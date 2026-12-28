(url, kind, action, profileUrl) => {
  // Only the exact row or the current profile header may supply a button.
  if (location.origin!=='https://www.facebook.com'||document.querySelector('input[type=password]')) return [];
  const plain=s=> (s||'').replace(/\s+/g,' ').trim();
  const visible=n=>n.getClientRects().length && !n.closest('[aria-hidden=true],[role=article],article');
  const candidates=new Map();
  const buttonText=b=>[b.innerText,b.getAttribute('aria-label')].map(plain);
  const rules={
    send:/^(친구 추가|친구 요청 보내기|친구 .+님 추가|add friend|add .+ as (?:a )?friend|加为好友|添加好友|友達になる|友達リクエストを送信)$/i,
    cancel:/^(요청 취소|친구 요청 취소|cancel request|cancel friend request|取消请求|取消好友请求|リクエストを取り消す|リクエストをキャンセル)$/i,
    accept:/^(확인|수락|친구 요청 수락|confirm|accept|确认|接受|承認)$/i,
    decline:/^(삭제|요청 삭제|delete|delete request|删除|削除)$/i
  };
  const actions={profile:['send','cancel'],received:['accept','decline'],sent:['cancel'],suggested:['send']}[kind];
  if(!actions)return [];
  const linkUrl=n=>profileUrl(n).toLowerCase();
  const target=url.toLowerCase();
  const prior=window.__viewerFriend;
  // A request row may disappear immediately. Check fresh feedback before looking for the old button.
  if(action==='observe' && prior?.url===url){
    const confirmations={
      send:/친구 요청을 보냈|friend request sent|已发送好友请求|リクエストを送信しました/i,
      cancel:/친구 요청을 취소했|friend request cancel+ed|已取消好友请求|リクエストを取り消しました/i,
      accept:/친구 요청을 수락했|친구가 되었습니다|friend request accepted|已接受好友请求|リクエストを承認しました/i,
      decline:/친구 요청을 삭제했|friend request deleted|已删除好友请求|リクエストを削除しました/i
    };
    if([...document.querySelectorAll('[role=alert],[role=status]')].filter(visible)
      .some(n=>!prior.notices.has(plain(n.innerText)) && confirmations[prior.action]?.test(plain(n.innerText))))return ['done'];
  }
  let scope;
  if(kind==='profile'){
    if(url.includes('/groups/')||url.includes('/pages/'))return [];
    const here=new URL(location.href);
    here.pathname=here.pathname.replace(/\/about(?:\/.*)?$/,'');
    if(linkUrl(here)!==target)return [];
    scope=document.querySelector('[role=main],main');
    if(!scope)return [];
    const header=document.querySelector('h1,[role=heading][aria-level="1"]');
    if(!header)return [];
    // Do not match people in photos, friends lists or suggested profile cards.
    const tablist=scope.querySelector('[role=tablist]');
    if(!tablist)return [];
    for(const b of document.querySelectorAll('button,[role=button]')){
      if(!visible(b)||b.closest('[role=listitem],[role=dialog],[role=feed],li') ||
        !(header.compareDocumentPosition(b)&Node.DOCUMENT_POSITION_FOLLOWING) ||
        !(b.compareDocumentPosition(tablist)&Node.DOCUMENT_POSITION_FOLLOWING))continue;
      for(const a of actions)if(buttonText(b).some(t=>rules[a].test(t))) {
        candidates.set(a,candidates.has(a)?null:b);
      }
    }
  }else{
    const path=kind==='suggested'?'/friends/suggestions':'/friends/requests';
    if(location.pathname.replace(/\/$/,'')!==path)return [];
    const selector=kind==='sent'?'[role=dialog]':'[role=navigation],nav';
    const links=[...document.querySelectorAll('a[href]')].filter(n=>visible(n)&&n.closest(selector)&&linkUrl(n)===target);
    if(!links.length)return [];
    for(let el=links[0].parentElement; el && !el.matches(selector);el=el.parentElement){
      const urls=new Set([...el.querySelectorAll('a[href]')].filter(visible).map(linkUrl).filter(Boolean));
      if(!urls.has(target))break;
      // Mutual friends have linked avatars inside the row. Only named links
      // outside controls can identify the owner of a request.
      const owners=[...el.querySelectorAll('a[href]')].filter(n=>visible(n) && plain(n.innerText) &&
        !n.closest('[role=button],button') && !/함께 아는 친구|mutual friends?|共同好友|共通の友達/i.test(n.innerText));
      if(owners.some(n=>linkUrl(n)&&linkUrl(n)!==target))break;
      if(!owners.some(n=>linkUrl(n)===target))continue;
      const choices=[...el.querySelectorAll('button,[role=button]')].filter(visible);
      for(const a of actions){
        const hits=choices.filter(b=>buttonText(b).some(t=>rules[a].test(t)));
        if(hits.length===1)candidates.set(a,hits[0]);
      }
      if(candidates.size)break;
    }
  }
  const found=[...candidates].filter(([,b])=>b && !b.matches(':disabled,[aria-disabled=true]')).map(([a])=>a);
  if(kind==='received' && !(found.includes('accept') && found.includes('decline')))return [];
  if(!action)return found;
  if(action==='observe'){
    if(!prior || prior.url!==url)return [];
    return (prior.action==='send' && found.includes('cancel')) ||
      (prior.action==='cancel' && found.includes('send')) ? ['done'] : [];
  }
  if(!found.includes(action) || prior?.url===url)return [];
  window.__viewerFriend={url,action,notices:new Set([...document.querySelectorAll('[role=alert],[role=status]')].map(n=>plain(n.innerText)))};
  candidates.get(action).click();
  return ['clicked'];
}
