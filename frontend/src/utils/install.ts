/**
 * Whether this is an iPhone or iPad browser tab, not the installed app. Only
 * Apple's browsers have `standalone`, and only they need the advice: an
 * installed app there can't see what was saved in the browser.
 */
export const canInstallOnApple = () =>
  (navigator as Navigator & { standalone?: boolean }).standalone === false;
