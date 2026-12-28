(q, {profileUrl, all, buttons, login, samePost, paste, scrollMore}) => {
  const result = (state, fields={}) => ({state,...fields});
  const wait = () => result('wait');
  const label = n => n?.getAttribute('aria-label')?.trim() || '';
  const text = n => n?.innerText?.trim() || '';
  const norm = s => s.replace(/[\u200b\ufeff]/g,'').replace(/\s+/g,' ').trim();
  // Facebook can put a live presence label inside the profile photo link.
  const presence = /^(?:온라인(?:[ ,·]*현재 활동(?: 중)?)?|(?:현재 |지금 )?활동(?: 중)?|online(?:[ ,·]*active now)?|active now|在线|当前在线|オンライン|現在アクティブ)$/i;
  const profileName = a => text(a).split(/[\r\n]+/).map(norm)
    .filter(line=>line && !presence.test(line)).join(' ');
  const photo = a => !!a.querySelector('svg image, img:not([alt]), img[alt=""]');
  const commentLink = a => a.search?.includes('comment_id=') && new URLSearchParams(a.search).has('comment_id');
  function commentAuthor(node, anchors, stamp) {
    // Ignore mentions in the comment text, including links to the same person.
    const candidates = [];
    for (const a of anchors) {
      if (a===stamp) break;
      const container = a.closest('div[dir=auto],form,button,[role=button]');
      if (container && node.contains(container)) continue;
      const url = profileUrl(a);
      if (url) candidates.push({a,url,name:profileName(a),photo:photo(a)});
    }
    const header = norm(label(node));
    const named = candidates.filter(c=>c.name && !c.photo);
    const author = named.find(c=>header.includes(c.name)) ||
      named.find(c=>commentLink(c.a)) ||
      named.find(c=>candidates.some(p=>p.photo && p.url===c.url));
    if (author) return author;
    // A photo can establish a URL, but its status text is never a name.
    const avatar = candidates.find(c=>c.photo && commentLink(c.a));
    return {a:avatar?.a,url:avatar?.url||'',name:viewerLabels.unknown};
  }
  const requested = new URL(q.url);
  if (location.origin !== 'https://www.facebook.com') return wait();
  if (login()) return result('login');
  const samePath = u => samePost(requested, u);
  if (!samePath(location)) return wait();
  const dialogs = all(document,'[role=dialog]');
  const hasPost = root => buttons(root).some(n=>/게시물에 (댓글 남기기|공감하기)|评论此帖|投稿にコメント|comment on|react to/i.test(label(n))) ||
    root.querySelector('a[href*="comment_id="],form [contenteditable=true]');
  const root = dialogs.reverse().find(hasPost) || (!dialogs.length && all(document,'[role=main],main').find(hasPost));
  const inDialog = !!root?.matches?.('[role=dialog]');
  const inRoster=['switchRoster','roster','scrollRoster','closeRoster'].includes(q.op);
  if (!root&&!inRoster) return wait();
  const article = '[role=article][aria-label]';
  const {names,reaction,commentAction,postAction,selected}=viewerReactions;
  // A post-level reaction or roster does not need the comment thread.
  const skipRows = inRoster || (!q.id && ['openRoster','hover','picker','aim','react','reacted','dismiss'].includes(q.op));
  const entries = new Map();
  for (const node of skipRows?[]:all(root,article)) {
    const links = all(node,'a[href]').filter(a=>a.closest(article)===node);
    const stamp = links.find(a=>commentLink(a) && samePath(a) && text(a));
    if (!stamp) continue;
    const params = new URL(stamp.href).searchParams;
    const parent = params.get('comment_id'), reply = params.get('reply_comment_id');
    if (!parent) continue;
    const id = reply || parent;
    const author = commentAuthor(node,links,stamp);
    const prose = all(node,'div[dir=auto]').filter(el=>el.closest(article)===node &&
      !el.closest('button,[role=button],form') && !el.querySelector('div[dir=auto]'));
    const body = prose.map(text).filter(Boolean).join('\n') ||
      all(node,'img[alt]').filter(i=>!i.closest('a,button,[role=button]')).map(i=>i.alt).join(' ') || viewerLabels.attachment;
    const actions = buttons(node).filter(n=>n.closest(article)===node);
    const manage = actions.find(n=>n.getAttribute('aria-haspopup')==='menu' &&
      /수정 또는 삭제|编辑或删除|編集または削除|edit or delete/i.test(label(n)));
    const mine = !!manage && !!q.own && author.url.toLowerCase()===q.own.toLowerCase();
    const count = actions.map(label).find(s=>/^(공감 [\d,.천만]+개|[\d,.]+ reactions)/i.test(s))?.split(', ')[0] || '';
    const row = {id,parent:reply?parent:'',name:author.name,url:author.url,
      body,time:text(stamp),count,more:'',can_reply:actions.some(n=>/^(답글 달기|回复|返信|Reply)$/i.test(text(n)))};
    row.mine=mine;
    const source=new URL(requested);
    source.searchParams.set('comment_id',parent);
    if(reply) source.searchParams.set('reply_comment_id',reply);
    row.source=source.href;
    row.links=[];
    const pushLink=(raw,title)=>{
      try {
        let u=new URL(raw);
        if(/^(l|lm)\.facebook\.com$/.test(u.hostname)&&u.pathname==='/l.php') u=new URL(u.searchParams.get('u'));
        if(u.searchParams.has('fbclid')) u.searchParams.delete('fbclid');
        if(!/^https?:$/.test(u.protocol)||u.username||u.password||row.links.some(l=>l.url===u.href)) return;
        row.links.push({url:u.href,title:title && !title.startsWith('http')?title+' ('+u.hostname+')':u.href});
      } catch {}
    };
    for(const a of links){
      if(a===author.a||a===stamp||a.closest('form,[role=button]')||!text(a)) continue;
      if(a.origin===location.origin && (samePath(a)||(profileUrl(a)&&!/^https?:/i.test(text(a))))) continue;
      pushLink(a.href,text(a));
    }
    for(const p of prose) if(!p.querySelector('a[href]'))
      for(const u of text(p).match(/https?:\/\/[^\s<>"']+/gi)||[]) pushLink(u.replace(/[.,!?]+$/,''),'');
    const mineAction=actions.find(n=>commentAction(label(n)));
    row.reacted=selected(mineAction,true);
    const age=text(stamp).match(/^(\d+)\s*(초|분|시간|일|주|개월|년|s|m|h|d|w|mo|y)(?: 전)?$/);
    row.age=age?Number(age[1])*({초:1,분:60,시간:3600,일:86400,주:604800,개월:2592000,년:31536000,s:1,m:60,h:3600,d:86400,w:604800,mo:2592000,y:31536000})[age[2]]:/^(방금|Just now)/i.test(text(stamp))?0:null;
    const total=count.match(/[\d,.]+[천만]?/)?.[0]||'0';
    row.score=Math.round(parseFloat(total.replace(/,/g,''))*(total.endsWith('천')?1000:total.endsWith('만')?10000:1));
    entries.set(id,{row,node,actions,manage});
  }
  // Reply expanders are siblings of the comment, not children of its article.
  for (const b of skipRows?[]:buttons(root)) {
    if (!/^(답글(?: [\d,.천만]+개)? (?:더 |모두 )?보기|(?:view |see )?(?:all |more )?\d* ?repl(?:y|ies)|查看(?:全部|其他|更多)?\s*[\d,]*\s*(?:条)?回复|(?:返信(?:を|\s*)|他)[\d,]*件?(?:の返信)?(?:を)?(?:さらに|すべて)?見る)$/i.test(text(b))) continue;
    for (let p=b.parentElement;p && p!==root;p=p.parentElement) {
      const owners=[...entries.values()].filter(e=>!e.row.parent && p.contains(e.node));
      if (!owners.length) continue;
      if (owners.length===1) {
        owners[0].expand=b;
        owners[0].row.more=text(b);
      }
      break;
    }
  }
  const target = entries.get(q.id);
  if (q.id && !target && !['sent','selectEdit','replace','saveEdit','edited','deleted'].includes(q.op)) return result('missing');
  if (q.op==='focus') {
    const anchor = target?.actions.find(n=>n.getAttribute('aria-haspopup')==='menu') ||
      target?.node.querySelector('a[href*="comment_id="]') || root.querySelector('form [role=textbox]');
    anchor?.scrollIntoView({block:'center'});
    anchor?.focus();
    return result('ok');
  }
  const rows = [...entries.values()].map(e=>e.row);
  const editors = () => all(root,'form [role=textbox][contenteditable=true]');
  const isEdit = e => buttons(e.closest('form').parentElement)
    .some(b=>/^(취소|取消|キャンセル|Cancel)$/i.test(text(b)));
  const isReply = e => /에게|답글|답장|回复|返信|reply/i.test(label(e));
  const mainEditor = () => {
    const fields=editors().filter(e=>/댓글|评论|コメント|comment/i.test(label(e)) && !isReply(e) && !isEdit(e));
    return fields.length===1 ? fields[0] : null;
  };
  const postButtons = inRoster?[]:buttons(root).filter(n=>!n.closest(article));
  const count = postButtons.map(n=>label(n).match(/댓글 [\d,.천만]+개|[\d,]+ comments?/i)?.[0]).find(Boolean)||'';
  // A reaction total can include people whose names Facebook does not disclose.
  const roster=dialogs.find(d=>d!==root && d.querySelector('[role=tablist] [role=tab]') &&
    all(d,'[role=tab]').some(t=>/공감을 남긴 사람|回应的用户|リアクションした人|people who reacted|reactions?/i.test(label(t))));
  if(q.op==='closeRoster'){
    const close=roster && buttons(roster).find(n=>/^(닫기|关闭|閉じる|Close)$/i.test(label(n)));
    close?.click();
    return result('ok');
  }
  if(q.op==='openRoster'){
    if(roster) return result('stale');
    const summary=target?target.actions.find(n=>/^(공감 [\d,.천만]+개|[\d,.]+ reactions)/i.test(label(n))):
      postButtons.find(n=>/^(좋아요|최고예요|힘내요|웃겨요|멋져요|슬퍼요|화나요|Like|Love|Care|Haha|Wow|Sad|Angry)[:：, ]+\s*[\d,.천만KM]+(명| people)?$/i.test(label(n)));
    if(!summary) return result('noRoster');
    summary.click();
    return result('ok');
  }
  if(['switchRoster','roster','scrollRoster'].includes(q.op)){
    if(!roster) return wait();
    const tabs=all(roster,'[role=tab]');
    // Keep the native combo and switching requests in the same order.
    const allIndex=tabs.findIndex(t=>[label(t),text(t)].some(s=>/^(전체|모든|모두|全部|すべて|all)(?:\s|[:：,(]|\d|$)/i.test(s.trim())));
    if(allIndex>0) tabs.unshift(...tabs.splice(allIndex,1));
    const choices=tabs.map(t=>label(t).replace(' 공감을 남긴 사람','').replace(/ 표시$/,'')||text(t));
    if(allIndex<0 && tabs.length===1) choices[0]=viewerLabels.all+', '+choices[0];
    const active=tabs.findIndex(t=>t.getAttribute('aria-selected')==='true');
    if(active<0) return wait();
    if(q.op==='switchRoster'){
      if(!tabs[q.tab]) return result('stale');
      if(active!==q.tab) tabs[q.tab].click();
      return result('ok');
    }
    if(active!==q.tab||(!roster.querySelector('a[href]')&&all(roster,'[role=progressbar]').length)) return wait();
    const anchors=all(roster,'a[href]').filter(a=>profileUrl(a));
    if(q.op==='scrollRoster'){
      if(!anchors.length) return result('empty');
      const probe = scrollMore(anchors.at(-1), roster, true, 'bounded');
      return result(probe.at_end ? 'empty' : 'ok', {probe});
    }
    const people=new Map();
    for(const a of anchors){
      const url=profileUrl(a);
      const row=people.get(url)||{url,name:'',kind:''};
      if(text(a)) row.name=text(a);
      const hint=label(a).split('님이 ')[1]||'';
      const kind=hint.startsWith('좋아합니다')?'좋아요':names.find(n=>hint.startsWith(n));
      row.kind=kind||row.kind||names.find(n=>choices[active].startsWith(n))||'';
      people.set(url,row);
    }
    const probe = anchors.length ? scrollMore(anchors.at(-1), roster, false, 'bounded') : undefined;
    return result('ok',{choices,people:[...people.values()].filter(p=>p.name),probe});
  }
  const snapshot = () => {
    const last = [...entries.values()].at(-1)?.node;
    const probe = last ? scrollMore(last, root, false, inDialog ? 'modal' : 'document') : undefined;
    return result('ok',{rows,count,write:!!mainEditor(),probe});
  };
  // Scope every destructive step to the selected author, ID and original text.
  const menus=()=>all(document,'[role=menu]');
  const ownTarget=target?.row.mine && target.row.body===q.original;
  const editing=()=>editors().filter(isEdit);
  const flow=window.__viewerCommentAction;
  const bound=flow && q.id && flow.id===q.id && flow.url===q.url;
  if (q.op==='manage') {
    if (!ownTarget || menus().length || editing().length) return result('stale');
    window.__viewerCommentAction={id:q.id,url:q.url,trigger:target.manage};
    target.manage.click();
    return result('ok');
  }
  if (q.op==='edit' || q.op==='delete') {
    if (!ownTarget || !bound || target.manage!==flow.trigger) return result('stale');
    const items=menus();
    if (!items.length) return wait();
    if (items.length!==1 || target.manage.getAttribute('aria-expanded')!=='true') return result('stale');
    const options=all(items[0],'[role=button],[role=menuitem]');
    const action=q.op==='edit'?/^(수정|编辑|編集|Edit)$/i:/^(삭제|删除|削除|Delete)$/i;
    const match=options.filter(n=>action.test(text(n)));
    if (match.length!==1 || !options.some(n=>/^(수정|编辑|編集|Edit)$/i.test(text(n)))) return result('stale');
    flow.kind=q.op;
    match[0].click();
    return result('ok');
  }
  if (q.op==='confirmDelete') {
    if (!ownTarget || !bound || flow.kind!=='delete') return result('stale');
    const confirms=all(document,'[role=dialog],[role=alertdialog]').filter(el=>
      !el.contains(root) && !el.querySelector('[role=article]') &&
      /이 (댓글|답글)을 삭제하시겠|删除这条评论|このコメントを削除|delete this (comment|reply)/i.test(text(el)));
    const choices=[...new Set(confirms.flatMap(el=>buttons(el).filter(b=>/^(삭제|删除|削除|Delete)$/i.test(text(b)))))];
    if (!choices.length) return wait();
    if (choices.length!==1) return result('stale');
    flow.kind='deleting';
    choices[0].click();
    return result('ok');
  }
  if (q.op==='deleted') {
    if (!bound || flow.kind!=='deleting' || target || !mainEditor() ||
        all(root,'a[href*="comment_id="]').some(a=>{
          const p=new URL(a.href).searchParams;
          return (p.get('reply_comment_id')||p.get('comment_id'))===q.id;
        })) return wait();
    delete window.__viewerCommentAction;
    return snapshot();
  }
  if (q.op==='selectEdit' || q.op==='replace' || q.op==='saveEdit') {
    if (!bound || flow.kind!=='edit') return result('stale');
    const fields=editing();
    if (fields.length!==1) return wait();
    const e=fields[0];
    if (q.op==='selectEdit') {
      if (norm(text(e))!==norm(q.original)) return result('draft');
      flow.editor=e;
      e.focus();
      const range=document.createRange();
      range.selectNodeContents(e);
      getSelection().removeAllRanges();
      getSelection().addRange(range);
      document.dispatchEvent(new Event('selectionchange'));
      return result('ok');
    }
    if (e!==flow.editor || document.activeElement!==e || !norm(q.value)) return result('draft');
    if (q.op==='replace') {
      if (norm(text(e))!==norm(q.original) || norm(getSelection().toString())!==norm(q.original)) return result('draft');
      paste(e,q.value);
      return result('ok');
    }
    if (norm(text(e))!==norm(q.value)) return result('draft');
    flow.kind='saving';
    e.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true,cancelable:true}));
    return result('ok');
  }
  if (q.op==='edited') {
    if (!bound || flow.kind!=='saving' || !target?.row.mine || norm(target.row.body)!==norm(q.value) || editing().length) return wait();
    delete window.__viewerCommentAction;
    return snapshot();
  }
  if (q.op==='read') {
    if (!rows.length && !mainEditor() && !postButtons.length) return wait();
    return snapshot();
  }
  if (q.op==='more') {
    const last = [...entries.values()].at(-1)?.node;
    if (!last) return result('empty');
    const more = buttons(root).find(n=>/^(댓글 더 보기|이전 댓글 보기|더 많은 댓글 보기|查看更多评论|以前のコメントを表示|他のコメントを見る|view (?:more|previous) comments)$/i.test(text(n)));
    if (more) {
      more.click();
      const probe = scrollMore(last, root, false, inDialog ? 'modal' : 'document');
      probe.triggered = true;
      probe.at_end = false;
      return result('ok', {probe});
    }
    const probe = scrollMore(last, root, true, inDialog ? 'modal' : 'document');
    return result(probe.at_end ? 'empty' : 'ok', {probe});
  }
  if (q.op==='expand') {
    if (!target?.expand) return result('empty');
    target.expand.click();
    return result('ok');
  }
  const matchAction = n => target ? commentAction(label(n)) : postAction(label(n));
  const actions=(target?.actions || postButtons).filter(matchAction);
  const primary=actions.length===1 ? actions[0] : null;
  const current=selected(primary,!!target);
  const picker = dialogs.find(el=>buttons(el).some(n=>/^(공감 닫기|关闭回应|リアクションを閉じる|close reactions)$/i.test(text(n)||label(n))) &&
    buttons(el).filter(n=>reaction(label(n))).length>=2);
  if (q.op==='hover') {
    if (!primary) return result('unavailable');
    if (picker) return result('stale');
    primary.scrollIntoView({block:'center'});
    for (const type of ['pointerover','mouseover','mouseenter','pointerenter','mousemove'])
      primary.dispatchEvent(new (type.startsWith('pointer')?PointerEvent:MouseEvent)(type,{bubbles:true,view:window,pointerType:'mouse'}));
    return result('ok');
  }
  if (q.op==='picker') {
    if (!picker && primary && q.tryMenu) {
      // Only open a separate menu. Clicking the primary action would change the reaction.
      const toggles=(target?.actions||postButtons).filter(n=>n!==primary &&
        /^(공감|공감하기|回应|リアクション|React)$|공감 변경$|게시물에 공감하기$/i.test(label(n)));
      if (toggles.length===1 && toggles[0].getAttribute('aria-disabled')!=='true') toggles[0].click();
      return wait();
    }
    if (!picker || !primary) return wait();
    const choices=buttons(picker).map(b=>reaction(label(b).replace(/ 삭제$/,''))).filter(Boolean);
    return result('ok',{choices,current});
  }
  if (q.op==='dismiss') {
    if (picker) {
      const close=buttons(picker).find(n=>/^(공감 닫기|关闭回应|リアクションを閉じる|close reactions)$/i.test(text(n)||label(n)));
      for (const node of [close,picker,primary].filter(Boolean))
        for (const type of ['pointerout','mouseout','mouseleave','pointerleave'])
          node.dispatchEvent(new MouseEvent(type,{bubbles:true,relatedTarget:document.body,view:window}));
      close?.click();
    }
    return result('ok');
  }
  if (q.op==='aim' || q.op==='react') {
    if (!primary || !picker || current!==q.previous) return result('stale');
    const button=buttons(picker).find(b=>reaction(label(b))===q.value && q.value);
    if (q.value && button && q.value!==current && button.getAttribute('aria-disabled')!=='true') {
      // The picker handles input on the rendered icon, not its accessible wrapper.
      const r=button.getBoundingClientRect(), clientX=r.left+r.width/2, clientY=r.top+r.height/2;
      const hit=button.querySelector('canvas') || document.elementFromPoint(clientX,clientY);
      if (!hit || !button.contains(hit)) return result('stale');
      if (q.op==='aim') {
        for (const type of ['pointerover','mouseover','mouseenter','pointerenter','mousemove'])
          hit.dispatchEvent(new (type.startsWith('pointer')?PointerEvent:MouseEvent)(type,
            {bubbles:true,view:window,clientX,clientY,pointerType:'mouse'}));
        return result('ok');
      }
      hit.click();
    }
    else if (!q.value && current && primary.getAttribute('aria-disabled')!=='true') {
      if (q.op==='react') primary.click();
    }
    else return result('stale');
    return result('ok');
  }
  if (q.op==='reacted') {
    if (!primary || picker || current!==q.value) return wait();
    return result('ok',{current,rows:target?[target.row]:[]});
  }
  if (q.op==='prepare') {
    if (editing().length) return result('draft');
    if (target) {
      if (editors().some(e=>isReply(e) && text(e))) return result('draft');
      const reply=target.actions.find(n=>/^(답글 달기|回复|返信|Reply)$/i.test(text(n)));
      if (!reply) return result('unavailable');
      reply.click();
    } else if (!mainEditor()) return result('unavailable');
    return result('ok');
  }
  const editor = () => {
    if (!target) return mainEditor();
    const candidates=editors().filter(e=>isReply(e) && !isEdit(e));
    // A reply to one's own comment has no mention. Check the enclosing thread.
    if (candidates.length!==1) return null;
    const e=candidates[0];
    if (label(e).includes('에게') && !norm(label(e)).includes(norm(target.row.name))) return null;
    let group=e.closest('form');
    while (group && group!==root && !group.contains(target.node)) group=group.parentElement;
    if (!group || group===root || group.contains(mainEditor() || document.body)) return null;
    const thread=target.row.parent || target.row.id;
    if ([...entries.values()].some(e=>group.contains(e.node) && (e.row.parent || e.row.id)!==thread)) return null;
    return e;
  };
  if (q.op==='insert') {
    const e=editor();
    if (!e) return wait();
    const prefix=norm(text(e));
    if (prefix && (!target || prefix.replace(/^@/,'')!==norm(target.row.name))) return result('draft');
    e.focus();
    const range=document.createRange();
    range.selectNodeContents(e);
    range.collapse(false);
    const selection=getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    window.__viewerComposer={editor:e,url:q.url,id:q.id};
    paste(e,(prefix?' ':'')+q.value);
    return result('ok');
  }
  if (q.op==='submit') {
    const composer=window.__viewerComposer;
    delete window.__viewerComposer;
    const e=editor();
    if (!e || document.activeElement!==e || composer?.editor!==e ||
        composer.url!==q.url || composer.id!==q.id || editing().length) return result('draft');
    const value=norm(text(e));
    if (!norm(q.value) || (value!==norm(q.value) && !(target && value.replace(/^@/,'')===norm(target.row.name+' '+q.value)))) return result('draft');
    const send=buttons(e.closest('form')).find(n=>/^(게시|전송|보내기|发布|发送|投稿|送信|Post|Send|Submit)$/i.test(label(n)) && n.getAttribute('aria-disabled')!=='true');
    if (send) send.click();
    else e.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true,cancelable:true}));
    return result('ok');
  }
  if (q.op==='sent') {
    const parent = target?.row.parent || q.id;
    const found=rows.find(r=>r.mine && !q.before.includes(r.id) && r.parent===parent &&
      (norm(r.body)===norm(q.value) || (target && norm(r.body)===norm(target.row.name+' '+q.value))));
    if (!found || editors().some(e=>norm(text(e)).endsWith(norm(q.value)))) return wait();
    return {...snapshot(),added:found.id};
  }
  return result('unavailable');
}
