/**
 * Svelte action for a modal <dialog>: a click on the dimmed area around it
 * closes it, like pressing × or Esc.
 *
 * - Only a click that both starts and ends outside the box counts, so
 *   selecting text inside and letting go outside never closes it.
 * - `busy()` true (a sign-in running, feedback sending, …) = the click is
 *   ignored; × keeps working as before.
 */
export function outsideClose(dlg: HTMLDialogElement, busy: () => boolean = () => false) {
  let busyNow = busy;
  let downOutside = false;

  // Clicks on the backdrop report the dialog itself as the target; the box's
  // own padding does too, so check the point against the box.
  const outside = (e: MouseEvent) => {
    if (e.target !== dlg) return false;
    const r = dlg.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  };
  const onDown = (e: PointerEvent) => {
    downOutside = e.button === 0 && outside(e);
  };
  const onClick = (e: MouseEvent) => {
    const close = downOutside && outside(e);
    downOutside = false;
    if (close && dlg.open && !busyNow()) dlg.close();
  };

  dlg.addEventListener('pointerdown', onDown);
  dlg.addEventListener('click', onClick);
  return {
    update(next: () => boolean = () => false) {
      busyNow = next;
    },
    destroy() {
      dlg.removeEventListener('pointerdown', onDown);
      dlg.removeEventListener('click', onClick);
    },
  };
}
