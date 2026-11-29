document.addEventListener('alpine:init', () => {
  const defaults = {
    title: 'Yakin lanjutkan?',
    label: 'Ya, lanjutkan',
    tone: 'danger',
  };

  const sourceOf = (form, submitter) =>
    submitter && submitter.dataset.confirm ? submitter : form;

  window.Alpine.data('confirmDialog', () => ({
    open: false,
    title: defaults.title,
    message: '',
    label: defaults.label,
    tone: defaults.tone,
    form: null,
    submitter: null,

    intercept(event) {
      const form = event.target;
      if (!(form instanceof HTMLFormElement) || form.dataset.confirmed === 'true') {
        return;
      }
      const source = sourceOf(form, event.submitter);
      if (!source.dataset.confirm) {
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      this.form = form;
      this.submitter = event.submitter || null;
      this.message = source.dataset.confirm;
      this.title = source.dataset.confirmTitle || defaults.title;
      this.label = source.dataset.confirmLabel || defaults.label;
      this.tone = source.dataset.confirmTone || defaults.tone;
      this.open = true;
      this.$nextTick(() => this.$refs.cancel.focus());
    },

    accept() {
      const form = this.form;
      const submitter = this.submitter;
      this.close();
      if (!form) {
        return;
      }
      form.dataset.confirmed = 'true';
      form.requestSubmit(submitter && submitter.form === form ? submitter : undefined);
      delete form.dataset.confirmed;
    },

    close() {
      this.open = false;
      this.form = null;
      this.submitter = null;
    },
  }));
});
