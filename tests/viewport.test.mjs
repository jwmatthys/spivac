import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

const source = await readFile(new URL('../src/viewport.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 },
}).outputText
const { frequencyPosition, keyboardZoomFactor, materialViewport, timeAtPosition, timePosition, zoomTimeViewport, wheelZoomFactor } =
  await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`)

const view = (start, end, isStatic = false) => ({
  timeStartSeconds: start, timeEndSeconds: end, isStatic, minFrequencyHz: 20, maxFrequencyHz: 20000,
})
const close = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-10, `${actual} != ${expected}`)

test('wheel zoom keeps the time under the cursor fixed and handles trackpad deltas', () => {
  const extent = materialViewport(view(0, 10))
  const anchor = 0.3152
  const zoomed = zoomTimeViewport(extent, extent, anchor, wheelZoomFactor(-100, 0))
  close(timeAtPosition(anchor, zoomed), 3.152)
  close(zoomed.timeEndSeconds - zoomed.timeStartSeconds, 10 / 1.1)
  const trackpad = zoomTimeViewport(extent, extent, anchor, wheelZoomFactor(-10, 0))
  close(timeAtPosition(anchor, trackpad), 3.152)
  assert.ok(trackpad.timeEndSeconds - trackpad.timeStartSeconds > zoomed.timeEndSeconds - zoomed.timeStartSeconds)
  close(wheelZoomFactor(-100 / 16, 1), wheelZoomFactor(-100, 0))
})

test('keyboard-sized zoom is bounded and retains frequency extent', () => {
  const extent = materialViewport(view(2, 12))
  const key = (key, modifiers = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, ...modifiers })
  const zoomed = zoomTimeViewport(extent, extent, 0.5, keyboardZoomFactor(key('+')))
  close(timeAtPosition(0.5, zoomed), 7)
  assert.deepEqual(zoomTimeViewport(zoomed, extent, 0.5, keyboardZoomFactor(key('-'))), extent)
  assert.equal(keyboardZoomFactor(key('=')), 1 / 1.1)
  assert.equal(keyboardZoomFactor(key('+', { metaKey: true })), null)
  const minimum = zoomTimeViewport(extent, extent, 0, 0.00001)
  close(minimum.timeEndSeconds - minimum.timeStartSeconds, 0.05)
  assert.equal(minimum.timeStartSeconds, 2)
  assert.equal(minimum.frequencyMinHz, 20)
  assert.equal(minimum.frequencyMaxHz, 20000)
  const end = zoomTimeViewport(minimum, extent, 1, 1000)
  assert.deepEqual(end, extent)
  const clamped = zoomTimeViewport(minimum, extent, 1, 40)
  assert.equal(clamped.timeStartSeconds, extent.timeStartSeconds)
  close(clamped.timeEndSeconds, 4)
})

test('playhead and selection times project consistently onto canvas and timeline after zoom', () => {
  const extent = materialViewport(view(0, 10))
  const zoomed = zoomTimeViewport(extent, extent, 0.4, 0.5)
  for (const [time, expectedPosition] of [[4, 0.4], [2, 0], [3, 0.2]]) {
    const sharedPosition = timePosition(time, zoomed)
    close(sharedPosition, expectedPosition)
    close(timeAtPosition(sharedPosition, zoomed), time)
    const canvasFraction = (85 + sharedPosition * 895 - 85) / 895
    const timelineFraction = (8.5 + sharedPosition * 89.5 - 8.5) / 89.5
    close(canvasFraction, timelineFraction)
  }
})

test('short and static materials retain nonzero display extents', () => {
  const short = materialViewport(view(1, 1.02))
  assert.deepEqual(zoomTimeViewport(short, short, 0.5, 0.1), short)
  const frame = materialViewport(view(1.603, 1.603, true))
  close(frame.timeStartSeconds, 1.103)
  close(frame.timeEndSeconds, 2.103)
  close(timeAtPosition(timePosition(1.603, frame), frame), 1.603)
})

test('frequency axis always starts at 20 Hz with a positive display span', () => {
  assert.equal(materialViewport({ ...view(0, 1), minFrequencyHz: 1, maxFrequencyHz: 1000 }).frequencyMinHz, 20)
  assert.equal(materialViewport({ ...view(0, 1), minFrequencyHz: 500, maxFrequencyHz: 1000 }).frequencyMinHz, 20)
  assert.equal(materialViewport({ ...view(0, 1), minFrequencyHz: 1, maxFrequencyHz: 10 }).frequencyMaxHz, 22)
  assert.equal(frequencyPosition(20, 20, 1000), 0)
  assert.ok(frequencyPosition(10, 20, 1000) < 0)
})
