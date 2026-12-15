import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate as tick } from 'node:timers/promises'
import { Script } from 'node:vm'
import ts from 'typescript'
import { launcherScript, statements } from './launcher-source.mjs'
import { autoPadLayoutControl, keybindGroups } from '../src/controls.ts'
import * as keyboard from '../src/pages/settings/bindings.ts'

// Use the editor and its actual save queue. The IPC and DOM stand-ins never
// open files or dialogs. Capture all write payloads before simulating replies.
const functions = [
  'applyBindings', 'bindingPaths', 'persistBindings', 'refreshBindings', 'formatKeyLabel',
  'focusBinding', 'writeBindingAction', 'commitCapturedKey', 'handleBindingRange', 'handleBindingClick',
  'domKeyToToken', 'mouseButtonToToken', 'renderKeybindsTab', 'renderBindingSwitch',
]
const handlers = statements.filter(n => ts.isFunctionDeclaration(n) && functions.includes(n.name?.text))
assert.equal(handlers.length, functions.length)
const script = new Script(launcherScript(handlers.map(n => n.getText()).join('\n')))
const esc = value => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;').replaceAll("'", '&#39;')
const t = (source, ...args) => source.replace(/\{(\d+)\}/g, (_, i) => String(args[Number(i)]))

function fixture(keys, language = 'en') {
  const writes = [], prompts = [], saved = [], failures = [], focus = []
  const source = { path: 'bindings.ini', digest: 'original' }
  const model = { enabled: false, ...keyboard.bindingDefaults, invertY: true, keys: structuredClone(keys) }
  const warning = { hidden: true }
  const state = {
    keyboard, t, esc, tx: (...args) => esc(t(...args)), getLanguage: () => language,
    boot: { singleKeyActions: ['Horn', 'Headlights', 'Handbrake'] },
    config: { paths: { bindings: source.path, gameDir: 'game', dataDir: 'data' } },
    bindingsState: structuredClone(model), bindingsSource: { ...source }, bindingsRevision: 0,
    bindingsLoading: false, bindingsQueue: Promise.resolve(), savingCount: 0,
    tab: 'Settings', settingsTab: 'keybinds', search: '', changedOnly: false, capturingBind: null,
    keybindGroups, autoPadLayoutControl, icons: {}, autoCenterOptions: [], sprintModeOptions: [], promptStyleOptions: [],
    renderChoices: () => '', renderSwitch: () => '', drawSettingsTabContent() {}, syncSettingsCounts() {},
    structuredClone, updateSyncPill() {}, window: { clearTimeout() {} }, setNotice() {},
    reportSaveFailure: error => failures.push(error), flashSaved: label => saved.push(label),
    el: id => id === 'kb-write-failure' ? warning : {
      focus() { focus.push(id) }, setSelectionRange(start, end) { state.selection = [start, end] },
    },
    confirmAction(...args) {
      prompts.push(args)
      return new Promise(resolve => { state.answer = resolve })
    },
    invoke(command, args) {
      if (command === 'load_bindings') {
        return { source: { ...source, digest: 'new-load' }, bindings: structuredClone(model) }
      }
      assert.equal(command, 'save_bindings')
      writes.push(structuredClone(args))
      if (state.reject) return Promise.reject(state.reject)
      return { source: { ...source, digest: 'save-' + writes.length }, bindings: args.bindings, error: null }
    },
  }
  script.runInNewContext(state)
  const click = dataset => state.handleBindingClick({ dataset })
  const search = (value, position = value.length) => state.handleBindingRange({
    id: 'kb-find', value, selectionStart: position, selectionEnd: position, selectionDirection: 'none',
  })
  return { state, click, search, writes, prompts, saved, failures, warning, focus }
}

test('capture ignores held keys and IME, distinguishes keypad and mouse and keeps layout fallback', () => {
  const { state } = fixture({})
  for (const [code, key, expected] of [
    ['KeyW', 'ц', 'W'], ['KeyA', 'q', 'Q'], ['Digit7', '&', '7'], ['Numpad7', 'Home', 'Num7'],
    ['NumpadAdd', '+', '0x6B'], ['NumpadDivide', '/', '0x6F'], ['IntlBackslash', '\\', '0xE2'],
    ['ShiftRight', 'Shift', 'Shift'], ['F12', 'F12', 'F12'], ['F13', 'F13', null],
  ]) assert.equal(state.domKeyToToken({ code, key }), expected)
  for (const flag of ['repeat', 'isComposing', 'metaKey']) {
    assert.equal(state.domKeyToToken({ code: 'KeyW', key: 'w', [flag]: true }), null)
  }
  assert.deepEqual([0, 1, 2, 3, 4, 5].map(state.mouseButtonToToken), ['Mouse1', 'Mouse3', 'Mouse2', 'Mouse4', 'Mouse5', null])
  assert.equal(state.formatKeyLabel('0x6B'), 'Num +')
  assert.equal(state.formatKeyLabel('0x48'), 'H')
  assert.equal(state.formatKeyLabel('0x01'), 'LMB')
})

test('a duplicate preserves the old VK and other slots, and single-key actions cannot append', () => {
  const keys = ['0x48', 'X', 'Mouse1']
  assert.equal(keyboard.capturedKeys(keys, null, 'H', false), null)
  assert.equal(keyboard.capturedKeys(keys, 0, 'H', false), null)
  assert.deepEqual(keyboard.capturedKeys(keys, 1, 'H', false), ['0x48', 'Mouse1'])
  assert.deepEqual(keys, ['0x48', 'X', 'Mouse1'])
  assert.equal(keyboard.capturedKeys(keys, 9, 'H', false), null)
  assert.equal(keyboard.capturedKeys(['N'], null, 'H', true), null)
  assert.deepEqual(keyboard.capturedKeys(['Ctrl'], null, 'LCtrl', false), ['Ctrl', 'LCtrl'])
})

test('cancel, repeated keys and invalid slots do not alter the draft or queue a save', async () => {
  const { state, click, writes } = fixture({ Horn: ['0x48'] })
  assert.equal(click({ kbCapture: 'Horn' }), false)
  assert.equal(click({ kbCapture: 'Horn', kbIndex: '1' }), false)
  assert.equal(click({ kbCapture: 'Horn', kbIndex: '0' }), true)
  assert.match(state.renderKeybindsTab(), /data-kb-cancel="1"/)
  click({ kbCancel: '1' })
  state.commitCapturedKey('R')
  click({ kbCapture: 'Horn', kbIndex: '0' })
  state.commitCapturedKey('H')
  await state.bindingsQueue
  assert.equal(state.capturingBind, null)
  assert.deepEqual(state.bindingsState.keys, { Horn: ['0x48'] })
  assert.equal(writes.length, 0)
})

test('conflicts warn before editing, accept retains the other action, cancel and stale confirmation write nothing', async () => {
  for (const outcome of ['cancel', 'accept', 'reload']) {
    const keys = { Horn: ['N'], Headlights: ['0x48'] }
    const { state, click, writes, prompts } = fixture(keys, 'ru')
    click({ kbCapture: 'Horn', kbIndex: '0' })
    state.commitCapturedKey('H')
    assert.equal(prompts.length, 1)
    assert.equal(prompts[0][0], 'Клавиша уже используется')
    assert.match(prompts[0][1], /Horn.*N → H/)
    assert.match(prompts[0][1], /Headlights/)
    assert.equal(state.capturingBind, null)
    assert.deepEqual(state.bindingsState.keys, keys)
    assert.equal(writes.length, 0)
    if (outcome === 'reload') await state.refreshBindings()
    state.answer(outcome !== 'cancel')
    await tick()
    if (outcome === 'accept') {
      assert.equal(writes.length, 1)
      assert.deepEqual(writes[0].bindings.keys, { Horn: ['H'], Headlights: ['0x48'] })
      assert.equal(writes[0].bindings.enabled, false)
      assert.equal(writes[0].bindings.invertY, true)
      assert.deepEqual(Object.keys(writes[0].bindings).sort(), ['enabled', 'keys', ...Object.keys(keyboard.bindingDefaults)].sort())
    } else {
      assert.equal(writes.length, 0)
      assert.deepEqual(state.bindingsState.keys, keys)
    }
  }
})

test('different contexts and shifted existing conflicts do not prompt, overlapping modifiers do', () => {
  assert.deepEqual(keyboard.newConflicts({ X: ['Space'] }, 'Handbrake', ['Space'], []), [])
  assert.deepEqual(keyboard.newConflicts({ B: ['R', 'Space'], X: ['Space'] }, 'B', ['Space'], []), [])
  assert.deepEqual(keyboard.newConflicts({ A: ['LCtrl'] }, 'Sprint', ['Ctrl'], []), [{ index: 0, others: ['A'] }])
})

test('row reset and one undo keep other settings and follow the real save queue digest', async () => {
  const keys = { Horn: ['Z'], Headlights: ['H'], B: ['0x52', 'Backspace'] }
  const { state, click, writes, saved } = fixture(keys)
  click({ kbReset: 'Horn' })
  assert.match(state.renderKeybindsTab(), /data-kb-undo="1"/)
  click({ kbUndo: '1' })
  await state.bindingsQueue
  assert.equal(writes.length, 2)
  assert.deepEqual(writes[0].bindings.keys, { ...keys, Horn: ['N'] })
  assert.deepEqual(writes[1].bindings.keys, keys)
  assert.deepEqual(writes.map(item => item.expected.digest), ['original', 'save-1'])
  assert.deepEqual(saved, ['Keybind saved'])
  assert.doesNotMatch(state.renderKeybindsTab(), /data-kb-undo="1"/)
  click({ kbUndo: '1' })
  assert.equal(state.bindingsRevision, 2)
  assert.deepEqual(keyboard.defaultKeys.Horn, ['N'])
})

test('reset warns before adding a collision and reload invalidates history', async () => {
  const keys = { Horn: ['Z'], Headlights: ['N'] }
  const { state, click, writes, prompts } = fixture(keys)
  click({ kbReset: 'Horn' })
  assert.equal(prompts.length, 1)
  state.answer(false)
  await tick()
  assert.equal(writes.length, 0)
  click({ kbRemove: 'Horn', kbIndex: '0' })
  await state.bindingsQueue
  assert.deepEqual(writes[0].bindings.keys.Horn, [])
  await state.refreshBindings()
  click({ kbUndo: '1' })
  await state.bindingsQueue
  assert.equal(writes.length, 1)
  assert.deepEqual(state.bindingsState.keys, keys)
})

test('retry a failed save but never retry against a changed file', async () => {
  for (const error of ['disk-full', 'bindings-changed']) {
    const { state, click, writes, failures, warning, saved } = fixture({ Horn: ['N'] })
    state.reject = error
    click({ kbCapture: 'Horn', kbIndex: '0' })
    click({ kbBindEsc: '1' })
    await state.bindingsQueue
    assert.equal(saved.length, 0)
    assert.equal(failures.length, 1)
    assert.deepEqual(writes[0].bindings.keys.Horn, ['Esc'])
    assert.equal(warning.hidden, error === 'bindings-changed')
    state.reject = undefined
    click({ kbRetry: '1' })
    await state.bindingsQueue
    if (error === 'disk-full') {
      assert.equal(writes.length, 2)
      assert.equal(writes[1].expected.digest, 'original')
      assert.equal(warning.hidden, true)
      assert.equal(saved.length, 1)
      assert.match(state.renderKeybindsTab(), /data-kb-undo="1"/)
    } else {
      assert.equal(writes.length, 1)
      assert.equal(state.bindingsState, undefined)
      assert.equal(state.bindingsSource, undefined)
    }
  }
})

test('a failed launcher config write must not offer to rewrite a successfully saved binding file', async () => {
  const { state, click, writes, saved, warning, failures } = fixture({ Horn: ['N'] })
  state.config.paths.bindings = ''
  state.saveConfig = async () => { throw new Error('config unavailable') }
  click({ kbRemove: 'Horn', kbIndex: '0' })
  await state.bindingsQueue
  assert.equal(writes.length, 1)
  assert.equal(state.bindingsSource.digest, 'save-1')
  assert.equal(failures[0].message, 'config unavailable')
  assert.equal(saved.length, 0)
  assert.equal(warning.hidden, true)
  assert.equal(click({ kbRetry: '1' }), false)
})

test('find actual keys, aliases and translated action names without false single-letter matches', () => {
  const find = (query, tokens, fields = []) => keyboard.matchesBinding(query, fields, tokens, String)
  assert.equal(find('h', ['0x48']), true)
  assert.equal(find('h', ['N'], ['Horn']), false)
  assert.equal(find('0x48', ['H']), true)
  assert.equal(find('ЛКМ', ['Mouse1']), true)
  assert.equal(find('lmb', ['0x01']), true)
  assert.equal(find('колесо вверх', ['WheelUp']), true)
  assert.equal(find('сИгНаЛ n', ['N'], ['Сигнал']), true)
  assert.equal(find('Space', ['Backspace']), false)
  assert.equal(find('F1', ['F10']), false)
})

test('local filters, search escaping and global search leave the bindings untouched', () => {
  const { state, search, click, writes } = fixture({ ...keyboard.defaultKeys, Horn: ['H'] }, 'ru')
  assert.match(state.renderKeybindsTab(), /Найти действие или клавишу/)
  click({ kbMode: 'conflicts' })
  let html = state.renderKeybindsTab()
  assert.match(html, /data-row-key="Horn"/)
  assert.match(html, /data-row-key="Headlights"/)
  assert.doesNotMatch(html, /data-row-key="MoveUp"/)
  click({ kbMode: 'unbound' })
  assert.match(state.renderKeybindsTab(), /data-row-key="Sprint"/)
  click({ kbMode: 'changed' })
  html = state.renderKeybindsTab()
  assert.match(html, /data-kb-reset="Horn"/)
  assert.doesNotMatch(html, /data-row-key="Headlights"/)
  search('"><img>', 1)
  html = state.renderKeybindsTab()
  assert.deepEqual(state.selection, [1, 1])
  assert.match(html, /Нет подходящих назначений/)
  assert.doesNotMatch(html, /<img>/)
  state.search = 'other settings'
  assert.match(state.renderKeybindsTab(), /data-row-key="MoveUp"/)
  state.search = ''
  state.changedOnly = true
  assert.match(state.renderKeybindsTab(), /data-row-key="MoveUp"/)
  state.changedOnly = false
  click({ kbClear: '1' })
  search('LookUp')
  html = state.renderKeybindsTab()
  assert.match(html, /data-row-key="LookUp"/)
  assert.doesNotMatch(html, /id="kb-look-disclosure"/)
  assert.equal(writes.length, 0)
})
