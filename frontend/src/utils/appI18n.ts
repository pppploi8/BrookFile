import i18n from '@/i18n'

interface AppTextSource {
  id: string
  name: string
  description?: string
  origin?: string
}

function translated(key: string, fallback: string): string {
  const locale = i18n.global.locale.value
  if (i18n.global.te(key, locale)) return String(i18n.global.t(key))
  return fallback
}

export function appDisplayName(app: AppTextSource): string {
  if (app.origin !== 'builtin') return app.name
  return translated(`aiOpen.builtinApps.${app.id}.name`, app.name)
}

export function appDescription(app: AppTextSource): string {
  const fallback = app.description || ''
  if (app.origin !== 'builtin') return fallback
  return translated(`aiOpen.builtinApps.${app.id}.description`, fallback)
}
