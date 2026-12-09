import type { AuditionState } from './audioPlayer'
import type { ViewFrame } from './sessionApi'

export function adjacentFrameTime(frames: ViewFrame[], time: number, direction: -1 | 1): number | null {
  if (!frames.length) return null
  const lowerBound = (value: number, strict: boolean) => {
    let low = 0
    let high = frames.length
    while (low < high) {
      const middle = Math.floor((low + high) / 2)
      if (frames[middle].timeSeconds < value || (strict && frames[middle].timeSeconds === value)) low = middle + 1
      else high = middle
    }
    return low
  }
  const right = lowerBound(time, false)
  const left = right - 1
  const nearest = right === frames.length ? left : left < 0 ? right
    : time - frames[left].timeSeconds <= frames[right].timeSeconds - time ? left : right
  const nearestTime = frames[nearest].timeSeconds
  const index = direction < 0 ? lowerBound(nearestTime, false) - 1 : lowerBound(nearestTime, true)
  return frames[index]?.timeSeconds ?? null
}

export function auditionShortcut(
  event: Pick<KeyboardEvent, 'key' | 'code' | 'repeat' | 'shiftKey' | 'ctrlKey' | 'metaKey' | 'altKey'>,
  state: AuditionState,
): 'play' | 'restart' | 'stop' | 'freeze' | null {
  if (event.repeat || event.ctrlKey || event.metaKey || event.altKey) return null
  if (event.key === ' ' || event.code === 'Space') {
    if (event.shiftKey) return 'restart'
    return state === 'stopped' ? 'play' : 'stop'
  }
  if (!event.shiftKey && event.key.toLowerCase() === 'f') return 'freeze'
  return null
}
