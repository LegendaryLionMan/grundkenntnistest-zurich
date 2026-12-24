function showPseudo() {
  const st = document.getElementById('cc-hide-pseudo');
  if (st) st.remove();
  document.body.classList.remove('cc-ph');
  return true;
}
