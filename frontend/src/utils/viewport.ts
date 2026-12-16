const MOBILE_UA_PATTERN = /Android|iPhone|iPad|iPod|Mobile|HarmonyOS|OpenHarmony|Windows Phone|BlackBerry|IEMobile|Opera Mini/i

export function isMobileClient(): boolean {
  if (typeof navigator === 'undefined') return false
  return MOBILE_UA_PATTERN.test(navigator.userAgent || '')
}