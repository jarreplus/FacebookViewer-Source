function profileUrl(link) {
  if (!link || link.origin !== location.origin) return '';
  const path = link.pathname.replace(/\/$/, '');
  const id = new URLSearchParams(link.search).get('id');
  if (path === '/profile.php' && /^\d+$/.test(id)) return location.origin + path + '?id=' + id;
  const user = path.match(/^\/groups\/[^/]+\/user\/(\d+)$/);
  if (user) return location.origin + '/profile.php?id=' + user[1];
  if (/^\/(people|pages)\/[^/]+\/\d+$/.test(path)) return location.origin + path;
  if (!/^\/[a-z0-9.]+$/i.test(path) || /\.php$/i.test(path) ||
      /^\/(me|friends|groups|watch|marketplace|gaming|feeds|home|reels?|events|share|photo|videos|login|logout|help|settings|stories|pages|notifications|search)$/i.test(path)) return '';
  return location.origin + path;
}
