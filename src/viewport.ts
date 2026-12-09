import type { MaterialView } from './sessionApi'

export type Viewport = {
  timeStartSeconds: number
  timeEndSeconds: number
  frequencyMinHz: number
  frequencyMaxHz: number
}

export function materialViewport(view: MaterialView): Viewport {
  const frequencyMinHz = 20
  // A single spectral state has no temporal extent; retain its display-only window.
  const singleTime = view.isStatic || view.timeEndSeconds <= view.timeStartSeconds
  const timeStartSeconds = singleTime ? Math.max(0, view.timeStartSeconds - 0.5) : view.timeStartSeconds
  return {
    timeStartSeconds,
    timeEndSeconds: singleTime ? timeStartSeconds + 1 : view.timeEndSeconds,
    frequencyMinHz,
    frequencyMaxHz: Math.max(view.maxFrequencyHz, frequencyMinHz * 1.1),
  }
}

export function timePosition(time: number, viewport: Viewport): number {
  return (time - viewport.timeStartSeconds) / (viewport.timeEndSeconds - viewport.timeStartSeconds)
}

export function timeAtPosition(position: number, viewport: Viewport): number {
  return viewport.timeStartSeconds + position * (viewport.timeEndSeconds - viewport.timeStartSeconds)
}

export function frequencyPosition(frequencyHz: number, minFrequencyHz: number, maxFrequencyHz: number): number {
  return (Math.log(frequencyHz) - Math.log(minFrequencyHz)) / (Math.log(maxFrequencyHz) - Math.log(minFrequencyHz))
}

export function zoomTimeViewport(viewport: Viewport, extent: Viewport, focusPosition: number, factor: number): Viewport {
  const extentDuration = extent.timeEndSeconds - extent.timeStartSeconds
  const duration = viewport.timeEndSeconds - viewport.timeStartSeconds
  const newDuration = Math.min(extentDuration, Math.max(Math.min(0.05, extentDuration), duration * factor))
  const focus = Math.max(0, Math.min(1, focusPosition))
  const focusTime = timeAtPosition(focus, viewport)
  const start = Math.max(extent.timeStartSeconds, Math.min(extent.timeEndSeconds - newDuration, focusTime - focus * newDuration))
  return {
    ...viewport,
    timeStartSeconds: start,
    timeEndSeconds: start + newDuration,
  }
}

export function wheelZoomFactor(delta: number, deltaMode: number): number {
  // A 100-pixel wheel step changes the visible duration by 10%; smaller trackpad deltas scale smoothly.
  const pixels = delta * (deltaMode === 1 ? 16 : deltaMode === 2 ? 800 : 1)
  return Math.exp(Math.max(-500, Math.min(500, pixels)) * Math.log(1.1) / 100)
}

export function keyboardZoomFactor(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>): number | null {
  if (event.ctrlKey || event.metaKey || event.altKey) return null
  if (event.key === '+' || event.key === '=') return 1 / 1.1
  if (event.key === '-') return 1.1
  return null
}
