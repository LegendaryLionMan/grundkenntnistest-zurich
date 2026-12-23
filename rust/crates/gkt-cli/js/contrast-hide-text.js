function hideText() {
  for (const el of window.__ccEls) {
    el.style.setProperty('-webkit-text-fill-color', 'transparent', 'important');
    el.style.setProperty('text-shadow', 'none', 'important');
  }
  return window.__ccEls.length;
}
