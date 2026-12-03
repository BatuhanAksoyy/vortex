// A bottom sheet follows a finger that holds its top (the grip and the title
// row) and goes down with it: past a third of its height, or on a quick flick,
// it closes; otherwise it springs back.
//
// A sheet marked `data-detents` also has a middle and a top height, as the
// sheets of other apps do: it opens at the middle, goes up to the top when
// pulled up (or when its content is scrolled), and stays where it is let go.

import { dragCloses, sheetSnap } from './state.js';

/** How long a sheet takes to settle at a height; the CSS transition is shorter. */
const SETTLE_MS = 240;
/** How far the content scrolls at the middle before the sheet goes up to show it. */
const SCROLL_TO_TOP = 6;

/**
 * The sheet's heights in px, by changing the detent for a moment: nothing is
 * drawn in between, and the scroll position, which a taller layout would
 * clamp, is put back.
 * @param {HTMLDialogElement} sheet
 */
function measure(sheet) {
  const was = sheet.dataset.detent ?? 'mid';
  const scrolled = sheet.scrollTop;
  const before = sheet.style.transition;
  sheet.style.transition = 'none';
  const heights = { mid: 0, top: 0 };
  let overflows = false;
  for (const detent of /** @type {const} */ (['mid', 'top'])) {
    sheet.dataset.detent = detent;
    heights[detent] = sheet.getBoundingClientRect().height;
    if (detent === 'mid') overflows = sheet.scrollHeight > sheet.clientHeight + 1;
  }
  sheet.dataset.detent = was;
  sheet.scrollTop = scrolled;
  sheet.style.transition = before;
  const mid = heights.mid;
  // With nothing more to show, the top would only be empty space.
  return { mid, top: was === 'top' || overflows ? Math.max(heights.top, mid) : mid };
}

/**
 * A sheet that was closed opens at its middle again.
 * @param {HTMLDialogElement} sheet
 */
export function resetDetent(sheet) {
  delete sheet.dataset.detent;
  sheet.style.blockSize = '';
  sheet.style.maxBlockSize = '';
  sheet.style.translate = '';
}

/**
 * @param {HTMLDialogElement} sheet
 */
export function dragToClose(sheet) {
  const detents = sheet.hasAttribute('data-detents');
  /** @type {{ timer: ReturnType<typeof setTimeout>, detent: 'mid' | 'top' } | null} */
  let settling = null;
  /** @type {{ from: 'mid' | 'top', mid: number, top: number, height: number, frame: number } | null} */
  let held = null;

  /** Ends a settling at once: the detent it was heading for is the sheet's own height. */
  const finish = () => {
    if (!settling) return;
    clearTimeout(settling.timer);
    if (sheet.open) sheet.dataset.detent = settling.detent;
    settling = null;
    sheet.style.blockSize = '';
    sheet.style.maxBlockSize = '';
  };

  /** Puts the sheet at `height` px, below the middle by moving it down. */
  const place = (/** @type {number} */ height, /** @type {number} */ mid) => {
    sheet.style.maxBlockSize = 'none';
    sheet.style.blockSize = `${Math.max(height, mid)}px`;
    sheet.style.translate = height < mid ? `0 ${mid - height}px` : '';
  };

  /** Lets the sheet's own transition take it from where it is to the detent. */
  const settle = (/** @type {'mid' | 'top'} */ detent, /** @type {number} */ height) => {
    sheet.style.maxBlockSize = 'none';
    sheet.style.blockSize = `${height}px`;
    sheet.style.translate = '';
    settling = { timer: setTimeout(finish, SETTLE_MS), detent };
  };

  if (detents) {
    let seen = 0;
    sheet.addEventListener('scroll', () => {
      // Only a scroll that passes the threshold on its way down the content takes the sheet up: one already scrolled, brought
      // to the middle by the finger, stays there.
      const before = seen;
      seen = sheet.scrollTop;
      if (held || settling || (sheet.dataset.detent ?? 'mid') !== 'mid' || before >= SCROLL_TO_TOP || seen < SCROLL_TO_TOP) return;
      const { mid, top } = measure(sheet);
      if (top <= mid) return;
      sheet.style.blockSize = `${mid}px`;
      sheet.getBoundingClientRect();
      settle('top', top);
    }, { passive: true });
  }

  for (const handle of sheet.querySelectorAll('.grip, .sheet-head')) {
    /** @type {{ id: number, from: number, at: number, last: number, lastAt: number, speed: number } | null} */
    let drag = null;

    handle.addEventListener('pointerdown', (raw) => {
      const event = /** @type {PointerEvent} */ (raw);
      // A button keeps its tap; only the bare top of the sheet is held.
      if (drag || !event.isPrimary || (event.target instanceof Element && event.target.closest('button'))) return;
      drag = { id: event.pointerId, from: event.clientY, at: event.timeStamp, last: event.clientY, lastAt: event.timeStamp, speed: 0 };
      handle.setPointerCapture(event.pointerId);
      if (!detents) return;
      finish();
      const from = sheet.dataset.detent === 'top' ? 'top' : 'mid';
      const heights = measure(sheet);
      held = { from, ...heights, height: heights[from], frame: 0 };
    });

    handle.addEventListener('pointermove', (raw) => {
      const event = /** @type {PointerEvent} */ (raw);
      if (!drag || event.pointerId !== drag.id) return;
      const elapsed = event.timeStamp - drag.lastAt;
      if (elapsed > 0) drag.speed = (event.clientY - drag.last) / elapsed;
      drag.last = event.clientY;
      drag.lastAt = event.timeStamp;
      sheet.style.transition = 'none';
      if (!held) {
        // Only down: pulling up past the top has nothing to show.
        sheet.style.translate = `0 ${Math.max(0, event.clientY - drag.from)}px`;
        return;
      }
      const base = held[held.from];
      held.height = Math.min(held.top, base - (event.clientY - drag.from));
      // One layout a frame, however many events the finger makes.
      const now = held;
      if (!now.frame) now.frame = requestAnimationFrame(() => { now.frame = 0; place(now.height, now.mid); });
    });

    /** @param {Event} raw @param {boolean} cancelled */
    const release = (raw, cancelled) => {
      const event = /** @type {PointerEvent} */ (raw);
      if (!drag || event.pointerId !== drag.id) return;
      const speed = drag.speed;
      const offset = Math.max(0, event.clientY - drag.from);
      const stop = held;
      drag = null;
      held = null;
      if (!stop) {
        const closes = !cancelled && dragCloses(offset, sheet.getBoundingClientRect().height, speed);
        // The sheet's own transition takes it from where the finger left it.
        sheet.style.transition = '';
        sheet.style.translate = '';
        if (closes) sheet.close();
        return;
      }
      cancelAnimationFrame(stop.frame);
      place(stop.height, stop.mid);
      sheet.getBoundingClientRect();
      sheet.style.transition = '';
      const snap = cancelled ? stop.from : sheetSnap(stop.from, stop.height, speed, stop.mid, stop.top);
      if (snap === 'close') {
        sheet.style.translate = '';
        sheet.close();
      } else {
        settle(snap, stop[snap]);
      }
    };
    handle.addEventListener('pointerup', (event) => release(event, false));
    handle.addEventListener('pointercancel', (event) => release(event, true));
  }
}
