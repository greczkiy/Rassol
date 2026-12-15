import type { Language } from './types'

export const LAUNCHER_LANGUAGES: readonly [Language, string][] = [
  ['auto', 'Follow system language'],
  ['en', 'English'],
  ['ar', 'العربية'],
  ['zh-CN', '简体中文'],
  ['zh-TW', '繁體中文'],
  ['es', 'Español'],
  ['pt-BR', 'Português (Brasil)'],
  ['fr', 'Français'],
  ['de', 'Deutsch'],
  ['ru', 'Русский'],
  ['it', 'Italiano'],
  ['pl', 'Polski'],
  ['tr', 'Türkçe'],
  ['ko', '한국어'],
]

type Locale = Exclude<Language, 'auto'>
type Messages = Readonly<Record<string, string>>

// Even English needs a list of known launcher labels. Reuse the English
// keys of a complete catalog so arbitrary backend messages stay verbatim.
const catalogs: Record<Locale, () => Promise<Messages>> = {
  en: async () => Object.fromEntries(Object.keys(await catalogs.ru())
    .filter(key => key.includes('VODKA')).map(key => [key, key])),
  'ar': async () => (await import('./locales/ar')).default,
  'zh-CN': async () => (await import('./locales/zh-CN')).default,
  'zh-TW': async () => (await import('./locales/zh-TW')).default,
  'es': async () => (await import('./locales/es')).default,
  'pt-BR': async () => (await import('./locales/pt-BR')).default,
  'fr': async () => (await import('./locales/fr')).default,
  'de': async () => (await import('./locales/de')).default,
  'ru': async () => (await import('./locales/ru')).default,
  'it': async () => (await import('./locales/it')).default,
  'pl': async () => (await import('./locales/pl')).default,
  'tr': async () => (await import('./locales/tr')).default,
  'ko': async () => (await import('./locales/ko')).default,
}

let language: Locale = 'en'
let messages: Messages = {}
let request = 0

export function systemLocale(tags: readonly string[]): Locale {
  for (const tag of tags) {
    try {
      const locale = new Intl.Locale(tag.replaceAll('_', '-'))
      const code = locale.language
      if (code === 'zh') return locale.maximize().script === 'Hant' ? 'zh-TW' : 'zh-CN'
      if (code === 'pt') return 'pt-BR'
      if (Object.hasOwn(catalogs, code)) return code as Locale
    } catch {
      // Ignore malformed OS language tags.
    }
  }
  return 'en'
}

/** Keep the saved preference separate from the language currently displayed. */
export async function setLanguage(value: string, system: string | null): Promise<Language | null> {
  const serial = ++request
  const preference = Object.hasOwn(catalogs, value) ? value as Locale : 'auto'
  const next = preference === 'auto' ? systemLocale(system ? [system] : navigator.languages) : preference
  const table = await catalogs[next]()
  if (serial !== request) return null
  messages = table
  language = next
  document.documentElement.lang = next
  document.documentElement.dir = next === 'ar' ? 'rtl' : 'ltr'
  return preference
}

export function getLanguage(): Locale {
  return language
}

// These native labels refer to the product. A real filename in a path,
// command, picker or diagnostic must retain its spelling.
const runtimeLabels: Record<string, { en: string; ru: string }> = {
  'GPU used by vodka.exe': { en: 'GPU for RASSOL', ru: 'Видеокарта для RASSOL' },
  'vodka.exe now runs on the High performance GPU.': {
    en: 'RASSOL now uses the high-performance GPU.',
    ru: 'Для RASSOL выбрана высокопроизводительная видеокарта.',
  },
  "The driver's shader heap is raised for vodka.exe (fewer 0x887A0005 device resets).": {
    en: 'The driver has a larger shader heap for RASSOL to reduce GPU resets (0x887A0005).',
    ru: 'В драйвере увеличен лимит памяти для шейдеров RASSOL. Это снижает риск сброса видеокарты с ошибкой 0x887A0005.',
  },
  'Starting vodka.exe': { en: 'Starting RASSOL', ru: 'Запуск RASSOL' },
  'Stopping vodka.exe': { en: 'Stopping RASSOL', ru: 'Остановка RASSOL' },
  'Missing shader-replace folder next to vodka.exe. Extract the full vodka-win64.zip archive (including shader-replace) into one folder.': {
    en: 'The shader-replace folder is missing from RASSOL. Extract the entire release archive into one folder.',
    ru: 'В папке RASSOL нет каталога shader-replace. Распакуйте весь архив релиза в одну папку.',
  },
}

export function t(source: string, ...args: (string | number)[]): string {
  if (Object.hasOwn(runtimeLabels, source)) {
    if (language === 'ru' || language === 'en') return runtimeLabels[source][language]
    return Object.hasOwn(messages, source)
      ? messages[source].replaceAll('vodka.exe', 'RASSOL') : runtimeLabels[source].en
  }
  // Substitute only in known templates, before inserting paths or URLs.
  const text = Object.hasOwn(messages, source) ? messages[source].replaceAll('VODKA', 'RASSOL') : source
  if (!args.length) return text
  // Keep the two operands together in an RTL sentence. The inner isolates
  // still protect each operand (including Arabic digits and localized units).
  const template = language === 'ar'
    ? text.replace(/\{\d+\}\s*\/\s*\{\d+\}/g, '\u2066$&\u2069')
    : text
  const formatted = template.replace(/\{(\d+)\}/g, (key, index) => {
    const value = args[Number(index)]
    if (value == null) return key
    // Keep paths, hardware names and dimensions readable inside Arabic sentences.
    return language === 'ar' && value !== '' ? '\u2068' + value + '\u2069' : String(value)
  })
  // Runtime downloads also join two separately formatted sizes with a slash.
  // Keep each value with its unit and the separator between two LTR runs.
  if (language === 'ar' && /^\{0\} (?:[KMG]i)?B$/.test(source)) return '\u200e\u2066' + formatted + '\u2069\u200e'
  return formatted
}
