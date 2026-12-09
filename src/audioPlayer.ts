import type { RenderedAudition } from './sessionApi'

export type AuditionState = 'stopped' | 'rendering' | 'playing'

const FADE_SECONDS = 0.020

type Voice = {
  source: AudioBufferSourceNode
  gain: GainNode
  startedAt: number
  offset: number
  duration: number
  timeline: { startSeconds: number; endSeconds: number; advances: boolean } | null
}

export class AudioPlayer {
  private context: AudioContext | null = null
  private current: Voice | null = null
  private voices = new Set<Voice>()
  private generation = 0
  private state: AuditionState = 'stopped'
  private readonly onStateChange: (state: AuditionState) => void
  private readonly createContext: () => AudioContext
  private readonly onError: (message: string) => void
  private readonly onPositionChange: (position: number) => void

  constructor(
    onStateChange: (state: AuditionState) => void,
    createContext: () => AudioContext = () => new AudioContext(),
    onError: (message: string) => void = (message) => console.error(message),
    onPositionChange: (position: number) => void = () => {},
  ) {
    this.onStateChange = onStateChange
    this.createContext = createContext
    this.onError = onError
    this.onPositionChange = onPositionChange
  }

  private positionOf(voice: Voice, finished = false): number | null {
    if (!voice.timeline || !this.context) return null
    const elapsed = finished ? voice.duration
      : Math.min(voice.duration, voice.offset + Math.max(0, this.context.currentTime - voice.startedAt))
    return voice.timeline.advances
      ? Math.min(voice.timeline.endSeconds, voice.timeline.startSeconds + elapsed)
      : voice.timeline.startSeconds
  }

  getPosition(): number | null {
    return this.current ? this.positionOf(this.current) : null
  }

  private reportPosition(voice: Voice, finished = false) {
    const position = this.positionOf(voice, finished)
    if (position !== null) this.onPositionChange(position)
  }

  private setState(state: AuditionState) {
    this.state = state
    this.onStateChange(state)
  }

  private disconnect(voice: Voice) {
    voice.source.onended = null
    voice.source.disconnect()
    voice.gain.disconnect()
    this.voices.delete(voice)
  }

  private fadeOut(voice: Voice) {
    const context = this.context
    if (!context || context.state !== 'running') {
      voice.source.stop()
      this.disconnect(voice)
      return
    }
    const now = context.currentTime
    const level = Math.max(0, Math.min(1, (now - voice.startedAt) / FADE_SECONDS))
    voice.gain.gain.cancelScheduledValues(now)
    voice.gain.gain.setValueAtTime(level, now)
    voice.gain.gain.linearRampToValueAtTime(0, now + FADE_SECONDS)
    voice.source.stop(now + FADE_SECONDS)
  }

  stop() {
    this.generation += 1
    const current = this.current
    if (current) this.reportPosition(current)
    this.current = null
    if (current) this.fadeOut(current)
    this.setState('stopped')
  }

  async play(
    render: () => Promise<RenderedAudition>,
    options: {
      preservePosition?: boolean
      timeline?: { startSeconds: number; endSeconds: number; advances: boolean }
    } = {},
  ): Promise<RenderedAudition | null> {
    const generation = ++this.generation
    const previous = this.current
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
      const now = context.currentTime
      const sameTimeline = !options.timeline && !previous?.timeline ||
        Boolean(options.timeline && previous?.timeline &&
          options.timeline.startSeconds === previous.timeline.startSeconds &&
          options.timeline.advances === previous.timeline.advances)
      const offset = options.preservePosition && previous && sameTimeline
        ? previous.offset + Math.max(0, now - previous.startedAt)
        : 0
      if (offset >= buffer.duration) {
        if (this.current) this.reportPosition(this.current)
        if (this.current) this.fadeOut(this.current)
        this.current = null
        this.setState('stopped')
        return null
      }
      const source = context.createBufferSource()
      const gain = context.createGain()
      const voice: Voice = { source, gain, startedAt: now, offset, duration: buffer.duration, timeline: options.timeline ?? null }
      source.buffer = buffer
      source.connect(gain)
      gain.connect(context.destination)
      gain.gain.setValueAtTime(0, now)
      gain.gain.linearRampToValueAtTime(1, now + FADE_SECONDS)
      source.onended = () => {
        this.disconnect(voice)
        if (this.current === voice) {
          this.reportPosition(voice, true)
          this.current = null
          if (this.state === 'playing') this.setState('stopped')
        }
      }
      try {
        source.start(now, offset)
      } catch (error) {
        source.onended = null
        source.disconnect()
        gain.disconnect()
        throw error
      }
      this.voices.add(voice)
      const old = this.current
      this.current = voice
      this.reportPosition(voice)
      if (old) this.fadeOut(old)
      this.setState('playing')
      return audio
    } catch (error) {
      if (generation !== this.generation) return null
      const current = this.current
      if (current) this.reportPosition(current)
      this.current = null
      if (current) this.fadeOut(current)
      this.setState('stopped')
      throw error
    }
  }

  getState() {
    return this.state
  }

  async close() {
    this.generation += 1
    this.current = null
    for (const voice of this.voices) {
      voice.source.stop()
      this.disconnect(voice)
    }
    this.setState('stopped')
    if (this.context) {
      const context = this.context
      this.context = null
      context.onstatechange = null
      await context.close()
    }
  }
}
