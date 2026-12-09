import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

const source = await readFile(new URL('../src/auditionShortcuts.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 },
}).outputText
const { auditionShortcut } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`)

const key = (key, options = {}) => ({
  key, code: key === ' ' ? 'Space' : `Key${key.toUpperCase()}`,
  repeat: false, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
  ...options,
})

test('Space toggles and Shift+Space restarts during playback or rendering', () => {
  assert.equal(auditionShortcut(key(' '), 'stopped'), 'play')
  assert.equal(auditionShortcut(key(' '), 'rendering'), 'stop')
  assert.equal(auditionShortcut(key(' '), 'playing'), 'stop')
  assert.equal(auditionShortcut(key(' ', { shiftKey: true }), 'playing'), 'restart')
})

test('F freezes and key repeats or modified shortcuts do not start audition', () => {
  assert.equal(auditionShortcut(key('f'), 'stopped'), 'freeze')
  assert.equal(auditionShortcut(key('f', { repeat: true }), 'playing'), null)
  assert.equal(auditionShortcut(key(' ', { ctrlKey: true }), 'stopped'), null)
  assert.equal(auditionShortcut(key('x'), 'stopped'), null)
})
