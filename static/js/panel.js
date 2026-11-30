document.addEventListener('change', (event) => {
  const field = event.target;
  if (!(field instanceof HTMLElement) || !field.matches('[data-auto-submit]')) {
    return;
  }
  const form = field.closest('form');
  if (form) {
    form.requestSubmit();
  }
});
