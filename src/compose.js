(target, account, {profileUrl, all, buttons, login, paste}, request = {}) => {
  const status = state => ({state});
  if (location.origin !== 'https://www.facebook.com') return status('wait');
  if (login()) return status('login');
  const text = n => (n?.innerText || n?.getAttribute('aria-label') || '').trim();
  const label = n => (n?.getAttribute('aria-label') || text(n)).trim();
  const key = url => {
    const u = new URL(url);
    const id = u.searchParams.get('id') || u.pathname.match(/^\/people\/[^/]+\/(\d+)/)?.[1];
    return id ? 'id:' + id : 'path:' + u.pathname.replace(/\/$/, '').toLowerCase();
  };
  const main = document.querySelector('[role=main],main');
  if (!main) return status('wait');
  const group = target && new URL(target).pathname.startsWith('/groups/');
  if (group) {
    if (location.pathname.replace(/\/$/,'').toLowerCase() !== new URL(target).pathname.toLowerCase()) return status('target');
  } else if (target) {
    if (profileUrl(location).toLowerCase() !== target.toLowerCase()) return status('target');
  } else {
    if (!['/', '/home.php'].includes(location.pathname)) return status('wait');
    const own = document.querySelector('[role=navigation]:is([aria-label="바로가기"],[aria-label="바로 가기"],[aria-label="Shortcuts" i],[aria-label="快捷方式"],[aria-label="ショートカット"]) a[href]');
    if (!own || !profileUrl(own)) return status('account');
    if (key(own.href) !== account) return status('changed');
  }
  const dialogs = all(document,'[role=dialog]');
  const step = window.__viewerCompose;
  const clean = s => s.replace(/\r\n?/g,'\n').replace(/\u00a0/g,' ').replace(/[\u200b\ufeff]/g,'').trim();
  // A disappearing editor alone does not prove publication. Accept a fresh
  // story only when the author, full text and a new permalink agree.
  const stories = () => {
    const rows = new Map();
    for (const node of all(main,'[data-ad-preview="message"],[data-ad-comet-preview="message"],[data-ad-rendering-role="story_message"]')) {
      const card = node.closest('[aria-posinset],[role=article]');
      if (!card || node.closest('form,[role=dialog]')) continue;
      const author = card.querySelector('h2 a[href],h3 a[href],h4 a[href],[data-ad-rendering-role=profile_name] a[href]');
      if (!author || !profileUrl(author) || key(author.href) !== account) continue;
      const stamp = [...card.querySelectorAll('a[href*="/posts/"],a[href*="story_fbid="]')].find(a =>
        a.origin === location.origin && (a.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING));
      if (!stamp) continue;
      const url = new URL(stamp.href);
      const id = url.searchParams.get('story_fbid') || url.pathname.match(/\/posts\/([^/]+)/)?.[1];
      if (id && !rows.has(id)) rows.set(id, {node,stamp});
    }
    return rows;
  };
  if (request.action === 'observe') {
    if (!step?.sent || step.url !== location.href) return status('wait');
    // Accept only new, standalone confirmation notices outside the feed.
    const notices = [...step.notices];
    if (notices.some(t => /승인 대기|승인을 기다|等待批准|承認待ち|pending approval/i.test(t))) return status('pending');
    if (notices.some(t => /게시하지 못|게시할 수 없|couldn.t post|发布失败|投稿できませんでした|failed to post/i.test(t))) return status('failed');
    if (step.editor.isConnected && step.editor.getClientRects().length) return status('wait');
    if (notices.some(t => /^(?:게시물이 (?:성공적으로 )?게시되었습니다|帖子已发布|投稿しました|게시되었습니다|게시물을 공유했습니다|(?:your )?post (?:was )?(?:published|shared))(?:[.!\s]|$)/i.test(t))) return status('success');
    if (step.before.size && Date.now() - step.clickedAt >= 2000 && !dialogs.length) {
      for (const [id,{node,stamp}] of stories()) {
        if (!step.before.has(id) && clean(node.innerText) === step.body &&
            [label(stamp),text(stamp)].some(v => /^(방금(?: 전)?|刚刚|たった今|just now)$/i.test(v))) return status('matched');
      }
    }
    return status('wait');
  }
  if (request.action && (!step?.ready || step.sent)) return status('changed');
  if (!step) {
    if (dialogs.some(d => d.querySelector('[contenteditable=true]'))) return status('blocked');
    const pattern = group ? /^(글쓰기|글을 써보세요|write something|写点什么|投稿する|テキストを入力)(?:\.{3}|…)?$/i : target ? /님에게 글을 남|^write something to |^(?:给|向).+?(?:留言|写点什么)|.+(?:さんに|さんのタイムラインに)(?:何か|投稿|メッセージ)/i : /무슨 생각|你在想什么|今なにしてる|what.s on your mind/i;
    const matches = buttons(main).filter(b => !b.closest('[role=article],[role=feed],article') &&
      !b.matches('[aria-disabled=true],:disabled') && pattern.test(text(b)) && text(b).length < 120);
    if (matches.length !== 1) return status('missing');
    window.__viewerCompose = {opened:true};
    matches[0].click();
    return status('opening');
  }
  if (step.current && !step.closed) {
    const panel = dialogs.find(d => d.querySelector('input[type=radio],[role=radio]') &&
      buttons(d).some(b => /^(돌아가기|뒤로|返回|戻る|Back)$/i.test(label(b))));
    if (!panel) return status('options');
    const radios = [...panel.querySelectorAll('input[type=radio],[role=radio]')];
    if (!radios.length) return status('options');
    const choices = [];
    const options = new Map();
    const checked = r => r.checked || r.getAttribute('aria-checked') === 'true';
    if (!radios.some(checked)) return status('options');
    let current = step.current;
    for (const r of radios) {
      let row = r;
      for (let i=0; i<5 && !text(row); i++) row = row.parentElement;
      const name = text(row).split('\n')[0].trim();
      if (!/^(전체 공개|친구만|친구|나만 보기|친한 친구|公开|好友|仅自己|密友|公開|友達|自分のみ|親しい友達|Public|Friends|Only me|Close friends)$/i.test(name) ||
          r.matches('[aria-disabled=true]') || r.querySelector('[role=button],button')) continue;
      if (checked(r)) current = name;
      options.set(name, r);
      if (!choices.includes(name)) choices.push(name);
    }
    if (!request.action) {
      if (!choices.length) return status('options');
      step.ready = true;
      step.initial = current;
      return {state:'ready',current,choices};
    }
    const same = request.scope === step.initial;
    if (!step.selecting && current !== step.initial) return status('changed');
    if (!same) {
      const radio = options.get(request.scope);
      if (!radio) return status('changed');
      if (!checked(radio)) {
        if (!step.selecting) {
          step.selecting = true;
          radio.click();
        }
        return status('options');
      }
      // Facebook marks the current default as checked and disabled until
      // a different audience is selected. Never commit a default change.
      if (panel.querySelector('input[type=checkbox]:checked,[role=checkbox][aria-checked=true]'))
        return status('changed');
    }
    const done = buttons(panel).find(b => same ? /^(돌아가기|뒤로|返回|戻る|Back)$/i.test(label(b)) : /^(완료|完成|完了|Done)$/i.test(label(b)));
    if (!done || done.matches(':disabled,[aria-disabled=true]')) return status('options');
    step.closed = true;
    done.click();
    return status('wait');
  }
  const d = dialogs.find(n => n.querySelector('[role=textbox][contenteditable=true]') && /게시물 만들기|创建帖子|投稿を作成|create post/i.test(label(n)+' '+text(n)));
  if (!d) return status('dialog');
  const editor = d.querySelector('[role=textbox][contenteditable=true]');
  if (!step.pasted && clean(editor.innerText)) return status('draft');
  const links = all(d,'a[href]').filter(a => profileUrl(a));
  if (!links.some(a => key(a.href) === account && (group || /타임라인|时间线|タイムライン|timeline/i.test(label(a))))) return status('actor');
  if (target && !group && !/님에게|님께|write something|(?:给|向).+?(?:留言|写点什么)|.+(?:さんに|さんのタイムラインに)(?:何か|投稿|メッセージ)/i.test(label(editor)+' '+editor.getAttribute('aria-placeholder'))) return status('recipient');
  const scope = buttons(d).find(b => /^(공개 범위 수정|编辑受众|编辑隐私设置|公開範囲を編集|Edit privacy|Edit audience)/i.test(label(b)));
  if (!scope) return status('scope');
  const current = label(scope).replace(/^(공개 범위 수정|编辑受众|编辑隐私设置|公開範囲を編集|Edit privacy|Edit audience)[.:,\s]*/i,'').trim() || text(scope);
  if (!current || /^(공개 범위 수정|编辑受众|编辑隐私设置|公開範囲を編集|Edit privacy|Edit audience)$/i.test(current)) return status('scope');
  if (group) {
    // A single, fixed group audience and the signed-in author are mandatory at each step.
    if (!scope.matches('[aria-disabled=true],:disabled') ||
        !/공개 그룹|공개그룹|公开小组|私密小组|公開グループ|非公開グループ|public group|private group/i.test(current)) return status('scope');
    const anonymous = all(d,'[role=switch],[aria-pressed],input[type=checkbox]').find(n=>
      /익명|anonymous|匿名/i.test(label(n)+' '+text(n.parentElement)));
    if (anonymous && !(anonymous.matches('[aria-checked=false],[aria-pressed=false]') ||
         (anonymous.matches('input[type=checkbox]')&&!anonymous.checked))) return status('actor');
    if (/익명 참여자|익명 멤버|anonymous participant|anonymous member|匿名成员|匿名メンバー/i.test(label(editor))) return status('actor');
    if (step.groupDialog && step.groupDialog!==d) return status('changed');
    step.groupDialog=d;
    if (request.action && current!==step.original) return status('scope');
  }
  if (request.action) {
    const normalize = s => s.replace(/^친구만$/, '친구');
    if (request.scope === step.initial ? current !== step.original :
        ![current, text(scope)].some(v => normalize(v) === normalize(request.scope))) return status('scope');
    if (!clean(request.body) || dialogs.some(other => other !== d && other.querySelector('input[type=radio]')))
      return status('wait');
    if (!step.pasted) {
      if (request.action !== 'prepare') return status('changed');
      editor.focus();
      step.pasted = true;
      paste(editor, request.body);
      return status('wait');
    }
    const body = clean(request.body);
    const lines = [...editor.children].map(p => p.innerText.replace(/\n$/,'')).join('\n');
    if (![editor.innerText, lines].some(v => clean(v) === body)) return status('body');
    if (d.querySelector('[data-lexical-decorator=true],video,[aria-label="删除附件"],[aria-label="添付ファイルを削除"],[aria-label="Remove attachment"],[aria-label="첨부 파일 삭제"],[aria-label="미리 보기 삭제"]'))
      return status('attachment');
    const publish = buttons(d).filter(b => /^(게시|发布|投稿|Post)$/i.test(label(b)) && !b.matches(':disabled,[aria-disabled=true]'));
    if (publish.length !== 1) return status('wait');
    if (request.action === 'prepare') return status('verified');
    if (request.action !== 'publish') return status('changed');
    const messages = () => all(document,'[role=alert],[role=status]')
      .filter(n => !n.closest('article,[role=article],[role=feed],[contenteditable=true]'))
      .map(text).filter(t => t.length && t.length < 300);
    const previous = new Set(messages());
    step.notices = new Set();
    // Facebook can remove the toast before the next poll.
    const observer = new MutationObserver(() => {
      for (const t of messages()) if (!previous.has(t)) step.notices.add(t);
    });
    observer.observe(document.body,{subtree:true,childList:true,characterData:true});
    setTimeout(() => observer.disconnect(),20000);
    step.url = location.href;
    step.before = new Set(stories().keys());
    step.body = body;
    step.clickedAt = Date.now();
    step.editor = editor;
    step.sent = true;
    publish[0].click();
    return status('sent');
  }
  step.original = current;
  if (scope.matches('[aria-disabled=true],:disabled')) {
    step.ready = true;
    step.initial = current;
    return {state:'ready',current,choices:[]};
  }
  step.current = current;
  scope.click();
  return status('options');
}
