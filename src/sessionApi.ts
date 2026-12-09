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
  frameTimeSeconds: number | null
  creationMethod: string
  createdFrom: string[]
  provenance: string[]
}

export type SessionOverview = {
  sessionName: string
  path: string
  isSaved: boolean
  materials: MaterialSummary[]
  frameExtractionSupported: boolean
}

export type ViewObservation = {
  frequencyHz: number
  amplitude: number
  trackId: string | null
  exposureId: string | null
  exposureRank: number | null
}

export type ViewFrame = {
  timeSeconds: number
  observations: ViewObservation[]
}

export type MaterialView = {
  isStatic: boolean
  timeStartSeconds: number
  timeEndSeconds: number
  durationSeconds: number
  minFrequencyHz: number
  maxFrequencyHz: number
  trackCount: number
  observationCount: number
  exposureMax: number
  frames: ViewFrame[]
}

export type ExtractionResult = {
  overview: SessionOverview
  materialId: string
}

export type RenderedAudition = {
  sampleRate: number
  samples: number[]
  frozenView: MaterialView | null
}

export const renderMaterial = (materialId: string, startSeconds: number, freeze: boolean, exposureCount: number) =>
  invoke<RenderedAudition>('render_material', { materialId, startSeconds, freeze, exposureCount })

export type RegionOperation =
  | {
      kind: 'frequency_transform'
      mode: 'additive' | 'multiplicative' | 'exponential'
      amount: number
      pivotHz?: number
    }
  | {
      kind: 'quantize_to_scale'
      scale: 'chromatic_12_tet' | 'major' | 'natural_minor' | 'pentatonic_major' | 'pentatonic_minor'
      rootFrequencyHz: number
    }
  | {
      kind: 'harmonic_stretch'
      fundamentalHz: number
      stretchRatio: number
    }

export const openSession = (path: string) =>
  invoke<SessionOverview>('open_session', { path })

export const openAudio = (path: string) =>
  invoke<SessionOverview>('open_audio', { path })

export const saveSessionAs = (path: string) =>
  invoke<SessionOverview>('save_session_as', { path })

export const reloadSession = () =>
  invoke<SessionOverview>('reload_session')

export const deleteMaterial = (materialId: string) =>
  invoke<SessionOverview>('delete_material', { materialId })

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

export const extractFrame = (materialId: string, requestedSeconds: number) =>
  invoke<ExtractionResult>('extract_frame', { materialId, requestedSeconds })

export const applyRegionOperation = (
  materialId: string,
  selection: {
    timeStartSeconds: number
    timeEndSeconds: number
    minFrequencyHz: number
    maxFrequencyHz: number
  } | null,
  operation: RegionOperation,
) =>
  invoke<ExtractionResult>('apply_region_operation', {
    materialId,
    selection,
    operation,
  })

export const freezeMaterial = (materialId: string, requestedSeconds: number) =>
  invoke<MaterialView>('freeze_material', { materialId, requestedSeconds })
