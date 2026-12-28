(step => {
  if (location.origin !== 'https://www.facebook.com') return;
  const visible = n => n.getClientRects().length && n.getAttribute('aria-disabled') !== 'true';
  const item = () => [...document.querySelectorAll('[role=menu] [role=menuitem]')]
    .find(n => visible(n) && /^(로그아웃|退出登录|ログアウト|Log out)$/i.test(n.innerText.trim()));
  const account = [...document.querySelectorAll('[role=button][aria-haspopup=dialog]')]
    .find(n => visible(n) && /^(계정|账号|账户|アカウント|Account)(?:$|[, ])/i.test(n.getAttribute('aria-label') || ''));
  if (step === 'check' || step === 'signed-out') {
    if (account || document.readyState === 'loading' ||
        !/^\/(?:login(?:\.php|\/.*)?|index\.php|home\.php)?$/.test(location.pathname)) return false;
    const form = [...document.forms].some(f => {
      const email = f.querySelector('input[name=email],input[autocomplete=username]');
      const password = f.querySelector('input[type=password]');
      return email && password && visible(email) && visible(password);
    });
    const chooser = [...document.querySelectorAll('a,button,[role=button]')]
      .some(n => visible(n) && /^(다른 계정으로 로그인|다른 계정 사용|登录其他账号|別のアカウントでログイン|Log into another account|Log in to another account)$/i.test(n.innerText.trim()));
    return form || chooser;
  }
  if (step === 'ready') return !!account || !!item();
  if (!account || !['open', 'menu'].includes(step)) return false;
  const logout = item();
  if (logout) {
    logout.click();
    return true;
  }
  if (step === 'open') account.click();
  return false;
})
