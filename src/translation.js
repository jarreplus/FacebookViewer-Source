(q)=>{
  // Use only the public translation page. Never submit a form or follow a challenge.
  const wait={state:'wait'}, fail={state:'blocked'};
  if(location.href==='about:blank')return wait;
  if(location.origin!=='https://translate.google.com'||location.pathname!=='/')return fail;
  const url=new URL(location.href);
  if(url.searchParams.get('tl')?.toLowerCase()!==q.target.toLowerCase())return fail;
  const visible=n=>n.getClientRects().length&&!n.closest('[aria-hidden=true]');
  if(document.querySelector('iframe[src*="recaptcha"],form[action*="sorry"]'))return fail;
  const input=[...document.querySelectorAll('textarea')].find(n=>visible(n)&&!n.disabled&&!n.readOnly);
  if(!input)return wait;
  if(q.text){
    if(input.value || document.readyState!=='complete')return wait;
    input.focus();
    const setter=Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set;
    setter.call(input,q.text);
    input.dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'insertFromPaste',data:q.text}));
    window.__viewerInput=input.value;
    return {state:'sent'};
  }
  if(!window.__viewerInput || input.value!==window.__viewerInput)return fail;
  const pieces=[...document.querySelectorAll('span.ryNqvb')].filter(visible);
  const output=pieces[0]?.closest('[jsname=W297wb]') ||
    [...document.querySelectorAll('[jsname=W297wb]')].find(visible);
  if(!pieces.length&&!output)return wait;
  if(document.querySelector('[role=progressbar][aria-busy=true]'))return wait;
  const body=output && pieces.every(n=>output.contains(n)) ? output.innerText :
    pieces.map(n=>n.innerText).join(' ');
  const text=body?.trim();
  return text?{state:'ok',text}:wait;
}
