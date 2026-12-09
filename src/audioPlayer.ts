import type { RenderedAudition } from './sessionApi'

export type AuditionState = 'stopped' | 'rendering' | 'playing'

export class AudioPlayer {
  private context: AudioContext | null = null
  private source: AudioBufferSourceNode | null = null
  private generation = 0
  private state: AuditionState = 'stopped'
  private readonly onStateChange: (state: AuditionState) => void
  private readonly createContext: () => AudioContext
  private readonly onError: (message: string) => void

  constructor(
    onStateChange: (state: AuditionState) => void,
    createContext: () => AudioContext = () => new AudioContext(),
    onError: (message: string) => void = (message) => console.error(message),
  ) {
    this.onStateChange = onStateChange
    this.createContext = createContext
    this.onError = onError
  }

  private setState(state: AuditionState) {
    this.state = state
    this.onStateChange(state)
  }

  private releaseSource() {
    if (!this.source) return
    this.source.onended = null
    this.source.stop()
    this.source.disconnect()
    this.source = null
  }

  stop() {
    this.generation += 1
    this.releaseSource()
    this.setState('stopped')
  }

  async play(render: () => Promise<RenderedAudition>): Promise<RenderedAudition | null> {
    const generation = ++this.generation
    this.releaseSource()
    this.setState('rendering')
    try {
      const context = this.context ?? this.createContext()
      if (!this.context) {
        context.onstatechange = () => {
          if (this.state === 'playing' && context.state !== 'running') {
            this.stop()
            this.onError(`Audio output is ${context.state}.`)
          }
        }
      }
      this.context = context
      // Resume during the keyboard gesture, before waiting for offline rendering.
      const [_, audio] = await Promise.all([context.resume(), render()])
      if (generation !== this.generation) return null
      if (context.state !== 'running') throw new Error(`Audio output is ${context.state}.`)
      if (!audio.samples.length || !Number.isFinite(audio.sampleRate) || audio.sampleRate <= 0 ||
          audio.samples.some((sample) => !Number.isFinite(sample) || Math.abs(sample) > 1)) {
        throw new Error('Renderer returned invalid PCM audio.')
      }
      const buffer = context.createBuffer(1, audio.samples.length, audio.sampleRate)
      buffer.copyToChannel(Float32Array.from(audio.samples), 0)
      const source = context.createBufferSource()
      source.buffer = buffer
      source.connect(context.destination)
      source.onended = () => {
        if (generation !== this.generation) return
        source.disconnect()
        this.source = null
        this.setState('stopped')
      }
      try {
        source.start()
      } catch (error) {
        source.disconnect()
        throw error
      }
      this.source = source
      this.setState('playing')
      return audio
    } catch (error) {
      if (generation !== this.generation) return null
      this.releaseSource()
      this.setState('stopped')
      throw error
    }
  }

  getState() {
    return this.state
  }

  async close() {
    this.stop()
    if (this.context) {
      const context = this.context
      this.context = null
      context.onstatechange = null
      await context.close()
    }
  }
}
