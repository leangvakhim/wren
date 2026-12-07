// Wren's sealed preview for the phone page (Project.svelte → Previews).
// It runs in <iframe sandbox="allow-scripts">, so it has an opaque origin: it
// can't read the phone page, its storage or its keys. The relay sends this
// page with a policy that blocks every network request (connect-src 'none',
// scripts only from the relay), so a page the AI made can't send anything out.
// The phone page posts one message: {kind: 'html' | 'react', name, text}.
(() => {
  let done = false;

  function page(html) {
    document.open();
    document.write(html);
    document.close();
  }

  function load(src) {
    return new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.src = src;
      s.onload = resolve;
      s.onerror = () => reject(new Error(src));
      document.head.append(s);
    });
  }

  async function design(text, name) {
    const root = document.createElement('div');
    root.id = 'root';
    document.body.replaceChildren(root);
    try {
      await load('design/tailwind.js');
      await load('design/runtime.js');
    } catch {
      document.body.textContent = "Couldn't load the design libraries from the relay.";
      return;
    }
    window.WrenDesign.renderSource(text, name);
  }

  addEventListener('message', (e) => {
    if (done || e.source !== parent) return;
    const m = e.data || {};
    if (typeof m.text !== 'string') return;
    done = true;
    if (m.kind === 'react') design(m.text, String(m.name || 'design.jsx'));
    else page(m.text);
  });

  parent.postMessage({ ready: true }, '*');
})();
