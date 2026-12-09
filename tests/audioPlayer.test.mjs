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
  const errors = []
  const context = {
    state: 'running',
    destination: {},
    async resume() {},
    async close() {},
    createBuffer(_channels, length, rate) {
      return { length, rate, copyToChannel(samples) { this.samples = samples } }
    },
    createBufferSource() {
      const source = {
        onended: null,
        connect() {},
        disconnect() { this.disconnected = true },
        start() { this.started = true },
        stop() { this.stopped = true },
      }
      sources.push(source)
      return source
    },
  }
  const player = new AudioPlayer((state) => states.push(state), () => context, (error) => errors.push(error))
  return { player, states, sources, context, errors }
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

test('replacing playback stops the previous source and reports failures', async () => {
  const { player, sources } = fixture()
  await player.play(async () => audio)
  await player.play(async () => audio)
  assert.equal(sources[0].stopped, true)
  await assert.rejects(player.play(async () => { throw new Error('render failed') }), /render failed/)
  assert.equal(sources[1].stopped, true)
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
