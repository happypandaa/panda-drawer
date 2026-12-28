// First successful lock per application document. No platform bridge or storage.
(() => {
  if (window !== window.top || location.protocol !== 'http:' || location.hostname !== '127.0.0.1') return;

  function show(event) {
    if (!event.isTrusted || !document.pointerLockElement) return;
    document.removeEventListener('pointerlockchange', show, true);

    const hint = document.createElement('div');
    hint.textContent = __ESC_HINT__;
    hint.setAttribute('role', 'status');
    hint.style.cssText = `
      all: initial; position: fixed; z-index: 2147483647; pointer-events: none;
      inset: 12% auto auto 50%; transform: translateX(-50%); margin: 0;
      font: 500 14px/20px system-ui, sans-serif; white-space: nowrap;
      background: rgba(19, 21, 26, .9); color: white; padding: 9px 16px;
      border-radius: 10px; box-shadow: 0 2px 12px #0003; user-select: none;
    `;
    // A manual popover stays above fullscreen canvases without taking focus.
    hint.setAttribute('popover', 'manual');
    document.documentElement.append(hint);
    hint.showPopover?.();

    function dismiss() {
      clearTimeout(timer);
      document.removeEventListener('pointerlockchange', dismiss, true);
      hint.remove();
    }
    const timer = setTimeout(dismiss, 2500);
    document.addEventListener('pointerlockchange', dismiss, true);
  }
  document.addEventListener('pointerlockchange', show, true);
})();
