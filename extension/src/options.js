const api = globalThis.browser ?? globalThis.chrome;
const radios = [...document.querySelectorAll('input[name="accent"]')];

const { accent = 'oxkey' } = await api.storage.local.get('accent');
for (const r of radios) {
  r.checked = r.value === accent;
  r.addEventListener('change', () => api.storage.local.set({ accent: r.value }));
}
radios.find((r) => r.checked)?.focus();
