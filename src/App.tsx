import { useEffect, useMemo, useRef, useState } from 'react'
import type { MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { message, open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import {
  applyRegionOperation,
  deleteMaterial,
  extractFrame,
  extractRegion,
  getMaterialView,
  openAudio,
  openSession,
  reloadSession,
  renderMaterial,
  saveSessionAs,
} from './sessionApi'
import type { MaterialCategory, MaterialSummary, MaterialView, RegionOperation, SessionOverview } from './sessionApi'
import { AudioPlayer } from './audioPlayer'
import type { AuditionState } from './audioPlayer'
import { adjacentFrameTime, auditionShortcut } from './auditionShortcuts'
import { exposedMaterial, exposureColor, exposureCount, exposureGradientStops, exposureShortcut, initialExposureCount, tracksFromView } from './harmonicExposure'
import type { Track } from './harmonicExposure'
import { frequencyPosition, keyboardZoomFactor, materialViewport, timeAtPosition, timePosition, wheelZoomFactor, zoomTimeViewport } from './viewport'
import type { Viewport } from './viewport'
import './App.css'

type LayerKey =
  | 'pitchLabels'
  | 'referenceMaterials'
  | 'frozenMaterials'
  | 'pitchGrid'
  | 'observationPoints'
  | 'trackIds'
  | 'correspondence'
  | 'regionMatches'
  | 'statistics'
  | 'validation'
  | 'debugInformation'

type Marker = { id: number; label: string; timeSeconds: number }
type RegionSelection = {
  timeStartSeconds: number
  timeEndSeconds: number
  minFrequencyHz: number
  maxFrequencyHz: number
}
type CanvasPoint = { x: number; y: number; clientX: number; clientY: number }
type SelectionHandle =
  | 'move'
  | 'left'
  | 'right'
  | 'top'
  | 'bottom'
  | 'top-left'
  | 'top-right'
  | 'bottom-left'
  | 'bottom-right'
type SelectionDrag = {
  pointerId: number
  start: CanvasPoint
  moved: boolean
  handle: SelectionHandle | null
  originalSelection: RegionSelection | null
}
type HoveredTrack = { track: Track; x: number; y: number; frequencyHz: number }
type TransformDialogId = 'frequency_transform' | 'quantize_to_scale' | 'harmonic_stretch'
type TransformScope = 'material' | 'region'
type OperationId =
  | 'extract_region'
  | 'frequency_transform'
  | 'quantize_to_scale'
  | 'harmonic_stretch'
  | 'extract_frame'
  | 'mark_frame'
  | 'freeze'
  | 'properties'
  | 'clear_selection'
type OperationDescriptor = {
  id: OperationId
  label: string
  requiresSelection: boolean
  available: boolean
  handler: OperationHandler
  unavailableReason?: string
}
type OperationHandler =
  | 'extract_region'
  | 'open_frequency_dialog'
  | 'open_quantize_dialog'
  | 'open_harmonic_stretch_dialog'
  | 'extract_frame'
  | 'mark_frame'
  | 'freeze'
  | 'show_properties'
  | 'clear_selection'
type ContextMenuState = { x: number; y: number; withRegion: boolean }

const PLOT_LEFT = 85
const PLOT_RIGHT = 980
const PLOT_TOP = 40
const PLOT_BOTTOM = 510
const MIN_SELECTION_SIZE = 12
const SELECTION_HANDLE_HIT_RADIUS = 5
const layerGroups: Array<{ label: string; layers: Array<{ key: LayerKey; label: string }> }> = [
  {
    label: 'Composer Layers',
    layers: [
      { key: 'pitchLabels', label: 'Pitch Labels' },
      { key: 'referenceMaterials', label: 'Reference Materials' },
      { key: 'frozenMaterials', label: 'Frozen Materials' },
      { key: 'pitchGrid', label: 'Pitch Grid' },
    ],
  },
  {
    label: 'Analysis Layers',
    layers: [
      { key: 'observationPoints', label: 'Observation Points' },
      { key: 'trackIds', label: 'Track IDs' },
      { key: 'correspondence', label: 'Correspondence' },
      { key: 'regionMatches', label: 'Region Matches' },
    ],
  },
  {
    label: 'Diagnostic Layers',
    layers: [
      { key: 'statistics', label: 'Statistics' },
      { key: 'validation', label: 'Validation' },
      { key: 'debugInformation', label: 'Debug Information' },
    ],
  },
]
const initialLayers: Record<LayerKey, boolean> = {
  pitchLabels: true,
  referenceMaterials: true,
  frozenMaterials: true,
  pitchGrid: true,
  observationPoints: false,
  trackIds: false,
  correspondence: false,
  regionMatches: false,
  statistics: false,
  validation: false,
  debugInformation: false,
}
const referenceColors = ['#d6a86f', '#b4a1ed', '#77c9b0', '#db8e93']
const noteNames = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']
const pitchGridFrequencies = [130.81, 164.81, 196, 261.63, 329.63, 392, 440, 523.25, 659.25, 783.99, 880, 1046.5]
const quantizationToleranceCents = 100
const operationDescriptors: Record<OperationId, OperationDescriptor> = {
  extract_region: { id: 'extract_region', label: 'Extract Region', requiresSelection: true, available: true, handler: 'extract_region' },
  frequency_transform: { id: 'frequency_transform', label: 'Frequency Transform', requiresSelection: false, available: true, handler: 'open_frequency_dialog' },
  quantize_to_scale: { id: 'quantize_to_scale', label: 'Quantize To Scale', requiresSelection: false, available: true, handler: 'open_quantize_dialog' },
  harmonic_stretch: { id: 'harmonic_stretch', label: 'Harmonic Stretch', requiresSelection: false, available: true, handler: 'open_harmonic_stretch_dialog' },
  extract_frame: {
    id: 'extract_frame',
    label: 'Extract Frame',
    requiresSelection: false,
    available: true,
    handler: 'extract_frame',
  },
  mark_frame: { id: 'mark_frame', label: 'Mark Frame', requiresSelection: false, available: true, handler: 'mark_frame' },
  freeze: { id: 'freeze', label: 'Freeze', requiresSelection: false, available: true, handler: 'freeze' },
  properties: { id: 'properties', label: 'Properties', requiresSelection: false, available: true, handler: 'show_properties' },
  clear_selection: { id: 'clear_selection', label: 'Clear Selection', requiresSelection: true, available: true, handler: 'clear_selection' },
}
const regionContextGroups: OperationId[][] = [
  ['extract_region'],
  ['frequency_transform', 'quantize_to_scale', 'harmonic_stretch'],
  ['properties', 'clear_selection'],
]
const noRegionContextGroups: OperationId[][] = [
  ['mark_frame', 'freeze', 'extract_frame'],
  ['frequency_transform', 'quantize_to_scale', 'harmonic_stretch'],
  ['properties'],
]
const inspectorRegionOperations: OperationId[] = [
  'frequency_transform',
  'quantize_to_scale',
  'harmonic_stretch',
]

function frequencyToY(frequencyHz: number, minFrequencyHz: number, maxFrequencyHz: number) {
  const normalized = frequencyPosition(frequencyHz, minFrequencyHz, maxFrequencyHz)
  return PLOT_BOTTOM - normalized * (PLOT_BOTTOM - PLOT_TOP)
}

function frequencyFromY(y: number, minFrequencyHz: number, maxFrequencyHz: number) {
  const normalized = (y - PLOT_TOP) / (PLOT_BOTTOM - PLOT_TOP)
  return minFrequencyHz * (maxFrequencyHz / minFrequencyHz) ** (1 - normalized)
}

function trackPath(
  track: Track,
  minFrequencyHz: number,
  maxFrequencyHz: number,
  canvasTimeStart: number,
  canvasTimeEnd: number,
) {
  const duration = canvasTimeEnd - canvasTimeStart
  return track.points.map((point, index) => {
    const position = (point.timeSeconds - canvasTimeStart) / duration
    const x = PLOT_LEFT + position * (PLOT_RIGHT - PLOT_LEFT)
    const y = frequencyToY(point.frequencyHz, minFrequencyHz, maxFrequencyHz)
    return `${index === 0 ? 'M' : 'L'} ${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ')
}

function selectionFromPoints(
  start: CanvasPoint,
  end: CanvasPoint,
  timeStartSeconds: number,
  timeEndSeconds: number,
  minFrequencyHz: number,
  maxFrequencyHz: number,
): RegionSelection {
  function boundedRange(first: number, second: number, min: number, max: number) {
    let lower = Math.max(min, Math.min(first, second))
    let upper = Math.min(max, Math.max(first, second))
    if (upper - lower < MIN_SELECTION_SIZE) {
      const center = (lower + upper) / 2
      lower = Math.max(min, Math.min(center - MIN_SELECTION_SIZE / 2, max - MIN_SELECTION_SIZE))
      upper = lower + MIN_SELECTION_SIZE
    }
    return [lower, upper] as const
  }
  const [left, right] = boundedRange(start.x, end.x, PLOT_LEFT, PLOT_RIGHT)
  const [top, bottom] = boundedRange(start.y, end.y, PLOT_TOP, PLOT_BOTTOM)
  const timeDuration = timeEndSeconds - timeStartSeconds
  return {
    timeStartSeconds:
      timeStartSeconds + ((left - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)) * timeDuration,
    timeEndSeconds:
      timeStartSeconds + ((right - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)) * timeDuration,
    minFrequencyHz: frequencyFromY(bottom, minFrequencyHz, maxFrequencyHz),
    maxFrequencyHz: frequencyFromY(top, minFrequencyHz, maxFrequencyHz),
  }
}

function selectionGeometry(
  selection: RegionSelection,
  timeStartSeconds: number,
  timeEndSeconds: number,
  minFrequencyHz: number,
  maxFrequencyHz: number,
) {
  const timeDuration = timeEndSeconds - timeStartSeconds
  const x = PLOT_LEFT + ((selection.timeStartSeconds - timeStartSeconds) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)
  const right = PLOT_LEFT + ((selection.timeEndSeconds - timeStartSeconds) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)
  const y = frequencyToY(selection.maxFrequencyHz, minFrequencyHz, maxFrequencyHz)
  const bottom = frequencyToY(selection.minFrequencyHz, minFrequencyHz, maxFrequencyHz)
  return { x, y, width: right - x, height: bottom - y }
}

function selectionFromGeometry(
  geometry: { x: number; y: number; width: number; height: number },
  timeStartSeconds: number,
  timeEndSeconds: number,
  minFrequencyHz: number,
  maxFrequencyHz: number,
): RegionSelection {
  const timeDuration = timeEndSeconds - timeStartSeconds
  return {
    timeStartSeconds:
      timeStartSeconds + ((geometry.x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)) * timeDuration,
    timeEndSeconds:
      timeStartSeconds + ((geometry.x + geometry.width - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)) * timeDuration,
    minFrequencyHz: frequencyFromY(geometry.y + geometry.height, minFrequencyHz, maxFrequencyHz),
    maxFrequencyHz: frequencyFromY(geometry.y, minFrequencyHz, maxFrequencyHz),
  }
}

function selectionHandleAt(
  point: Pick<CanvasPoint, 'x' | 'y'>,
  geometry: { x: number; y: number; width: number; height: number },
): SelectionHandle | null {
  const radius = SELECTION_HANDLE_HIT_RADIUS
  const right = geometry.x + geometry.width
  const bottom = geometry.y + geometry.height
  const nearLeft = Math.abs(point.x - geometry.x) <= radius
  const nearRight = Math.abs(point.x - right) <= radius
  const nearTop = Math.abs(point.y - geometry.y) <= radius
  const nearBottom = Math.abs(point.y - bottom) <= radius
  const alongX = point.x >= geometry.x + radius && point.x <= right - radius
  const alongY = point.y >= geometry.y + radius && point.y <= bottom - radius

  if (nearLeft && nearTop) return 'top-left'
  if (nearRight && nearTop) return 'top-right'
  if (nearLeft && nearBottom) return 'bottom-left'
  if (nearRight && nearBottom) return 'bottom-right'
  if (nearLeft && alongY) return 'left'
  if (nearRight && alongY) return 'right'
  if (nearTop && alongX) return 'top'
  if (nearBottom && alongX) return 'bottom'
  if (point.x >= geometry.x && point.x <= right && point.y >= geometry.y && point.y <= bottom) {
    return 'move'
  }
  return null
}

function selectionHandlePoints(geometry: { x: number; y: number; width: number; height: number }) {
  const middleX = geometry.x + geometry.width / 2
  const middleY = geometry.y + geometry.height / 2
  const right = geometry.x + geometry.width
  const bottom = geometry.y + geometry.height
  return [
    { handle: 'top-left' as const, x: geometry.x, y: geometry.y },
    { handle: 'top' as const, x: middleX, y: geometry.y },
    { handle: 'top-right' as const, x: right, y: geometry.y },
    { handle: 'right' as const, x: right, y: middleY },
    { handle: 'bottom-right' as const, x: right, y: bottom },
    { handle: 'bottom' as const, x: middleX, y: bottom },
    { handle: 'bottom-left' as const, x: geometry.x, y: bottom },
    { handle: 'left' as const, x: geometry.x, y: middleY },
  ]
}

function selectionAfterDrag(
  original: RegionSelection,
  handle: SelectionHandle,
  start: CanvasPoint,
  end: CanvasPoint,
  timeStartSeconds: number,
  timeEndSeconds: number,
  minFrequencyHz: number,
  maxFrequencyHz: number,
  extent: Viewport,
): RegionSelection {
  const originalGeometry = selectionGeometry(
    original,
    timeStartSeconds,
    timeEndSeconds,
    minFrequencyHz,
    maxFrequencyHz,
  )
  let left = originalGeometry.x
  let right = left + originalGeometry.width
  let top = originalGeometry.y
  let bottom = top + originalGeometry.height
  const dragViewport = { ...extent, timeStartSeconds, timeEndSeconds }
  const minimumX = PLOT_LEFT + timePosition(extent.timeStartSeconds, dragViewport) * (PLOT_RIGHT - PLOT_LEFT)
  const maximumX = PLOT_LEFT + timePosition(extent.timeEndSeconds, dragViewport) * (PLOT_RIGHT - PLOT_LEFT)

  if (handle === 'move') {
    const width = right - left
    const height = bottom - top
    left = Math.max(minimumX, Math.min(maximumX - width, left + end.x - start.x))
    top = Math.max(PLOT_TOP, Math.min(PLOT_BOTTOM - height, top + end.y - start.y))
    right = left + width
    bottom = top + height
  } else {
    if (handle.includes('left')) left = Math.max(minimumX, Math.min(end.x, right - MIN_SELECTION_SIZE))
    if (handle.includes('right')) right = Math.min(maximumX, Math.max(end.x, left + MIN_SELECTION_SIZE))
    if (handle.includes('top')) top = Math.max(PLOT_TOP, Math.min(end.y, bottom - MIN_SELECTION_SIZE))
    if (handle.includes('bottom')) bottom = Math.min(PLOT_BOTTOM, Math.max(end.y, top + MIN_SELECTION_SIZE))
  }

  return selectionFromGeometry(
    { x: left, y: top, width: right - left, height: bottom - top },
    timeStartSeconds,
    timeEndSeconds,
    minFrequencyHz,
    maxFrequencyHz,
  )
}

function pitchName(frequencyHz: number) {
  const midi = 69 + 12 * Math.log2(frequencyHz / 440)
  const nearestMidi = Math.round(midi)
  const cents = Math.round((midi - nearestMidi) * 100)
  const name = `${noteNames[(nearestMidi % 12 + 12) % 12]}${Math.floor(nearestMidi / 12) - 1}`
  return { name, cents }
}

function formatAxisTime(time: number, duration: number) {
  const decimals = Math.max(1, Math.min(6, Math.ceil(-Math.log10(duration / 4))))
  return time.toFixed(decimals)
}

function materialTypeLabel(category: MaterialCategory) {
  switch (category) {
    case 'analysis': return 'Analysis'
    case 'region': return 'Region'
    case 'frame': return 'Frame'
    case 'morph': return 'Morph'
    case 'derived': return 'Derived'
  }
}

function materialGlyph(category: MaterialCategory) {
  switch (category) {
    case 'analysis': return '∿'
    case 'region': return '◇'
    case 'frame': return '◈'
    case 'morph': return '◆'
    case 'derived': return '▣'
  }
}

function materialCreatedFrom(material: MaterialSummary) {
  if (material.createdFrom?.length) return material.createdFrom.join(', ')
  const lastProvenanceStep = material.provenance[material.provenance.length - 1]
  const parents = lastProvenanceStep === material.creationMethod
    ? material.provenance.slice(0, -1)
    : material.provenance
  return parents.length ? parents.join(', ') : material.sourceName
}

function App() {
  const desktopAppAvailable = isTauri()
  const [overview, setOverview] = useState<SessionOverview | null>(null)
  const [activeId, setActiveId] = useState<string | null>(null)
  const [activeView, setActiveView] = useState<MaterialView | undefined>()
  const [visibleHarmonics, setVisibleHarmonics] = useState(0)
  const [viewport, setViewport] = useState<Viewport | null>(null)
  const [referenceIds, setReferenceIds] = useState<string[]>([])
  const [referenceViews, setReferenceViews] = useState<Record<string, MaterialView>>({})
  const [layers, setLayers] = useState(initialLayers)
  const [playhead, setPlayhead] = useState(0)
  const playheadRef = useRef(playhead)
  playheadRef.current = playhead
  const [markers, setMarkers] = useState<Marker[]>([])
  const [labelMode, setLabelMode] = useState<'pitch' | 'frequency'>('pitch')
  const [inspectorVisible, setInspectorVisible] = useState(true)
  const [layersOpen, setLayersOpen] = useState(false)
  const [hoveredTrack, setHoveredTrack] = useState<HoveredTrack | null>(null)
  const [regionSelection, setRegionSelection] = useState<RegionSelection | null>(null)
  const [selectionPreview, setSelectionPreview] = useState<RegionSelection | null>(null)
  const [selectionHover, setSelectionHover] = useState<SelectionHandle | null>(null)
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null)
  const [transformDialog, setTransformDialog] = useState<TransformDialogId | null>(null)
  const [transformScope, setTransformScope] = useState<TransformScope>('material')
  const [frequencyMode, setFrequencyMode] = useState<'additive' | 'multiplicative' | 'exponential'>('additive')
  const [frequencyAmount, setFrequencyAmount] = useState('0')
  const [multiplicativePivotHz, setMultiplicativePivotHz] = useState('0')
  const [exponentialPivotHz, setExponentialPivotHz] = useState('0')
  const [selectedScale, setSelectedScale] = useState<Extract<RegionOperation, { kind: 'quantize_to_scale' }>['scale']>('major')
  const [rootNote, setRootNote] = useState('C')
  const [fundamentalHz, setFundamentalHz] = useState('440')
  const [stretchRatio, setStretchRatio] = useState('1')
  const [dialogError, setDialogError] = useState('')
  const [frozenView, setFrozenView] = useState<MaterialView | null>(null)
  const [frozenAt, setFrozenAt] = useState<number | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [auditionState, setAuditionState] = useState<AuditionState>('stopped')
  const player = useRef<AudioPlayer | null>(null)
  const auditionRequest = useRef<{ start: number; freeze: boolean } | null>(null)
  const noticeTimeout = useRef<number | undefined>()
  const selectionDrag = useRef<SelectionDrag | null>(null)
  const viewRequest = useRef(0)
  const deletingMaterial = useRef(false)
  const canvasRef = useRef<SVGSVGElement | null>(null)
  const pointerClientX = useRef<number | null>(null)

  const materials = overview?.materials ?? []
  const activeMaterial = materials.find((material) => material.id === activeId)
  const referenceMaterials = materials.filter(
    (material) => referenceIds.includes(material.id) && material.id !== activeMaterial?.id,
  )
  const displayedMaterial = useMemo(
    () => activeView ? exposedMaterial(activeView, visibleHarmonics) : undefined,
    [activeView, visibleHarmonics],
  )
  const activeTracks = useMemo(() => tracksFromView(displayedMaterial), [displayedMaterial])
  const extent = activeView ? materialViewport(activeView) : null
  const displayedViewport = viewport ?? extent ?? {
    timeStartSeconds: 0, timeEndSeconds: 1, frequencyMinHz: 20, frequencyMaxHz: 20_000,
  }
  const timeStart = displayedViewport.timeStartSeconds
  const timeEnd = displayedViewport.timeEndSeconds
  const timeDuration = timeEnd - timeStart
  const minFrequency = displayedViewport.frequencyMinHz
  const maxFrequency = displayedViewport.frequencyMaxHz
  const displayedSelection = selectionPreview ?? regionSelection
  const selectedGeometry = displayedSelection
    ? selectionGeometry(displayedSelection, timeStart, timeEnd, minFrequency, maxFrequency)
    : null
  const activeSelectionGeometry = regionSelection
    ? selectionGeometry(regionSelection, timeStart, timeEnd, minFrequency, maxFrequency)
    : null
  const selectionCursor = selectionDrag.current?.handle ?? selectionHover
  const selectionEditClass = selectionDrag.current?.handle === 'move'
    ? 'is-moving'
    : selectionDrag.current?.handle
      ? 'is-resizing'
      : ''
  const playheadFraction = timePosition(playhead, displayedViewport)

  function announce(message: string) {
    setNotice(message)
    window.clearTimeout(noticeTimeout.current)
    noticeTimeout.current = window.setTimeout(() => setNotice(''), 3500)
  }

  async function loadMaterial(materialId: string, session = overview, resetPlayhead = false): Promise<boolean> {
    player.current?.stop()
    auditionRequest.current = null
    setActiveId(materialId)
    setActiveView(undefined)
    setReferenceIds((current) => current.filter((id) => id !== materialId))
    setHoveredTrack(null)
    setRegionSelection(null)
    setSelectionPreview(null)
    setSelectionHover(null)
    setContextMenu(null)
    setFrozenView(null)
    setFrozenAt(null)
    selectionDrag.current = null
    pointerClientX.current = null
    const request = ++viewRequest.current
    const material = session?.materials.find((item) => item.id === materialId)
    if (!material) return false
    try {
      const view = await getMaterialView(materialId)
      if (request === viewRequest.current) {
        const newExtent = materialViewport(view)
        const previousExtent = activeView ? materialViewport(activeView) : null
        const previousPosition = previousExtent ? Math.max(0, Math.min(1, timePosition(playhead, previousExtent))) : 0
        const newPlayhead = resetPlayhead ? view.timeStartSeconds
          : activeId === materialId && activeView ? playhead : timeAtPosition(previousPosition, newExtent)
        setPlayhead(view.isStatic ? view.timeStartSeconds
          : Math.max(view.timeStartSeconds, Math.min(view.timeEndSeconds, newPlayhead)))
        setViewport((current) => activeId === materialId && !resetPlayhead && current
          ? { ...zoomTimeViewport(current, newExtent, 0.5, 1), frequencyMinHz: newExtent.frequencyMinHz, frequencyMaxHz: newExtent.frequencyMaxHz }
          : newExtent)
        setActiveView(view)
        setVisibleHarmonics(initialExposureCount(view))
        return true
      }
    } catch (error) {
      if (request === viewRequest.current) announce(`Could not load material: ${String(error)}`)
    }
    return false
  }

  async function chooseMaterial(materialId: string) {
    if (busy) return
    await loadMaterial(materialId)
  }

  async function handleDeleteMaterial() {
    if (!activeMaterial || busy || deletingMaterial.current) return
    deletingMaterial.current = true
    const material = activeMaterial
    const index = materials.findIndex((item) => item.id === material.id)
    try {
      setBusy(true)
      const session = await deleteMaterial(material.id)
      viewRequest.current += 1
      setOverview(session)
      setReferenceIds((current) => current.filter((id) => id !== material.id))
      setReferenceViews((current) => {
        const remaining = { ...current }
        delete remaining[material.id]
        return remaining
      })
      const next = session.materials[Math.min(index, session.materials.length - 1)]
      if (next) {
        if (!(await loadMaterial(next.id, session, true))) return
      } else {
        player.current?.stop()
        auditionRequest.current = null
        setActiveId(null)
        setActiveView(undefined)
        setViewport(null)
        setVisibleHarmonics(0)
        setPlayhead(0)
        setHoveredTrack(null)
        setRegionSelection(null)
        setSelectionPreview(null)
        setSelectionHover(null)
        setContextMenu(null)
        setFrozenView(null)
        setFrozenAt(null)
        selectionDrag.current = null
        pointerClientX.current = null
      }
      announce(`Deleted ${material.name}.`)
    } catch (error) {
      announce(`Could not delete material: ${String(error)}`)
    } finally {
      deletingMaterial.current = false
      setBusy(false)
    }
  }

  async function handleSaveSession(): Promise<boolean> {
    if (!desktopAppAvailable || !overview) return false

    try {
      const path = await saveDialog({
        defaultPath: `${overview.sessionName}.spivac`,
        filters: [{ name: 'SPIVAC Session', extensions: ['spivac'] }],
      })
      if (!path) return false
      setBusy(true)
      const session = await saveSessionAs(path)
      setOverview(session)
      announce(`Saved ${session.sessionName}.`)
      return true
    } catch (error) {
      announce(`Could not save session: ${String(error)}`)
      return false
    } finally {
      setBusy(false)
    }
  }

  async function confirmWorkspaceReplacement(): Promise<boolean> {
    if (!overview || overview.isSaved) return true
    const choice = await message(
      'This audio workspace has not been saved. Save it before opening another item?',
      {
        title: 'Unsaved workspace',
        kind: 'warning',
        buttons: { yes: 'Save', no: 'Discard', cancel: 'Cancel' },
      },
    )
    if (choice === 'Save') return handleSaveSession()
    return choice === 'Discard'
  }

  useEffect(() => {
    return () => {
      if (player.current) {
        void player.current.close().catch((error: unknown) => console.error('Could not close audio:', error))
        player.current = null
      }
    }
  }, [])

  useEffect(() => {
    if (auditionState === 'stopped') return
    let frame: number
    const update = () => {
      const position = player.current?.getPosition()
      if (position !== null && position !== undefined) {
        playheadRef.current = position
        setPlayhead(position)
      }
      frame = window.requestAnimationFrame(update)
    }
    frame = window.requestAnimationFrame(update)
    return () => window.cancelAnimationFrame(frame)
  }, [auditionState])

  useEffect(() => {
    if (!desktopAppAvailable || !overview || overview.isSaved) return
    let disposed = false
    let unlisten: (() => void) | undefined
    void getCurrentWindow()
      .onCloseRequested(async (event) => {
        event.preventDefault()
        try {
          if (await confirmWorkspaceReplacement()) {
            await getCurrentWindow().destroy()
          }
        } catch (error) {
          announce(`Could not close the workspace: ${String(error)}`)
        }
      })
      .then((listener) => {
        if (disposed) listener()
        else unlisten = listener
      })
      .catch((error: unknown) => {
        if (!disposed) announce(`Could not enable the unsaved-workspace reminder: ${String(error)}`)
      })
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [desktopAppAvailable, overview])

  async function handleOpenAudio() {
    if (!desktopAppAvailable) {
      announce('Opening audio files requires the SPIVAC desktop app. The browser preview cannot access local files.')
      return
    }

    try {
      if (!(await confirmWorkspaceReplacement())) return
      const path = await openDialog({
        multiple: false,
        filters: [{ name: 'WAV Audio', extensions: ['wav'] }],
      })
      if (!path || Array.isArray(path)) return
      player.current?.stop()
      setBusy(true)
      viewRequest.current += 1
      const session = await openAudio(path)
      setOverview(session)
      setReferenceIds([])
      setReferenceViews({})
      setPlayhead(0)
      if (session.materials[0]) {
        await loadMaterial(session.materials[0].id, session, true)
      } else {
        setActiveId(null)
        setActiveView(undefined)
      }
      announce(`Analyzed ${session.sessionName}. Save the workspace to keep it.`)
    } catch (error) {
      announce(`Could not open audio: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  async function handleOpenSession() {
    if (!desktopAppAvailable) {
      announce('Opening sessions requires the SPIVAC desktop app. The browser preview cannot access local files.')
      return
    }

    try {
      if (!(await confirmWorkspaceReplacement())) return
      const path = await openDialog({
        multiple: false,
        filters: [{ name: 'SPIVAC Session', extensions: ['spivac'] }],
      })
      if (!path || Array.isArray(path)) return
      player.current?.stop()
      setBusy(true)
      viewRequest.current += 1
      const session = await openSession(path)
      setOverview(session)
      setReferenceIds([])
      setReferenceViews({})
      setPlayhead(0)
      if (session.materials[0]) {
        await loadMaterial(session.materials[0].id, session, true)
      } else {
        setActiveId(null)
        setActiveView(undefined)
      }
      announce(`Opened ${session.sessionName}.`)
    } catch (error) {
      announce(`Could not open session: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  async function handleRefresh() {
    try {
      viewRequest.current += 1
      setBusy(true)
      const session = await reloadSession()
      setOverview(session)
      if (activeId && session.materials.some((material) => material.id === activeId)) {
        await loadMaterial(activeId, session)
      } else if (session.materials[0]) {
        await loadMaterial(session.materials[0].id, session)
      } else {
        setActiveId(null)
        setActiveView(undefined)
      }
      announce('Materials refreshed from the session.')
    } catch (error) {
      announce(`Could not refresh session: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  async function toggleReference(materialId: string) {
    if (busy) return
    if (referenceIds.includes(materialId)) {
      setReferenceIds((current) => current.filter((id) => id !== materialId))
      return
    }
    try {
      const view = await getMaterialView(materialId)
      setReferenceViews((current) => ({ ...current, [materialId]: view }))
      setReferenceIds((current) => [...current, materialId])
    } catch (error) {
      announce(`Could not load reference material: ${String(error)}`)
    }
  }

  function toggleLayer(key: LayerKey) {
    setLayers((current) => ({ ...current, [key]: !current[key] }))
  }

  function canvasPoint(event: ReactPointerEvent<SVGSVGElement>): CanvasPoint {
    const bounds = event.currentTarget.getBoundingClientRect()
    return {
      x: ((event.clientX - bounds.left) / bounds.width) * 1000,
      y: ((event.clientY - bounds.top) / bounds.height) * 560,
      clientX: event.clientX,
      clientY: event.clientY,
    }
  }

  function canvasFocus(clientX: number): number {
    const bounds = canvasRef.current?.getBoundingClientRect()
    if (!bounds || bounds.width <= 0) return 0.5
    const x = ((clientX - bounds.left) / bounds.width) * 1000
    return Math.max(0, Math.min(1, (x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)))
  }

  function zoomAt(focus: number, factor: number) {
    if (!extent || selectionDrag.current) return
    setViewport((current) => zoomTimeViewport(current ?? extent, extent, focus, factor))
  }

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || !activeView) return
    function onWheel(event: WheelEvent) {
      if (event.ctrlKey || event.metaKey || selectionDrag.current) return
      const delta = event.deltaY || event.deltaX
      if (!delta) return
      event.preventDefault()
      pointerClientX.current = event.clientX
      zoomAt(canvasFocus(event.clientX), wheelZoomFactor(delta, event.deltaMode))
    }
    canvas.addEventListener('wheel', onWheel, { passive: false })
    return () => canvas.removeEventListener('wheel', onWheel)
  }, [activeView, viewport])

  useEffect(() => {
    setHoveredTrack((previous) => {
      if (!previous) return null
      const position = Math.max(0, Math.min(1, (previous.x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)))
      const time = timeStart + position * timeDuration
      const point = previous.track.points.reduce((best, candidate) =>
        Math.abs(candidate.timeSeconds - time) < Math.abs(best.timeSeconds - time) ? candidate : best,
      )
      return { ...previous, y: frequencyToY(point.frequencyHz, minFrequency, maxFrequency), frequencyHz: point.frequencyHz }
    })
  }, [timeStart, timeEnd, minFrequency, maxFrequency])

  function beginCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    if (!activeView || event.button !== 0 || !event.isPrimary) return
    const point = canvasPoint(event)
    if (point.x < PLOT_LEFT || point.x > PLOT_RIGHT || point.y < PLOT_TOP || point.y > PLOT_BOTTOM) return
    const handle = activeSelectionGeometry
      ? selectionHandleAt(point, activeSelectionGeometry)
      : null
    selectionDrag.current = {
      pointerId: event.pointerId,
      start: point,
      moved: false,
      handle,
      originalSelection: handle ? regionSelection : null,
    }
    setSelectionHover(handle)
    setSelectionPreview(null)
    setHoveredTrack(null)
    event.currentTarget.setPointerCapture(event.pointerId)
    event.preventDefault()
  }

  function moveCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    if (!extent) return
    const drag = selectionDrag.current
    const point = canvasPoint(event)
    pointerClientX.current = event.clientX
    if (!drag || drag.pointerId !== event.pointerId) {
      setSelectionHover(
        activeSelectionGeometry ? selectionHandleAt(point, activeSelectionGeometry) : null,
      )
      return
    }
    if (drag.handle && drag.originalSelection) {
      if (Math.hypot(point.x - drag.start.x, point.y - drag.start.y) >= 1) {
        drag.moved = true
        setRegionSelection(
          selectionAfterDrag(
            drag.originalSelection,
            drag.handle,
            drag.start,
            point,
            timeStart,
            timeEnd,
            minFrequency,
            maxFrequency,
            extent,
          ),
        )
      }
      return
    }
    if (Math.hypot(point.clientX - drag.start.clientX, point.clientY - drag.start.clientY) >= 5) {
      drag.moved = true
      setSelectionPreview(
        selectionFromPoints(drag.start, point, timeStart, timeEnd, minFrequency, maxFrequency),
      )
    }
  }

  function finishCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    if (!extent) return
    const drag = selectionDrag.current
    if (!drag || drag.pointerId !== event.pointerId) return
    const point = canvasPoint(event)
    selectionDrag.current = null
    setSelectionPreview(null)
    if (drag.handle && drag.originalSelection) {
      if (drag.moved) {
        setRegionSelection(
          selectionAfterDrag(
            drag.originalSelection,
            drag.handle,
            drag.start,
            point,
            timeStart,
            timeEnd,
            minFrequency,
            maxFrequency,
            extent,
          ),
        )
      }
      setSelectionHover(drag.handle)
      setContextMenu(null)
      return
    }
    if (drag.moved) {
      setRegionSelection(
        selectionFromPoints(drag.start, point, timeStart, timeEnd, minFrequency, maxFrequency),
      )
      setSelectionHover(null)
      setContextMenu(null)
      announce('Region selected. Press X to extract.')
    } else {
      seekToPosition(Math.max(0, Math.min(1, (point.x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT))))
    }
  }

  function cancelCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    const drag = selectionDrag.current
    if (drag?.pointerId !== event.pointerId) return
    selectionDrag.current = null
    setSelectionPreview(null)
    if (drag.originalSelection) setRegionSelection(drag.originalSelection)
    setSelectionHover(null)
  }

  function updateHoveredTrack(event: ReactPointerEvent<SVGElement>, track: Track) {
    const bounds = event.currentTarget.ownerSVGElement?.getBoundingClientRect()
    if (!bounds) return
    const x = ((event.clientX - bounds.left) / bounds.width) * 1000
    const position = Math.max(0, Math.min(1, (x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)))
    const time = timeStart + position * timeDuration
    const point = track.points.reduce((best, candidate) =>
      Math.abs(candidate.timeSeconds - time) < Math.abs(best.timeSeconds - time) ? candidate : best,
    )
    setHoveredTrack({
      track,
      x,
      y: frequencyToY(point.frequencyHz, minFrequency, maxFrequency),
      frequencyHz: point.frequencyHz,
    })
  }

  function seekToPosition(position: number) {
    if (!activeView) return
    const time = timeAtPosition(position, displayedViewport)
    seekToTime(activeView.isStatic ? activeView.timeStartSeconds
      : Math.max(activeView.timeStartSeconds, Math.min(activeView.timeEndSeconds, time)))
  }

  function seekToTime(time: number) {
    if (!activeView) return
    const freeze = auditionRequest.current?.freeze === true
    const playing = player.current && player.current.getState() !== 'stopped'
    if (freeze || (playing && !activeView.isStatic && time < activeView.timeEndSeconds)) {
      if (freeze || player.current?.getPosition() == null) {
        playheadRef.current = time
        setPlayhead(time)
      }
      void startAudition(freeze, false, visibleHarmonics, time)
      return
    }
    if (playing && !activeView.isStatic && time >= activeView.timeEndSeconds) {
      player.current?.stop()
      auditionRequest.current = null
    }
    playheadRef.current = time
    setPlayhead(time)
  }

  async function extractActiveSelection() {
    if (!activeMaterial || !regionSelection || busy) return
    try {
      setBusy(true)
      const result = await extractRegion(activeMaterial.id, regionSelection)
      setOverview(result.overview)
      setRegionSelection(null)
      const loaded = await loadMaterial(result.materialId, result.overview)
      if (!loaded) return
      const extracted = result.overview.materials.find((material) => material.id === result.materialId)
      announce(`Extracted ${extracted?.name ?? 'region'}.`)
    } catch (error) {
      announce(`Region extraction failed: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  async function extractCurrentFrame() {
    if (!activeMaterial || !activeView || busy) return
    try {
      setBusy(true)
      const result = await extractFrame(activeMaterial.id, timeAtPlayhead)
      setOverview(result.overview)
      if (await loadMaterial(result.materialId, result.overview)) {
        announce(`Extracted ${result.overview.materials.find((material) => material.id === result.materialId)?.name ?? 'frame'}.`)
      }
    } catch (error) {
      announce(`Frame extraction failed: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  function showContextMenu(event: ReactMouseEvent<HTMLDivElement>) {
    event.preventDefault()
    const withRegion = Boolean(regionSelection)
    const menuHeight = withRegion ? 245 : 265
    setContextMenu({
      x: Math.max(8, Math.min(event.clientX, window.innerWidth - 232)),
      y: Math.max(8, Math.min(event.clientY, window.innerHeight - menuHeight - 8)),
      withRegion,
    })
  }

  function openTransformDialog(id: TransformDialogId, scope: TransformScope) {
    setDialogError('')
    setTransformScope(scope)
    setTransformDialog(id)
    setContextMenu(null)
  }

  async function startAudition(freeze: boolean, fromBeginning = false, count = visibleHarmonics, startOverride?: number, preservePosition = false) {
    if (!activeMaterial || !activeView || busy) {
      announce('Select a loaded material before auditioning.')
      return
    }
    if (!desktopAppAvailable) {
      announce('Audio audition requires the SPIVAC desktop app.')
      return
    }
    if (!activeView.isStatic && activeView.exposureMax === 0) {
      announce('This material has no tracked trajectories to audition.')
      return
    }
    const start = startOverride ?? (fromBeginning || activeView.isStatic ? activeView.timeStartSeconds : playheadRef.current)
    const request = { start, freeze }
    auditionRequest.current = request
    setFrozenView(null)
    setFrozenAt(null)
    try {
      const audioPlayer = player.current ?? new AudioPlayer(
        setAuditionState,
        () => new AudioContext(),
        (message) => announce(`Could not audition material: ${message}`),
        (position) => {
          playheadRef.current = position
          setPlayhead(position)
        },
      )
      player.current = audioPlayer
      const result = await audioPlayer.play(
        () => renderMaterial(activeMaterial.id, start, freeze, count),
        {
          preservePosition,
          timeline: {
            startSeconds: start,
            endSeconds: activeView.timeEndSeconds,
            advances: !freeze && !activeView.isStatic && activeView.frames.length > 1 &&
              activeView.timeEndSeconds > activeView.timeStartSeconds,
          },
        },
      )
      if (result?.frozenView) {
        setFrozenView(result.frozenView)
        setFrozenAt(start)
      }
    } catch (error) {
      if (auditionRequest.current === request) auditionRequest.current = null
      announce(`Could not audition material: ${String(error)}`)
    }
  }

  function changeExposure(change: number) {
    if (!activeView) return
    const count = exposureCount(visibleHarmonics, change, activeView.exposureMax)
    if (count === visibleHarmonics) return
    setVisibleHarmonics(count)
    setHoveredTrack(null)
    setFrozenView(null)
    setFrozenAt(null)
    const request = auditionRequest.current
    if (request && player.current && (request.freeze || player.current.getState() !== 'stopped')) {
      void startAudition(request.freeze, false, count, request.start, !request.freeze)
    }
  }

  function runOperation(id: OperationId, scope: TransformScope = regionSelection ? 'region' : 'material') {
    const operation = operationDescriptors[id]
    setContextMenu(null)
    if (!operation.available) {
      announce(operation.unavailableReason ?? 'Operation not yet implemented.')
      return
    }
    if (operation.requiresSelection && !regionSelection) {
      announce('Select a region before using this operation.')
      return
    }
    switch (operation.handler) {
      case 'extract_region':
        void extractActiveSelection()
        break
      case 'open_frequency_dialog':
        openTransformDialog('frequency_transform', scope)
        break
      case 'open_quantize_dialog':
        openTransformDialog('quantize_to_scale', scope)
        break
      case 'open_harmonic_stretch_dialog':
        openTransformDialog('harmonic_stretch', scope)
        break
      case 'mark_frame':
        setMarkers((current) => [
          ...current,
          { id: Date.now(), label: String.fromCharCode(65 + (current.length % 26)), timeSeconds: timeAtPlayhead },
        ])
        announce('Marker added to the timeline.')
        break
      case 'freeze':
        void startAudition(true)
        break
      case 'show_properties':
        setInspectorVisible(true)
        break
      case 'clear_selection':
        setRegionSelection(null)
        setSelectionPreview(null)
        setSelectionHover(null)
        announce('Region selection cleared.')
        break
      case 'extract_frame':
        void extractCurrentFrame()
        break
    }
  }

  async function applyTransform() {
    if (!activeMaterial || !activeView || !transformDialog || busy) return
    if (transformScope === 'region' && !regionSelection) {
      setDialogError('Select a region before applying this operation.')
      return
    }
    let operation: RegionOperation
    if (transformDialog === 'frequency_transform') {
      const amount = Number(frequencyAmount)
      if (!frequencyAmount.trim() || !Number.isFinite(amount) || (frequencyMode !== 'additive' && amount <= 0)) {
        setDialogError(frequencyMode === 'additive' ? 'Enter a finite frequency amount.' : 'Enter a value greater than zero.')
        return
      }
      const pivotText = frequencyMode === 'multiplicative' ? multiplicativePivotHz : exponentialPivotHz
      const pivot = Number(pivotText)
      if (frequencyMode !== 'additive' && (!pivotText.trim() || !Number.isFinite(pivot) || pivot < 0)) {
        setDialogError('Pivot must be zero or greater.')
        return
      }
      operation = { kind: 'frequency_transform', mode: frequencyMode, amount, ...(frequencyMode === 'additive' ? {} : { pivotHz: pivot }) }
    } else if (transformDialog === 'quantize_to_scale') {
      const noteIndex = noteNames.indexOf(rootNote)
      if (noteIndex < 0) {
        setDialogError('Select a valid root note.')
        return
      }
      operation = {
        kind: 'quantize_to_scale',
        scale: selectedScale,
        rootFrequencyHz: 440 * 2 ** ((60 + noteIndex - 69) / 12),
      }
    } else {
      const fundamental = Number(fundamentalHz)
      const ratio = Number(stretchRatio)
      if (!Number.isFinite(fundamental) || fundamental <= 0 || !Number.isFinite(ratio) || ratio <= 0) {
        setDialogError('Fundamental and stretch ratio must be greater than zero.')
        return
      }
      operation = { kind: 'harmonic_stretch', fundamentalHz: fundamental, stretchRatio: ratio }
    }
    try {
      setBusy(true)
      const result = await applyRegionOperation(activeMaterial.id, transformScope === 'region' ? regionSelection : null, operation)
      setOverview(result.overview)
      setRegionSelection(null)
      setTransformDialog(null)
      const loaded = await loadMaterial(result.materialId, result.overview)
      if (!loaded) return
      const material = result.overview.materials.find((item) => item.id === result.materialId)
      announce(`Created ${material?.name ?? operationDescriptors[transformDialog].label}.`)
    } catch (error) {
      setDialogError(`Operation failed: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (transformDialog) {
        setTransformDialog(null)
        setDialogError('')
        return
      }
      if (contextMenu) {
        setContextMenu(null)
        return
      }
      if (regionSelection || selectionDrag.current) {
        selectionDrag.current = null
        setSelectionPreview(null)
        setRegionSelection(null)
        setSelectionHover(null)
        announce('Region selection cleared.')
      }
      return
    }
    const target = event.target as HTMLElement | null
    if (
      target?.isContentEditable ||
      target?.tagName === 'INPUT' ||
      target?.tagName === 'TEXTAREA' ||
      target?.tagName === 'SELECT'
    ) return
    if ((event.key === 'Delete' || event.key === 'Backspace') &&
        !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey &&
        !transformDialog) {
      event.preventDefault()
      if (!event.repeat) void handleDeleteMaterial()
      return
    }
    if (event.key === 'Tab') {
      event.preventDefault()
      setLabelMode((current) => (current === 'pitch' ? 'frequency' : 'pitch'))
      return
    }
    if (event.key.toLowerCase() === 'i' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      setInspectorVisible((visible) => !visible)
      return
    }
    if (event.key.toLowerCase() === 'w' && !event.repeat && !event.shiftKey &&
        !event.metaKey && !event.ctrlKey && !event.altKey && !transformDialog) {
      if (activeView?.frames.length) {
        event.preventDefault()
        seekToTime(activeView.frames[0].timeSeconds)
      }
      return
    }
    const exposureChange = exposureShortcut(event)
    if (exposureChange && activeView && !transformDialog) {
      event.preventDefault()
      changeExposure(exposureChange)
      return
    }
    const zoomFactor = keyboardZoomFactor(event)
    if (zoomFactor !== null) {
      if (!activeView) return
      event.preventDefault()
      const focus = pointerClientX.current === null ? 0.5 : canvasFocus(pointerClientX.current)
      zoomAt(focus, zoomFactor)
      return
    }
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault()
      if (!activeView || !extent) return
      const direction = event.key === 'ArrowLeft' ? -1 : 1
      const freezeActive = auditionRequest.current?.freeze === true
      if (event.shiftKey) {
        const ordered = [...markers].sort((a, b) => a.timeSeconds - b.timeSeconds)
        const epsilon = (extent.timeEndSeconds - extent.timeStartSeconds) * 0.001
        const marker = direction < 0
          ? [...ordered].reverse().find((item) => item.timeSeconds < playheadRef.current - epsilon)
          : ordered.find((item) => item.timeSeconds > playheadRef.current + epsilon)
        if (marker) seekToTime(Math.max(activeView.timeStartSeconds, Math.min(activeView.timeEndSeconds, marker.timeSeconds)))
        return
      }
      if (freezeActive) {
        const time = adjacentFrameTime(activeView.frames, playheadRef.current, direction)
        if (time !== null) seekToTime(time)
        return
      }
      const step = (extent.timeEndSeconds - extent.timeStartSeconds) * 0.0125
      seekToTime(Math.max(activeView.timeStartSeconds, Math.min(activeView.timeEndSeconds, playheadRef.current + direction * step)))
      return
    }
    const audition = auditionShortcut(event, player.current?.getState() ?? 'stopped')
    if (audition) {
      event.preventDefault()
      if (audition === 'stop') {
        player.current?.stop()
        auditionRequest.current = null
        setFrozenView(null)
        setFrozenAt(null)
      } else {
        void startAudition(audition === 'freeze', audition === 'restart')
      }
      return
    }
    if (event.key.toLowerCase() === 'm' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      setMarkers((current) => [
        ...current,
        { id: Date.now(), label: String.fromCharCode(65 + (current.length % 26)), timeSeconds: timeAtPlayhead },
      ])
      announce('Marker added to the timeline.')
      return
    }
    if (event.key.toLowerCase() === 'x' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.preventDefault()
      runOperation(regionSelection ? 'extract_region' : 'extract_frame')
    }
  }

  useEffect(() => {
    window.addEventListener('keydown', handleKeyDown)
    return () => {
      window.removeEventListener('keydown', handleKeyDown)
      window.clearTimeout(noticeTimeout.current)
    }
  })

  const hoverPitch = hoveredTrack ? pitchName(hoveredTrack.frequencyHz) : null
  const hoverLabelText =
    labelMode === 'pitch' && hoverPitch
      ? `${hoverPitch.name}${Math.abs(hoverPitch.cents) <= 3 ? '' : ` ${hoverPitch.cents > 0 ? '+' : ''}${hoverPitch.cents} cents`}`
      : hoveredTrack
        ? `${hoveredTrack.frequencyHz.toFixed(1)} Hz`
        : ''
  const hoverLabelWidth = labelMode === 'pitch' ? 126 : 100
  const hoverLabelX = hoveredTrack
    ? Math.max(PLOT_LEFT + 8, Math.min(hoveredTrack.x + 14, PLOT_RIGHT - hoverLabelWidth))
    : 0
  const hoverLabelY = hoveredTrack
    ? Math.max(PLOT_TOP + 18, Math.min(hoveredTrack.y - 16, PLOT_BOTTOM - 8))
    : 0
  const referenceById = new Map(referenceMaterials.map((material, index) => [
    material.id,
    referenceColors[index % referenceColors.length],
  ]))
  const timeAtPlayhead = activeView?.isStatic ? activeView.timeStartSeconds : playhead

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand-lockup" aria-label="SPIVAC workspace">
          <div className="brand-mark" aria-hidden="true">
            <svg viewBox="0 0 32 32">
              <path d="M5 22.5 13.4 8l4.3 7.4L21.9 8 27 16.8l-3.1 5.7H5Z" />
              <path d="M8.2 19h15.1" />
            </svg>
          </div>
          <div className="brand-name">SPIVAC<span>STUDIO</span></div>
          <span className="topbar-divider" />
          <span className="project-name">{overview?.sessionName ?? 'No workspace open'}</span>
          <span className="preview-pill">
            {overview
              ? overview.isSaved ? 'SAVED' : 'UNSAVED'
              : desktopAppAvailable ? 'READY' : 'BROWSER PREVIEW'}
          </span>
        </div>
        <div className="topbar-actions">
          <button
            className="toolbar-button primary-action"
            onClick={() => void handleOpenAudio()}
            disabled={busy || !desktopAppAvailable}
            title={desktopAppAvailable ? 'Choose a WAV audio file to start a workspace' : 'Open audio in the SPIVAC desktop app'}
          >
            Open Audio
          </button>
          <button
            className="toolbar-button"
            onClick={() => void handleOpenSession()}
            disabled={busy || !desktopAppAvailable}
            title={desktopAppAvailable ? 'Open an existing saved SPIVAC workspace' : 'Open workspaces in the SPIVAC desktop app'}
          >
            Open Workspace
          </button>
          {overview && !overview.isSaved && (
            <button className="toolbar-button" onClick={() => void handleSaveSession()} disabled={busy}>
              Save Workspace
            </button>
          )}
          {overview && (
            <button className="toolbar-button" onClick={() => void handleRefresh()} disabled={busy}>
              Refresh
            </button>
          )}
          <button
            className={`toolbar-button ${layersOpen ? 'is-active' : ''}`}
            onClick={() => setLayersOpen((open) => !open)}
            aria-expanded={layersOpen}
            aria-controls="layer-menu"
          >
            <span className="layers-icon" aria-hidden="true"><i /><i /><i /></span>
            Layers
          </button>
          <span className="topbar-divider" />
          <button
            className={`icon-button inspector-toggle ${inspectorVisible ? 'is-active' : ''}`}
            onClick={() => setInspectorVisible((visible) => !visible)}
            aria-label={`${inspectorVisible ? 'Hide' : 'Show'} inspector (I)`}
            title={`${inspectorVisible ? 'Hide' : 'Show'} Inspector · I`}
          >
            <span aria-hidden="true">◫</span>
          </button>
          {layersOpen && (
            <div className="layer-menu" id="layer-menu">
              <div className="layer-menu-heading">
                <div><span className="eyebrow">DISPLAY</span><h2>Layers</h2></div>
                <button className="close-button" onClick={() => setLayersOpen(false)} aria-label="Close layers">×</button>
              </div>
              {layerGroups.map((group) => (
                <section className="layer-group" key={group.label}>
                  <h3>{group.label}</h3>
                  {group.layers.map((layer) => (
                    <button
                      className="layer-toggle"
                      role="switch"
                      aria-checked={layers[layer.key]}
                      key={layer.key}
                      onClick={() => toggleLayer(layer.key)}
                    >
                      <span>{layer.label}</span><span className="switch-track"><span /></span>
                    </button>
                  ))}
                </section>
              ))}
              <p className="layer-note">Some analysis and diagnostic overlays are not yet available.</p>
            </div>
          )}
        </div>
      </header>

      <div className="workbench" onClick={() => layersOpen && setLayersOpen(false)}>
        <aside className="material-browser">
          <div className="panel-heading browser-heading">
            <h1>Materials</h1>
          </div>
          <div className="browser-scroll">
            <div className="material-list">
              {materials.map((material) => {
                const isActive = material.id === activeMaterial?.id
                const isReference = referenceIds.includes(material.id) && !isActive
                return (
                  <div
                    className={`material-row ${isActive ? 'is-selected' : ''} ${isReference ? 'is-reference' : ''}`}
                    key={material.id}
                  >
                    <button
                      className="material-select"
                      onClick={() => void chooseMaterial(material.id)}
                      aria-current={isActive ? 'true' : undefined}
                      aria-label={`${materialTypeLabel(material.category)}: ${material.name}${isActive ? ', active material' : ''}`}
                      title={`Set ${material.name} as active material`}
                    >
                      <span className={`material-symbol material-${material.category}`} aria-hidden="true">
                        {materialGlyph(material.category)}
                      </span>
                      <span className="material-text">
                        <span className="material-name">{material.name}</span>
                      </span>
                      {isActive && <span className="active-indicator" aria-label="Active material" />}
                    </button>
                    {!isActive && (
                      <button
                        className={`reference-button ${isReference ? 'is-on' : ''}`}
                        onClick={() => void toggleReference(material.id)}
                        aria-label={`${isReference ? 'Remove' : 'Add'} ${material.name} ${isReference ? 'reference overlay' : 'as reference overlay'}`}
                        aria-pressed={isReference}
                        title={isReference ? 'Hide reference overlay' : 'Show as reference overlay'}
                      >
                        <span aria-hidden="true">{isReference ? '◉' : '○'}</span>
                      </button>
                    )}
                  </div>
                )
              })}
              {!materials.length && (
                <div className="material-empty">
                  <p>No materials loaded.</p>
                  <span>
                    {desktopAppAvailable
                      ? 'Open an audio file to begin composing with spectral materials.'
                      : 'Open Audio in the SPIVAC desktop app to begin composing with spectral materials.'}
                  </span>
                </div>
              )}
            </div>
          </div>
          <div className="browser-footer">
            <span className="preview-dot" />
            <span>
              {overview
                ? overview.path
                : desktopAppAvailable
                  ? 'Open audio or a saved workspace to begin'
                  : 'Local files require the desktop app'}
            </span>
          </div>
        </aside>

        <main className="studio">
          <section className="canvas-section" aria-label="Spectral workspace">
            <div className="canvas-toolbar">
              <div className="canvas-title">
                <span className="canvas-live-dot" />
                <span className="canvas-material-name">{activeMaterial?.name ?? 'Spectral Canvas'}</span>
              </div>
              <div className="canvas-tools">
                <span className="canvas-time">{activeView ? `${timeAtPlayhead.toFixed(2)} ` : '-- '}<span>s</span></span>
                <span className="tool-divider" />
                <button
                  className="label-mode-button"
                  onClick={() => setLabelMode((current) => (current === 'pitch' ? 'frequency' : 'pitch'))}
                  title="Toggle label mode · Tab"
                  aria-label={`Switch to ${labelMode === 'pitch' ? 'frequency' : 'pitch'} labels`}
                >
                  <span className="label-mode-symbol" aria-hidden="true">{labelMode === 'pitch' ? '♮' : 'Hz'}</span>
                  {labelMode === 'pitch' ? 'Pitch labels' : 'Frequency labels'}<kbd>Tab</kbd>
                </button>
              </div>
            </div>
            <div className="canvas-plot" onContextMenu={showContextMenu}>
              {activeView ? (
                <svg
                  ref={canvasRef}
                  className={`spectral-svg${selectionCursor ? ` selection-cursor-${selectionCursor}` : ''}`}
                  viewBox="0 0 1000 560"
                  preserveAspectRatio="none"
                  role="img"
                  aria-label={`Spectral canvas for ${activeMaterial?.name}; time on the horizontal axis and frequency on the vertical axis`}
                  onPointerDown={beginCanvasPointer}
                  onPointerMove={moveCanvasPointer}
                  onPointerEnter={(event) => { pointerClientX.current = event.clientX }}
                  onPointerUp={finishCanvasPointer}
                  onPointerCancel={cancelCanvasPointer}
                  onPointerLeave={() => {
                    pointerClientX.current = null
                    setSelectionHover(null)
                  }}
                >
                  <defs>
                    <linearGradient id="active-track-glow" x1="0" x2="0" y1="0" y2="1">
                      <stop offset="0%" stopColor="#78d8ed" stopOpacity="0.11" />
                      <stop offset="100%" stopColor="#78d8ed" stopOpacity="0" />
                    </linearGradient>
                    <clipPath id="plot-clip"><rect x={PLOT_LEFT} y={PLOT_TOP} width={PLOT_RIGHT - PLOT_LEFT} height={PLOT_BOTTOM - PLOT_TOP} /></clipPath>
                  </defs>
                  <rect x={PLOT_LEFT} y={PLOT_TOP} width={PLOT_RIGHT - PLOT_LEFT} height={PLOT_BOTTOM - PLOT_TOP} fill="url(#active-track-glow)" />
                  {Array.from({ length: 6 }, (_, index) => {
                    const frequency = minFrequency * (maxFrequency / minFrequency) ** (index / 5)
                    const y = frequencyToY(frequency, minFrequency, maxFrequency)
                    return (
                      <g key={frequency}>
                        <line className="frequency-grid-line" x1={PLOT_LEFT} x2={PLOT_RIGHT} y1={y} y2={y} />
                        <text className="frequency-axis-label" x={PLOT_LEFT - 12} y={y + 4} textAnchor="end">
                          {frequency >= 1000 ? `${(frequency / 1000).toFixed(1)}k` : Math.round(frequency)}
                        </text>
                      </g>
                    )
                  })}
                  {layers.pitchGrid && pitchGridFrequencies
                    .filter((frequency) => frequency >= minFrequency && frequency <= maxFrequency)
                    .map((frequency) => (
                      <line className="pitch-grid-line" key={frequency} x1={PLOT_LEFT} x2={PLOT_RIGHT}
                        y1={frequencyToY(frequency, minFrequency, maxFrequency)}
                        y2={frequencyToY(frequency, minFrequency, maxFrequency)} />
                    ))}
                  {[0, 0.25, 0.5, 0.75, 1].map((position) => {
                    const x = PLOT_LEFT + position * (PLOT_RIGHT - PLOT_LEFT)
                    const time = timeStart + position * timeDuration
                    return (
                      <g key={position}>
                        <line className="time-grid-line" x1={x} x2={x} y1={PLOT_TOP} y2={PLOT_BOTTOM} />
                        <text className="time-axis-label" x={x} y={PLOT_BOTTOM + 24} textAnchor="middle">{formatAxisTime(time, timeDuration)}s</text>
                      </g>
                    )
                  })}
                  <text className="axis-title" transform="translate(22 286) rotate(-90)" textAnchor="middle">FREQUENCY</text>
                  <text className="axis-title" x={(PLOT_LEFT + PLOT_RIGHT) / 2} y="553" textAnchor="middle">TIME</text>
                  <g clipPath="url(#plot-clip)">
                    {layers.referenceMaterials && referenceMaterials.map((material) => {
                      const view = referenceViews[material.id]
                      if (!view) return null
                      return (
                        <g key={material.id} className="reference-tracks">
                          {tracksFromView(view).map((track) => (
                            track.points.length === 1 ? (
                              <circle key={track.id} cx={PLOT_LEFT + ((track.points[0].timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                                cy={frequencyToY(track.points[0].frequencyHz, minFrequency, maxFrequency)}
                                r="3" fill={referenceById.get(material.id)} fillOpacity="0.25" />
                            ) : <path key={track.id} d={trackPath(track, minFrequency, maxFrequency, timeStart, timeEnd)}
                              fill="none" stroke={referenceById.get(material.id)} strokeWidth="1.5" strokeOpacity="0.25"
                              strokeLinecap="round" vectorEffect="non-scaling-stroke" />
                          ))}
                        </g>
                      )
                    })}
                    {activeTracks.map((track, trackIndex) => {
                      const d = trackPath(track, minFrequency, maxFrequency, timeStart, timeEnd)
                      const first = track.points[0]
                      const last = track.points[track.points.length - 1]
                      const colors = track.points.map((point) => exposureColor(point.exposureRank, point.frameExposureCount))
                      const gradient = last.timeSeconds > first.timeSeconds && colors.some((color) => color !== colors[0])
                      const gradientId = `active-track-rank-${trackIndex}`
                      const stroke = gradient ? `url(#${gradientId})` : colors[0]
                      return (
                        <g key={track.id}>
                          {gradient && (
                            <defs>
                              <linearGradient id={gradientId} gradientUnits="userSpaceOnUse"
                                x1={PLOT_LEFT + ((first.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                                x2={PLOT_LEFT + ((last.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                                y1="0" y2="0">
                                {exposureGradientStops(track.points).map((stop, index) => (
                                  <stop key={index} offset={(stop.timeSeconds - first.timeSeconds) / (last.timeSeconds - first.timeSeconds)}
                                    stopColor={stop.color} />
                                ))}
                              </linearGradient>
                            </defs>
                          )}
                          {track.points.length === 1 && (
                            <circle cx={PLOT_LEFT + ((first.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                              cy={frequencyToY(first.frequencyHz, minFrequency, maxFrequency)}
                              r="4" fill={hoveredTrack?.track.id === track.id ? '#f5fbfc' : colors[0]}
                              onPointerMove={(event) => updateHoveredTrack(event, track)} onPointerLeave={() => setHoveredTrack(null)} />
                          )}
                          <path d={d} fill="none" stroke={hoveredTrack?.track.id === track.id ? '#f5fbfc' : stroke}
                            strokeWidth={hoveredTrack?.track.id === track.id ? '2.7' : '1.8'} strokeOpacity="0.94"
                            strokeLinecap="round" vectorEffect="non-scaling-stroke" />
                          <path d={d} fill="none" stroke="transparent" strokeWidth="16" pointerEvents="stroke"
                            onPointerMove={(event) => updateHoveredTrack(event, track)} onPointerLeave={() => setHoveredTrack(null)} />
                          {layers.observationPoints && track.points.map((point, index) => (
                            <circle className="observation-point" key={`${track.id}-${index}`}
                              cx={PLOT_LEFT + ((point.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                              cy={frequencyToY(point.frequencyHz, minFrequency, maxFrequency)} r="2.2"
                              style={{ fill: colors[index] }} />
                          ))}
                          {layers.trackIds && first && (
                            <text className="track-id-label"
                              x={PLOT_LEFT + ((first.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT) + 8}
                              y={frequencyToY(first.frequencyHz, minFrequency, maxFrequency) - 8}>
                              T{activeTracks.indexOf(track) + 1}
                            </text>
                          )}
                        </g>
                      )
                    })}
                    {layers.frozenMaterials && frozenView && frozenAt !== null && frozenView.frames.flatMap((frame) =>
                      frame.observations.map((observation, index) => (
                        <circle key={`frozen-${frame.timeSeconds}-${index}`} className="frozen-observation"
                          cx={PLOT_LEFT + ((frozenAt - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                          cy={frequencyToY(observation.frequencyHz, minFrequency, maxFrequency)} r="4"
                          style={observation.exposureRank === null ? undefined : { fill: exposureColor(observation.exposureRank, frame.observations.length) }} />
                      )))}
                    {selectedGeometry && (
                      <g
                        className={[
                          'region-selection-group',
                          selectionHover && 'is-hovered',
                          selectionEditClass,
                        ].filter(Boolean).join(' ')}
                        pointerEvents="none"
                      >
                        <rect className="region-selection" x={selectedGeometry.x} y={selectedGeometry.y}
                          width={selectedGeometry.width} height={selectedGeometry.height} />
                        {regionSelection && !selectionPreview && selectionHandlePoints(selectedGeometry).map(({ handle, x, y }) => (
                          <circle key={handle}
                            className={`region-selection-handle${selectionHover === handle ? ' is-hovered' : ''}`}
                            cx={x} cy={y} r="4" />
                        ))}
                      </g>
                    )}
                    <line className="canvas-playhead" pointerEvents="none"
                      x1={PLOT_LEFT + playheadFraction * (PLOT_RIGHT - PLOT_LEFT)}
                      x2={PLOT_LEFT + playheadFraction * (PLOT_RIGHT - PLOT_LEFT)} y1={PLOT_TOP} y2={PLOT_BOTTOM} />
                  </g>
                  {hoveredTrack && layers.pitchLabels && (
                    <g className="hover-label" pointerEvents="none">
                      <rect x={hoverLabelX} y={hoverLabelY - (labelMode === 'pitch' && hoverPitch && Math.abs(hoverPitch.cents) > 3 ? 17 : 0)}
                        width={hoverLabelWidth} height={labelMode === 'pitch' && hoverPitch && Math.abs(hoverPitch.cents) > 3 ? 40 : 25} rx="5" />
                      {labelMode === 'pitch' && hoverPitch && Math.abs(hoverPitch.cents) > 3 ? (
                        <>
                          <text className="hover-label-note" x={hoverLabelX + 10} y={hoverLabelY - 1}>{hoverPitch.name}</text>
                          <text className="hover-label-cents" x={hoverLabelX + 10} y={hoverLabelY + 13}>{hoverPitch.cents > 0 ? '+' : ''}{hoverPitch.cents} cents</text>
                        </>
                      ) : (
                        <text className={labelMode === 'pitch' ? 'hover-label-note' : 'hover-label-frequency'}
                          x={hoverLabelX + 10} y={hoverLabelY + 16}>{hoverLabelText}</text>
                      )}
                    </g>
                  )}
                </svg>
              ) : (
                <div className="canvas-empty">
                  <span className="eyebrow">SPECTRAL CANVAS</span>
                  <p>
                    {overview
                      ? 'Select an analysis or material to view its evaluated spectrum.'
                      : desktopAppAvailable
                        ? 'Open an audio file to begin, or open an existing session.'
                        : 'The browser preview cannot open local files. Use the SPIVAC desktop app.'}
                  </p>
                </div>
              )}
            </div>
            <div className="canvas-caption">
              <span className="caption-mark" />
              <span>{activeView ? `${activeView.observationCount} observations · ${activeView.trackCount} tracks` : 'Canvas displays evaluated session data'}</span>
              <span className="caption-separator" /><span>{referenceMaterials.length} references</span>
            </div>
          </section>

          <Timeline
            markers={markers}
            playhead={playhead}
            selection={displayedSelection}
            viewport={displayedViewport}
            extent={extent}
            onSeek={seekToPosition}
          />
        </main>

        {inspectorVisible && (
          <aside className="inspector-panel">
            <div className="panel-heading inspector-heading">
              <div><span className="eyebrow">DETAILS</span><h2>Inspector</h2></div>
              <button className="small-icon-button" aria-label="Hide inspector" title="Hide Inspector · I"
                onClick={() => setInspectorVisible(false)}>×</button>
            </div>
            <div className="inspector-content">
              {activeMaterial ? (
                <>
                  <div className={`inspector-material-icon material-${activeMaterial.category}`}>
                    {materialGlyph(activeMaterial.category)}
                  </div>
                  <span className="eyebrow">SELECTED MATERIAL</span>
                  <h3>{activeMaterial.name}</h3>
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">HARMONIC EXPOSURE</span>
                    <div className="exposure-controls">
                      <span aria-live="polite" title="Maximum simultaneous eligible partials in any frame">Visible: {activeView ? visibleHarmonics : 0} / {activeView?.exposureMax ?? 0}</span>
                      <div>
                        <button type="button" className="small-icon-button" aria-label="Hide one harmonic"
                          disabled={!activeView || visibleHarmonics <= 1} onClick={() => changeExposure(-1)}>−</button>
                        <button type="button" className="small-icon-button" aria-label="Show one harmonic"
                          disabled={!activeView || visibleHarmonics >= activeView.exposureMax} onClick={() => changeExposure(1)}>+</button>
                      </div>
                      {activeView && !activeView.isStatic && activeView.exposureMax === 0 && (
                        <p className="empty-note">No tracked trajectories available.</p>
                      )}
                    </div>
                  </div>
                  {regionSelection && (
                    <>
                      <div className="inspector-divider" />
                      <div className="metadata-section selection-metadata">
                        <span className="eyebrow">SELECTION</span>
                        <MetadataRow label="Start Time" value={`${regionSelection.timeStartSeconds.toFixed(2)} s`} />
                        <MetadataRow label="End Time" value={`${regionSelection.timeEndSeconds.toFixed(2)} s`} />
                        <MetadataRow label="Duration" value={`${(regionSelection.timeEndSeconds - regionSelection.timeStartSeconds).toFixed(2)} s`} />
                        <MetadataRow label="Min Frequency" value={`${regionSelection.minFrequencyHz.toFixed(1)} Hz`} />
                        <MetadataRow label="Max Frequency" value={`${regionSelection.maxFrequencyHz.toFixed(1)} Hz`} />
                        <MetadataRow label="Frequency Range" value={`${(regionSelection.maxFrequencyHz - regionSelection.minFrequencyHz).toFixed(1)} Hz`} />
                        <MetadataRow label="Tracks Intersecting" value="Not available" />
                        <MetadataRow label="Observations Intersecting" value="Not available" />
                        <div className="available-operations">
                          <span className="eyebrow">SELECTION OPERATIONS</span>
                          {inspectorRegionOperations.map((id) => {
                            const operation = operationDescriptors[id]
                            return (
                              <button key={id} className="inspector-operation-button"
                                disabled={busy || !operation.available}
                                onClick={() => runOperation(id, 'region')}>
                                {operation.label}<span aria-hidden="true">›</span>
                              </button>
                            )
                          })}
                        </div>
                      </div>
                    </>
                  )}
                  {activeView && (
                    <div className="available-operations">
                      <span className="eyebrow">MATERIAL OPERATIONS</span>
                      {inspectorRegionOperations.map((id) => (
                        <button key={id} className="inspector-operation-button" disabled={busy}
                          onClick={() => runOperation(id, 'material')}>
                          {operationDescriptors[id].label}<span aria-hidden="true">›</span>
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">MATERIAL DETAILS</span>
                    <MetadataRow label="Type" value={materialTypeLabel(activeMaterial.category)} />
                    <MetadataRow label="Creation Method" value={activeMaterial.creationMethod} />
                    <MetadataRow label="Source Material" value={activeMaterial.sourceName} />
                    <MetadataRow label="Created From" value={materialCreatedFrom(activeMaterial)} />
                    {activeMaterial.frameTimeSeconds != null && <MetadataRow label="Frame Time" value={`${activeMaterial.frameTimeSeconds.toFixed(3)} s`} />}
                    <MetadataRow label="Duration" value={`${(activeView?.durationSeconds ?? activeMaterial.durationSeconds).toFixed(2)} s`} />
                    <MetadataRow label="Track Count" value={String(activeView?.trackCount ?? activeMaterial.trackCount)} />
                    <MetadataRow label="Observation Count" value={activeView ? String(activeView.observationCount) : activeMaterial.observationCount === null ? 'Load to evaluate' : String(activeMaterial.observationCount)} />
                  </div>
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">PROVENANCE &amp; TRANSFORM HISTORY</span>
                    {activeMaterial.provenance.length ? activeMaterial.provenance.map((step, index) => (
                      <div className="provenance-step" key={`${step}-${index}`}>{step}</div>
                    )) : <p className="empty-note">No provenance available.</p>}
                  </div>
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">REFERENCES</span>
                    {referenceMaterials.length ? referenceMaterials.map((material, index) => (
                      <div className="reference-chip" key={material.id}>
                        <span className="reference-swatch" style={{ backgroundColor: referenceColors[index % referenceColors.length] }} />
                        <span>{material.name}</span><span className="reference-opacity">25%</span>
                      </div>
                    )) : <p className="empty-note">No reference materials selected.</p>}
                  </div>
                </>
              ) : (
                <div className="session-empty inspector-empty">
                  <span className="eyebrow">NO MATERIAL SELECTED</span>
                  <p>
                    {desktopAppAvailable
                      ? 'Open audio or an existing session, then select a material to inspect its metadata.'
                      : 'Open audio or an existing session in the SPIVAC desktop app to inspect material metadata.'}
                  </p>
                </div>
              )}
            </div>
          </aside>
        )}
      </div>

      {contextMenu && (
        <div className="operation-menu-backdrop" onMouseDown={() => setContextMenu(null)}
          onContextMenu={(event) => event.preventDefault()}>
          <div className="operation-context-menu" role="menu" aria-label="Material operations"
            style={{ left: contextMenu.x, top: contextMenu.y }}
            onMouseDown={(event) => event.stopPropagation()}>
            {(contextMenu.withRegion ? regionContextGroups : noRegionContextGroups).map((group, groupIndex) => (
              <div className="operation-menu-group" key={groupIndex}>
                {groupIndex > 0 && <div className="operation-menu-separator" />}
                {group.map((id) => {
                  const operation = operationDescriptors[id]
                  const disabled = busy || (!activeMaterial && id !== 'properties') || !operation.available ||
                    (operation.requiresSelection && !contextMenu.withRegion) ||
                    (!activeView && inspectorRegionOperations.includes(id))
                  return (
                    <button key={id} className="operation-menu-item" role="menuitem"
                      disabled={disabled}
                      title={operation.unavailableReason}
                      onClick={() => runOperation(id)}>
                      {operation.label}
                      {!operation.available && <span className="operation-unavailable">Unavailable</span>}
                    </button>
                  )
                })}
              </div>
            ))}
          </div>
        </div>
      )}

      {transformDialog && (
        <div className="transform-dialog-backdrop" onMouseDown={(event) => {
          if (event.currentTarget === event.target) {
            setTransformDialog(null)
            setDialogError('')
          }
        }}>
          <section className="transform-dialog" role="dialog" aria-modal="true"
            aria-labelledby="transform-dialog-title">
            <header className="transform-dialog-header">
              <div>
                <span className="eyebrow">{transformScope === 'region' ? 'REGION OPERATION' : 'MATERIAL OPERATION'}</span>
                <h2 id="transform-dialog-title">{operationDescriptors[transformDialog].label}</h2>
              </div>
              <button className="small-icon-button" aria-label="Close dialog"
                onClick={() => {
                  setTransformDialog(null)
                  setDialogError('')
                }}>×</button>
            </header>
            <div className="transform-dialog-content">
              {transformDialog === 'frequency_transform' && (
                <>
                  <fieldset className="transform-fieldset">
                    <legend>Mode</legend>
                    {(['additive', 'multiplicative', 'exponential'] as const).map((mode) => (
                      <label key={mode} className="transform-radio">
                        <input type="radio" name="frequency-mode" value={mode}
                          checked={frequencyMode === mode} onChange={() => setFrequencyMode(mode)} />
                        <span>{mode[0].toUpperCase() + mode.slice(1)}</span>
                      </label>
                    ))}
                  </fieldset>
                  <label className="transform-field">
                    <span>{frequencyMode === 'additive' ? 'Amount (Hz)' : frequencyMode === 'multiplicative' ? 'Ratio' : 'Exponent'}</span>
                    <input type="number" step="any" value={frequencyAmount}
                      onChange={(event) => setFrequencyAmount(event.target.value)} />
                  </label>
                  {frequencyMode !== 'additive' && (
                    <label className="transform-field">
                      <span>Pivot (Hz)</span>
                      <input type="number" min="0" step="any"
                        value={frequencyMode === 'multiplicative' ? multiplicativePivotHz : exponentialPivotHz}
                        onChange={(event) => frequencyMode === 'multiplicative'
                          ? setMultiplicativePivotHz(event.target.value)
                          : setExponentialPivotHz(event.target.value)} />
                    </label>
                  )}
                </>
              )}
              {transformDialog === 'quantize_to_scale' && (
                <>
                  <label className="transform-field">
                    <span>Scale</span>
                    <select value={selectedScale} onChange={(event) => setSelectedScale(event.target.value as typeof selectedScale)}>
                      <option value="major">Major</option>
                      <option value="natural_minor">Natural Minor</option>
                      <option value="chromatic_12_tet">Chromatic</option>
                      <option value="pentatonic_major">Pentatonic Major</option>
                      <option value="pentatonic_minor">Pentatonic Minor</option>
                    </select>
                  </label>
                  <label className="transform-field">
                    <span>Root</span>
                    <select value={rootNote} onChange={(event) => setRootNote(event.target.value)}>
                      {noteNames.map((note) => <option value={note} key={note}>{note}</option>)}
                    </select>
                  </label>
                  <p className="transform-help">Quantization tolerance: {quantizationToleranceCents} cents.</p>
                </>
              )}
              {transformDialog === 'harmonic_stretch' && (
                <>
                  <label className="transform-field">
                    <span>Fundamental (Hz)</span>
                    <input type="number" min="0" step="any" value={fundamentalHz}
                      onChange={(event) => setFundamentalHz(event.target.value)} />
                  </label>
                  <label className="transform-field">
                    <span>Stretch Ratio</span>
                    <input type="number" min="0" step="any" value={stretchRatio}
                      onChange={(event) => setStretchRatio(event.target.value)} />
                  </label>
                </>
              )}
              {dialogError && <p className="transform-error" role="alert">{dialogError}</p>}
            </div>
            <footer className="transform-dialog-footer">
              <button className="toolbar-button" onClick={() => {
                setTransformDialog(null)
                setDialogError('')
              }}>Cancel</button>
              <button className="transform-apply-button" disabled={busy} onClick={() => void applyTransform()}>
                {busy ? 'Applying…' : 'Apply'}
              </button>
            </footer>
          </section>
        </div>
      )}

      <footer className="statusbar">
        <div className="status-left">
          <span className="status-indicator" />
          <span>{overview ? overview.isSaved ? 'Session workspace' : 'Unsaved workspace' : 'No workspace open'}</span>
          <span className="status-dot">·</span>
          <span aria-live="polite">
            {auditionState === 'rendering' ? 'Rendering audio…'
              : auditionState === 'playing' ? 'Playing'
              : busy
              ? 'Working…'
              : overview
                ? overview.isSaved ? 'Session data loaded' : 'Unsaved workspace · save to keep it'
                : desktopAppAvailable
                  ? 'Open audio to begin'
                  : 'Use the SPIVAC desktop app to open audio'}
          </span>
        </div>
        <div className="keyboard-hints">
          <span><kbd>Space</kbd> {auditionState === 'stopped' ? 'Play' : 'Stop'}</span><span><kbd>F</kbd> Freeze</span><span><kbd>M</kbd> Mark</span>
          <span><kbd>X</kbd> Extract</span><span><kbd>Esc</kbd> Clear region</span><span><kbd>I</kbd> Inspector</span>
        </div>
      </footer>
      {notice && <div className="toast-notice" role="status">{notice}</div>}
    </div>
  )
}

function MetadataRow({ label, value }: { label: string; value: string }) {
  return <div className="metadata-row"><span>{label}</span><span>{value}</span></div>
}

function Timeline({
  markers,
  playhead,
  selection,
  viewport,
  extent,
  onSeek,
}: {
  markers: Marker[]
  playhead: number
  selection: RegionSelection | null
  viewport: Viewport
  extent: Viewport | null
  onSeek: (position: number) => void
}) {
  const { timeStartSeconds: timeStart, timeEndSeconds: timeEnd } = viewport
  const duration = timeEnd - timeStart
  const hasMaterial = Boolean(extent)
  const playheadPosition = timePosition(playhead, viewport)
  const selectionStart = selection ? Math.max(timeStart, selection.timeStartSeconds) : 0
  const selectionEnd = selection ? Math.min(timeEnd, selection.timeEndSeconds) : 0
  function seek(event: ReactPointerEvent<HTMLDivElement>) {
    const bounds = event.currentTarget.getBoundingClientRect()
    const x = event.clientX - bounds.left
    const plotLeft = bounds.width * 0.085
    const plotWidth = bounds.width * 0.895
    onSeek(Math.max(0, Math.min(1, (x - plotLeft) / plotWidth)))
  }
  return (
    <section className="timeline-section" aria-label="Timeline">
      <div className="timeline-heading">
        <div className="timeline-title"><span className="eyebrow">ARRANGEMENT</span><span>Timeline</span></div>
        <div className="timeline-readout">{hasMaterial ? `${playhead.toFixed(2)} ` : '-- '}
          <span>{extent ? `/ ${(extent.timeEndSeconds - extent.timeStartSeconds).toFixed(2)} s` : '/ --'}</span>
        </div>
      </div>
      <div className="timeline-ruler" onPointerDown={seek} role="slider" aria-label="Playhead position"
        aria-valuemin={extent?.timeStartSeconds ?? 0} aria-valuemax={extent?.timeEndSeconds ?? 1}
        aria-valuenow={hasMaterial ? playhead : 0} tabIndex={0}>
        {selection && selectionStart < selectionEnd && (
          <span className="timeline-region-selection"
            style={{
              left: `calc(8.5% + ${timePosition(selectionStart, viewport) * 89.5}%)`,
              width: `${((selectionEnd - selectionStart) / duration) * 89.5}%`,
            }} aria-hidden="true" />
        )}
        <div className="timeline-track" />
        {[0, 0.25, 0.5, 0.75, 1].map((position) => (
          <span className="timeline-tick" key={position} style={{ left: `calc(8.5% + ${position * 89.5}%)` }}>
            <span>{hasMaterial ? `${formatAxisTime(timeStart + position * duration, duration)}s` : '--'}</span>
          </span>
        ))}
        {markers.filter((marker) => marker.timeSeconds >= timeStart && marker.timeSeconds <= timeEnd).map((marker) => (
          <span className="timeline-marker" key={marker.id} style={{ left: `calc(8.5% + ${timePosition(marker.timeSeconds, viewport) * 89.5}%)` }}
            title={`Marker ${marker.label} · ${marker.timeSeconds.toFixed(2)} s`}>
            <span className="marker-stem" /><span className="marker-label">{marker.label}</span>
          </span>
        ))}
        {hasMaterial && playheadPosition >= 0 && playheadPosition <= 1 && (
          <span className="timeline-playhead" style={{ left: `calc(8.5% + ${playheadPosition * 89.5}%)` }} aria-hidden="true"><span /></span>
        )}
      </div>
      <div className="timeline-footer">
        <span><span className="playhead-legend" />Playhead</span>
        <span><span className="marker-legend" />Markers <b>{String(markers.length).padStart(2, '0')}</b></span>
        <span>Shift + ← / → to navigate markers</span>
      </div>
    </section>
  )
}

export default App
