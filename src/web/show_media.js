(() => {
  if (location.origin !== 'https://www.facebook.com') return false;
  const attachment = /^https:\/\/scontent[^/]*\.fbcdn\.net\//;
  function restore(image, attr) {
    const url = image.getAttribute(attr);
    if (!attachment.test(url)) return;
    // Chromium can reuse a document-local image even with no-store. A trailing
    // separator gives it a distinct cache key and preserves every query field.
    const fresh = value => {
      const original = value.split('#')[0];
      return original + (original.includes('?') ? '&' : '?');
    };
    image.setAttribute(attr, attr === 'srcset'
      ? url.replace(/https:\/\/[^\s,]+/g, fresh)
      : fresh(url));
  }
  for (const image of document.images) {
    if (image.naturalWidth <= 1) {
      restore(image, 'srcset');
      restore(image, 'src');
    }
  }
  for (const image of document.querySelectorAll('svg image[href]')) {
    restore(image, 'href');
  }
  for (const video of document.querySelectorAll('video')) {
    if (video.dataset.viewerPreload) {
      const [preload, autoplay] = JSON.parse(video.dataset.viewerPreload);
      if (preload === null) video.removeAttribute('preload');
      else video.preload = preload;
      video.autoplay = autoplay;
      delete video.dataset.viewerPreload;
    }
    if (video.error && video.currentSrc.startsWith('https://')) video.load();
  }
  return true;
})()
