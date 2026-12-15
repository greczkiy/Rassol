import type { Hardware, Values } from './types'

// Only independent, writable image/world settings belong in this table.
// Output size is a launch option. Mode is on the independent upscaling tab.
export const detailLevels = ['low', 'medium', 'high', 'ultra'] as const
export type DetailLevel = typeof detailLevels[number]

// 'default' removes the override from settings.ini. This restores the captured
// Ultra defaults for the additional effects. The last three overrides must
// stay unset to let draw_scale control the whole scene.
const table: Record<string, [string,string,string,string]> = {
  texture_detail:                  ['2 levels down', '1 level down', 'full', 'full'],
  draw_scale:                      ['40%', '60%', '80%', '100%'],
  crowd_density:                   ['25%', '50%', '75%', '100%'],
  traffic_density:                 ['25%', '50%', '75%', '100%'],
  directional_shadow_quality:      ['low', 'low', 'medium', 'high'],
  local_shadow_quality:            ['low', 'low', 'medium', 'medium'],
  lighting_quality:                ['low', 'medium', 'high', 'high'],
  global_illumination_quality:     ['low', 'medium', 'medium', 'high'],
  reflection_quality:              ['low', 'medium', 'high', 'ultra'],
  mirror_quality:                  ['low', 'low', 'medium', 'medium'],
  volumetrics_quality:             ['low', 'low', 'medium', 'high'],
  water_quality:                   ['low', 'medium', 'medium', 'high'],
  pom_quality:                     ['low', 'low', 'medium', 'high'],
  bvh_quality:                     ['low', 'medium', 'medium', 'high'],
  rt_directional_shadows:          ['low', 'low', 'low', 'medium'],
  rt_local_shadows:                ['low', 'low', 'low', 'medium'],
  rt_lod_light_shadows:            ['off', 'off', 'off', 'on'],
  rt_dynamic_shadows:              ['off', 'off', 'on', 'on'],
  particle_quality:                ['low', 'medium', 'medium', 'default'],
  decal_quality:                   ['low', 'medium', 'medium', 'default'],
  tree_quality:                    ['low', 'medium', 'medium', 'default'],
  tree_tessellation_enabled:       ['off', 'off', 'default', 'default'],
  shadow_grass_shadows:            ['low', 'low', 'medium', 'default'],
  shadow_soft_shadows:             ['low', 'low', 'medium', 'default'],
  shadow_particle_shadows:         ['off', 'off', 'default', 'default'],
  volumetrics_lighting_quality:    ['low', 'low', 'medium', 'default'],
  water_lighting_quality:          ['low', 'medium', 'medium', 'default'],
  water_tessellation_quality:      ['low', 'low', 'medium', 'default'],
  lod_scale:                       ['default', 'default', 'default', 'default'],
  grass_lod:                       ['default', 'default', 'default', 'default'],
  small_cull_threshold:            ['default', 'default', 'default', 'default'],
}
export const detailKeys = Object.keys(table)

export function detailSettings(level: DetailLevel): Values {
  const idx = detailLevels.indexOf(level)
  return Object.fromEntries(detailKeys.map(key => [key, table[key][idx]]))
}

export const presetKeys = ['resolution', 'upscaler_mode', ...detailKeys]
export const iniPresetKeys = presetKeys.filter(k => k !== 'resolution')
const outputs: Record<DetailLevel, [string, string]> = {
  low:    ['1920x1080', 'performance'],
  medium: ['2560x1440', 'balanced'],
  high:   ['2560x1440', 'quality'],
  ultra:  ['3840x2160', 'quality'],
}

export function presetValues(level: DetailLevel): Values {
  const [resolution, upscaler_mode] = outputs[level]
  return { resolution, upscaler_mode, ...detailSettings(level) }
}

export function presetMatch(values: Values): DetailLevel | null {
  const level = detailMatch(values)
  return level && values.resolution === outputs[level][0] && values.upscaler_mode === outputs[level][1] ? level : null
}

// A conservative starting point, never applied implicitly. A card's memory
// alone is not a GPU benchmark. Cap Auto at High except for known 4K targets.
export function suggestLevel(hw?: Hardware | null): DetailLevel | null {
  if (!hw?.logicalCores || !hw.vramBytes || hw.vramBytes <= 0) return null
  const gb = hw.vramBytes / 2**30
  if (hw.logicalCores < 8 || gb < 7.5) return 'low'
  if (hw.logicalCores < 12 || gb < 11.5) return 'medium'
  return hw.logicalCores >= 16 && gb >= 15.5 && /\bRTX\s+(?:4090|5080|5090)\b/i.test(hw.gpu ?? '') ? 'ultra' : 'high'
}

export function detailMatch(values: Values): DetailLevel | null {
  // A missing texture override is the same full-resolution request as 'full'.
  const texture = values.texture_detail ?? 'default'
  const effective: Values = { ...values, texture_detail: texture === 'default' ? 'full' : texture }
  return detailLevels.find((_, i) => detailKeys.every(key => (effective[key] ?? 'default') === table[key][i])) ?? null
}
