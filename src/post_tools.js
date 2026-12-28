(q,{all,login,samePost,profileUrl})=>{
  if(location.origin!=='https://www.facebook.com'||login())return 'blocked';
  const visible=n=>!n.closest('[aria-hidden=true],form')&&!n.matches(':disabled,[aria-disabled=true]');
  const label=n=>(n.getAttribute('aria-label')||n.innerText||'').trim().split('\n')[0].trim();
  const options=/이 게시물에 대한 .*옵션|게시물 옵션|actions for this post|more options for this post|此帖子的操作|この投稿の操作/i;
  const menu=()=>all(document,'[role=menu]').filter(visible);
  const entries={
    edit:/^(게시물 수정|게시물 편집|Edit post|编辑帖子|投稿を編集)$/i,
    audience:/^(공개 범위 수정|공개 대상 수정|공개 범위 변경|Edit audience|Edit privacy|编辑受众|修改隐私设置|公開範囲を編集)$/i,
    save:/^(게시물 저장|동영상 저장|링크 저장|저장 취소|게시물 저장 취소|저장된 항목에서 삭제|(?:un)?save (post|video|link)|remove from saved|收藏帖子|取消收藏|投稿を保存|保存を取り消す)$/i,
    hide:/^(게시물 숨기기|숨기기|hide post|隐藏帖子|投稿を非表示)$/i,
    follow:/팔로우 취소|팔로우하기|^팔로우$|^unfollow |^follow |取消关注|^关注|フォローをやめる|フォローする/i
  };
  if(q.compose){
    if(!samePost(q.url,location)||window.__fbComposePost!==q.url)return 'blocked';
    const pattern=q.action==='edit'?/^(게시물 수정|게시물 편집|Edit post|编辑帖子|投稿を編集)$/i:/^(공유|공유하기|게시물 공유|Share(?: post)?|分享|シェア)$/i;
    const candidates=[];
    for(const root of all(document,'[role=dialog]')){
      if(![label(root),...all(root,'h1,h2,[role=heading]').map(label)].some(s=>pattern.test(s)))continue;
      const editors=all(root,'[role=textbox][contenteditable=true]').filter(n=>n.closest('[role=dialog]')===root&&!n.closest('[role=article]'));
      if(editors.length===1)candidates.push({root,editor:editors[0]});
    }
    if(candidates.length!==1)return 'wait';
    const {editor,root}=candidates[0];
    const original=editor.innerText||'';
    if(q.action==='edit'&&!original.trim())return 'wait';
    if(editor.querySelector('a[href],[contenteditable=false],img,video,[data-mention]'))return 'manual';
    if(window.__fbDraft?.editor!==editor||window.__fbDraft.original!==original){
      window.__fbDraft={root,editor,original,url:location.href,time:Date.now()};
      return 'wait';
    }
    return Date.now()-window.__fbDraft.time>=320?'draft:'+original:'wait';
  }
  let root;
  if(q.permalink){
    if(!samePost(q.url,location))return 'wait';
    root=all(document,'[role=dialog]').find(d=>all(d,'button,[role=button]').some(n=>options.test(label(n))));
    if(!root)return 'wait';
  }else{
    root=all(document,'[data-viewer-id]').find(n=>n.dataset.viewerId===q.card);
    if(!root)return q.menu?'blocked':'card';
  }
  const authors=[...root.querySelectorAll('h2 a[href],h3 a[href],h4 a[href],[role=heading] a[href],[data-ad-rendering-role=profile_name] a[href]')]
    .filter(n=>!n.closest('[role=article][aria-label*="댓글"]')&&profileUrl(n));
  const ownAction=q.action==='edit'||q.action==='audience';
  const sameAuthor=q.author && authors.length && profileUrl(authors[0]).toLowerCase()===q.author.toLowerCase();
  // Facebook recycles cards. Never identify a post by its author's name or profile alone.
  if(!q.permalink){
    const body=root.querySelector('[data-ad-preview="message"],[data-ad-comet-preview="message"],[data-ad-rendering-role="story_message"]');
    const stamp=[...root.querySelectorAll('a[href]')].find(a=>{
      if(a.origin!==location.origin || a.closest('form,h2,h3,h4,[role=heading]') ||
          (body && !(a.compareDocumentPosition(body)&Node.DOCUMENT_POSITION_FOLLOWING)))return false;
      const params=new URLSearchParams(a.search);
      if(params.has('comment_id')||params.has('reply_comment_id'))return false;
      return /\/(posts|permalink)\/[^/]+/.test(a.pathname)||params.has('story_fbid')||params.has('multi_permalinks')||
        (a.hasAttribute('aria-label') && (params.has('fbid')||params.has('v')||/\/videos\/\d+/.test(a.pathname)));
    });
    if(!q.url || !stamp || !samePost(q.url,stamp) || (ownAction&&!sameAuthor)){
      if(q.menu)return 'blocked';
      if(q.revealed||!q.url)return 'author';
      root.scrollIntoView({block:'center'});
      return 'revealed';
    }
  }else if(ownAction&&!sameAuthor)return q.menu?'blocked':'wait';
  if(q.menu){
    const trigger=window.__viewerPostTrigger;
    if(!trigger || !root.contains(trigger) || !options.test(label(trigger)) ||
        trigger.getAttribute('aria-expanded')==='false')return 'blocked';
    const menus=menu();
    if(!menus.length)return 'wait';
    if(q.permalink&&!samePost(q.url,location))return 'blocked';
    if(menus.length!==1)return 'blocked';
    const controls=trigger.getAttribute('aria-controls');
    if(controls && !document.getElementById(controls)?.contains(menus[0]))return 'blocked';
    const items=all(menus[0],'[role=menuitem]').filter(visible);
    if(!items.length)return 'wait';
    const matches=items.filter(n=>[label(n),n.innerText.trim().split('\n')[0].trim()].some(t=>entries[q.action]?.test(t)));
    if(matches.length!==1)return 'missing';
    const b=matches[0];
    if(q.action==='edit'||q.action==='audience'){
      window.__fbComposePost=q.url;
      b.click();
      return q.action==='edit'?'compose':'opened';
    }
    // Let the user hear the current action before making any one-click change.
    b.scrollIntoView({block:'nearest'});
    if(!document.hasFocus())window.addEventListener('focus',()=>{
      if(b.isConnected&&menus[0].contains(b))b.focus();
    },{once:true});
    b.focus();
    return document.activeElement===b?'focused':'missing';
  }
  if(menu().length)return 'missing';
  const buttons=all(root,'button,[role=button]').filter(b=>!b.matches(':disabled,[aria-disabled=true]') && !b.closest('form [contenteditable=true]'));
  const share=q.action==='share';
  const triggers=buttons.filter(b=>share?/^((?:.+의 )?게시물 공유|공유하기|공유|share (?:.+['’]s )?post|share|分享帖子|分享|投稿をシェア|シェア)$/i.test(label(b)):
    options.test(label(b)));
  if(triggers.length!==1)return q.permalink?'wait':'trigger';
  triggers[0].scrollIntoView({block:'center'});
  if(!share)window.__viewerPostTrigger=triggers[0];
  if(share)window.__fbComposePost=q.url;
  triggers[0].click();
  return share?'compose':'menu';
}
