(q, {profileUrl, all, login, samePost}) => {
  const wait = 'wait', stop = 'blocked';
  if (location.origin !== 'https://www.facebook.com') return wait;
  if (login()) return stop;
  const text = n => (n.innerText || n.getAttribute('aria-label') || '').trim();
  const label = n => (n.getAttribute('aria-label') || '').trim();
  const enabled = n => !n.matches(':disabled,[aria-disabled=true]');
  const same = samePost(q.url,location);
  const dialogs = () => all(document,'[role=dialog],[role=alertdialog]');
  const menus = () => all(document,'[role=menu]');
  const owner = d => all(d,'h2 a,h3 a,h4 a,[role=heading] a,[data-ad-rendering-role=profile_name] a')
    .some(a => !a.closest('[role=article][aria-label*="댓글"],form') &&
      profileUrl(a).toLowerCase() === q.own.toLowerCase());
  const flow = window.__viewerRemove;
  if (q.op === 'open') {
    if (!same) return wait;
    if (flow || menus().length) return stop;
    // The background feed also contains action buttons. Only use the permalink dialog.
    const actions = all(document,'[aria-haspopup=menu]').filter(n => {
      const d = n.closest('[role=dialog]');
      return d && enabled(n) && owner(d) &&
        /(?:이 게시물에 대한 .*옵션|^게시물 옵션|Actions for this post|More options for this post)/i.test(label(n));
    });
    if (actions.length !== 1) return wait;
    const trigger = actions[0];
    window.__viewerRemove = {trigger,root:trigger.closest('[role=dialog]'),url:q.url,own:q.own};
    trigger.click();
    return 'opened';
  }
  if (!flow || flow.url !== q.url || flow.own !== q.own) return stop;
  if (flow.started) {
    const notices = [...flow.notices];
    if (notices.some(t => /삭제할 수 없|이동할 수 없|삭제하지 못|오류가 발생|couldn.t|failed/i.test(t))) return 'failed';
    if (notices.some(t => flow.kind === 'trash'
      ? /휴지통으로 (?:이동했|이동되었|옮겼|옮겨졌)|moved to (?:the )?(?:trash|recycle bin)/i.test(t)
      : /게시물(?:을|이) 삭제(?:했|되)|post (?:was |has been )?deleted|you deleted (?:your|this) post/i.test(t))) return 'done';
    if (q.op !== 'confirm' || flow.confirmed) return wait;
    if (!same) return wait;
    const trash = flow.kind === 'trash';
    const prompt = trash ? /휴지통으로 (?:이동|옮)|move to (?:trash|recycle bin)/i :
      /게시물.{0,20}삭제|delete (?:this |your )?post/i;
    const action = trash ? /^(?:이동|휴지통으로 이동|옮기기|Move|Move to trash|Move to recycle bin)$/i :
      /^(?:삭제|게시물 삭제|Delete|Delete post)$/i;
    const choices = dialogs().filter(d => !flow.previous.has(d) && !d.contains(flow.root) &&
        !d.querySelector('[role=article]') && prompt.test(text(d)) && !/댓글을 삭제|답글을 삭제|delete (?:this )?(?:comment|reply)/i.test(text(d)))
      .flatMap(d => all(d,'button,[role=button]').filter(b => enabled(b) && action.test(text(b))));
    if (!choices.length) return wait;
    if (choices.length !== 1) return stop;
    flow.confirmed = true;
    choices[0].click();
    return 'sent';
  }
  if (!same || !flow.trigger.isConnected || !flow.root.contains(flow.trigger) || !owner(flow.root)) return stop;
  const open = menus();
  if (!open.length) return wait;
  if (open.length !== 1 || flow.trigger.getAttribute('aria-expanded') !== 'true') return stop;
  const items = all(open[0],'[role=menuitem]').filter(enabled);
  const title = n => text(n).split('\n')[0].trim();
  if (!items.length) return wait;
  if (!items.some(n => /^(게시물 수정|Edit post)$/i.test(title(n)))) return stop;
  const trash = items.filter(n => /^(휴지통으로 이동|휴지통으로 옮기기|Move to trash|Move to recycle bin)$/i.test(title(n)));
  const choices = trash.length ? trash : items.filter(n => /^(게시물 삭제|Delete post)$/i.test(title(n)));
  if (choices.length !== 1) return stop;
  const kind = trash.length ? 'trash' : 'delete';
  if (q.op === 'inspect') {
    flow.item = choices[0];
    flow.kind = kind;
    return kind;
  }
  if (q.op !== 'select' || q.kind !== kind || flow.kind !== kind || flow.item !== choices[0]) return stop;
  const messages = () => all(document,'[role=alert],[role=status]')
    .filter(n => !n.closest('[role=article],[role=feed],[role=dialog]')).map(text).filter(t => t.length < 300);
  const before = new Set(messages());
  flow.notices = new Set();
  const observer = new MutationObserver(() => {
    for (const t of messages()) if (!before.has(t)) flow.notices.add(t);
  });
  observer.observe(document.body,{subtree:true,childList:true,characterData:true});
  setTimeout(() => observer.disconnect(),20000);
  flow.previous = new Set(dialogs());
  flow.started = true;
  flow.item.click();
  return 'selected';
}
