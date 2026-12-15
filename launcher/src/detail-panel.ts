import { icons } from './controls'
import { iniPresetKeys, presetKeys, detailLevels, presetMatch, presetValues, suggestLevel, type DetailLevel } from './detail-levels'
import { getLanguage, t } from './i18n'
import { formatChoiceLabel, settingValue, tx } from './render'
import { flushSettingWrites, saveConfig } from './persistence'
import { state } from './state'
import { esc } from './ui'
import { views } from './views'
import type { Values } from './types'

const ru = () => getLanguage() === 'ru'
function nameFor(id: DetailLevel): string {
  return ru() ? ({low:'Низкие', medium:'Средние', high:'Высокие', ultra:'Ультра'})[id] : formatChoiceLabel(id)
}
function readCurrent(): Values {
  return Object.fromEntries(presetKeys.map(key => [key, key === 'resolution' ? state.config.launch.resolution : settingValue(key)]))
}
function snapshotId(): string {
  return 'rassol.previous.v2.' + state.config.paths.dataDir
}
const fallback = new Map<string, Values>()
function remember(values: Values): void {
  const id = snapshotId()
  fallback.set(id, values)
  try { localStorage.setItem(id, JSON.stringify(values)) } catch { /* local session only */ }
}
function allowed(values: Values | null): values is Values {
  return !!values && presetKeys.every(key => {
    const def = state.definitions.get(key)
    return def && (key === 'resolution' || !def.launchOnly)
      && typeof values[key] === 'string' && (values[key] === 'default' || def.choices.includes(values[key]))
  })
}
function previous(): Values | null {
  const id = snapshotId()
  let values = fallback.get(id)
  if (!values) {
    try { values = JSON.parse(localStorage.getItem(id) ?? 'null') } catch { return null }
  }
  return allowed(values ?? null) ? values! : null
}

// The launch resolution belongs in launcher-config.json. Only writable title
// fields enter the INI batch. Undo restores both, including a custom mode.
export function setDetailLevel(id: string): void {
  const level = detailLevels.find(key => key === id)
  const target = level ? presetValues(level) : id === 'undo' ? previous() : null
  if (!allowed(target)) return
  const current = readCurrent()
  if (level && presetMatch(current) === level) return
  const changed = iniPresetKeys.filter(k => !Object.hasOwn(state.config.linux?.pins ?? {}, k) && current[k] !== target[k])
  const resize = target.resolution !== current.resolution
  if (!changed.length && !resize) return
  remember(current)
  if (resize) {
    state.config.launch.resolution = target.resolution
    void saveConfig(changed.length ? undefined : t('Resolution')).catch(() => undefined)
  }
  if (changed.length) state.settingsRequest++
  for (const k of changed) {
    state.pendingSettingWrites[k] = target[k]
    if (target[k] === 'default') delete state.values[k]
    else state.values[k] = target[k]
  }
  if (changed.length) void flushSettingWrites(level ? nameFor(level) : t('Graphics'))
  views.refreshSettingsViewPreservingFocus()
}

export function detailPanel(): string {
  const values = readCurrent()
  const current = presetMatch(values)
  const suggested = !current ? suggestLevel(state.hardware) : null
  const buttons = detailLevels.map(id => {
    const opt = presetValues(id)
    const hint = [nameFor(id), formatChoiceLabel(opt.resolution) + ' · ' + formatChoiceLabel(opt.upscaler_mode), t('Texture detail') + ' · ' + formatChoiceLabel(opt.texture_detail),
      (ru() ? 'Дальность' : 'Distance') + ' · ' + opt.draw_scale, t('Crowd density') + ' · ' + opt.crowd_density,
      t('Reflection quality') + ' · ' + formatChoiceLabel(opt.reflection_quality)].join('\n')
    return `<button type="button" class="seg-btn" id="detail-${id}" data-action="detail-level" data-level="${id}"
      aria-pressed="${current === id}" title="${esc(hint)}"${allowed(opt) ? '' : ' disabled'}>${esc(nameFor(id))}</button>`
  }).join('')
  const undo = previous()
  const undoLabel = ru() ? 'Вернуть предыдущие настройки графики' : 'Restore previous graphics settings'
  const note = current
    ? [formatChoiceLabel(values.resolution), formatChoiceLabel(values.upscaler_mode),
        (ru() ? 'Дальность ' : 'Distance ') + values.draw_scale,
        (ru() ? 'Трафик ' : 'Traffic ') + values.traffic_density].map(esc).join(' · ')
    : (ru() ? 'Профиль меняет разрешение, режим апскейлера и детализацию.' : 'Presets set resolution, scaling mode and detail.')
  return `<div class="detail-block">
    <div class="detail-line">
      <h2 class="section-title">${tx('Graphics')}</h2>
      <div class="segmented detail-levels" role="group" aria-label="${tx('Quick graphics settings')}">${buttons}</div>
      ${current ? '' : `<span class="detail-custom">${tx('Custom mix')}</span>`}
      <button type="button" class="btn icon-only sm ghost" data-action="detail-level" id="detail-undo" data-level="undo"
        title="${undoLabel}" aria-label="${undoLabel}"${!undo || presetKeys.every(key => values[key] === undo[key]) ? ' disabled' : ''}>${icons.revert}</button>
      <button class="link-btn detail-info" type="button" data-action="detail-info" id="detail-info">${icons.info}${ru() ? 'Состав профилей' : 'Compare presets'}</button>
    </div>
    <div class="detail-note">${suggested ? `<span>${ru() ? 'Рекомендация' : 'Suggested'} · <b>${esc(nameFor(suggested))}</b></span>` : ''}${note}
      ${state.tab === 'Play' ? `<button type="button" class="link-btn" data-jump-settings="quality">${ru() ? 'Настроить' : 'Customize'}${icons.arrowRight}</button>` : ''}
    </div>
  </div>`
}

export function showDetailInfo(customize: () => void): void {
  const d = document.createElement('dialog')
  const cell = (s: string) => {
    const neuter: Values = {low: 'Низкое', medium: 'Среднее', high: 'Высокое'}
    if (s === 'default') return ru() ? 'Авто' : 'Auto'
    return esc(ru() && Object.hasOwn(neuter, s) ? neuter[s] : formatChoiceLabel(s))
  }
  const hw = state.hardware
  const suggestion = suggestLevel(hw)
  d.className = 'save-confirm level-comparison'
  d.setAttribute('aria-labelledby', 'level-heading')
  d.innerHTML = `<header><h2 id="level-heading">${ru() ? 'Профили графики' : 'Graphics presets'}</h2>
    <button class="btn sm icon-only" aria-label="${tx('Close')}" autofocus>${icons.close}</button></header>
    <p>${ru() ? 'Профиль задаёт разрешение, режим апскейлера и детализацию при следующем запуске. Выбор технологии и генерация кадров сохраняются.' :
        'Choose a column for the next launch. Resolution, scaling mode and detail change. The upscaler and frame generation stay as selected.'}</p>
    <p>${ru() ? '«Ультра» использует настройки тестового ПК в 4К. Для ещё большей детализации можно вручную повысить дальность и качество теней.' :
        'Ultra uses our 4K reference settings. You can manually raise draw distance and shadow quality further.'}</p>
    <div class="level-grid"><table><thead><tr><th>${tx('Graphics')}</th><th>${ru() ? 'Сейчас' : 'Current'}</th>${detailLevels.map(id =>
      `<th scope="col"><button type="button" class="level-pick" data-choose="${id}" aria-pressed="false"${allowed(presetValues(id)) ? '' : ' disabled'}>
        <strong>${esc(nameFor(id))}</strong><small></small></button></th>`).join('')}</tr></thead><tbody></tbody></table></div>
    <div class="level-status"><span role="status"></span>
      <button type="button" class="btn sm" id="level-customize">${ru() ? 'Настроить вручную' : 'Customize'}${icons.arrowRight}</button></div>
    <p>* ${tx('Untested on PC. May cause rendering errors.')}</p>`
  const update = () => {
    const current = readCurrent()
    const active = presetMatch(current)
    const selections = detailLevels.map(presetValues)
    for (const button of d.querySelectorAll<HTMLButtonElement>('[data-choose]')) {
      const chosen = button.dataset.choose === active
      button.setAttribute('aria-pressed',String(chosen))
      button.querySelector('small')!.textContent = chosen ? (ru() ? '✓ Выбрано' : '✓ Selected') : (ru() ? 'Применить' : 'Apply')
    }
    d.querySelector('tbody')!.innerHTML = presetKeys.map(k => {
      const def = state.definitions.get(k)
      const now = k === 'texture_detail' && current[k] === 'default' ? 'full' : current[k]
      const vals = detailLevels.map((id,i) => `<td class="${active === id ? 'chosen' : ''}">${cell(selections[i][k])}</td>`).join('')
      return `<tr><th scope="row">${tx(def?.label ?? k)}${def?.advanced ? ' *' : ''}</th><td>${cell(now)}</td>${vals}</tr>`
    }).join('')
    const label = d.querySelector<HTMLElement>('[role="status"]')!
    label.textContent = state.saveError ? t('Save failed') : [
      (ru() ? 'Текущий профиль' : 'Current preset') + ' · ' + (active ? nameFor(active) : t('Custom mix')),
      !active && suggestion && hw ? (ru() ? 'Рекомендация' : 'Suggested') + ' · ' + nameFor(suggestion) : '',
    ].filter(Boolean).join('     /     ')
  }
  d.querySelector('header button')!.addEventListener('click', () => d.close())
  d.querySelector('#level-customize')!.addEventListener('click', () => { d.close('customize'); customize() })
  for (const button of d.querySelectorAll<HTMLButtonElement>('[data-choose]')) {
    button.onclick = async () => {
      setDetailLevel(button.dataset.choose!)
      update()
      await Promise.all([state.settingsQueue, state.configQueue])
      if (state.saveError) { d.close(); return }
      if (d.open) update()
    }
  }
  update()
  d.addEventListener('close', () => {
    d.remove()
    if (d.returnValue !== 'customize') document.querySelector<HTMLElement>('#detail-info')?.focus({ preventScroll:true })
  }, {once:true})
  document.body.append(d)
  d.showModal()
}
