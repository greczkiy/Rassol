import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { LAUNCHER_LANGUAGES, setLanguage, t } from '../src/i18n.ts'
import { runtimePlan, vendor } from '../src/runtimePlan.ts'

registerHooks({
  resolve(specifier, context, next) {
    return next(/^(\.\/locales\/|\.\/(controls|ui|i18n)$)/.test(specifier) ? specifier + '.ts' : specifier, context)
  },
})
const { renderMods } = await import('../src/mods.ts')

function fixture() {
  return {
    folders: [{ path: 'mods', default: true }, { path: 'other', fromEnv: true }],
    mods: [
      { name: '<x>&.asi', enabled: true, path: 'mods/<x>&.asi', folder: 'mods', shadowed: true },
      { name: 'a.dll', enabled: true, path: 'other/a.dll', folder: 'other', conflict: true },
    ],
    warnings: ['<script>bad()</script>'],
    noMods: true,
    vise: { enabled: true, canToggle: false, pluginsDir: 'plugins', scriptsDir: 'scripts', watch: false,
      plugins: [{ name: 'vise-luau.asi', enabled: false }], scripts: [{ name: 'one.luau', enabled: true }] },
  }
}
const inputs = html => html.match(/<input[^>]*>/g) ?? []

test('Mods safely renders every language and keeps file actions tied to their original paths', async () => {
  globalThis.document = { documentElement: {} }
  for (const [language] of LAUNCHER_LANGUAGES.slice(1)) {
    await setLanguage(language)
    const html = renderMods(fixture(), 'other', false, false)
    assert.ok(html.includes(t('Native mods')))
    assert.ok(html.includes(t('Inactive')))
    assert.ok(html.includes(t('Live reload is off.')))
    assert.ok(html.includes('LARP_NO_MODS=1'))
    assert.doesNotMatch(html, /<x>|<script>/)
    assert.match(html, /&lt;x&gt;&amp;\.asi/)
    const switches = inputs(html)
    assert.equal(switches.length, 6)
    assert.deepEqual(switches.map(s => s.includes(' disabled')), [true, false, true, true, false, false])
    const key = switches[1].match(/data-mod="([^"]+)"/)[1]
    assert.deepEqual(JSON.parse(decodeURIComponent(key)), { kind: 'file', path: 'mods/<x>&.asi' })
  }
  await setLanguage('en')
})

test('busy state prevents changes but leaves browsing and refresh available', () => {
  const list = fixture()
  const html = renderMods(list, 'other', false, true)
  assert.ok(inputs(html).every(input => input.includes(' disabled')))
  for (const kind of ['default', 'extra', 'plugins', 'scripts']) assert.ok(html.includes('id="mods-open-' + kind + '"'))
  assert.match(html, /data-action="mods-clear" disabled/)
  assert.match(html, /data-action="mods-browse" disabled/)
  assert.match(html, /data-action="mods-refresh">/)
  assert.match(renderMods({ ...list, vise: null, mods: [] }, '', false, false), /No native mods found/)
})

const packages = ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'streamline', 'mfg', 'fsr', 'xess']
  .map(id => ({ id, status: 'Verified' }))
const settings = { upscaler: 'default', generator: 'default', generation: 'off', int8: false, rr: 'off', unlocker: false }
test('only recommend packages needed by the selected GPU and features', () => {
  const plan = (vendorId, overrides) => runtimePlan(packages, { vendorId }, { ...settings, ...overrides }).recommended.map(p => p.id)
  assert.deepEqual(plan(0x1002), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x1002, { upscaler: 'dlss', generator: 'dlss', generation: '2x', unlocker: true }), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x8086, { upscaler: 'xess' }), ['agility', 'sdl', 'xess'])
  assert.deepEqual(plan(0x10de, { upscaler: 'off' }), ['agility', 'sdl'])
  assert.deepEqual(plan(0x10de, { rr: 'on', int8: true, generation: '3x', unlocker: true }),
    ['agility', 'sdl', 'dlss', 'dlss-int8', 'dlss-rr', 'streamline', 'mfg'])
  assert.equal(vendor({ vendorId: 0x1002, gpu: 'NVIDIA' }), 'amd')
  assert.equal(vendor({ gpu: 'Intel Arc' }), 'intel')
  assert.equal(vendor(), 'unknown')
})
test('an installed package with a mismatched hash still needs repair', () => {
  const altered = packages.map(p => ({ ...p, status: p.id === 'fsr' ? 'Installed' : p.id === 'mfg' ? 'Missing' : p.status }))
  const plan = runtimePlan(altered, { vendorId: 0x1002 }, settings)
  assert.deepEqual(plan.pending.map(p => p.id), ['fsr'])
  assert.equal(plan.verified, 2)
})

test('RASSOL has one graphics switch, separate from native plug-ins in both languages', async () => {
  globalThis.document = { documentElement: {} }
  for (const language of ['ru', 'en']) {
    await setLanguage(language)
    const optional = ['host','kerosene','radio','oneclick'].map(id =>
      ({id, enabled:false, installed:true, conflict:false}))
    const list = {folders:[],mods:[],optional,vise:null,warnings:[],noMods:false}
    const start = renderMods(list,'',false,false)
    const checks = inputs(start)
    assert.equal(checks.length,5) // native master, three native mods, one graphics package
    assert.deepEqual(checks.map(s => s.includes(' checked')), [true,false,false,false,false])
    assert.deepEqual(checks.map(s => s.includes(' disabled')), [false,false,true,true,false])
    assert.match(start,/data-folder="music"/)
    assert.match(start,/DLSS 5 OneClick/)
    assert.doesNotMatch(start,/reshade/i)
    const disabled = inputs(renderMods(list,'',true,false))
    assert.ok(disabled.every(s => !s.includes(' checked')))
    assert.deepEqual(disabled.map(s => s.includes(' disabled')), [false,true,true,true,false])
    optional[0].enabled = true
    optional[3].enabled = true
    assert.ok(inputs(renderMods(list,'',false,false)).every(s => !s.includes(' disabled')))
    optional[1].enabled = true
    assert.deepEqual(inputs(renderMods(list,'',false,false)).map(s => s.includes(' disabled')), [false,true,false,false,false])
    optional[2].installed = false
    assert.match(renderMods(list,'',false,false), /data-action="mods-import" data-pack="radio"/)
    assert.ok(inputs(renderMods(list,'',false,true)).every(s => s.includes(' disabled')))
    optional[3].enabled = false
    optional[3].partial = true
    assert.match(renderMods(list,'',true,false), /Partly active|Часть комплекта/)
    optional[3].installed = false
    const repair = renderMods(list,'',true,false)
    assert.match(repair, /data-action="mods-import" data-pack="oneclick"/)
    assert.match(repair, /Some files are missing|Не хватает файлов/)
    assert.doesNotMatch(repair, /reshade/i)
  }
})

test('descriptions remain visible before import, when locked and when enabled', async () => {
  globalThis.document = { documentElement: {} }
  for (const language of ['ru', 'en']) {
    await setLanguage(language)
    for (const installed of [false, true]) for (const enabled of [false, true]) {
      const optional = ['host','kerosene','radio','oneclick'].map(id =>
        ({id, enabled: installed && enabled, installed, conflict:false}))
      const html = renderMods({folders:[],mods:[],optional,vise:null,warnings:[],noMods:false},'',!enabled,false)
      const captions = Array.from(html.matchAll(/<small class="mod-description">([^<]+)<\/small>/g), m => m[1])
      assert.equal(captions.length,5)
      assert.match(captions[4], language === 'ru' ? /6 в верхнем ряду на ПК/ : /6 \(top row\) on PC/)
      assert.match(captions[4], /R3 \+ L1.*RS \+ LB/)
      assert.match(captions[1],/Kerosene/)
      assert.match(captions[2],language === 'ru' ? /телепортации/ : /teleporting/)
      assert.match(captions[3],/MP3/)
    }
  }
})
