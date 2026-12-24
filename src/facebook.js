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
  return {profileUrl, all, buttons, login, samePost, paste};
}