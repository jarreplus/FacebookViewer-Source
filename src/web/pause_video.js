root => {
  if (location.origin !== 'https://www.facebook.com') return false;
  for (const video of root.querySelectorAll('video')) {
    if (!video.hasAttribute('data-viewer-preload')) {
      video.dataset.viewerPreload = JSON.stringify([video.getAttribute('preload'), video.autoplay]);
      video.autoplay = false;
      video.preload = 'none';
    }
    if (!video.paused) video.pause();
  }
  return true;
}
