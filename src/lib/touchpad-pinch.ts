/**
 * The touchpad pinch on Linux (spec `touchpad-pinch`): the app stops it
 * before the webview zooms the interface (`src-tauri/src/pinch.rs`) and sends
 * it here. It becomes a Ctrl+wheel event under the pointer, as browsers report
 * a pinch, so a canvas zooms its board; elsewhere nothing happens.
 */
import { listen } from '@tauri-apps/api/event';

export const TOUCHPAD_PINCH_EVENT = 'touchpad-pinch';

export interface TouchpadPinch {
  /** The pointer's place as a share (0..1) of the window's width and height. */
  x: number;
  y: number;
  /** The scale since the gesture's previous event. */
  factor: number;
}

/** The wheel delta that zooms a canvas by `factor` (`pinchWheelFactor` turned round). */
export function pinchDelta(factor: number): number {
  return -Math.log2(factor) / 0.002;
}

function dispatchPinch({ x, y, factor }: TouchpadPinch) {
  const clientX = x * window.innerWidth;
  const clientY = y * window.innerHeight;
  document.elementFromPoint(clientX, clientY)?.dispatchEvent(
    new WheelEvent('wheel', { deltaY: pinchDelta(factor), ctrlKey: true, clientX, clientY, bubbles: true, cancelable: true }),
  );
}

/** Listen for pinches; answers the function that stops it. */
export function installTouchpadPinch(): () => void {
  const unlisten = listen<TouchpadPinch>(TOUCHPAD_PINCH_EVENT, (e) => dispatchPinch(e.payload));
  return () => void unlisten.then((stop) => stop());
}
