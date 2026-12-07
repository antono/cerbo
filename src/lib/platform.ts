/** Set by vite.config.js at build time. */
declare const __CERBO_MOBILE__: boolean | undefined;

/**
 * True in a mobile build (Android, iOS): no folder picker, no hardware
 * keyboard to show shortcuts for, vaults in the app's own storage. Decided
 * when the frontend is built (vite.config.js), not by sniffing the device.
 */
export const IS_MOBILE: boolean = typeof __CERBO_MOBILE__ !== 'undefined' && __CERBO_MOBILE__ === true;
