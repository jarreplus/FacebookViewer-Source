(step, prompt, marker) => {
  // A fresh conversation only. Never write to an identity provider or a challenge.
  const wait = {state:'wait'}, error = {state:'error'};
  if (location.origin !== 'https://chatgpt.com') return step === 'check' ? wait : error;
  const visible = el => el && el.getClientRects().length && getComputedStyle(el).visibility !== 'hidden';
  const norm = s => s.replace(/[\u200b\ufeff]/g,'').replace(/\s+/g,' ').trim();
  const messages = [...document.querySelectorAll('[data-message-author-role]')].filter(visible);
  const editor = [...document.querySelectorAll('#mobile-composer-prompt,#desktop-composer-prompt,#prompt-textarea,textarea[name="prompt-textarea"]')].find(visible);
  const value = () => norm(editor.value ?? editor.innerText ?? '');
  if (step === 'answer') {
    if (!marker || document.querySelector('[data-testid="stop-button"],.result-streaming,button[aria-label="응답 중지"],button[aria-label="Stop generating"]')) return wait;
    // Require both delimiters after the submitted prompt. The prompt itself
    // contains the marker only once, so it cannot be mistaken for a draft.
    const parts = document.body.innerText.split(marker);
    if (parts.length === 4 && parts[2].trim()) return {state:'done',body:parts[2].trim()};
    const user = messages.find(m => m.dataset.messageAuthorRole === 'user');
    if (!user) return wait;
    if (norm(user.innerText) !== norm(prompt)) return error;
    const replies = messages.slice(messages.indexOf(user)+1);
    if (replies.some(m=>m.dataset.messageAuthorRole==='user')) return error;
    const reply = replies.filter(m=>m.dataset.messageAuthorRole==='assistant').at(-1);
    if (!reply || document.querySelector('[data-testid="stop-button"],.result-streaming') ||
        reply.closest('[aria-busy="true"]')) return wait;
    const body = [...reply.querySelectorAll('.markdown')].filter(visible)
      .map(el=>el.innerText.trim()).filter(Boolean).join('\n\n');
    if (!body) return wait;
    const turn = reply.closest('article,[data-testid^="conversation-turn-"]');
    if (!turn?.querySelector('[data-testid="copy-turn-action-button"],button[aria-label*="복사"],button[aria-label*="Copy"]')) return wait;
    return body.includes(marker) ? wait : {state:'done',body};
  }
  if (location.pathname !== '/' || messages.length) return step === 'check' ? wait : error;
  if (!editor || editor.disabled || document.readyState === 'loading' ||
      [...document.querySelectorAll('[role="dialog"],[aria-modal="true"]')].some(visible)) return wait;
  if (step === 'check') return value() ? error : {state:'ready'};
  if (step === 'fill') {
    if (value() || !prompt) return error;
    editor.focus();
    if (editor instanceof HTMLTextAreaElement) {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(editor,prompt);
      editor.dispatchEvent(new Event('input',{bubbles:true}));
    } else if (editor.isContentEditable) {
      document.execCommand('insertText',false,prompt);
    } else return error;
    return {state:'filled'};
  }
  if (step !== 'send' || value() !== norm(prompt)) return error;
  const send = [...(editor.closest('form') || document).querySelectorAll(
    'button[data-testid="send-button"],button[aria-label="메시지 보내기"],button[aria-label="Send message"],button[aria-label="Send prompt"],[role="button"][aria-label="메시지 보내기"]'
  )].find(visible);
  if (!visible(send) || send.disabled || send.getAttribute('aria-disabled')==='true') return wait;
  send.click();
  return {state:'sent'};
}
