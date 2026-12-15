import { icons } from './controls'
import { getLanguage, t } from './i18n'
import { esc, renderSwitch } from './ui'

type ModFile = { name: string; enabled: boolean; conflict: boolean }
type NativeMod = ModFile & { path: string; folder: string; shadowed: boolean; viaViceHook: boolean }
type Vise = {
  enabled: boolean; canToggle: boolean; pluginsDir: string; scriptsDir: string
  watch: boolean; plugins: ModFile[]; scripts: ModFile[]
}
type OptionalMod = { id: string; partial?: boolean; installed: boolean; enabled: boolean; conflict: boolean }
export interface ModList {
  optional?: OptionalMod[]
  folders: { path: string; exists: boolean; default: boolean; fromEnv: boolean }[]
  mods: NativeMod[]
  noMods: boolean
  warnings: string[]
  vise: Vise | null
}

// Each row is bound to the exact file shown. A rescan or reordering never
// retargets a click to another file at the same position.
export type ModChange =
  | { kind: 'native' | 'vise' }
  | { kind: 'file'; path: string }
  | { kind: 'optional'; id: string }
  | { kind: 'plugin' | 'script'; name: string }

export function renderMods(list: ModList | undefined, extra: string, nativeOff: boolean, busy: boolean) {
  const refresh = `<button class="btn sm" id="mods-refresh" data-action="mods-refresh">${icons.refresh}${esc(t('Refresh'))}</button>`
  if (!list) return `<div class="mod-head">${refresh}</div>`
  function folder(kind: string, path: string, title: string) {
    return `<div class="mod-folder">
      <div><strong>${esc(title)}</strong><bdi class="mod-path" dir="ltr">${esc(path)}</bdi></div>
      <button class="btn sm" data-action="mods-open" data-folder="${kind}" id="mods-open-${kind}">${icons.folder}${esc(t('Open folder'))}</button>
    </div>`
  }
  function modName(label: string, description = '', note = '') {
    return `<span class="mod-copy"><span class="mod-heading"><bdi>${esc(label)}</bdi>${note ? `<small class="mod-requirement">${esc(note)}</small>` : ''}</span>${description ? `<small class="mod-description">${esc(description)}</small>` : ''}</span>`
  }
  function row(label: string, change: ModChange, checked: boolean, note = '', locked = false, description = '') {
    const key = encodeURIComponent(JSON.stringify(change))
    return `<label class="mod-row">${modName(label,description,note)}
      ${renderSwitch('mod', key, label, checked, busy || locked)}</label>`
  }
  const disabled = nativeOff || list.noMods
  const paused = t('Inactive')
  const conflict = t('File conflict')
  const native = list.folders.map(dir => {
    const kind = dir.default ? 'default' : 'extra'
    const title = dir.fromEnv ? 'LARP_MODS_DIR' : dir.default ? t('Mods folder') : t('Extra mods folder')
    const files = list.mods.filter(file => file.folder === dir.path)
    return folder(kind, dir.path, title) + files.map(file => {
      const note = file.conflict ? conflict : file.shadowed ? t('Duplicate name') : disabled ? paused : file.viaViceHook ? 'ViceHook' : ''
      return row(file.name, { kind: 'file', path: file.path }, file.enabled, note, file.conflict)
    }).join('')
  }).join('')
  const ru = getLanguage() === 'ru'
  const title = (en: string, localized: string) => ru ? localized : en
  const packages = (list.optional ?? []).filter(p => p.id !== 'reshade')
  const active = (id: string) => packages.some(p => p.id === id && p.enabled && !p.conflict)
  const names: Record<string, string> = {
    host: 'ViceHook', kerosene: 'Kerosene', radio: 'Our Radio', oneclick: 'DLSS 5 OneClick',
  }
  const descriptions: Record<string, string> = {
    oneclick: title('Default · 6 (top row) on PC, R3 + L1 on PlayStation, RS + LB on Xbox', '6 в верхнем ряду на ПК, R3 + L1 на PlayStation, RS + LB на Xbox'),
    host: title('Loads ASI mods such as Kerosene and Our Radio.', 'Загружает моды .asi, в том числе Kerosene и Our Radio.'),
    kerosene: title('In-game menu for vehicles and teleporting to a waypoint.', 'Меню в игре для выбора машин и телепортации к метке.'),
    radio: title('Plays your MP3 tracks on the in-game radio.', 'Воспроизводит ваши MP3 на игровом радио.'),
  }
  const masterNote = title('Allows game mods to load when you start the game.', 'Разрешает загрузку игровых модов при запуске игры.')
  function optional(p: OptionalMod) {
    const label = names[p.id] ?? p.id
    const description = descriptions[p.id] ?? ''
    if (p.conflict) return row(label, { kind: 'optional', id: p.id }, p.enabled, conflict, true, description)
    if (!p.installed) return `<div class="mod-row">${modName(label,description,p.partial ? title('Some files are missing. Import the full package.', 'Не хватает файлов. Импортируйте комплект.') : title('Not installed', 'Не установлен'))}
      <button class="btn sm" id="mods-import-${esc(p.id)}" data-action="mods-import" data-pack="${esc(p.id)}" ${busy ? 'disabled' : ''}>${title('Import', 'Импорт')}</button></div>`
    let reason = ''
    const nativeMod = ['host','kerosene','radio'].includes(p.id)
    if (nativeMod && disabled && !p.enabled) reason = title('Needs Native mods', 'Нужны нативные моды')
    else if (!p.enabled && ['kerosene','radio'].includes(p.id) && !active('host')) reason = title('Requires ViceHook', 'Нужен ViceHook')
    else if (p.id === 'host' && p.enabled && (active('kerosene') || active('radio'))) reason = title('Turn off Kerosene and Our Radio first', 'Сначала выключите Kerosene и Our Radio')
    const note = nativeMod && disabled ? paused : p.id === 'oneclick' && p.partial
      ? title('Partly active. Turn on to enable the full package.', 'Часть комплекта уже активна. Включите, чтобы запустить весь комплект.') : ''
    return row(label, { kind: 'optional', id: p.id }, p.enabled, reason || note, !!reason, description)
  }
  const options = packages.length ? `<div class="r-pack-grid">
    <section class="r-pack">
      <div class="r-pack-head">${icons.mods}<strong>${title('Game mods', 'Игровые моды')}</strong></div>
      ${row(t('Native mods'), { kind: 'native' }, !disabled, list.noMods ? 'LARP_NO_MODS=1' : '', list.noMods, masterNote)}
      ${packages.filter(p => p.id !== 'oneclick').map(optional).join('')}
      <div class="mod-head"><span class="setting-desc">${title('Our Radio · Your tracks', 'Our Radio · Ваши треки')}</span>
      <button class="btn sm" id="mods-open-music" data-action="mods-open" data-folder="music">${icons.folder}${title('Music folder','Папка музыки')}</button></div>
    </section>
    <section class="r-pack">
      <div class="r-pack-head">${icons.spark}<strong>${title('Graphics add-ons', 'Графические моды')}</strong></div>
      ${packages.filter(p => p.id === 'oneclick').map(optional).join('')}
      <p class="setting-desc">${title('One switch controls the complete graphics package. Native mods can stay off.', 'Весь комплект включается одной кнопкой. Нативные моды можно оставить выключенными.')}</p>
      <p class="setting-desc">${title('Import from a trusted port folder. The package stays off until you enable it.', 'Для импорта выберите папку проверенной сборки. После импорта комплект останется выключенным.')}</p>
    </section>
    </div>` : ''
  const vise = list.vise
  function group(kind: 'plugin' | 'script', path: string, files: ModFile[]) {
    const title = kind === 'plugin' ? t('Plugins') : t('Scripts')
    const inactive = !vise?.enabled || (kind === 'script' &&
      !vise.plugins.some(file => file.enabled && file.name.toLowerCase() === 'vise-luau.asi'))
    return folder(kind + 's', path, title) + files.map(file =>
      row(file.name, { kind, name: file.name }, file.enabled, file.conflict ? conflict : inactive ? paused : '', file.conflict),
    ).join('')
  }
  const visePanel = vise ? `
    <section class="card">
      ${row('VISE', { kind: 'vise' }, vise.enabled, vise.canToggle ? '' : t('Check the VISE installation.'), !vise.canToggle)}
      ${group('plugin', vise.pluginsDir, vise.plugins)}
      ${group('script', vise.scriptsDir, vise.scripts)}
      ${vise.scripts.length ? `<p class="setting-desc">${esc(t('Scripts require vise-luau.asi.'))} ${vise.watch ? '' : esc(t('Live reload is off.'))}</p>` : ''}
    </section>` : ''
  return `<div class="mods-page">
    <div class="mod-head"><p class="setting-desc">${esc(t('Only add mods you trust. Copy .dll or .asi files directly into the mods folder.'))}</p>${refresh}</div>
    ${busy ? `<p class="callout" role="status">${esc(t('Stop the current operation before changing mods.'))}</p>` : ''}
    ${list.warnings.length ? `<details class="mod-warning"><summary>${esc(t('Check your mod folders.'))}</summary>
      ${list.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
    ${options}
    <section class="card r-mod-folders">
      ${packages.length ? '' : row(t('Native mods'), { kind: 'native' }, !disabled, list.noMods ? 'LARP_NO_MODS=1' : '', list.noMods, masterNote)}
      ${native || `<p class="setting-desc">${esc(t('Check the game folder and VODKA core in Settings → Folders.'))}</p>`}
      ${list.mods.length === 0 && !packages.some(p => p.installed && ['host','kerosene','radio'].includes(p.id)) ? `<p class="setting-desc">${esc(t('No native mods found.'))}</p>` : ''}
      <div class="mod-head">
        <div><strong>${esc(t('Extra mods folder'))}</strong>
          <p class="setting-desc">${esc(t('Optional. Mods here load first.'))}</p>
          ${extra && !list.folders.some(f => f.path === extra) ? `<bdi class="mod-path" dir="ltr">${esc(extra)}</bdi>` : ''}
        </div>
        <div class="mod-buttons">
          ${extra ? `<button id="mods-clear" class="btn sm" data-action="mods-clear" ${busy ? 'disabled' : ''}>${esc(t('Clear'))}</button>` : ''}
          <button id="mods-browse" class="btn sm" data-action="mods-browse" ${busy ? 'disabled' : ''}>${esc(t('Browse'))}</button>
        </div>
      </div>
    </section>
    ${visePanel}
    <div class="mod-head"><p class="setting-desc">${esc(t('Check Logs for mods that failed to load.'))}</p>
      <button class="btn sm" data-tab="Logs">${esc(t('Logs'))}</button></div>
  </div>`
}
