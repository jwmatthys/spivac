import { invoke } from '@tauri-apps/api/core'

export type MaterialCategory = 'analysis' | 'region' | 'frame' | 'morph' | 'derived'

export type MaterialSummary = {
  id: string
  name: string
  category: MaterialCategory
  sourceName: string
  durationSeconds: number
  trackCount: number
  observationCount: number | null
  creationMethod: string
  provenance: string[]
}

export type SessionOverview = {
  sessionName: string
  path: string
  materials: MaterialSummary[]
  frameExtractionSupported: boolean
}

export type ViewObservation = {
  frequencyHz: number
  amplitude: number
  trackId: string | null
}

export type ViewFrame = {
  timeSeconds: number
  observations: ViewObservation[]
}

export type MaterialView = {
  timeStartSeconds: number
  timeEndSeconds: number
  durationSeconds: number
  minFrequencyHz: number
  maxFrequencyHz: number
  trackCount: number
  observationCount: number
  frames: ViewFrame[]
}

export type ExtractionResult = {
  overview: SessionOverview
  materialId: string
}

export const openSession = (path: string) =>
  invoke<SessionOverview>('open_session', { path })

export const reloadSession = () =>
  invoke<SessionOverview>('reload_session')

export const getMaterialView = (materialId: string) =>
  invoke<MaterialView>('get_material_view', { materialId })

export const extractRegion = (
  materialId: string,
  bounds: {
    timeStartSeconds: number
    timeEndSeconds: number
    minFrequencyHz: number
    maxFrequencyHz: number
  },
) =>
  invoke<ExtractionResult>('extract_region', {
    materialId,
    ...bounds,
  })
