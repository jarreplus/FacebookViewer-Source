(main, values) => {
  // One action per snapshot. A new document starts with no filter state.
  const key = JSON.stringify(values);
  const state = window.__viewerPostFilter ??= {key, started: performance.now()};
  const now = performance.now();
  if (state.key !== key) return 'wait';
  if (state.ready) return 'ok';
  const all = (root, sel) => [...root.querySelectorAll(sel)].filter(el => el.getClientRects().length);
  const text = el => (el.innerText || el.getAttribute('aria-label') || '').trim();
  const buttons = root => all(root, '[role=button],button');
  const dialog = all(document, '[role=dialog]').find(el =>
    /^(게시물 필터|帖子筛选|筛选帖子|投稿フィルター|投稿を絞り込む|Post filters|Filter posts)$/im.test(text(el)));
  const findFilter = () => buttons(main).find(el => /^(필터|筛选|フィルター|Filters)$/i.test(text(el)) &&
    !el.closest('[role=article],[aria-posinset]'));
  if (now - state.started > 16000) return 'filter_error';
  if (state.submitted) {
    if (dialog || now - state.submitted < 650) return 'wait';
    // Do not pass pre-filter stories to the reader or automatic scrap.
    if (state.old && state.old.isConnected) {
      // Facebook can retain the same first card. Reopen the dialog once
      // and verify the selected values instead of waiting for its removal.
      if (now - state.submitted < 1800) return 'wait';
      const button = findFilter();
      if (!button) return 'wait';
      state.confirm = true;
      state.submitted = 0;
      button.click();
      return 'wait';
    }
    state.ready = true;
    delete state.old;
    return 'ok';
  }
  if (!dialog) {
    if (!state.opened) {
      const button = findFilter();
      if (button) {
        state.opened = true;
        button.click();
      }
    }
    return 'wait';
  }
  const combos = all(dialog, '[role=combobox]');
  const labels = [/종료 날짜 년|年|year/i,/종료 날짜 월|月|month/i,/종료 날짜 일|日|day/i,
    /게시자|发布者|投稿者|posted by/i,/개인정보|공개 범위|隐私|公開範囲|privacy/i,/태그된|标记|タグ|tagged/i];
  const choices = {
    '나':['me','you','我','自己','自分'],'기타':['others','其他人','その他'],'전체 공개':['public','公开','公開'],'친구만':['friends','好友','友達'],
    '나만 보기':['only me','仅自己','自分のみ'],'내가 태그된 게시물만 표시':['仅显示标记了我的帖子','自分がタグ付けされた投稿のみ','only show posts i’m tagged in',"only show posts i'm tagged in"]
  };
  for (let i=0; i<values.length; i++) {
    const value = values[i];
    if (!value) continue;
    const combo = combos.find(c=>labels[i].test(c.getAttribute('aria-label')||''));
    if (!combo) return 'wait';
    const valid = [value,...(choices[value]||[])];
    if (i<3) valid.push(value.slice(0,-1),value.slice(0,-1)+['年','月','日'][i]);
    if (i===1) valid.push(new Date(2000,Number(value.slice(0,-1))-1,1).toLocaleString('en-US',{month:'long'}).toLowerCase());
    const matches = el => valid.includes(text(el).toLowerCase());
    if (matches(combo)) continue;
    if (state.confirm) return 'filter_error';
    if (state.selecting !== i) {
      state.selecting = i;
      combo.click();
      return 'wait';
    }
    const option = all(document, '[role=listbox] [role=option]').find(matches);
    if (option && state.clicked !== i) {
      state.clicked = i;
      option.click();
    }
    return 'wait';
  }
  if (state.confirm) {
    const close=buttons(dialog).find(el=>/^(닫기|关闭|閉じる|Close)$/i.test(el.getAttribute('aria-label')||text(el)));
    if (!close) return 'filter_error';
    close.click();
    state.old = null;
    state.submitted = now;
    return 'wait';
  }
  const done = buttons(dialog).find(el=>/^(완료|完成|完了|Done)$/i.test(text(el)));
  if (!done || done.getAttribute('aria-disabled')==='true') return 'wait';
  state.old = main.querySelector('[aria-posinset]');
  state.submitted = now;
  done.click();
  return 'wait';
}
