profileUrl => {
  const all = (root, selector) =>
    [...root.querySelectorAll(selector)].filter(node => node.getClientRects().length);
  const buttons = root => all(root,'[role=button],button');
  const login = () => !!document.querySelector('input[type=password],form[action*="/login"]') ||
    /^\/(login|checkpoint|two_step_verification|recover|auth_platform)/.test(location.pathname);
  const samePost = (expected, actual) => {
    const a = new URL(expected), b = new URL(actual.href);
    return a.origin === b.origin && a.pathname.replace(/\/$/,'') === b.pathname.replace(/\/$/,'') &&
      [...a.searchParams].every(([k,v]) => b.searchParams.get(k) === v);
  };
  // Lexical handles paste without changing the system clipboard.
  const paste = (editor,value) => {
    const data = new DataTransfer();
    data.setData('text/plain',value);
    editor.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:data}));
  };
  const scrollMore = (anchor, boundary, scroll = true, mode = 'document') => {
    const scope = boundary || document.body || document.documentElement;
    const loading = !!scope && all(scope, '[role=progressbar]').length > 0;
    let pane = null;
    for (let el = anchor?.parentElement; el; el = el.parentElement) {
      if (mode === 'modal' && (el === document.body || el === document.documentElement)) break;
      if (el.scrollHeight > el.clientHeight + 4 && /auto|scroll|overlay/.test(getComputedStyle(el).overflowY)) {
        pane = el;
        break;
      }
      if (mode === 'bounded' && boundary && el === boundary) break;
    }
    const target = pane || (mode === 'document' ? (document.scrollingElement || document.documentElement) : null);
    if (!target) {
      return {
        triggered: false,
        loading,
        at_end: !loading,
        scroll_height: Math.round(scope?.scrollHeight || 0),
      };
    }
    const max = Math.max(0, target.scrollHeight - target.clientHeight);
    const before = target.scrollTop;
    let moved = false;
    if (scroll && max > 2) {
      target.scrollTop = target.scrollHeight;
      moved = target.scrollTop > before + 2;
    }
    const atEnd = !!scroll && !moved && !loading && max <= 2;
    return {
      triggered: moved,
      loading,
      at_end: atEnd,
      scroll_height: Math.round(target.scrollHeight),
    };
  };
  return {profileUrl, all, buttons, login, samePost, paste, scrollMore};
}