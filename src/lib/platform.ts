/** True in the Android app (its WebView says Android in the user agent). */
export const IS_ANDROID = typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
