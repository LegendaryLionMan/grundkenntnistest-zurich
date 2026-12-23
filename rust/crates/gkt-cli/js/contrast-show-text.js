function showText() {
  for (const el of window.__ccEls) {
    el.style.removeProperty('-webkit-text-fill-color');
    el.style.removeProperty('text-shadow');
  }
  return true;
}
