import type { Bindings } from '../../types'

// Bootstrap supplies singleKeyActions but no default bindings. Contract tests
// compare both the actions and every default with bindings.rs.
export const bindingDefaults: Omit<Bindings, 'enabled' | 'keys'> = {
  sensitivity: 0.135, nativeAim: true, aimSensitivity: 0.0015, invertY: false,
  menuMouse: true, prompts: 'auto', keyboardDriving: true, vehicleAutoCenter: 'auto',
  nativeActions: true, autoPadLayout: true, wheelWeaponSwitch: true, sprintMode: 'tap',
}

export const defaultKeys: Bindings['keys'] = {
  MoveUp: ['W'], MoveDown: ['S'], MoveLeft: ['A'], MoveRight: ['D'], Sprint: [],
  RT: ['Mouse1'], LT: ['Mouse2'], A: ['Shift', 'Enter'], B: ['R', 'Backspace'],
  X: ['Space', 'X'], Y: ['F'], LB: ['Tab'], RB: ['Q', 'Mouse5'], LS: ['Ctrl'], RS: ['C', 'Mouse3'],
  Menu: ['Esc'], View: ['V'], DpadUp: ['Up'], DpadDown: ['Down'], DpadLeft: ['Left'], DpadRight: ['E', 'Right'],
  Headlights: ['H'], QuickThrow: ['G'], SwitchShoulder: ['X'], Dive: ['Ctrl'], VehicleAim: ['Mouse2'],
  Horn: ['N'], Handbrake: ['Space'], AircraftYawLeft: ['Q'], AircraftYawRight: ['E'],
  AircraftPitchForward: ['Shift'], AircraftPitchBack: ['Ctrl'], AircraftGear: ['G'], Focus: ['CapsLock', 'Mouse4'],
  RightStickMouse: ['Alt'], LookUp: ['I'], LookDown: ['K'], LookLeft: ['J'], LookRight: ['L'],
}

export function bindingChanged(b: Bindings, key: string): boolean {
  if (Object.hasOwn(defaultKeys, key)) {
    const current = b.keys[key] ?? []
    return current.length !== defaultKeys[key].length || current.some((k, i) => k !== defaultKeys[key][i])
  }
  const prop = key as keyof typeof bindingDefaults
  return b[prop] !== bindingDefaults[prop]
}

export function resetBinding(b: Bindings, key: string): void {
  if (Object.hasOwn(defaultKeys, key)) b.keys[key] = [...defaultKeys[key]]
  else if (Object.hasOwn(bindingDefaults, key)) Object.assign(b, { [key]: bindingDefaults[key as keyof typeof bindingDefaults] })
}

// The launcher groups by control type. Runtime dispatch in gameinput/mnk.rs
// instead depends on the seat, aiming, swimming, menus and stick overrides.
const onFoot = ['foot', 'aim']
const movement = [...onFoot, 'swim', 'vehicle', 'boat', 'aircraft']
const driving = ['vehicle', 'boat']
const gameplay = [...onFoot, ...driving]
const navigation = [...gameplay, 'menu']
export const actionContexts: Record<string, string[]> = {
  MoveUp: movement, MoveDown: movement, MoveLeft: movement, MoveRight: movement,
  Sprint: onFoot, RT: movement, LT: onFoot, A: [...onFoot, 'menu'], B: navigation,
  X: ['foot', 'boat'], Y: movement, LB: gameplay, RB: gameplay, LS: onFoot, RS: gameplay,
  Menu: [...movement, 'menu'], View: movement, DpadUp: navigation, DpadDown: navigation,
  DpadLeft: navigation, DpadRight: navigation,
  Headlights: driving, QuickThrow: onFoot, SwitchShoulder: ['aim'], Dive: ['swim'], VehicleAim: driving,
  Horn: driving, Handbrake: ['vehicle'], AircraftYawLeft: ['aircraft'], AircraftYawRight: ['aircraft'],
  AircraftPitchForward: ['aircraft'], AircraftPitchBack: ['aircraft'], AircraftGear: ['aircraft'],
  Focus: gameplay, RightStickMouse: ['stick'], LookUp: ['stick'], LookDown: ['stick'], LookLeft: ['stick'], LookRight: ['stick'],
}

// The backend canonicalizes spelling but preserves hexadecimal virtual keys.
// A generic modifier overlaps either side. Left and right remain independent.
const virtualKeys: Record<string, number> = {
  Mouse1: 1, Mouse2: 2, Mouse3: 4, Mouse4: 5, Mouse5: 6, Backspace: 8, Tab: 9, Enter: 13,
  Shift: 16, Ctrl: 17, Alt: 18, CapsLock: 20, Esc: 27, Space: 32, PageUp: 33, PageDown: 34,
  End: 35, Home: 36, Left: 37, Up: 38, Right: 39, Down: 40, Insert: 45, Delete: 46,
  LShift: 160, RShift: 161, LCtrl: 162, RCtrl: 163, LAlt: 164, RAlt: 165,
}

// Show familiar names for hexadecimal VKeys while keeping the original payload.
const vkNames = new Map(Object.entries(virtualKeys).map(([name, value]) => [value, name] as const))
export function keyName(token: string): string {
  if (!/^0x[0-9a-f]{2}$/i.test(token)) return token
  const code = Number(token)
  if ((code >= 65 && code <= 90) || (code >= 48 && code <= 57)) return String.fromCharCode(code)
  if (code >= 0x70 && code <= 0x7b) return 'F' + (code - 0x6f)
  if (code >= 0x60 && code <= 0x69) return 'Num' + (code - 0x60)
  return vkNames.get(code) ?? token
}

function codes(token: string): (number | string)[] {
  if (/^F\d+$/.test(token)) return [111 + Number(token.slice(1))]
  if (/^Num\d$/.test(token)) return [96 + Number(token.slice(3))]
  if (token.length === 1) return [token.toUpperCase().charCodeAt(0)]
  const vk = /^0x/i.test(token) ? Number(token) : virtualKeys[token]
  if (vk >= 16 && vk <= 18) return [160 + (vk - 16) * 2, 161 + (vk - 16) * 2]
  return [vk ?? token]
}

export type BindingConflict = { index: number; others: string[] }

export function bindingConflicts(keys: Bindings['keys'], single: string[]): Map<string, BindingConflict[]> {
  const result = new Map<string, BindingConflict[]>()
  const slots = Object.entries(keys).flatMap(([action, list]) =>
    (single.includes(action) ? list.slice(0, 1) : list).map((token, index) => ({
      action, index, keys: codes(token), contexts: actionContexts[action] ?? [],
    })))
  for (const slot of slots) {
    const others = slots.filter(other => other.action !== slot.action &&
      slot.keys.some(code => other.keys.includes(code)) &&
      slot.contexts.some(ctx => other.contexts.includes(ctx)))
    if (!others.length) continue
    const conflicts = result.get(slot.action) ?? []
    conflicts.push({ index: slot.index, others: [...new Set(others.map(o => o.action))] })
    result.set(slot.action, conflicts)
  }
  return result
}

// Keep transient editor state out of the config and bindings.ini payloads.
export type BindingFilter = 'all' | 'conflicts' | 'unbound' | 'changed'
type UndoBinding = { action: string; before: string[]; after: string[]; revision: number }
type EditorState = { query: string; filter: BindingFilter; undo?: UndoBinding }
const editors = new WeakMap<object, EditorState>()

export function bindingEditor(owner: object): EditorState {
  let editor = editors.get(owner)
  if (!editor) {
    editor = { query: '', filter: 'all' }
    editors.set(owner, editor)
  }
  return editor
}

export function editorWords(language: string) {
  return language === 'ru' ? {
    find: 'Найти действие или клавишу',
    example: 'Сигнал, Space или ЛКМ',
    all: 'Все', conflicts: 'Конфликты', unbound: 'Без клавиши', changed: 'Изменены',
    clear: 'Очистить фильтры', noMatch: 'Нет подходящих назначений.',
    undo: 'Отменить последнее изменение', restore: 'Вернуть по умолчанию',
    automatic: 'Изменения сохраняются автоматически.',
    failed: 'Изменения не записаны в bindings.ini.', retry: 'Повторить запись',
    collision: 'Клавиша уже используется',
    sameContext: 'В одной игровой ситуации могут сработать сразу несколько действий.',
    keep: 'Оставить оба назначения', keepMany: 'Сохранить назначения',
    unassigned: 'Нет клавиши', original: 'По умолчанию',
    chooseEsc: 'Назначить Esc', count: 'Показано действий',
  } : {
    find: 'Find an action or key',
    example: 'Try horn, Space or LMB',
    all: 'All', conflicts: 'Conflicts', unbound: 'Unbound', changed: 'Changed',
    clear: 'Clear filters', noMatch: 'No matching bindings.',
    undo: 'Undo last edit', restore: 'Restore default',
    automatic: 'Changes save automatically.',
    failed: 'Changes were not written to bindings.ini.', retry: 'Retry save',
    collision: 'Key already in use',
    sameContext: 'More than one action may trigger in the same gameplay situation.',
    keep: 'Keep both bindings', keepMany: 'Keep bindings',
    unassigned: 'Unbound', original: 'Default',
    chooseEsc: 'Bind Esc', count: 'Actions shown',
  }
}

export function sameBinding(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((key, index) => key === right[index])
}

export function undoFor(owner: object, revision: number, keys: Bindings['keys']): UndoBinding | undefined {
  const undo = bindingEditor(owner).undo
  if (!undo || undo.revision !== revision || !sameBinding(keys[undo.action] ?? [], undo.after)) return
  return undo
}

// A literal and its numeric VK are the same key. Generic Ctrl and LCtrl
// overlap in play but are distinct assignments and should not be collapsed.
function sameToken(a: string, b: string): boolean {
  const left = codes(a)
  const right = codes(b)
  return left.length === right.length && left.every((key, i) => key === right[i])
}

export function capturedKeys(current: string[], index: number | null, token: string, single: boolean): string[] | null {
  if (index === null && single && current.length) return null
  if (index !== null && (!Number.isInteger(index) || index < 0 || index >= current.length)) return null
  const next = [...current]
  const duplicate = next.findIndex(old => sameToken(old, token))
  if (duplicate !== -1) {
    // Keep an existing spelling, including a hand-written hexadecimal VK.
    if (index === null || duplicate === index) return null
    next.splice(index, 1)
  } else if (index === null) next.push(token)
  else next[index] = token
  return next
}

// Compare the active slots by value rather than position. Deleting a slot
// must not redisplay unrelated warnings just because the indices changed.
export function newConflicts(keys: Bindings['keys'], action: string, next: string[], single: string[]): BindingConflict[] {
  const before = keys[action] ?? []
  const previous = bindingConflicts(keys, single).get(action) ?? []
  const proposed = bindingConflicts({ ...keys, [action]: next }, single).get(action) ?? []
  return proposed.filter(({ index, others }) => !previous.some(old =>
    sameToken(before[old.index], next[index]) && others.every(other => old.others.includes(other))))
}

const aliases: Record<string, string> = {
  Mouse1: 'lmb лкм левая мышь', Mouse2: 'rmb пкм правая мышь', Mouse3: 'mmb скм средняя мышь',
  Mouse4: 'mb4 боковая мышь', Mouse5: 'mb5 боковая мышь',
  WheelUp: 'wheel up колесо вверх', WheelDown: 'wheel down колесо вниз',
  Space: 'пробел', Ctrl: 'control контрол', Shift: 'шифт', Alt: 'альт',
  Enter: 'return ввод', Esc: 'escape', Left: 'влево', Right: 'вправо', Up: 'вверх', Down: 'вниз',
}

export function matchesBinding(query: string, fields: string[], tokens: string[], display: (key: string) => string): boolean {
  const words = query.toLowerCase().trim().split(/\s+/).filter(Boolean)
  if (!words.length) return true
  const keyNames = tokens.flatMap(token => {
    const vk = codes(token)
    const name = keyName(token)
    const literal = vk.length === 1 && typeof vk[0] === 'number' ? vk[0] : undefined
    return [token, display(token), name, aliases[name] ?? '',
      literal === undefined ? '' : '0x' + literal.toString(16).padStart(2, '0')]
  }).map(word => word.toLowerCase())
  // Exact key searches should not match descriptions, Backspace for Space or F10 for F1.
  if (words.length === 1 && /^(?:[a-z0-9]|f\d{1,2}|space|num\d|0x[\da-f]{2})$/.test(words[0])) {
    return keyNames.includes(words[0])
  }
  const all = [...fields, ...keyNames].join(' ').toLowerCase().replaceAll('ё', 'е')
  return words.every(word => word.length === 1 && /^[a-z0-9]$/.test(word)
    ? keyNames.includes(word) : all.includes(word.replaceAll('ё', 'е')))
}
