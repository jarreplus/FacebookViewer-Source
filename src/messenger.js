(q,{all,login,paste})=>{
  const result=(state,rows=[],pin=false)=>({state,rows,pin});
  if(location.origin!=='https://www.facebook.com'||login())return result('origin');
  const label=n=>(n?.getAttribute('aria-label')||'').trim();
  const clean=s=>(s||'').replace(/\s+/g,' ').trim();
  const text=n=>clean(n.innerText);
  const accessible=n=>{
    const ids=(n.getAttribute('aria-labelledby')||'').split(/\s+/).filter(Boolean);
    const refs=ids.map(id=>document.getElementById(id)).filter(Boolean);
    return clean(label(n)||refs.map(el=>label(el)||el.textContent).join(' ')||text(n));
  };
  const pin=all(document,'input,[role=textbox],button,[role=button]').some(n=>/\bPIN\b/i.test(label(n)+' '+(n.placeholder||'')));
  const chatPath=path=>/^\/messages\/(?:e2ee\/)?t\/[a-zA-Z0-9._-]+\/?$/.test(path);
  const settingsFor=name=>all(document,'[role=button],button').filter(b=>{
    const s=clean(label(b));
    return s.startsWith(name) && /^[,，、 ]+?(?:채팅 설정|chat settings|聊天设置|チャット設定)$/i.test(s.slice(name.length));
  });
  if(['settings','fullChat','chatPath'].includes(q.op)){
    if(chatPath(location.pathname))return result('threadPath',[{path:location.pathname,value:''}]);
    if(q.op==='chatPath')return result('wait');
    if(!window.__viewerContact||window.__viewerContact.name!==q.recipient)return result('blocked');
    if(q.op==='settings'){
      const hits=settingsFor(clean(q.recipient));
      if(hits.length!==1||window.__viewerContact.previous.has(hits[0]))return result('wait');
      if(all(document,'[role=menu]').length)return result('blocked');
      hits[0].click();
      return result('menu');
    }
    const open=all(document,'[role=menuitem]').filter(b=>/^(Messenger에서 열기|Open in Messenger|在 Messenger 中打开|Messengerで開く)$/i.test(label(b)||text(b)));
    if(open.length!==1)return result('wait');
    const a=open[0].closest('a[href]')||open[0].querySelector('a[href]');
    if(a&&a.origin===location.origin&&chatPath(a.pathname))return result('threadPath',[{path:a.pathname,value:''}]);
    if(a)return result('blocked');
    open[0].click();
    return result('moving');
  }
  if(q.op==='contact'){
    const expected=new URL(q.path);
    const actual=new URL(location.href);
    const same=actual.pathname.replace(/\/$/,'')===expected.pathname.replace(/\/$/,'') &&
      actual.searchParams.get('id')===expected.searchParams.get('id');
    const matches=all(document,'[role=button],button,a[href*="/messages/"]').filter(n=>
      !n.closest('[role=dialog],[role=article],[role=banner],[role=navigation]') &&
      /^(메시지|메시지 보내기|Message|Send message|发消息|发送消息|メッセージ|メッセージを送信)$/i.test(label(n)||text(n)) &&
      !n.matches('[aria-disabled=true],:disabled'));
    const name=clean(q.recipient);
    const names=all(document,'h1,[role=heading][aria-level="1"],[role=button],img[alt],[role=img]').filter(n=>
      !n.closest('[role=dialog],[role=article],[role=banner],[role=navigation]') &&
      [label(n),text(n),n.alt].some(s=>clean(s)===name));
    // Require the selected profile address and a matching name in its header.
    let section=matches[0]?.parentElement;
    while(section && section!==document.body && !section.matches('main,[role=main]') &&
         !names.some(n=>section.contains(n)))section=section.parentElement;
    const header=section && section!==document.body && names.some(n=>section.contains(n));
    if(!same||!name||!header||matches.length!==1)return {...result('wait'),counts:[Number(same),names.length,matches.length,Number(!!header),Number(expected.searchParams.has('id'))]};
    window.__viewerContact={name:q.recipient,previous:new Set(settingsFor(name))};
    matches[0].click();
    return result('opened');
  }
  if(!q.path){
    if(!['/','/home.php'].includes(location.pathname))return result('home');
    const dialog=all(document,'[role=dialog]').find(d=>/Messenger/i.test(label(d))||d.querySelector('a[href*="/messages/"]'));
    if(!dialog){
      const opener=all(document,'[role=banner] [role=button],header button').find(n=>/^Messenger(?:$|[ ,，、])/i.test(label(n)));
      if(opener&&!opener.dataset.viewerOpened){
        opener.dataset.viewerOpened='true';
        opener.click();
      }
      return result(opener?'dialog':'header');
    }
    const grid=all(dialog,'[role=grid]').find(g=>g.querySelector('[role=row]'));
    if(!grid)return result('chats',[],pin);
    const rows=[],seen=new Set();
    for(const row of all(grid,'[role=row]')){
      const a=all(row,'a[href]').find(a=>a.origin===location.origin&&/^\/messages\/(?:e2ee\/)?t\/[a-zA-Z0-9._-]+\/?$/.test(a.pathname));
      if(!a||seen.has(a.pathname))continue;
      const value=accessible(a)||accessible(row);
      if(!value)continue;
      // Limit matching to status labels, never a message preview containing "unread".
      const unread=/^(?:[^:：·]{1,100}\s)?(?:읽지 않은 메시지|Unread messages?|未读消息|未読メッセージ)\s*[:：]/i.test(value) ||
        [row,a,...row.querySelectorAll('[aria-label],[title]')].some(n=>
        [label(n),n.title].some(s=>/^(?:읽지 않음|읽지 않은 (?:메시지|대화)|Unread(?: (?:chat|message)s?)?|未读(?:消息)?|未読(?:メッセージ)?)$/i.test(typeof s==='string'?s.trim():'')));
      rows.push({path:a.pathname,value,unread});
      seen.add(a.pathname);
    }
    return result(rows.length?'ok':'links',rows,pin);
  }
  if(location.pathname.replace(/\/$/,'')!==q.path.replace(/\/$/,''))return result('address',[],pin);
  // A recovery prompt belongs to Facebook. Never read or fill the PIN control.
  if(pin && all(document,'[role=dialog]').some(d=>d.querySelector('input') && /PIN/i.test(d.innerText)))return result('restore',[],true);
  const mains=all(document,'[role=main],main').filter(m=>m.querySelector('[role=grid],[role=log]'));
  const main=mains.find(m=>m.querySelector('[role=log]'))||mains[0];
  if(!main)return result('main',[],pin);
  const grids=all(main,'[role=log],[role=grid]').filter(g=>!g.closest('[role=navigation],aside,[role=dialog]') &&
    (g.matches('[role=log]') || !all(g,'[role=row] a[href]').some(a=>a.origin===location.origin&&/^\/messages\/(?:e2ee\/)?t\//.test(a.pathname))));
  const grid=grids.find(g=>g.matches('[role=log]'))||grids[0];
  if(!grid)return result('thread',[],pin);
  // Messenger exposes each message as an article or a document. Some
  // versions put the accessible sender and text on an inner group.
  // Some wrappers have display:contents. Check visibility on their children.
  const visibleNodes=sel=>[...grid.querySelectorAll(sel)].filter(n=>
    !n.closest('[aria-hidden=true],[hidden]') && (n.getClientRects().length || all(n,'[role=group],span,a,div').length));
  let nodes=[];
  for(const sel of ['[role=document],[role=article],article','[role=row],[role=listitem]',
      '[role=group][aria-label],[role=group][aria-labelledby]','[data-scope=message]']){
    nodes=visibleNodes(sel).filter(n=>!grid.contains(n.parentElement.closest(sel)));
    if(nodes.length)break;
  }
  const rows=[];
  for(const n of nodes){
    const group=n.querySelector('[role=group][aria-label],[role=group][aria-labelledby]');
    const value=(group && accessible(group))||accessible(n)||clean(n.textContent);
    if(value){
      const heading=n.querySelector('[role=heading],h3,h4,h5');
      const own=/보낸 메시지|내가 보냄|^you sent|^you:|你发送了|你发的消息|自分が送信|あなたが送信/i.test(clean(heading?.innerText||value));
      const links=new Map();
      for(const a of n.querySelectorAll('a[href]')){
        try{
          let url=new URL(a.href);
          if(/^(?:l|lm)\.facebook\.com$/.test(url.hostname)&&url.pathname==='/l.php')url=new URL(url.searchParams.get('u'));
          if(!/^https?:$/.test(url.protocol)||url.username||url.password||
             (url.origin===location.origin && (/^\/messages\//.test(url.pathname)||a.querySelector('img,svg')&&!text(a))))continue;
          links.set(url.href,{title:text(a)||url.href,url:url.href});
        }catch{}
      }
      const raw=(n.innerText||'').trim();
      const flat=clean(raw);
      const detail=raw && flat!==raw && value.includes(flat)?value.replace(flat,()=>raw):'';
      const media=[];
      if(n.querySelector('video,[aria-label*="동영상"],[aria-label*="video" i]'))media.push('video');
      if(n.querySelector('audio,[aria-label*="음성 메시지"],[aria-label*="voice message" i]'))media.push('audio');
      if(n.querySelector('a[download],a[href*="attachment"],[aria-label*="파일 다운로드"],[aria-label*="Download file" i]'))media.push('file');
      if(all(n,'img').some(i=>i.width>=90 && i.height>=70 && !i.closest('[role=button]')))media.push('photo');
      rows.push({path:n.dataset.viewerMessageId ||= crypto.randomUUID(),value,own,detail,media,links:[...links.values()]});
    }
  }
  const editors=all(main,'[role=textbox][contenteditable=true]').filter(n=>!n.closest('[role=dialog],[role=navigation],[role=log]'));
  const editor=editors.length===1?editors[0]:null;
  const recipient=clean(label(grid)||main.querySelector('h1,[role=heading]')?.innerText);
  const cancelReply=()=>all(main,'[role=button],button').find(n=>
    /^(답장 취소|답글 취소|Cancel reply|Remove reply|取消回复|返信をキャンセル)$/i.test(label(n)));
  const menus=()=>all(document,'[role=menu]').filter(m=>m.querySelector('[role=menuitemradio]') && (m.querySelector('img[alt]')||/공감|reaction|表情|リアクション/i.test(label(m))));
  const ctx=window.__viewerAction;
  const valid=()=>ctx && ctx.grid===grid && ctx.recipient===recipient && q.recipient===recipient &&
    !pin && nodes.includes(ctx.node) && ctx.node.dataset.viewerMessageId===ctx.id &&
    rows.some(r=>r.path===ctx.id && r.value===ctx.value);
  const emoji=b=>clean(b.querySelector('img[alt]')?.alt||label(b)||text(b));
  const managementMenu=()=>all(document,'[role=menu]').filter(m=>!m.closest('[aria-hidden=true]')&&all(m,'[role=menuitem]').some(b=>b.closest('[role=menu]')===m));
  if(q.op==='listActions'||q.op==='manageItem'){
    if(!valid()||ctx.op!=='manage')return result('changed');
    const menus=managementMenu();
    if(!menus.length)return {...result('wait'),counts:['menu','menuitem','dialog','listbox','option'].map(r=>all(document,'[role='+r+']').length)};
    if(menus.length!==1)return result('blocked');
    const menu=menus[0];
    const action=b=>clean(label(b)||b.innerText.split('\n')[0]);
    if(q.op==='listActions'){
      const controls=all(menu,'[role=menuitem]').filter(b=>!b.matches('[aria-disabled=true],:disabled'));
      if(!controls.length)return result('wait');
      ctx.menu=menu;
      ctx.items=[];
      for(const b of controls){
        const value=action(b);
        const edit=/^(수정|편집|메시지 (수정|편집)|edit( message)?|编辑(消息)?|編集|メッセージを編集)$/i.test(value);
        const remove=/^(삭제|삭제하기|메시지 삭제|메시지 전송 취소|나에게서만 삭제|나만 삭제|전송 취소|보내기 취소|보낸 메시지 취소|모두에게서 삭제|remove( message)?|delete( message)?|unsend( message)?|(?:delete|remove|unsend) for (?:you|everyone)|删除(消息)?|撤回|送信を取り消す|削除|送信取消)$/i.test(value);
        if(edit||remove)ctx.items.push({b,edit,path:crypto.randomUUID(),value});
      }
      return result(ctx.items.length?'choices':'manual',ctx.items.map(({path,value})=>({path,value})));
    }
    const item=ctx.items?.find(i=>i.path===q.text);
    if(!item||menu!==ctx.menu||!menu.contains(item.b)||!item.b.getClientRects().length||
       item.b.matches('[aria-disabled=true],:disabled')||action(item.b)!==item.value)return result('blocked');
    // Only edit opens a composer. Never invoke a removal command automatically.
    if(item.edit)item.b.click();
    else {
      const focus=()=>{if(menu.contains(item.b)&&item.b.isConnected)item.b.focus()};
      if(!document.hasFocus())window.addEventListener('focus',focus,{once:true});
      focus();
    }
    return result(item.edit?'editor':'focused');
  }
  if(q.op==='replyReady'){
    if(!valid()||ctx.op!=='reply'||ctx.id!==q.text)return result('blocked');
    ctx.cancel=cancelReply();
    return result(ctx.cancel&&editor?'ready':'wait');
  }
  if(q.op==='options'){
    if(!valid()||ctx.op!=='react'||ctx.id!==q.text)return result('blocked');
    const pickers=menus();
    if(pickers.length!==1)return result('wait');
    const menu=pickers[0];
    if(!/공감|reaction|表情|心情|リアクション/i.test(accessible(menu)))return result('blocked');
    const options=all(menu,'[role=menuitemradio]').filter(b=>emoji(b)&&b.getAttribute('aria-disabled')!=='true');
    if(!options.length)return result('wait');
    ctx.menu=menu;
    ctx.items=options.map(b=>({b,path:crypto.randomUUID(),value:emoji(b),own:b.getAttribute('aria-checked')==='true'}));
    return result('choices',ctx.items.map(({path,value,own})=>({path,value,own})));
  }
  if(q.op==='choose'){
    if(!valid()||ctx.op!=='react'||!menus().includes(ctx.menu))return result('blocked');
    const item=ctx.items?.find(i=>i.path===q.text);
    if(!item||!ctx.menu.contains(item.b)||!item.b.getClientRects().length||emoji(item.b)!==item.value||
       (item.b.getAttribute('aria-checked')==='true')!==item.own||item.b.matches(':disabled,[aria-disabled=true]'))return result('blocked');
    delete window.__viewerAction;
    item.b.click();
    return result('requested');
  }
  if(q.op==='dismiss'){
    if(!ctx||ctx.grid!==grid||recipient!==q.recipient)return result('blocked');
    delete window.__viewerAction;
    if(ctx.op==='reply'){
      if(!ctx.cancel||cancelReply()!==ctx.cancel)return result('blocked');
      ctx.cancel.click();
    }else{
      const active=ctx.menu?.querySelector('[role=menuitemradio],[role=menuitem]');
      active?.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',code:'Escape',keyCode:27,bubbles:true}));
      if(ctx.menu?.isConnected && ctx.launcher?.isConnected && ctx.launcher.getClientRects().length && ctx.launcher.getAttribute('aria-expanded')==='true'){
        ctx.launcher.click();
      }else if(editor){
        for(const type of ['pointerdown','mousedown','mouseup','click'])editor.dispatchEvent(new (type==='pointerdown'?PointerEvent:MouseEvent)(type,{bubbles:true,view:window}));
        editor.focus();
      }
    }
    return result('closing');
  }
  if(q.op==='closed')return result(cancelReply()||menus().length||managementMenu().length?'wait':'closed');
  if(['reply','react','manage'].includes(q.op)){
    const node=nodes.find(n=>n.dataset.viewerMessageId===q.text);
    if(!node||!recipient||recipient!==q.recipient||pin||all(document,'[role=dialog]').length)return result('blocked');
    let root=node;
    const index=nodes.indexOf(node);
    while(root.parentElement && root.parentElement!==grid && ![nodes[index-1],nodes[index+1]].some(other=>other&&root.parentElement.contains(other))){
      root=root.parentElement;
      if(root.matches('[role=row]'))break;
    }
    const target=(window.__viewerActionTarget===node&&root.contains(window.__viewerTrigger)&&window.__viewerTrigger)||root.querySelector('[role=button][aria-label][tabindex]')||node.closest('[tabindex]')||node;
    const controls=all(root,'button,[role=button]');
    const wait=()=>({...result('wait'),counts:[controls.length,controls.filter(b=>/답장|답글|Reply/i.test(label(b))).length,
      controls.filter(b=>/공감|반응|리액션|React/i.test(label(b))).length,
      controls.filter(b=>/옵션|작업|더 보기|more|actions/i.test(label(b))).length,root.contains(document.activeElement)?1:0]});
    if(window.__viewerActionTarget!==node || !root.contains(document.activeElement)){
      window.__viewerActionTarget=node;
      window.__viewerTrigger=target;
      node.scrollIntoView({block:'center',behavior:'instant'});
      target.focus({preventScroll:true});
      for(const type of ['pointerover','mouseover','mouseenter','mousemove']){
        target.dispatchEvent(new (type==='pointerover'?PointerEvent:MouseEvent)(type,{bubbles:true,view:window}));
      }
      return wait();
    }
    if(q.op==='manage' && managementMenu().length)return result('blocked');
    const pattern=q.op==='manage'?/(?:옵션|작업|더 ?보기|more|actions|更多|その他|他のオプション)/i:q.op==='reply'?/^(?:(?:이 )?메시지에? )?(?:답장(?:하기)?|답글(?: 달기)?|Reply(?: to (?:this )?message)?|回复(?:消息)?|返信)$/i:
      /^(?:(?:이 )?메시지에? |이모티콘으로 |이모지로 |이모티콘으로 반응 )?(?:공감(?:하기| 표현(?:하기)?| 남기기| 추가)?|반응하기|리액션|React(?: to (?:this )?message)?|Add reaction|添加心情|表情回应|リアクション|リアクションする)$/i;
    const actions=controls.filter(n=>!n.hasAttribute('aria-pressed') && !n.querySelector('[role=heading],h3,h4,h5') &&
      (q.op!=='manage'||(!!label(n)&&label(n).length<=65&&!/삭제|취소|편집|수정|공감|답장|Delete|Remove|Unsend|React|Reply/i.test(label(n)))) &&
      (pattern.test((label(n)||n.title||'').replace(/\s*\([^)]*\)$/,'').trim()) || (q.op==='react' && /으로 공감하기$/.test(label(n)))) && !n.matches(':disabled,[aria-disabled=true]'));
    if(actions.length!==1)return wait();
    delete window.__viewerActionTarget;
    delete window.__viewerTrigger;
    const selected=rows.find(r=>r.path===q.text);
    if(!selected||cancelReply()||menus().length||(q.op==='reply'&&(!editor||clean(editor.innerText))))return result('blocked');
    window.__viewerAction={op:q.op,node,grid,id:q.text,value:selected.value,recipient,launcher:actions[0]};
    actions[0].click();
    return result('opened');
  }
  if(q.op==='older'){
    if(!recipient||recipient!==q.recipient||!nodes.length)return result('blocked');
    nodes[0].scrollIntoView({block:'start',behavior:'instant'});
    for(let p=nodes[0].parentElement;p&&main.contains(p);p=p.parentElement){
      if(p.scrollHeight>p.clientHeight+1&&/auto|scroll/.test(getComputedStyle(p).overflowY)){
        p.scrollTop=getComputedStyle(p).flexDirection==='column-reverse'?-p.scrollHeight:0;
        break;
      }
    }
  }
  if(['read','live','older'].includes(q.op))return {
    ...result(rows.length||(editor&&q.allowEmpty)?'ok':'messages',rows,pin),
    recipient,editable:!!editor,
    counts:[grid.querySelectorAll('[role=document]').length,grid.querySelectorAll('[role=article]').length,
      grid.querySelectorAll('[role=group]').length,grid.querySelectorAll('[aria-label]').length,grid.children.length]
  };
  if(!editor||pin||!recipient||recipient!==q.recipient||all(document,'[role=dialog]').length)return result('blocked');
  const norm=s=>s.replace(/\r\n?/g,'\n').replace(/\u00a0/g,' ').trim();
  const draft=()=>norm(editor.innerText);
  if(q.op==='prepare'||q.op==='send'){
    const cancel=cancelReply();
    if(q.reply){
      if(!valid()||ctx.op!=='reply'||ctx.id!==q.reply||!cancel||ctx.cancel!==cancel)return result('blocked');
    }else if(cancel||ctx?.op==='reply')return result('blocked');
  }
  if(q.op==='prepare'){
    // A failed attempt may leave this exact text in the Facebook composer.
    // Never append to it or replace another draft.
    if(!norm(q.text)||(draft()&&draft()!==norm(q.text)))return result('draft');
    if(editor.closest('[role=region]')?.querySelector('[aria-label*="첨부 파일 삭제"],[aria-label*="Remove attachment" i],[aria-label*="取消附件"],[aria-label*="添付ファイルを削除"]'))return result('draft');
    window.__viewerMessage={editor,grid,clicked:false,last:nodes.at(-1)};
    editor.focus();
    if(!draft())paste(editor,q.text);
    return result('prepared');
  }
  const job=window.__viewerMessage;
  if(!job||editor!==job.editor||grid!==job.grid)return result('blocked');
  if(q.op==='send'&&!job.clicked){
    if(draft()!==norm(q.text))return result('mismatch');
    const send=all(editor.closest('[role=region]')||main,'button,[role=button]').filter(n=>!n.closest('[role=log],[role=grid],[role=dialog]') &&
      /^(?:보내기|메시지 보내기|Enter 키를 눌러 (?:보내기|전송하세요|보내세요)|Send(?: message)?|Press Enter to send|发送(?:消息)?|送信|メッセージを送信)(?:\s*\(Enter\))?$/i.test(label(n)) &&
      !n.matches(':disabled,[aria-disabled=true]'));
    if(send.length!==1)return result('no_button');
    job.clicked=true;
    send[0].click();
    delete window.__viewerAction;
    return result('clicked');
  }
  if(q.op==='check'&&job.clicked){
    const last=nodes.at(-1);
    if(!draft()&&last&&last!==job.last&&rows.at(-1)?.own&&
       (clean(last.innerText).includes(clean(q.text))||rows.at(-1).value.includes(clean(q.text)))){
      delete window.__viewerMessage;
      return result('shown',rows);
    }
    return result('pending');
  }
  return result('blocked');
}
