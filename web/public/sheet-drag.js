// A bottom sheet follows a finger that holds its top (the grip and the title
// row) and goes down with it: past a third of its height, or on a quick flick,
// it closes; otherwise it springs back.

import { dragCloses } from './state.js';

/**
 * @param {HTMLDialogElement} sheet
 */
export function dragToClose(sheet) {
  const handles = sheet.querySelectorAll('.grip, .sheet-head');
  for (const handle of handles) {
    /** @type {{ id: number, from: number, at: number, last: number, lastAt: number, speed: number } | null} */
    let drag = null;

    handle.addEventListener('pointerdown', (raw) => {
      const event = /** @type {PointerEvent} */ (raw);
      // A button keeps its tap; only the bare top of the sheet is held.
      if (drag || !event.isPrimary || (event.target instanceof Element && event.target.closest('button'))) return;
      drag = { id: event.pointerId, from: event.clientY, at: event.timeStamp, last: event.clientY, lastAt: event.timeStamp, speed: 0 };
      handle.setPointerCapture(event.pointerId);
    });

    handle.addEventListener('pointermove', (raw) => {
      const event = /** @type {PointerEvent} */ (raw);
      if (!drag || event.pointerId !== drag.id) return;
      const elapsed = event.timeStamp - drag.lastAt;
      if (elapsed > 0) drag.speed = (event.clientY - drag.last) / elapsed;
      drag.last = event.clientY;
      drag.lastAt = event.timeStamp;
      // Only down: pulling up past the top has nothing to show.
      const offset = Math.max(0, event.clientY - drag.from);
      sheet.style.transition = 'none';
      sheet.style.translate = `0 ${offset}px`;
    });

    /** @param {Event} raw @param {boolean} cancelled */
    const release = (raw, cancelled) => {
      const event = /** @type {PointerEvent} */ (raw);
      if (!drag || event.pointerId !== drag.id) return;
      const offset = Math.max(0, event.clientY - drag.from);
      const closes = !cancelled && dragCloses(offset, sheet.getBoundingClientRect().height, drag.speed);
      drag = null;
      // The sheet's own transition takes it from where the finger left it.
      sheet.style.transition = '';
      sheet.style.translate = '';
      if (closes) sheet.close();
    };
    handle.addEventListener('pointerup', (event) => release(event, false));
    handle.addEventListener('pointercancel', (event) => release(event, true));
  }
}
