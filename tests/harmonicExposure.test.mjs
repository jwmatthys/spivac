import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

const source = await readFile(new URL('../src/harmonicExposure.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 },
}).outputText
const { exposureShortcut, exposureCount, exposedMaterial, initialExposureCount, tracksFromView, exposureColor, exposureGradientStops } =
  await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`)

const key = (key, modifiers = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...modifiers })

test('default uses maximum simultaneous tracks, while static frames remain all visible', () => {
  assert.equal(initialExposureCount({ isStatic: false, exposureMax: 24 }), 16)
  assert.equal(initialExposureCount({ isStatic: false, exposureMax: 12 }), 12)
  assert.equal(initialExposureCount({ isStatic: false, exposureMax: 0 }), 0)
  assert.equal(initialExposureCount({ isStatic: true, exposureMax: 24 }), 24)
})

test('up and down shortcuts clamp to available frame depth', () => {
  assert.equal(exposureShortcut(key('ArrowDown')), -1)
  assert.equal(exposureShortcut(key('ArrowUp')), 1)
  assert.equal(exposureShortcut(key('ArrowUp', { shiftKey: true })), 0)
  assert.equal(exposureShortcut(key('ArrowDown', { ctrlKey: true })), 0)
  assert.equal(exposureCount(3, -1, 3), 2)
  assert.equal(exposureCount(1, -1, 3), 1)
  assert.equal(exposureCount(3, 1, 3), 3)
  assert.equal(exposureCount(0, 1, 0), 0)
})

test('canvas follows frame-local ranks without bridging hidden track segments', () => {
  const observation = (exposureId, exposureRank) => ({ exposureId, exposureRank, frequencyHz: 220, amplitude: 1 })
  const view = {
    exposureMax: 2,
    frames: [
      { timeSeconds: 0, observations: [observation('a', 0), observation('b', 1), observation(null, null)] },
      { timeSeconds: 1, observations: [observation('a', 1), observation('b', 0)] },
      { timeSeconds: 2, observations: [observation('a', 0), observation('c', 1)] },
      { timeSeconds: 3, observations: [observation('a', 0), observation('d', 1)] },
    ],
  }
  const filtered = exposedMaterial(view, 1)
  assert.deepEqual(filtered.frames.map((frame) => frame.observations.map((item) => item.exposureId)), [['a'], ['b'], ['a'], ['a']])
  assert.deepEqual(tracksFromView(filtered).map((track) => track.points.map((point) => point.timeSeconds)), [[0], [1], [2, 3]])
  assert.deepEqual(exposedMaterial(view, 2).frames.map((frame) => frame.observations.length), [2, 2, 2, 2])
  assert.equal(view.frames[0].observations.length, 3)
})

test('exposure color follows each frame rank from cyan to purple', () => {
  assert.equal(exposureColor(0, 1), 'rgb(83, 237, 237)')
  assert.equal(exposureColor(0, 4), 'rgb(83, 237, 237)')
  assert.equal(exposureColor(2, 4), 'rgb(83, 83, 237)')
  assert.equal(exposureColor(3, 4), 'rgb(160, 83, 237)')
  const observation = (exposureRank) => ({ exposureId: 'track', exposureRank, frequencyHz: 220, amplitude: 1 })
  const view = { frames: [
    { timeSeconds: 0, observations: [observation(0), { ...observation(1), exposureId: 'other' }] },
    { timeSeconds: 1, observations: [observation(1), { ...observation(0), exposureId: 'other' }] },
  ] }
  const track = tracksFromView(view)[0]
  assert.deepEqual(track.points.map((point) => exposureColor(point.exposureRank, point.frameExposureCount)),
    ['rgb(83, 237, 237)', 'rgb(160, 83, 237)'])
  const stops = exposureGradientStops(track.points)
  assert.equal(stops.length, 3)
  assert.equal(stops[1].color, 'rgb(83, 83, 237)')
  assert.ok(Math.abs(stops[1].timeSeconds - 2 / 3) < 1e-10)
})
