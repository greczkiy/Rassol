import { allowsNative, icons, renderDimensions, renderScales } from '../../controls'
import { presetOverrides, upscalingPresetLabel } from '../../graphics-presets'
import { getLanguage, t } from '../../i18n'
import { displayChoice, formatChoiceLabel, getFieldDimState, isBusyProcess, isNvidiaGpu, settingValue, tx } from '../../render'
import { state } from '../../state'
import { esc } from '../../ui'

// Only change the render scale. The full graphics presets also adjust the
// console, draw distance and frame generation, which would confound A/B tests.
export function renderQualityModes(quick = false): string {
  const definition = state.definitions.get('upscaler_mode')
  if (!definition || state.hardwarePending || getFieldDimState('upscaler_mode').disabled) return ''
  const { console: profile, resolution } = state.config.launch
  const up = settingValue('upscaler')
  const nvidia = isNvidiaGpu()
  const current = displayChoice('upscaler_mode')
  const compact = ['default', 'ultra performance', 'performance', 'balanced']
  const choices = [...(quick ? compact : []), 'quality', 'ultra quality', 'super quality', 'native'].filter(mode =>
    (mode === 'default' || definition.choices.includes(mode)) && (mode !== 'native' || allowsNative(profile, resolution, up, nvidia)))
  if (!choices.length) return ''
  const entry = choices.includes(current) ? current : choices[0]
  const buttons = choices.map(mode => {
    const size = renderDimensions(profile, resolution, mode, up, nvidia)
    const percent = Math.round(renderScales.get(mode)! * 100)
    const label = mode === 'default' ? t('Auto')
      : getLanguage() === 'ru' && compact.includes(mode) ? mode.split(' ').map(word => word[0].toUpperCase() + word.slice(1)).join(' ')
      : mode === 'native' && !(up === 'dlss' || (up === 'default' && nvidia))
      ? t('Native') : mode === 'quality' && getLanguage() === 'ru' ? 'Quality' : formatChoiceLabel(mode)
    return `<button type="button" class="quality-mode${compact.includes(mode) ? ' scale-compact' : ''}" role="radio" id="quality-${mode.replaceAll(' ', '-')}"
        title="${esc(label)} · ${percent}% · ${esc(size)}" data-seg-kind="setting" data-seg-key="upscaler_mode" data-seg-value="${esc(mode)}"
        aria-checked="${current === mode}" tabindex="${entry === mode ? 0 : -1}">
      <span>${esc(label)}</span>
      <bdi dir="ltr">${percent}%</bdi>
      <small dir="ltr">${esc(size)}</small>
    </button>`
  }).join('')
  if (quick) return `<div class="quality-modes" role="radiogroup" aria-label="${tx('Upscaler mode')}">${buttons}</div>`
  return `<div class="quality-guide">
    <strong>${tx('Upscaler mode')}</strong>
    <p class="setting-desc" id="quality-help">${tx('Higher render scales preserve finer detail and use more GPU time. Only the render scale changes.')}</p>
    <div class="quality-modes" role="radiogroup" aria-label="${tx('Upscaler mode')}" aria-describedby="quality-help">${buttons}</div>
  </div>`
}

function renderUpscalingPreset(): string {
  if (state.hardwarePending) return ''
  const nvidia = isNvidiaGpu()
  const excluded = presetOverrides().length > 0
  return `${renderQualityModes()}<div class="upscaling-preset">
    <span class="setting-desc"><b>${tx('Preset')}</b> · ${esc(upscalingPresetLabel(nvidia))}
      ${excluded ? `<button type="button" class="link-btn" data-jump-settings="game" data-show-overrides>${tx('Launch overrides')}</button>` : ''}</span>
    <button type="button" class="btn sm" data-action="apply-best-preset">
      ${nvidia ? tx('Apply RTX preset') : excluded ? tx('Apply FSR preset') : tx('Apply FSR 2× Setup')}
    </button>
  </div>`
}

function renderDlssRuntimeCallouts(): string {
  if (!state.runtimesChecked) return ''
  const dlssAvailable = !getFieldDimState('dlssInt8').disabled
  const fg = settingValue('frame_generation')
  const fgActive = fg !== 'default' && fg !== 'off'
  const wantsXess = settingValue('upscaler') === 'xess' || (fgActive && settingValue('frame_generator') === 'xess')
  const features = [
    { enabled: wantsXess, id: 'xess', label: 'Intel XeSS 3.0.2' },
    { enabled: dlssAvailable && settingValue('ray_reconstruction') === 'on', id: 'dlss-rr', label: t('DLSS Ray Reconstruction') },
    { enabled: dlssAvailable && state.config.launch.dlssInt8 !== 'off', id: 'dlss-int8', label: t('DLSS INT8 Accelerator') },
  ]
  const unavailable = !state.config.paths.larpExe
  const disabled = unavailable || state.runtimeBusy || isBusyProcess() || state.updateInstalling
  return features
    .filter(({ enabled, id }) => enabled && state.packages.some(pkg => pkg.id === id && pkg.status === 'Missing'))
    .map(({ id, label }) => `
      <div class="callout" role="note">
        <div class="callout-body">
          <span class="callout-icon">${icons.info}</span>
          <p class="callout-text">${tx('Install {0} to use this option.', label)}</p>
        </div>
        <div class="callout-actions">
          <button type="button" class="btn sm primary" data-runtime="${esc(id)}" data-unavailable="${unavailable}"${disabled ? ' disabled' : ''}>
            ${icons.download}<span>${tx('Install {0}', label)}</span>
          </button>
        </div>
      </div>`)
    .join('')
}

// One preset implementation serves Play and Settings.
export { applyBestPreset } from '../../graphics-presets'
export { renderDlssRuntimeCallouts, renderUpscalingPreset }
