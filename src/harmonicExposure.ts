import type { MaterialView } from './sessionApi'

const DEFAULT_VISIBLE_HARMONICS = 16

export function initialExposureCount(view: MaterialView): number {
  return view.isStatic ? view.exposureMax : Math.min(DEFAULT_VISIBLE_HARMONICS, view.exposureMax)
}

export function exposureShortcut(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>): number {
  if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return 0
  if (event.key === 'ArrowUp') return 1
  if (event.key === 'ArrowDown') return -1
  return 0
}

export function exposureCount(current: number, change: number, available: number): number {
  return available === 0 ? 0 : Math.max(1, Math.min(available, current + change))
}

export function exposedMaterial(view: MaterialView, count: number): MaterialView {
  return {
    ...view,
    frames: view.frames.map((frame) => ({
      ...frame,
      observations: frame.observations.filter((observation) => observation.exposureRank !== null && observation.exposureRank < count),
    })),
  }
}

export function exposureColor(rank: number, visibleCount: number): string {
  const hue = 180 + 90 * (visibleCount > 1 ? rank / (visibleCount - 1) : 0)
  const chroma = 0.93 * 0.65
  const secondary = chroma * (1 - Math.abs((hue / 60) % 2 - 1))
  const base = 0.93 - chroma
  const channels = hue < 240 ? [0, secondary, chroma] : [secondary, 0, chroma]
  return `rgb(${channels.map((channel) => Math.round((channel + base) * 255)).join(', ')})`
}

export type Track = {
  id: string
  points: Array<{ timeSeconds: number; frequencyHz: number; amplitude: number; exposureRank: number; frameExposureCount: number }>
}

export function exposureGradientStops(points: Track['points']): Array<{ timeSeconds: number; color: string }> {
  const stops: Array<{ timeSeconds: number; color: string }> = []
  points.forEach((point, index) => {
    const previous = points[index - 1]
    if (previous && point.timeSeconds > previous.timeSeconds) {
      const before = previous.frameExposureCount > 1 ? previous.exposureRank / (previous.frameExposureCount - 1) : 0
      const after = point.frameExposureCount > 1 ? point.exposureRank / (point.frameExposureCount - 1) : 0
      const blue = 2 / 3
      if ((before < blue && after > blue) || (before > blue && after < blue)) {
        const fraction = (blue - before) / (after - before)
        stops.push({ timeSeconds: previous.timeSeconds + fraction * (point.timeSeconds - previous.timeSeconds), color: exposureColor(2, 4) })
      }
    }
    stops.push({ timeSeconds: point.timeSeconds, color: exposureColor(point.exposureRank, point.frameExposureCount) })
  })
  return stops
}

export function tracksFromView(view: MaterialView | undefined): Track[] {
  if (!view) return []
  const latest = new Map<string, { track: Track; frameIndex: number }>()
  const tracks: Track[] = []
  view.frames.forEach((frame, frameIndex) => {
    const frameExposureCount = frame.observations.filter((observation) => observation.exposureRank !== null).length
    for (const observation of frame.observations) {
      const key = observation.exposureId
      if (key === null || observation.exposureRank === null) continue
      let segment = latest.get(key)
      if (!segment || segment.frameIndex !== frameIndex - 1) {
        segment = { track: { id: `${key}:${frameIndex}`, points: [] }, frameIndex }
        tracks.push(segment.track)
        latest.set(key, segment)
      }
      segment.track.points.push({
        timeSeconds: frame.timeSeconds,
        frequencyHz: observation.frequencyHz,
        amplitude: observation.amplitude,
        exposureRank: observation.exposureRank,
        frameExposureCount,
      })
      segment.frameIndex = frameIndex
    }
  })
  return tracks
}
