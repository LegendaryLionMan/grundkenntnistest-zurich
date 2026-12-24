function hidePseudo() {
  const st = document.createElement('style');
  st.id = 'cc-hide-pseudo';
  st.textContent = (window.__ccPseudo || []).map(function (s) {
    return s + '{ -webkit-text-fill-color:transparent !important; text-shadow:none !important; }';
  }).join('\n');
  document.head.appendChild(st);
  document.body.classList.add('cc-ph');
  return (window.__ccPseudo || []).length;
}
