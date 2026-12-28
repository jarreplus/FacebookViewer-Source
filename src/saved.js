(q,{all,login,scrollMore})=>{
  if(location.origin!=='https://www.facebook.com'||login()||location.pathname.replace(/\/$/,'')!=='/saved')return null;
  const main=document.querySelector('[role=main],main');
  if(!main)return null;
  const clean=s=>(s||'').replace(/\s+/g,' ').trim();
  const label=b=>clean(b.getAttribute('aria-label')||b.innerText);
  const collection=/^(?:컬렉션에 추가|Add to collection|添加到收藏夹|添加到合集|コレクションに追加)(?:[,，、:：]\s*|$)/i;
  const more=/^(?:더 보기|옵션 더 보기|More(?: options)?|更多|その他)(?:[,，、:：]\s*|$)/i;
  const buttons=all(main,'button,[role=button]').filter(b=>!b.closest('[role=dialog],[role=menu],[aria-hidden=true]'));
  const anchors=buttons.filter(b=>collection.test(label(b)));
  const records=[],seen=new Set(),anchorSet=new Set(anchors);
  for(const b of anchors){
    let card=b.parentElement;
    while(card&&card!==main&&!card.querySelector('a[href]'))card=card.parentElement;
    if(!card||card===main||all(card,'button,[role=button]').some(other=>other!==b&&anchorSet.has(other)))continue;
    const a=all(card,'a[href]').find(a=>/^https?:$/.test(a.protocol)&&!a.username&&!a.password&&
      !(a.origin===location.origin&&/^\/(?:saved|profile\.php)(?:\/|$)/.test(a.pathname)));
    if(!a)continue;
    let url=new URL(a.href);
    if(/^(?:l|lm)\.facebook\.com$/.test(url.hostname)&&url.pathname==='/l.php'){
      try{url=new URL(url.searchParams.get('u'))}catch{continue}
    }
    if(!/^https?:$/.test(url.protocol)||url.username||url.password||seen.has(url.href))continue;
    const title=label(b).replace(collection,'')||all(card,'a[href]').map(label).find(Boolean);
    if(!title)continue;
    const type=url.origin!==location.origin?'link':/^\/(?:reel|watch|videos?)\b|\/videos\//.test(url.pathname)?'video':
      /\/photo/.test(url.pathname)?'photo':/\/(?:posts|permalink|story\.php|groups)\b/.test(url.pathname)?'post':'other';
    const key=b.dataset.viewerSaved ||= crypto.randomUUID();
    const record={key,title,url:url.href,kind:type};
    if(q.key===key&&q.url===record.url&&q.title===title){
      const control=q.collection?b:all(card,'[role=button],button').find(n=>more.test(label(n)));
      if(!control||control.matches(':disabled,[aria-disabled=true]'))return [];
      control.scrollIntoView({block:'center'});
      control.click();
      return [record];
    }
    seen.add(record.url);
    records.push(record);
  }
  if(q.key)return [];
  if(q.more&&anchors.length)scrollMore(anchors.at(-1),main,true,'document');
  if(records.length||/저장된 항목이 없습니다|No saved items|没有收藏|保存済みのアイテムはありません/i.test(main.innerText))return records;
  return null;
}
