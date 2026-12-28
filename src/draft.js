(q,{paste,login})=>{
  const ctx=window.__fbDraft;
  if(login()||location.origin!=='https://www.facebook.com'||!ctx||location.href!==ctx.url||
     !ctx.editor.isConnected||!ctx.root.contains(ctx.editor)||!ctx.editor.isContentEditable)return null;
  const norm=s=>s.replace(/\r\n?/g,'\n').replace(/\u00a0/g,' ').replace(/[\u200b\ufeff]/g,'').trim();
  const editor=ctx.editor;
  if(q.verify)return norm(editor.innerText)===norm(q.text)?[]:null;
  if(ctx.used||norm(editor.innerText)!==norm(ctx.original))return null;
  ctx.used=true;
  if(norm(q.text)===norm(ctx.original))return [];
  editor.focus();
  const range=document.createRange();
  range.selectNodeContents(editor);
  const selection=getSelection();
  selection.removeAllRanges();selection.addRange(range);
  if(!editor.contains(selection.anchorNode)||!editor.contains(selection.focusNode))return null;
  paste(editor,q.text);
  return [];
}
