// Puts the saved look on before the page paints, so it does not flash. A
// classic script, since a module would wait; what it reads was checked when
// it was saved, and is checked again here as it costs nothing.
(function () {
  try {
    const scheme = localStorage.getItem('vortex-remote-scheme');
    if (scheme === 'light' || scheme === 'dark') {
      const meta = document.querySelector('meta[name="color-scheme"]');
      if (meta) meta.setAttribute('content', scheme);
    }
    const kept = JSON.parse(localStorage.getItem('vortex-remote-theme') || 'null');
    if (!kept || typeof kept !== 'object') return;
    for (const [name, value] of Object.entries(kept)) {
      if (/^--[a-z-]+$/.test(name) && /^#[0-9a-f]{6}$/i.test(String(value))) {
        document.documentElement.style.setProperty(name, String(value));
      }
    }
  } catch {
    // Storage may be blocked; the built-in look stays.
  }
})();
