// Inspect data already delivered with the page. Never run inline JavaScript.
(title, clean) => {
  const norm = s => typeof s === 'string' ? clean(s).toLowerCase() : '';
  const pageTitle = norm(title);
  const pageUrls = new Set();
  const ids = new Set();
  function key(raw) {
    if (typeof raw !== 'string' || !raw || raw.startsWith('#')) return '';
    try {
      const u = new URL(raw, location.href);
      if (!/^https?:$/.test(u.protocol)) return '';
      for (const k of [...u.searchParams.keys()]) {
        if (/^(utm_.*|fbclid|gclid|ref|from|influxDiv|areaDiv|areaIdx)$/i.test(k)) u.searchParams.delete(k);
      }
      u.searchParams.sort();
      return u.hostname + u.pathname.replace(/\/$/, '') + u.search;
    } catch { return ''; }
  }
  for (const raw of [location.href, document.querySelector('link[rel="canonical"]')?.href,
      document.querySelector('meta[property="og:url"]')?.content]) {
    const urlKey = key(raw);
    if (!urlKey) continue;
    const u = new URL(raw, location.href);
    if (u.pathname !== '/' || u.search) pageUrls.add(urlKey);
    const last = u.pathname.replace(/\/$/, '').split('/').pop().replace(/\.(html?|aspx?|php)$/i,'');
    if (last && /\d/.test(last)) ids.add(last);
    for (const [k,v] of u.searchParams) {
      if (/^(?:(?:article|news|story|post|content)_?)?(?:id|idx|no|seq|aid|sid|nid|serial)$/i.test(k)) ids.add(v);
    }
  }

  const primary = /^(?:(?:article|news|story|post)[_-]?(?:body|content|text|html|innerTextContent)|body[_-]?(?:html|text))$/i;
  const generic = /^(body|content|text|html)$/i;
  const unrelated = /related|recommend|popular|ranking|comment|sidebar|breadcrumb|itemListElement|moreStories|latestNews|advertis|tracking|promotion/i;
  // Cap work on oversized pages and ignore nested lists of other stories.
  let best = null, budget = 35000;
  function prose(value) {
    if (!Array.isArray(value)) return value;
    const lines = [];
    for (const part of value) {
      if (typeof part === 'string') lines.push(part);
      else if (/^(paragraph|text|heading|blockquote)$/i.test(norm(part?.type || part?._type))) {
        const text = part.text ?? part.content ?? part.value;
        if (typeof text === 'string') lines.push(text);
      }
    }
    return lines.join('\n\n');
  }
  function consider(obj, schema) {
    const type = [].concat(obj['@type'] || obj.__typename || '');
    const article = type.some(v=>typeof v === 'string' && /(?:Article|BlogPosting|Reportage|NewsStory|LiveBlogPosting)$/i.test(v));
    const name = norm(obj.headline || obj.articleTitle || obj.newsTitle || obj.title || (article && obj.name));
    const titleMatch = name.length >= 5 && (pageTitle === name ||
      (name.length >= 12 && pageTitle.startsWith(name) && /^[\s|:–—-]/.test(pageTitle.slice(name.length))));
    const url = key(obj.canonicalUrl || obj.articleUrl || obj.mainEntityOfPage?.['@id'] ||
      (typeof obj.mainEntityOfPage === 'string' && obj.mainEntityOfPage) || obj.url || obj['@id']);
    const rawId = obj.articleIdx ?? obj.articleId ?? obj.article_id ?? obj.newsId ?? obj.storyId ?? obj.id;
    const id = typeof rawId === 'string' || typeof rawId === 'number' ? String(rawId) : '';
    const exactId = id.length >= 4 && ids.has(id);
    const exactUrl = !!url && pageUrls.has(url);
    if (!exactId && !exactUrl && !titleMatch) return;
    for (const field of Object.keys(obj)) {
      const explicit = primary.test(field);
      if (!explicit && !(generic.test(field) && (article || titleMatch && (exactId || exactUrl)))) continue;
      const value = prose(obj[field]);
      if (typeof value !== 'string' || value.length < 30 || value.length > 2000000) continue;
      if (value === obj.description || value === obj.summary || value === obj.articleSummaryContent) continue;
      const score = 8*exactUrl + 8*exactId + 6*titleMatch + 3*explicit + 2*article + schema;
      if (!best || score > best.score || (score === best.score && value.length > best.value.length))
        best = {score, value, schema};
    }
  }

  function visit(o, schema, depth = 0) {
    if (!o || typeof o !== 'object' || depth > 30 || --budget < 0) return;
    if (o.isAccessibleForFree === false || norm(o.isAccessibleForFree) === 'false') return;
    const keys = Object.keys(o);
    if (!Array.isArray(o) && keys.some(k=>primary.test(k) || generic.test(k))) consider(o, schema);
    for (const k of keys) {
      if (budget <= 0) break;
      if (typeof o[k] === 'object' && !unrelated.test(k)) visit(o[k],schema,depth+1);
    }
  }
  function parse(text) {
    try { return JSON.parse(text); } catch { return null; }
  }
  let charsLeft = 12000000;
  const flight = [];
  for (const script of document.scripts) {
    if (script.src || budget <= 0) continue;
    const raw = script.textContent.trim();
    if (!raw || raw.length > charsLeft) continue;
    const type = script.type.split(';')[0].trim().toLowerCase();
    const schema = type === 'application/ld+json';
    const json = schema || type === 'application/json' || /^[\[{]/.test(raw);
    // Frameworks also serialize page data inside assignments and queue pushes.
    const assignment = !json && raw.match(/^(?:(?:var|let|const)\s+)?[\w$.\[\]"']+\s*=\s*(?=[\[{]|JSON\.parse\()/);
    const push = !json && !assignment && raw.match(/\.push\(\s*(?=[\[{])/);
    if (!json && !assignment && !push) continue;
    charsLeft -= raw.length;
    let payload = raw.slice(assignment ? assignment[0].length : 0).replace(/;$/, '');
    if (push) payload = raw.slice(push.index + push[0].length, raw.lastIndexOf(')'));
    if (assignment && payload.startsWith('JSON.parse(')) {
      const decoded = parse(payload.slice(11, payload.lastIndexOf(')')));
      if (typeof decoded !== 'string') continue;
      payload = decoded;
    }
    const value = parse(payload);
    if (!value) continue;
    if (push && raw.includes('__next_f') && typeof value[1] === 'string') flight.push(value[1]);
    else visit(value, Number(schema));
  }
  if (flight.length) {
    for (const line of flight.join('').split('\n')) {
      if (budget <= 0) break;
      const record = line.match(/^[\da-f]+:([{\[].*)$/i);
      if (record) visit(parse(record[1]), 0);
    }
  }
  if (!best) return null;
  // Template contents have an inert owner document: no image, frame or script loads.
  const template = document.createElement('template');
  if (/<(?:p|div|br|span|article|section|blockquote|strong|h[1-6]|a|figure|img)\b/i.test(best.value))
    template.innerHTML = best.value;
  else template.content.textContent = best.value;
  return {node:template.content, source:best.schema ? 'schema' : 'state'};
}
