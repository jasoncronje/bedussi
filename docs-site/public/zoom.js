// Click a photo in the docs to see it full size; click again or press Esc to close.
document.addEventListener('click', (event) => {
  const img = event.target.closest('.sl-markdown-content img');
  if (!img) return;
  const dialog = document.createElement('dialog');
  dialog.className = 'zoom';
  dialog.setAttribute('aria-label', img.alt || 'Photo');
  const big = document.createElement('img');
  big.src = img.currentSrc || img.src;
  big.alt = img.alt;
  dialog.append(big);
  dialog.addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
});
