import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

const source = await readFile(new URL('../src/auditionShortcuts.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 },
}).outputText
const { adjacentFrameTime, auditionShortcut } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`)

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

test('freeze stepping chooses adjacent distinct frames from the nearest frame', () => {
  const frames = [0, 0.1, 0.1, 0.4, 1].map((timeSeconds) => ({ timeSeconds }))
  assert.equal(adjacentFrameTime(frames, 0.24, 1), 0.4)
  assert.equal(adjacentFrameTime(frames, 0.25, 1), 0.4)
  assert.equal(adjacentFrameTime(frames, 0.4, -1), 0.1)
  assert.equal(adjacentFrameTime(frames, 0.1, 1), 0.4)
  assert.equal(adjacentFrameTime(frames, 0, -1), null)
  assert.equal(adjacentFrameTime(frames, 1, 1), null)
  assert.equal(adjacentFrameTime([], 0, 1), null)
})
