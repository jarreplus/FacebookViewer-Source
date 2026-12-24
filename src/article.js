readEmbedded => {
  if (location.protocol !== 'https:' && location.protocol !== 'http:') return null;
  if (!document.body || document.readyState === 'loading') return null;
  const clean = s => (s || '').replace(/[\u200B\uFEFF]/g,'').replace(/\s+/g,' ').trim();
  const title = clean(document.querySelector('meta[property="og:title"]')?.content ||
    document.querySelector('h1#article,article h1,main h1,h1')?.innerText || document.title || location.hostname);
  if (document.contentType === 'text/plain') {
    const body = document.body.innerText.trim();
    return body && body.length<=2000000 ? {title,body,source:"plain"} : null;
  }
  if (!['text/html','application/xhtml+xml'].includes(document.contentType)) return null;
  const explicit = [...document.querySelectorAll('#wikicon, .wikitree_content, [itemprop~="articleBody"], #dic_area, #articleBodyContents, #articleBody, .article_body, .article-body, .article-view-content-div, .news_end, .news_body, .entry-content')].find(el =>
    el.getClientRects().length && !el.closest('aside,nav,footer,[hidden],[aria-hidden=true]') && clean(el.textContent).length >= 30);
  if (!explicit && document.querySelector('input[type=password]') && !document.querySelector('article')) return null;

  function extract(source, article) {
    const ignored = 'script,style,noscript,iframe,embed,object,video,audio,svg,canvas,button,form,input,select,textarea,nav,aside,footer,figure,figcaption,dialog,[hidden],[aria-hidden=true],[role=navigation],[role=banner],[role=dialog],[role=button],[role=contentinfo],[role=complementary],.advertisement,ins.adsbygoogle,.keyword_wrap,.tip_off,.copyright';
    const clutter = /(?:^|[-_\s])(?:ads?\d*|adverts?|advertising|advertisement|banner|sponsored|recommend(?:ed|ation)?|related|popular|ranking|sns|shares?|sharing|social|comments?|reply|relatednews|byline|reporter|copyright|outbrain|taboola|pagination|newsletter|promo|toolbar|tags?|hashtags?|breadcrumb|caption|sidebar|widgets?|cookie|paywall|subscribe)(?:$|[-_\s])/i;
    const copy = source.cloneNode(true);
    // Work on a detached copy so navigation and the original document are untouched.
    const originalNodes = source.querySelectorAll('*');
    const nodes = copy.querySelectorAll('*');
    for (let i=0; i<nodes.length; i++) {
      const n=nodes[i];
      if (!copy.contains(n)) continue;
      const orig=originalNodes[i];
      if (n.matches(ignored) || clutter.test(n.id+' '+n.getAttribute('class')) ||
          orig.style.display==='none' || orig.style.visibility==='hidden' ||
          (orig.isConnected && n.matches('p,div,section,span,li') && getComputedStyle(orig).display==='none')) n.remove();
    }
    for (const br of copy.querySelectorAll('br')) br.replaceWith('\n');
    const length = el => clean(el.textContent).length;
    const linkLength = el => [...el.querySelectorAll('a')].reduce((n,a)=>n+length(a),0);
    // Prefer a dense cluster of prose to page-wide text and lists of navigation links.
    let root=copy;
    if (!article) {
      const scores=new Map();
      for (const p of copy.querySelectorAll('p,pre,blockquote,div:not(:has(div,p,section,article))')) {
        const size=length(p)-linkLength(p);
        if (size<25) continue;
        let candidate=p.parentElement;
        for(let depth=0;candidate && depth<4;depth++,candidate=candidate.parentElement) {
          const score=Math.min(size,900)/(1+depth*.6);
          scores.set(candidate,(scores.get(candidate)||0)+score);
        }
      }
      let best=0;
      for (const [el,score] of scores) {
        const density=linkLength(el)/Math.max(1,length(el));
        const rank=score*(1-density)*(el.matches('article,main,[role=main]')?1.35:1);
        if(rank>best){best=rank;root=el;}
      }
      if(!best) root=copy.querySelector('article,main,[role=main]') || copy;
    }
    const lines=[];
    const push = line => {
      const s=clean(line);
      if(!s || s===title || s===lines.at(-1) || /^(?:광고|관련 기사|추천 기사|기사 공유|무단 전재|저작권자|기사 제보|구독하기|공유하기|advertisement|sponsored|copyright|©|ⓒ)(?:\s|$)/i.test(s))return;
      lines.push(s);
    };
    for (const el of root.querySelectorAll('a')) {
      const parent=el.closest('p,li,div,section,blockquote');
      if (!parent || (length(el)>0 && length(el)>=length(parent)*.8)) el.remove();
    }
    for (const el of root.querySelectorAll('h1,header')) el.remove();
    for (const el of root.querySelectorAll('p,div,section,article,h2,h3,h4,h5,blockquote,pre,li,tr,dt,dd')) {
      el.before('\n'); el.after('\n');
    }
    for(const line of root.textContent.split(/\r?\n/))push(line);
    const body=lines.join('\n\n');
    if (body.length<30 || body.length>2000000 || (!article && root===copy && !copy.querySelector('p,pre') && lines.length>20))return null;
    return body;
  }
  const visible = explicit && extract(explicit, true);
  if (visible) return {title,body:visible,source:'dom'};
  try {
    const embedded = readEmbedded(title, clean);
    if (embedded) {
      const body = extract(embedded.node, true);
      if (body) return {title,body,source:embedded.source};
    }
  } catch {
    // Invalid page metadata must not prevent the normal prose fallback.
  }
  const body = extract(document.body, false);
  return body ? {title,body,source:'prose'} : null;
}
