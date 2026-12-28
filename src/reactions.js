(() => {
  const names = ['좋아요','최고예요','힘내요','웃겨요','멋져요','슬퍼요','화나요'];
  const english = ['Like','Love','Care','Haha','Wow','Sad','Angry'];
  const reactions=[names,english,['赞','大爱','关心','哈哈','哇','难过','愤怒'],['いいね！','超いいね！','大切だね','うけるね','すごいね','悲しいね','ひどいね']];
  const reaction = s => names[reactions.find(row=>row.includes(s))?.indexOf(s)] || '';
  const undo = /공감 취소| (?:취소|삭제)$|取消(?:赞|回应|心情)|を取り消す|^Unlike\b|^Remove (?:your )?(?:reaction|like|love|care|haha|wow|sad|angry)\b/i;
  const commentAction = s => !!reaction(s.replace(/ (삭제|취소)$/,'')) || /^(공감 취소|取消赞|取消回应|いいね！を取り消す|Unlike|Remove (?:your )?reaction)/i.test(s);
  const postAction = s => /게시물에 .+공감 (남기기|취소)|게시물에서 .+ 삭제|게시물.*공감 취소|^(?:Like|Unlike|Remove (?:your )?(?:reaction|like|love|care|haha|wow|sad|angry))\b|^(?:赞|取消赞|取消回应)(?:这条|此)?帖子|投稿.*(?:いいね！|を取り消す)|^いいね！を取り消す/i.test(s);
  function selected(n,isComment) {
    if(!n)return '';
    const s=(n.getAttribute('aria-label')||'').trim().split(/게시물에서? /).pop();
    if (undo.test(s) || n.getAttribute('aria-pressed')==='true') {
      if (/^Unlike\b/i.test(s))return names[0];
      const normalized=s.replace(/^(?:Remove (?:your )?reaction[: ,]*|取消)/i,'');
      for(const row of reactions){
        const i=row.findIndex(v=>row===english?new RegExp('\\b'+v+'\\b','i').test(normalized):normalized.includes(v));
        if(i>=0)return names[i];
      }
      return '공감 중';
    }
    return isComment && reaction(s)!==names[0] ? reaction(s) : '';
  }
  return {names,reaction,commentAction,postAction,selected};
})()
