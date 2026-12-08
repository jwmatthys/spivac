import { useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import {
  extractRegion,
  getMaterialView,
  openSession,
  reloadSession,
} from './sessionApi'
import type { MaterialSummary, MaterialView, SessionOverview } from './sessionApi'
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

type Marker = { id: number; label: string; position: number }
type RegionSelection = {
  timeStartSeconds: number
  timeEndSeconds: number
  minFrequencyHz: number
  maxFrequencyHz: number
}
type CanvasPoint = { x: number; y: number; clientX: number; clientY: number }
type SelectionDrag = { pointerId: number; start: CanvasPoint; moved: boolean }
type Track = {
  id: string
  points: Array<{ timeSeconds: number; frequencyHz: number; amplitude: number }>
}
type HoveredTrack = { track: Track; x: number; y: number; frequencyHz: number }

const PLOT_LEFT = 85
const PLOT_RIGHT = 980
const PLOT_TOP = 40
const PLOT_BOTTOM = 510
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
const materialGroups: Array<{ label: string; category: MaterialSummary['category'] }> = [
  { label: 'Analyses', category: 'analysis' },
  { label: 'Regions', category: 'region' },
  { label: 'Extracted Frames', category: 'frame' },
  { label: 'Morph Materials', category: 'morph' },
  { label: 'Derived Materials', category: 'derived' },
]
const referenceColors = ['#d6a86f', '#b4a1ed', '#77c9b0', '#db8e93']
const noteNames = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']
const pitchGridFrequencies = [130.81, 164.81, 196, 261.63, 329.63, 392, 440, 523.25, 659.25, 783.99, 880, 1046.5]

function frequencyToY(frequencyHz: number, minFrequencyHz: number, maxFrequencyHz: number) {
  const bounded = Math.max(minFrequencyHz, Math.min(maxFrequencyHz, frequencyHz))
  const normalized =
    (Math.log(bounded) - Math.log(minFrequencyHz)) /
    (Math.log(maxFrequencyHz) - Math.log(minFrequencyHz))
  return PLOT_BOTTOM - normalized * (PLOT_BOTTOM - PLOT_TOP)
}

function frequencyFromY(y: number, minFrequencyHz: number, maxFrequencyHz: number) {
  const normalized = (y - PLOT_TOP) / (PLOT_BOTTOM - PLOT_TOP)
  return minFrequencyHz * (maxFrequencyHz / minFrequencyHz) ** (1 - normalized)
}

function tracksFromView(view: MaterialView | undefined): Track[] {
  if (!view) return []
  const grouped = new Map<string, Track>()
  for (const frame of view.frames) {
    for (const observation of frame.observations) {
      if (!observation.trackId) continue
      const track = grouped.get(observation.trackId) ?? {
        id: `track-${grouped.size + 1}`,
        points: [],
      }
      track.points.push({
        timeSeconds: frame.timeSeconds,
        frequencyHz: observation.frequencyHz,
        amplitude: observation.amplitude,
      })
      grouped.set(observation.trackId, track)
    }
  }
  return [...grouped.values()].map((track) => ({
    ...track,
    points: track.points.sort((left, right) => left.timeSeconds - right.timeSeconds),
  }))
}

function trackPath(
  track: Track,
  minFrequencyHz: number,
  maxFrequencyHz: number,
  canvasTimeStart: number,
  canvasTimeEnd: number,
) {
  const duration = Math.max(canvasTimeEnd - canvasTimeStart, 0.001)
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
  const minimumSize = 4
  function boundedRange(first: number, second: number, min: number, max: number) {
    let lower = Math.max(min, Math.min(first, second))
    let upper = Math.min(max, Math.max(first, second))
    if (upper - lower < minimumSize) {
      const center = (lower + upper) / 2
      lower = Math.max(min, Math.min(center - minimumSize / 2, max - minimumSize))
      upper = lower + minimumSize
    }
    return [lower, upper] as const
  }
  const [left, right] = boundedRange(start.x, end.x, PLOT_LEFT, PLOT_RIGHT)
  const [top, bottom] = boundedRange(start.y, end.y, PLOT_TOP, PLOT_BOTTOM)
  const timeDuration = Math.max(timeEndSeconds - timeStartSeconds, 0.001)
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
  const timeDuration = Math.max(timeEndSeconds - timeStartSeconds, 0.001)
  const x = PLOT_LEFT + ((selection.timeStartSeconds - timeStartSeconds) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)
  const right = PLOT_LEFT + ((selection.timeEndSeconds - timeStartSeconds) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)
  const y = frequencyToY(selection.maxFrequencyHz, minFrequencyHz, maxFrequencyHz)
  const bottom = frequencyToY(selection.minFrequencyHz, minFrequencyHz, maxFrequencyHz)
  return { x, y, width: right - x, height: bottom - y }
}

function pitchName(frequencyHz: number) {
  const midi = 69 + 12 * Math.log2(frequencyHz / 440)
  const nearestMidi = Math.round(midi)
  const cents = Math.round((midi - nearestMidi) * 100)
  const name = `${noteNames[(nearestMidi % 12 + 12) % 12]}${Math.floor(nearestMidi / 12) - 1}`
  return { name, cents }
}

function App() {
  const [overview, setOverview] = useState<SessionOverview | null>(null)
  const [activeId, setActiveId] = useState<string | null>(null)
  const [activeView, setActiveView] = useState<MaterialView | undefined>()
  const [referenceIds, setReferenceIds] = useState<string[]>([])
  const [referenceViews, setReferenceViews] = useState<Record<string, MaterialView>>({})
  const [layers, setLayers] = useState(initialLayers)
  const [playhead, setPlayhead] = useState(0)
  const [markers, setMarkers] = useState<Marker[]>([])
  const [labelMode, setLabelMode] = useState<'pitch' | 'frequency'>('pitch')
  const [inspectorVisible, setInspectorVisible] = useState(true)
  const [layersOpen, setLayersOpen] = useState(false)
  const [hoveredTrack, setHoveredTrack] = useState<HoveredTrack | null>(null)
  const [regionSelection, setRegionSelection] = useState<RegionSelection | null>(null)
  const [selectionPreview, setSelectionPreview] = useState<RegionSelection | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const noticeTimeout = useRef<number | undefined>()
  const selectionDrag = useRef<SelectionDrag | null>(null)
  const viewRequest = useRef(0)

  const materials = overview?.materials ?? []
  const activeMaterial = materials.find((material) => material.id === activeId)
  const referenceMaterials = materials.filter(
    (material) => referenceIds.includes(material.id) && material.id !== activeMaterial?.id,
  )
  const activeTracks = tracksFromView(activeView)
  const timeStart = activeView?.timeStartSeconds ?? 0
  const timeEnd = activeView?.timeEndSeconds ?? (activeMaterial?.durationSeconds ?? 0)
  const timeDuration = Math.max(timeEnd - timeStart, 0.001)
  const minFrequency = activeView?.minFrequencyHz ?? 20
  const maxFrequency = activeView?.maxFrequencyHz ?? 20_000
  const displayedSelection = selectionPreview ?? regionSelection
  const selectedGeometry = displayedSelection
    ? selectionGeometry(displayedSelection, timeStart, timeEnd, minFrequency, maxFrequency)
    : null
  const playheadPosition = `calc(8.5% + ${playhead * 89.5}%)`

  function announce(message: string) {
    setNotice(message)
    window.clearTimeout(noticeTimeout.current)
    noticeTimeout.current = window.setTimeout(() => setNotice(''), 3500)
  }

  async function loadMaterial(materialId: string, session = overview) {
    setActiveId(materialId)
    setActiveView(undefined)
    setReferenceIds((current) => current.filter((id) => id !== materialId))
    setHoveredTrack(null)
    setRegionSelection(null)
    setSelectionPreview(null)
    selectionDrag.current = null
    const request = ++viewRequest.current
    const material = session?.materials.find((item) => item.id === materialId)
    if (!material) return
    try {
      const view = await getMaterialView(materialId)
      if (request === viewRequest.current) setActiveView(view)
    } catch (error) {
      if (request === viewRequest.current) announce(`Could not load material: ${String(error)}`)
    }
  }

  async function chooseMaterial(materialId: string) {
    await loadMaterial(materialId)
  }

  async function handleOpenSession() {
    try {
      viewRequest.current += 1
      const path = await openDialog({
        multiple: false,
        filters: [{ name: 'SPIVAC Session', extensions: ['spivac'] }],
      })
      if (!path || Array.isArray(path)) return
      setBusy(true)
      const session = await openSession(path)
      setOverview(session)
      setReferenceIds([])
      setReferenceViews({})
      setPlayhead(0)
      if (session.materials[0]) {
        await loadMaterial(session.materials[0].id, session)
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

  function beginCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    if (!activeView || event.button !== 0 || !event.isPrimary) return
    const point = canvasPoint(event)
    if (point.x < PLOT_LEFT || point.x > PLOT_RIGHT || point.y < PLOT_TOP || point.y > PLOT_BOTTOM) return
    selectionDrag.current = { pointerId: event.pointerId, start: point, moved: false }
    setSelectionPreview(null)
    setHoveredTrack(null)
    event.currentTarget.setPointerCapture(event.pointerId)
    event.preventDefault()
  }

  function moveCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    const drag = selectionDrag.current
    if (!drag || drag.pointerId !== event.pointerId) return
    const point = canvasPoint(event)
    if (Math.hypot(point.clientX - drag.start.clientX, point.clientY - drag.start.clientY) >= 5) {
      drag.moved = true
      setSelectionPreview(
        selectionFromPoints(drag.start, point, timeStart, timeEnd, minFrequency, maxFrequency),
      )
    }
  }

  function finishCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    const drag = selectionDrag.current
    if (!drag || drag.pointerId !== event.pointerId) return
    const point = canvasPoint(event)
    selectionDrag.current = null
    setSelectionPreview(null)
    if (drag.moved) {
      setRegionSelection(
        selectionFromPoints(drag.start, point, timeStart, timeEnd, minFrequency, maxFrequency),
      )
      announce('Region selected. Press X to extract.')
    } else {
      setPlayhead(Math.max(0, Math.min(1, (point.x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT))))
    }
  }

  function cancelCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    if (selectionDrag.current?.pointerId !== event.pointerId) return
    selectionDrag.current = null
    setSelectionPreview(null)
  }

  function updateHoveredTrack(event: ReactPointerEvent<SVGPathElement>, track: Track) {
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

  async function extractActiveSelection() {
    if (!activeMaterial || !regionSelection || busy) return
    try {
      setBusy(true)
      const result = await extractRegion(activeMaterial.id, regionSelection)
      setOverview(result.overview)
      setRegionSelection(null)
      await loadMaterial(result.materialId, result.overview)
      const extracted = result.overview.materials.find((material) => material.id === result.materialId)
      announce(`Extracted ${extracted?.name ?? 'region'}.`)
    } catch (error) {
      announce(`Region extraction failed: ${String(error)}`)
    } finally {
      setBusy(false)
    }
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (regionSelection || selectionDrag.current) {
        selectionDrag.current = null
        setSelectionPreview(null)
        setRegionSelection(null)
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
    if (event.key === 'Tab') {
      event.preventDefault()
      setLabelMode((current) => (current === 'pitch' ? 'frequency' : 'pitch'))
      return
    }
    if (event.key.toLowerCase() === 'i' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      setInspectorVisible((visible) => !visible)
      return
    }
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault()
      const direction = event.key === 'ArrowLeft' ? -1 : 1
      if (event.shiftKey) {
        const ordered = [...markers].sort((a, b) => a.position - b.position)
        const marker = direction < 0
          ? [...ordered].reverse().find((item) => item.position < playhead - 0.001)
          : ordered.find((item) => item.position > playhead + 0.001)
        if (marker) setPlayhead(marker.position)
        return
      }
      setPlayhead((position) => Math.max(0, Math.min(1, position + direction * 0.0125)))
      return
    }
    if ((event.key === ' ' || event.code === 'Space') && !event.repeat) {
      event.preventDefault()
      announce(event.shiftKey ? 'Play from beginning is not available yet.' : 'Playback is not available yet.')
      return
    }
    if (event.key.toLowerCase() === 'm' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      setMarkers((current) => [
        ...current,
        { id: Date.now(), label: String.fromCharCode(65 + (current.length % 26)), position: playhead },
      ])
      announce('Marker added to the timeline.')
      return
    }
    if (event.key.toLowerCase() === 'f' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      announce('Freeze audition is not available yet.')
      return
    }
    if (event.key.toLowerCase() === 'x' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.preventDefault()
      if (regionSelection) {
        void extractActiveSelection()
      } else if (overview && !overview.frameExtractionSupported) {
        announce('Frame extraction is not supported by the current backend.')
      } else {
        announce('Select a material before extracting a frame.')
      }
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
  const timeAtPlayhead = timeStart + playhead * timeDuration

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
          <span className="project-name">{overview?.sessionName ?? 'No session open'}</span>
          <span className="preview-pill">{overview ? 'SESSION' : 'OFFLINE'}</span>
        </div>
        <div className="topbar-actions">
          <button className="toolbar-button" onClick={() => void handleOpenSession()} disabled={busy}>
            Open Session
          </button>
          <button className="toolbar-button" onClick={() => void handleRefresh()} disabled={!overview || busy}>
            Refresh
          </button>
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
            <div><span className="eyebrow">WORKSPACE</span><h1>Materials</h1></div>
          </div>
          <div className="browser-scroll">
            {materialGroups.map((group) => {
              const groupMaterials = materials.filter((material) => material.category === group.category)
              return (
                <section className="material-group" key={group.category}>
                  <div className="material-group-heading">
                    <span>{group.label}</span><span className="item-count">{String(groupMaterials.length).padStart(2, '0')}</span>
                  </div>
                  <div className="material-list">
                    {groupMaterials.map((material) => {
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
                            title={`Set ${material.name} as active material`}
                          >
                            <span className={`material-symbol material-${material.category}`} aria-hidden="true">
                              {material.category === 'analysis' ? '∿' : material.category === 'region' ? '⌗' : material.category === 'frame' ? '◇' : material.category === 'morph' ? '⇄' : '⌁'}
                            </span>
                            <span className="material-text">
                              <span className="material-name">{material.name}</span>
                              <span className="material-source">{material.sourceName} · {material.creationMethod}</span>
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
                    {!groupMaterials.length && overview && <p className="empty-note">No {group.label.toLowerCase()} in this session.</p>}
                  </div>
                </section>
              )
            })}
            {!overview && (
              <div className="session-empty">
                <p>Open a SPIVAC session to browse analyses and derived materials.</p>
                <button className="toolbar-button" onClick={() => void handleOpenSession()} disabled={busy}>Open Session</button>
              </div>
            )}
          </div>
          <div className="browser-footer">
            <span className="preview-dot" />
            <span>{overview ? overview.path : 'Session-backed materials only'}</span>
          </div>
        </aside>

        <main className="studio">
          <section className="canvas-section" aria-label="Spectral workspace">
            <div className="canvas-toolbar">
              <div className="canvas-title">
                <span className="canvas-live-dot" />
                <span className="canvas-material-name">{activeMaterial?.name ?? 'Spectral Canvas'}</span>
                {activeMaterial && <span className="canvas-kind">{activeMaterial.category}</span>}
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
            <div className="canvas-plot">
              {activeView ? (
                <svg
                  className="spectral-svg"
                  viewBox="0 0 1000 560"
                  preserveAspectRatio="none"
                  role="img"
                  aria-label={`Spectral canvas for ${activeMaterial?.name}; time on the horizontal axis and frequency on the vertical axis`}
                  onPointerDown={beginCanvasPointer}
                  onPointerMove={moveCanvasPointer}
                  onPointerUp={finishCanvasPointer}
                  onPointerCancel={cancelCanvasPointer}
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
                        <text className="time-axis-label" x={x} y={PLOT_BOTTOM + 24} textAnchor="middle">{time.toFixed(1)}s</text>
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
                            <path key={track.id} d={trackPath(track, minFrequency, maxFrequency, timeStart, timeEnd)}
                              fill="none" stroke={referenceById.get(material.id)} strokeWidth="1.5" strokeOpacity="0.25"
                              strokeLinecap="round" vectorEffect="non-scaling-stroke" />
                          ))}
                        </g>
                      )
                    })}
                    {activeTracks.map((track) => {
                      const d = trackPath(track, minFrequency, maxFrequency, timeStart, timeEnd)
                      const first = track.points[0]
                      return (
                        <g key={track.id}>
                          <path d={d} fill="none" stroke={hoveredTrack?.track.id === track.id ? '#f5fbfc' : '#78d8ed'}
                            strokeWidth={hoveredTrack?.track.id === track.id ? '2.7' : '1.8'} strokeOpacity="0.94"
                            strokeLinecap="round" vectorEffect="non-scaling-stroke" />
                          <path d={d} fill="none" stroke="transparent" strokeWidth="16" pointerEvents="stroke"
                            onPointerMove={(event) => updateHoveredTrack(event, track)} onPointerLeave={() => setHoveredTrack(null)} />
                          {layers.observationPoints && track.points.map((point, index) => (
                            <circle className="observation-point" key={`${track.id}-${index}`}
                              cx={PLOT_LEFT + ((point.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                              cy={frequencyToY(point.frequencyHz, minFrequency, maxFrequency)} r="2.2" />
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
                    {layers.observationPoints && activeView.frames.flatMap((frame) => frame.observations
                      .filter((observation) => !observation.trackId)
                      .map((observation, index) => (
                        <circle key={`${frame.timeSeconds}-${index}`} className="observation-point"
                          cx={PLOT_LEFT + ((frame.timeSeconds - timeStart) / timeDuration) * (PLOT_RIGHT - PLOT_LEFT)}
                          cy={frequencyToY(observation.frequencyHz, minFrequency, maxFrequency)} r="2.5" />
                      )))}
                    {selectedGeometry && (
                      <rect className="region-selection" x={selectedGeometry.x} y={selectedGeometry.y}
                        width={selectedGeometry.width} height={selectedGeometry.height} pointerEvents="none" />
                    )}
                    <line className="canvas-playhead"
                      x1={PLOT_LEFT + playhead * (PLOT_RIGHT - PLOT_LEFT)}
                      x2={PLOT_LEFT + playhead * (PLOT_RIGHT - PLOT_LEFT)} y1={PLOT_TOP} y2={PLOT_BOTTOM} />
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
                  <p>{overview ? 'Select an analysis or material to view its evaluated spectrum.' : 'Open a SPIVAC session to view real spectral materials.'}</p>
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
            playheadPosition={playheadPosition}
            selection={displayedSelection}
            timeStart={timeStart}
            timeEnd={timeEnd}
            hasMaterial={Boolean(activeMaterial)}
            onSeek={setPlayhead}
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
                  <div className="inspector-material-icon">{activeMaterial.category === 'morph' ? '⇄' : activeMaterial.category === 'frame' ? '◇' : '∿'}</div>
                  <span className="inspector-type">{activeMaterial.category}</span>
                  <h3>{activeMaterial.name}</h3>
                  <p className="inspector-source">{activeMaterial.sourceName}</p>
                  {regionSelection && (
                    <>
                      <div className="inspector-divider" />
                      <div className="metadata-section selection-metadata">
                        <span className="eyebrow">SELECTION</span>
                        <MetadataRow label="Start Time" value={`${regionSelection.timeStartSeconds.toFixed(2)} s`} />
                        <MetadataRow label="End Time" value={`${regionSelection.timeEndSeconds.toFixed(2)} s`} />
                        <MetadataRow label="Min Frequency" value={`${regionSelection.minFrequencyHz.toFixed(1)} Hz`} />
                        <MetadataRow label="Max Frequency" value={`${regionSelection.maxFrequencyHz.toFixed(1)} Hz`} />
                        <MetadataRow label="Tracks Intersecting" value="Not available" />
                        <MetadataRow label="Observations Intersecting" value="Not available" />
                      </div>
                    </>
                  )}
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">MATERIAL</span>
                    <MetadataRow label="Type" value={activeMaterial.category} />
                    <MetadataRow label="Source" value={activeMaterial.sourceName} />
                    <MetadataRow label="Duration" value={`${(activeView?.durationSeconds ?? activeMaterial.durationSeconds).toFixed(2)} s`} />
                    <MetadataRow label="Tracks" value={String(activeView?.trackCount ?? activeMaterial.trackCount)} />
                    <MetadataRow label="Observations" value={activeView ? String(activeView.observationCount) : activeMaterial.observationCount === null ? 'Load to evaluate' : String(activeMaterial.observationCount)} />
                    <MetadataRow label="Created by" value={activeMaterial.creationMethod} />
                  </div>
                  <div className="inspector-divider" />
                  <div className="metadata-section">
                    <span className="eyebrow">PROVENANCE</span>
                    {activeMaterial.provenance.map((step, index) => (
                      <div className="provenance-step" key={`${step}-${index}`}>{step}</div>
                    ))}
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
                  <p>Open a session and select a material to inspect its metadata.</p>
                </div>
              )}
            </div>
          </aside>
        )}
      </div>

      <footer className="statusbar">
        <div className="status-left">
          <span className="status-indicator" /><span>{overview ? 'Session workspace' : 'No session open'}</span>
          <span className="status-dot">·</span><span>{busy ? 'Working…' : overview ? 'Session data loaded' : 'Open a session to begin'}</span>
        </div>
        <div className="keyboard-hints">
          <span><kbd>Space</kbd> Play</span><span><kbd>F</kbd> Freeze</span><span><kbd>M</kbd> Mark</span>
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
  playheadPosition,
  selection,
  timeStart,
  timeEnd,
  hasMaterial,
  onSeek,
}: {
  markers: Marker[]
  playhead: number
  playheadPosition: string
  selection: RegionSelection | null
  timeStart: number
  timeEnd: number
  hasMaterial: boolean
  onSeek: (position: number) => void
}) {
  const duration = Math.max(timeEnd - timeStart, 0.001)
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
        <div className="timeline-readout">{hasMaterial ? `${(timeStart + playhead * duration).toFixed(2)} ` : '-- '}
          <span>{hasMaterial ? `/ ${duration.toFixed(2)} s` : '/ --'}</span>
        </div>
      </div>
      <div className="timeline-ruler" onPointerDown={seek} role="slider" aria-label="Playhead position"
        aria-valuemin={timeStart} aria-valuemax={timeEnd} aria-valuenow={timeStart + playhead * duration} tabIndex={0}>
        {selection && (
          <span className="timeline-region-selection"
            style={{
              left: `calc(8.5% + ${((selection.timeStartSeconds - timeStart) / duration) * 89.5}%)`,
              width: `${((selection.timeEndSeconds - selection.timeStartSeconds) / duration) * 89.5}%`,
            }} aria-hidden="true" />
        )}
        <div className="timeline-track" />
        {[0, 0.25, 0.5, 0.75, 1].map((position) => (
          <span className="timeline-tick" key={position} style={{ left: `calc(8.5% + ${position * 89.5}%)` }}>
            <span>{hasMaterial ? `${(timeStart + position * duration).toFixed(position === 0 || position === 1 ? 0 : 1)}s` : '--'}</span>
          </span>
        ))}
        {markers.map((marker) => (
          <span className="timeline-marker" key={marker.id} style={{ left: `calc(8.5% + ${marker.position * 89.5}%)` }}
            title={`Marker ${marker.label} · ${(timeStart + marker.position * duration).toFixed(2)} s`}>
            <span className="marker-stem" /><span className="marker-label">{marker.label}</span>
          </span>
        ))}
        <span className="timeline-playhead" style={{ left: playheadPosition }} aria-hidden="true"><span /></span>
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
