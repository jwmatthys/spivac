import type { AuditionState } from './audioPlayer'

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
