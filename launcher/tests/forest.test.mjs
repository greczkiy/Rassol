import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {buildThemeForPreset, resolveEffectiveTokens, getPreset, applyThemeToDocument} from '../src/palette.ts'

function contrast(a,b) {
  function luma(rgb) {
    return rgb.slice(1).match(/../g).reduce((sum,h,i) => {
      const c=parseInt(h,16)/255
      return sum+[.2126,.7152,.0722][i]*(c <= .04045 ? c/12.92 : ((c+.055)/1.055)**2.4)
    },0)
  }
  const x=luma(a), y=luma(b)
  return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)
}

test('the first paint and restored default palette agree on all fourteen tokens',()=>{
  const css = readFileSync(new URL('../src/theme.css',import.meta.url),'utf8').split('[data-theme="ember"]')[1].split('}')[0]
  const theme = resolveEffectiveTokens(buildThemeForPreset('ember'))
  assert.equal(getPreset('ember').name,'RASSOL')
  assert.equal(Object.keys(theme).length,14)
  for(const [key,value] of Object.entries(theme)) assert.ok(css.includes('--'+key+': '+value+';'), key)
  for(const [ink,paper] of [['accent-fg','accent'],['fg','surface'],['fg-muted','bg-elevated'],['accent','surface']]) {
    assert.ok(contrast(theme[ink],theme[paper])>=4.5,ink+' / '+paper)
  }
})
test('restoring the RASSOL preset keeps saved overrides until the user resets the theme',()=>{
  const values = new Map()
  globalThis.document={documentElement:{dataset:{},style:{
    setProperty:(k,v)=>values.set(k,v),removeProperty:(k)=>values.delete(k),
  }}}
  const choice=buildThemeForPreset('ember')
  applyThemeToDocument({...choice, colors:{accent:'#f68d44'}})
  assert.equal(values.get('--accent'),'#f68d44')
  applyThemeToDocument(choice)
  assert.equal(values.has('--accent'),false)
  applyThemeToDocument(buildThemeForPreset('paper'))
  assert.equal(document.documentElement.dataset.theme,'paper')
})
