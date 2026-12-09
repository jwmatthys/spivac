import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

const source = await readFile(new URL('../src/audioPlayer.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 },
}).outputText
const { AudioPlayer } = await import(`data:text/javascript;base64,${Buffer.from(compiled).toString('base64')}`)

function fixture() {
  const states = []
  const sources = []
  const gains = []
  const errors = []
  const positions = []
  const context = {
    state: 'running',
    currentTime: 0,
    destination: {},
    async resume() {},
    async close() {},
    createBuffer(_channels, length, rate) {
      return { length, rate, duration: length / rate, copyToChannel(samples) { this.samples = samples } }
    },
    createGain() {
      const events = []
      const gain = {
        events,
        gain: {
          setValueAtTime(value, time) { events.push(['set', value, time]) },
          linearRampToValueAtTime(value, time) { events.push(['ramp', value, time]) },
          cancelScheduledValues(time) { events.push(['cancel', time]) },
        },
        connect() {},
        disconnect() { this.disconnected = true },
      }
      gains.push(gain)
      return gain
    },
    createBufferSource() {
      const source = {
        onended: null,
        connect() {},
        disconnect() { this.disconnected = true },
        start(time, offset) { this.started = true; this.startTime = time; this.offset = offset },
        stop(time) { this.stopped = true; this.stopTime = time },
      }
      sources.push(source)
      return source
    },
  }
  const player = new AudioPlayer((state) => states.push(state), () => context, (error) => errors.push(error), (position) => positions.push(position))
  return { player, states, sources, gains, context, errors, positions }
}

const audio = { sampleRate: 48000, samples: [0, 0.5, 0], frozenView: null }

test('plays PCM and returns to stopped when the device finishes', async () => {
  const { player, states, sources } = fixture()
  assert.equal(await player.play(async () => audio), audio)
  assert.equal(sources[0].started, true)
  assert.equal(sources[0].buffer.rate, 48000)
  assert.deepEqual([...sources[0].buffer.samples], audio.samples)
  sources[0].onended()
  assert.deepEqual(states, ['rendering', 'playing', 'stopped'])
})

test('stopping an unfinished render prevents it from starting later', async () => {
  const { player, states, sources } = fixture()
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }))
  player.stop()
  resolve(audio)
  assert.equal(await pending, null)
  assert.equal(sources.length, 0)
  assert.deepEqual(states, ['rendering', 'stopped'])
})

test('replacing and stopping audio use 20 ms ramps and clean up ended voices', async () => {
  const { player, sources, gains, context } = fixture()
  await player.play(async () => audio)
  assert.deepEqual(gains[0].events, [['set', 0, 0], ['ramp', 1, 0.02]])
  context.currentTime = 0.01
  await player.play(async () => audio)
  assert.deepEqual(gains[0].events.slice(-3), [['cancel', 0.01], ['set', 0.5, 0.01], ['ramp', 0, 0.03]])
  assert.equal(sources[0].stopTime, 0.03)
  assert.deepEqual(gains[1].events, [['set', 0, 0.01], ['ramp', 1, 0.03]])
  sources[0].onended()
  assert.equal(sources[0].disconnected, true)
  assert.equal(gains[0].disconnected, true)
  context.currentTime = 0.015
  player.stop()
  assert.equal(sources[1].stopTime, 0.035)
  assert.deepEqual(gains[1].events.slice(-3), [['cancel', 0.015], ['set', 0.24999999999999994, 0.015], ['ramp', 0, 0.035]])
})

test('keeps current playback while rendering and resumes at its elapsed position', async () => {
  const { player, sources, context } = fixture()
  const longAudio = { ...audio, samples: Array(48000).fill(0.5) }
  await player.play(async () => longAudio)
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }), { preservePosition: true })
  assert.equal(sources[0].stopped, undefined)
  context.currentTime = 0.25
  resolve(longAudio)
  await pending
  assert.equal(sources[1].offset, 0.25)
  assert.equal(sources[0].stopTime, 0.27)
})

test('tracks the audio clock through replacement, stop, and natural completion', async () => {
  const { player, sources, context, positions } = fixture()
  const longAudio = { ...audio, samples: Array(48000).fill(0.5) }
  const timeline = { startSeconds: 3, endSeconds: 4, advances: true }
  await player.play(async () => longAudio, { timeline })
  assert.equal(player.getPosition(), 3)
  context.currentTime = 0.25
  assert.equal(player.getPosition(), 3.25)
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }), { timeline, preservePosition: true })
  context.currentTime = 0.5
  assert.equal(player.getPosition(), 3.5)
  resolve(longAudio)
  await pending
  assert.equal(player.getPosition(), 3.5)
  context.currentTime = 0.75
  player.stop()
  assert.equal(positions.at(-1), 3.75)
  assert.equal(player.getPosition(), null)

  await player.play(async () => longAudio, { timeline })
  context.currentTime = 1.75
  sources.at(-1).onended()
  assert.equal(positions.at(-1), 4)
  assert.equal(player.getPosition(), null)
})

test('seeking switches timeline origins only when the replacement starts; freeze stays fixed', async () => {
  const { player, context, sources, positions } = fixture()
  const longAudio = { ...audio, samples: Array(48000).fill(0.5) }
  await player.play(async () => longAudio, { timeline: { startSeconds: 1, endSeconds: 10, advances: true } })
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }), {
    timeline: { startSeconds: 7, endSeconds: 10, advances: true },
  })
  context.currentTime = 0.2
  assert.equal(player.getPosition(), 1.2)
  resolve(longAudio)
  await pending
  assert.equal(player.getPosition(), 7)
  await player.play(async () => longAudio, { timeline: { startSeconds: 5, endSeconds: 10, advances: false } })
  context.currentTime = 0.8
  assert.equal(player.getPosition(), 5)
  sources.at(-1).onended()
  assert.equal(positions.at(-1), 5)
})

test('exposure changes during a pending seek do not reuse the old timeline offset', async () => {
  const { player, sources, context } = fixture()
  const longAudio = { ...audio, samples: Array(48000).fill(0.5) }
  await player.play(async () => longAudio, { timeline: { startSeconds: 1, endSeconds: 10, advances: true } })
  context.currentTime = 0.4
  let resolve
  const timeline = { startSeconds: 7, endSeconds: 10, advances: true }
  const pending = player.play(() => new Promise((done) => { resolve = done }), { timeline })
  await player.play(async () => longAudio, { timeline, preservePosition: true })
  assert.equal(sources.at(-1).offset, 0)
  assert.equal(player.getPosition(), 7)
  resolve(longAudio)
  assert.equal(await pending, null)
})

test('superseded renders cannot replace the latest voice', async () => {
  const { player, sources } = fixture()
  await player.play(async () => audio)
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }))
  await player.play(async () => audio)
  resolve(audio)
  assert.equal(await pending, null)
  assert.equal(sources.length, 2)
})

test('does not restart an audition that ends while its replacement renders', async () => {
  const { player, sources, context } = fixture()
  const longAudio = { ...audio, samples: Array(48000).fill(0.5) }
  await player.play(async () => longAudio)
  let resolve
  const pending = player.play(() => new Promise((done) => { resolve = done }), { preservePosition: true })
  context.currentTime = 1
  sources[0].onended()
  resolve(longAudio)
  assert.equal(await pending, null)
  assert.equal(sources.length, 1)
  assert.equal(player.getState(), 'stopped')
})

test('closing disconnects both current and fading sources', async () => {
  const { player, sources, gains } = fixture()
  await player.play(async () => audio)
  await player.play(async () => audio)
  await player.close()
  assert.ok(sources.every((source) => source.disconnected))
  assert.ok(gains.every((gain) => gain.disconnected))
  assert.equal(player.getState(), 'stopped')
})

test('failed replacement fades out current playback and reports the error', async () => {
  const { player, sources } = fixture()
  await player.play(async () => audio)
  await assert.rejects(player.play(async () => { throw new Error('render failed') }), /render failed/)
  assert.equal(sources[0].stopTime, 0.02)
  assert.equal(player.getState(), 'stopped')
})

test('reports an interrupted output and leaves the player stopped', async () => {
  const { player, context, sources, errors } = fixture()
  await player.play(async () => audio)
  context.state = 'suspended'
  context.onstatechange()
  assert.equal(player.getState(), 'stopped')
  assert.equal(sources[0].stopped, true)
  assert.match(errors[0], /suspended/)
})
