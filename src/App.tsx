import { useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'
import './App.css'

type MaterialKind = 'analysis' | 'region' | 'frame' | 'morph'

type Track = {
  id: string
  centerHz: number
  driftSemitones: number
  vibratoCents: number
  phase: number
  start: number
  end: number
}

type Material = {
  id: string
  name: string
  kind: MaterialKind
  source: string
  durationSeconds: number
  tracks: Track[]
}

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
type HoveredTrack = { track: Track; x: number; y: number; frequencyHz: number }
type RegionSelection = {
  startTimeSeconds: number
  endTimeSeconds: number
  minFrequencyHz: number
  maxFrequencyHz: number
}
type CanvasPoint = { x: number; y: number; clientX: number; clientY: number }
type SelectionDrag = { pointerId: number; start: CanvasPoint; moved: boolean }

const PREVIEW_DURATION = 8
const PLOT_LEFT = 85
const PLOT_RIGHT = 980
const PLOT_TOP = 40
const PLOT_BOTTOM = 510
const MIN_FREQUENCY = 55
const MAX_FREQUENCY = 1400

const buildTracks = (
  definitions: Array<[number, number, number, number, number, number]>,
): Track[] =>
  definitions.map(([centerHz, driftSemitones, vibratoCents, phase, start, end], index) => ({
    id: `track-${index + 1}`,
    centerHz,
    driftSemitones,
    vibratoCents,
    phase,
    start,
    end,
  }))

const materials: Material[] = [
  {
    id: 'bell-analysis',
    name: 'Bell Analysis',
    kind: 'analysis',
    source: 'Bell sample.wav',
    durationSeconds: PREVIEW_DURATION,
    tracks: buildTracks([
      [196, 0.4, 8, 0, 0, 1],
      [293.7, -0.3, 10, 0.8, 0, 1],
      [392, 0.2, 8, 1.4, 0, 1],
      [587.3, -0.6, 12, 2.2, 0, 1],
      [784, 0.3, 10, 3.1, 0, 1],
      [987.8, -0.2, 14, 4.1, 0, 1],
    ]),
  },
  {
    id: 'trombone-analysis',
    name: 'Trombone Analysis',
    kind: 'analysis',
    source: 'Trombone sample.wav',
    durationSeconds: PREVIEW_DURATION,
    tracks: buildTracks([
      [146.8, 0.8, 22, 0.2, 0, 1],
      [220, 1.1, 18, 1, 0, 1],
      [293.7, 0.7, 20, 1.8, 0, 1],
      [440, 0.9, 24, 2.6, 0, 1],
      [587.3, 0.5, 16, 3.4, 0, 1],
    ]),
  },
  {
    id: 'bell-attack',
    name: 'Bell Attack',
    kind: 'region',
    source: 'Bell Analysis · 0.4–3.2 s',
    durationSeconds: 2.8,
    tracks: buildTracks([
      [196, 1.2, 10, 0.3, 0, 1],
      [392, 0.4, 13, 1.3, 0, 1],
      [587.3, -0.7, 18, 2.5, 0, 1],
      [784, -1.1, 20, 3.2, 0, 1],
    ]),
  },
  {
    id: 'frame-01',
    name: 'Extracted Frame 01',
    kind: 'frame',
    source: 'Bell Analysis · 2.4 s',
    durationSeconds: 0,
    tracks: buildTracks([
      [196, 0, 0, 0, 0.5, 0.5],
      [293.7, 0, 0, 1, 0.5, 0.5],
      [392, 0, 0, 2, 0.5, 0.5],
      [587.3, 0, 0, 3, 0.5, 0.5],
      [784, 0, 0, 4, 0.5, 0.5],
      [987.8, 0, 0, 5, 0.5, 0.5],
    ]),
  },
  {
    id: 'bell-morph',
    name: 'Bell → Trombone Morph',
    kind: 'morph',
    source: 'Bell Attack + Trombone Analysis',
    durationSeconds: PREVIEW_DURATION,
    tracks: buildTracks([
      [164.8, 0.7, 14, 0.2, 0, 1],
      [246.9, -0.2, 17, 0.9, 0, 1],
      [329.6, 0.5, 16, 1.6, 0, 1],
      [392, 0.2, 21, 2.3, 0, 1],
      [493.9, -0.3, 19, 3, 0, 1],
      [659.3, 0.4, 18, 3.7, 0, 1],
      [880, -0.5, 22, 4.4, 0, 1],
    ]),
  },
]

const materialGroups: Array<{ label: string; kind: MaterialKind }> = [
  { label: 'Analyses', kind: 'analysis' },
  { label: 'Extracted Regions', kind: 'region' },
  { label: 'Extracted Frames', kind: 'frame' },
  { label: 'Morph Materials', kind: 'morph' },
]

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

function frequencyToY(frequencyHz: number) {
  const boundedFrequency = Math.max(MIN_FREQUENCY, Math.min(MAX_FREQUENCY, frequencyHz))
  const normalized =
    (Math.log(boundedFrequency) - Math.log(MIN_FREQUENCY)) /
    (Math.log(MAX_FREQUENCY) - Math.log(MIN_FREQUENCY))
  return PLOT_BOTTOM - normalized * (PLOT_BOTTOM - PLOT_TOP)
}

function frequencyFromY(y: number) {
  const normalized = (y - PLOT_TOP) / (PLOT_BOTTOM - PLOT_TOP)
  return MIN_FREQUENCY * (MAX_FREQUENCY / MIN_FREQUENCY) ** (1 - normalized)
}

function selectionFromPoints(start: CanvasPoint, end: CanvasPoint): RegionSelection {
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
  const timeRange = PLOT_RIGHT - PLOT_LEFT
  return {
    startTimeSeconds: ((left - PLOT_LEFT) / timeRange) * PREVIEW_DURATION,
    endTimeSeconds: ((right - PLOT_LEFT) / timeRange) * PREVIEW_DURATION,
    minFrequencyHz: frequencyFromY(bottom),
    maxFrequencyHz: frequencyFromY(top),
  }
}

function selectionGeometry(selection: RegionSelection) {
  const timeRange = PLOT_RIGHT - PLOT_LEFT
  const x = PLOT_LEFT + (selection.startTimeSeconds / PREVIEW_DURATION) * timeRange
  const right = PLOT_LEFT + (selection.endTimeSeconds / PREVIEW_DURATION) * timeRange
  const y = frequencyToY(selection.maxFrequencyHz)
  const bottom = frequencyToY(selection.minFrequencyHz)
  return { x, y, width: right - x, height: bottom - y }
}

function frequencyAt(track: Track, position: number) {
  const vibrato = Math.sin(position * Math.PI * 8 + track.phase) * (track.vibratoCents / 100)
  const drift = track.driftSemitones * (position - 0.5)
  return track.centerHz * 2 ** ((vibrato + drift) / 12)
}

function trackPath(track: Track) {
  const samples = 48
  return Array.from({ length: samples + 1 }, (_, index) => {
    const position = track.start + (track.end - track.start) * (index / samples)
    const x = PLOT_LEFT + position * (PLOT_RIGHT - PLOT_LEFT)
    const y = frequencyToY(frequencyAt(track, position))
    return `${index === 0 ? 'M' : 'L'} ${x.toFixed(2)} ${y.toFixed(2)}`
  }).join(' ')
}

function pitchName(frequencyHz: number) {
  const midi = 69 + 12 * Math.log2(frequencyHz / 440)
  const nearestMidi = Math.round(midi)
  const cents = Math.round((midi - nearestMidi) * 100)
  const name = `${noteNames[(nearestMidi % 12 + 12) % 12]}${Math.floor(nearestMidi / 12) - 1}`
  return { name, cents }
}

function App() {
  const [activeId, setActiveId] = useState('bell-morph')
  const [referenceIds, setReferenceIds] = useState(['bell-analysis', 'trombone-analysis'])
  const [layers, setLayers] = useState(initialLayers)
  const [playhead, setPlayhead] = useState(0.3)
  const [markers, setMarkers] = useState<Marker[]>([
    { id: 1, label: 'A', position: 0.22 },
    { id: 2, label: 'B', position: 0.61 },
  ])
  const [labelMode, setLabelMode] = useState<'pitch' | 'frequency'>('pitch')
  const [inspectorVisible, setInspectorVisible] = useState(true)
  const [layersOpen, setLayersOpen] = useState(false)
  const [hoveredTrack, setHoveredTrack] = useState<HoveredTrack | null>(null)
  const [regionSelection, setRegionSelection] = useState<RegionSelection | null>(null)
  const [selectionPreview, setSelectionPreview] = useState<RegionSelection | null>(null)
  const [notice, setNotice] = useState('')
  const noticeTimeout = useRef<number | undefined>(undefined)
  const selectionDrag = useRef<SelectionDrag | null>(null)

  const activeMaterial = materials.find((material) => material.id === activeId) ?? materials[0]
  const referenceMaterials = materials.filter(
    (material) => referenceIds.includes(material.id) && material.id !== activeMaterial.id,
  )

  function announce(message: string) {
    setNotice(message)
    window.clearTimeout(noticeTimeout.current)
    noticeTimeout.current = window.setTimeout(() => setNotice(''), 2600)
  }

  function selectMaterial(materialId: string) {
    setActiveId(materialId)
    setReferenceIds((current) => current.filter((id) => id !== materialId))
    setHoveredTrack(null)
    setRegionSelection(null)
    setSelectionPreview(null)
    selectionDrag.current = null
  }

  function toggleReference(materialId: string) {
    setReferenceIds((current) =>
      current.includes(materialId)
        ? current.filter((id) => id !== materialId)
        : [...current, materialId],
    )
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
    if (event.button !== 0 || !event.isPrimary) return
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
      setSelectionPreview(selectionFromPoints(drag.start, point))
    }
  }

  function finishCanvasPointer(event: ReactPointerEvent<SVGSVGElement>) {
    const drag = selectionDrag.current
    if (!drag || drag.pointerId !== event.pointerId) return
    const point = canvasPoint(event)
    selectionDrag.current = null
    setSelectionPreview(null)
    if (drag.moved) {
      setRegionSelection(selectionFromPoints(drag.start, point))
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
    const position = Math.max(track.start, Math.min(track.end, (x - PLOT_LEFT) / (PLOT_RIGHT - PLOT_LEFT)))
    setHoveredTrack({
      track,
      x,
      y: frequencyToY(frequencyAt(track, position)),
      frequencyHz: frequencyAt(track, position),
    })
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
    ) {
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

    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault()
      const direction = event.key === 'ArrowLeft' ? -1 : 1
      if (event.shiftKey) {
        const orderedMarkers = [...markers].sort((a, b) => a.position - b.position)
        const targetMarker =
          direction < 0
            ? [...orderedMarkers].reverse().find((marker) => marker.position < playhead - 0.001)
            : orderedMarkers.find((marker) => marker.position > playhead + 0.001)
        if (targetMarker) setPlayhead(targetMarker.position)
        return
      }
      setPlayhead((position) => Math.max(0, Math.min(1, position + direction * 0.0125)))
      return
    }

    if ((event.key === ' ' || event.code === 'Space') && !event.repeat) {
      event.preventDefault()
      if (event.shiftKey) {
        // TODO: Implement per docs/SPIVAC User Workflow Specification Draft.md section 5.
        announce('Play from beginning is not available yet.')
      } else {
        // TODO: Implement per docs/SPIVAC User Workflow Specification Draft.md section 5.
        announce('Playback is not available yet.')
      }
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
      // TODO: Implement per docs/SPIVAC User Workflow Specification Draft.md section 5.
      announce('Freeze audition is not available yet.')
      return
    }

    if (event.key.toLowerCase() === 'x' && !event.metaKey && !event.ctrlKey && !event.altKey) {
      if (regionSelection) {
        // TODO: Connect region extraction per docs/SPIVAC User Workflow Specification Draft.md section 7.
        announce('Region extraction is not available yet.')
      } else {
        // TODO: Connect frame extraction per docs/SPIVAC User Workflow Specification Draft.md section 6.
        announce('Frame extraction is not available yet.')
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

  const activeColor = '#78d8ed'
  const displayedSelection = selectionPreview ?? regionSelection
  const selectedGeometry = displayedSelection ? selectionGeometry(displayedSelection) : null
  const referenceById = new Map(referenceMaterials.map((material, index) => [
    material.id,
    referenceColors[index % referenceColors.length],
  ]))
  const playheadPosition = `calc(8.5% + ${playhead * 89.5}%)`
  const label = hoveredTrack ? pitchName(hoveredTrack.frequencyHz) : null
  const hoverLabelText =
    labelMode === 'pitch' && label
      ? `${label.name}${Math.abs(label.cents) <= 3 ? '' : ` ${label.cents > 0 ? '+' : ''}${label.cents} cents`}`
      : hoveredTrack
        ? `${hoveredTrack.frequencyHz.toFixed(1)} Hz`
        : ''
  const hoverLabelWidth = labelMode === 'pitch' ? 126 : 100
  const hoverLabelX = hoveredTrack
    ? Math.max(PLOT_LEFT + 8, Math.min(hoveredTrack.x + 14, PLOT_RIGHT - hoverLabelWidth))
    : 0
  const hoverLabelY = hoveredTrack ? Math.max(PLOT_TOP + 18, Math.min(hoveredTrack.y - 16, PLOT_BOTTOM - 8)) : 0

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
          <span className="project-name">Untitled composition</span>
          <span className="preview-pill">PREVIEW</span>
        </div>
        <div className="topbar-actions">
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
                <div>
                  <span className="eyebrow">DISPLAY</span>
                  <h2>Layers</h2>
                </div>
                <button className="close-button" onClick={() => setLayersOpen(false)} aria-label="Close layers">
                  ×
                </button>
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
                      <span>{layer.label}</span>
                      <span className="switch-track"><span /></span>
                    </button>
                  ))}
                </section>
              ))}
              <p className="layer-note">Analysis and diagnostic overlays are display-only placeholders in this preview.</p>
            </div>
          )}
        </div>
      </header>

      <div className="workbench" onClick={() => layersOpen && setLayersOpen(false)}>
        <aside className="material-browser">
          <div className="panel-heading browser-heading">
            <div>
              <span className="eyebrow">WORKSPACE</span>
              <h1>Materials</h1>
            </div>
            <button className="small-icon-button" aria-label="Material browser options" title="Material browser">
              ···
            </button>
          </div>
          <div className="browser-scroll">
            {materialGroups.map((group) => {
              const groupMaterials = materials.filter((material) => material.kind === group.kind)
              return (
                <section className="material-group" key={group.kind}>
                  <div className="material-group-heading">
                    <span>{group.label}</span>
                    <span className="item-count">{String(groupMaterials.length).padStart(2, '0')}</span>
                  </div>
                  <div className="material-list">
                    {groupMaterials.map((material) => {
                      const isActive = material.id === activeMaterial.id
                      const isReference = referenceIds.includes(material.id) && !isActive
                      return (
                        <div
                          className={`material-row ${isActive ? 'is-selected' : ''} ${isReference ? 'is-reference' : ''}`}
                          key={material.id}
                        >
                          <button
                            className="material-select"
                            onClick={() => selectMaterial(material.id)}
                            aria-current={isActive ? 'true' : undefined}
                            title={`Set ${material.name} as active material`}
                          >
                            <span className={`material-symbol material-${material.kind}`} aria-hidden="true">
                              {material.kind === 'analysis' ? '∿' : material.kind === 'region' ? '⌗' : material.kind === 'frame' ? '◇' : '⇄'}
                            </span>
                            <span className="material-text">
                              <span className="material-name">{material.name}</span>
                              <span className="material-source">{material.source}</span>
                            </span>
                            {isActive && <span className="active-indicator" aria-label="Active material" />}
                          </button>
                          {!isActive && (
                            <button
                              className={`reference-button ${isReference ? 'is-on' : ''}`}
                              onClick={() => toggleReference(material.id)}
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
                  </div>
                </section>
              )
            })}
          </div>
          <div className="browser-footer">
            <span className="preview-dot" />
            <span>Sample materials for UI preview</span>
          </div>
        </aside>

        <main className="studio">
          <section className="canvas-section" aria-label="Spectral workspace">
            <div className="canvas-toolbar">
              <div className="canvas-title">
                <span className="canvas-live-dot" />
                <span className="canvas-material-name">{activeMaterial.name}</span>
                <span className="canvas-kind">{activeMaterial.kind}</span>
              </div>
              <div className="canvas-tools">
                <span className="canvas-time">{(playhead * PREVIEW_DURATION).toFixed(2)} <span>s</span></span>
                <span className="tool-divider" />
                <button
                  className="label-mode-button"
                  onClick={() => setLabelMode((current) => (current === 'pitch' ? 'frequency' : 'pitch'))}
                  title="Toggle label mode · Tab"
                  aria-label={`Switch to ${labelMode === 'pitch' ? 'frequency' : 'pitch'} labels`}
                >
                  <span className="label-mode-symbol" aria-hidden="true">{labelMode === 'pitch' ? '♮' : 'Hz'}</span>
                  {labelMode === 'pitch' ? 'Pitch labels' : 'Frequency labels'}
                  <kbd>Tab</kbd>
                </button>
              </div>
            </div>

            <div className="canvas-plot">
              <svg
                className="spectral-svg"
                viewBox="0 0 1000 560"
                preserveAspectRatio="none"
                role="img"
                aria-label={`Spectral canvas for ${activeMaterial.name}; time on the horizontal axis and frequency on the vertical axis`}
                onPointerDown={beginCanvasPointer}
                onPointerMove={moveCanvasPointer}
                onPointerUp={finishCanvasPointer}
                onPointerCancel={cancelCanvasPointer}
              >
                <defs>
                  <linearGradient id="active-track-glow" x1="0" x2="0" y1="0" y2="1">
                    <stop offset="0%" stopColor={activeColor} stopOpacity="0.11" />
                    <stop offset="100%" stopColor={activeColor} stopOpacity="0" />
                  </linearGradient>
                  <clipPath id="plot-clip">
                    <rect x={PLOT_LEFT} y={PLOT_TOP} width={PLOT_RIGHT - PLOT_LEFT} height={PLOT_BOTTOM - PLOT_TOP} />
                  </clipPath>
                </defs>
                <rect x={PLOT_LEFT} y={PLOT_TOP} width={PLOT_RIGHT - PLOT_LEFT} height={PLOT_BOTTOM - PLOT_TOP} fill="url(#active-track-glow)" />

                {[55, 110, 220, 440, 880, 1320].map((frequency) => {
                  const y = frequencyToY(frequency)
                  return (
                    <g key={frequency}>
                      <line className="frequency-grid-line" x1={PLOT_LEFT} x2={PLOT_RIGHT} y1={y} y2={y} />
                      <text className="frequency-axis-label" x={PLOT_LEFT - 12} y={y + 4} textAnchor="end">
                        {frequency >= 1000 ? `${(frequency / 1000).toFixed(frequency === 1000 ? 0 : 1)}k` : frequency}
                      </text>
                    </g>
                  )
                })}

                {layers.pitchGrid &&
                  pitchGridFrequencies.map((frequency) => (
                    <line
                      className="pitch-grid-line"
                      key={`pitch-${frequency}`}
                      x1={PLOT_LEFT}
                      x2={PLOT_RIGHT}
                      y1={frequencyToY(frequency)}
                      y2={frequencyToY(frequency)}
                    />
                  ))}

                {[0, 0.25, 0.5, 0.75, 1].map((position) => {
                  const x = PLOT_LEFT + position * (PLOT_RIGHT - PLOT_LEFT)
                  return (
                    <g key={position}>
                      <line className="time-grid-line" x1={x} x2={x} y1={PLOT_TOP} y2={PLOT_BOTTOM} />
                      <text className="time-axis-label" x={x} y={PLOT_BOTTOM + 24} textAnchor="middle">
                        {(position * PREVIEW_DURATION).toFixed(position === 0 || position === 1 ? 0 : 1)}s
                      </text>
                    </g>
                  )
                })}

                <text className="axis-title" transform="translate(22 286) rotate(-90)" textAnchor="middle">FREQUENCY</text>
                <text className="axis-title" x={(PLOT_LEFT + PLOT_RIGHT) / 2} y="553" textAnchor="middle">TIME</text>

                <g clipPath="url(#plot-clip)">
                  {layers.referenceMaterials &&
                    referenceMaterials.map((material) => (
                      <g key={material.id} className="reference-tracks">
                        {material.kind === 'frame'
                          ? material.tracks.map((track) => (
                              <circle
                                key={track.id}
                                cx={PLOT_LEFT + 0.5 * (PLOT_RIGHT - PLOT_LEFT)}
                                cy={frequencyToY(track.centerHz)}
                                r="3"
                                fill={referenceById.get(material.id)}
                                fillOpacity="0.25"
                              />
                            ))
                          : material.tracks.map((track) => (
                              <path
                                key={track.id}
                                d={trackPath(track)}
                                fill="none"
                                stroke={referenceById.get(material.id)}
                                strokeWidth="1.5"
                                strokeOpacity="0.25"
                                strokeLinecap="round"
                                vectorEffect="non-scaling-stroke"
                              />
                            ))}
                      </g>
                    ))}

                  {activeMaterial.kind === 'frame' ? (
                    activeMaterial.tracks.map((track) => {
                      const x = PLOT_LEFT + track.start * (PLOT_RIGHT - PLOT_LEFT)
                      const y = frequencyToY(track.centerHz)
                      return (
                        <g key={track.id}>
                          <circle className="frame-partial-halo" cx={x} cy={y} r="8" />
                          <circle className="frame-partial" cx={x} cy={y} r="3.5" />
                        </g>
                      )
                    })
                  ) : (
                    activeMaterial.tracks.map((track) => (
                      <g key={track.id}>
                        <path
                          d={trackPath(track)}
                          fill="none"
                          stroke={hoveredTrack?.track.id === track.id ? '#f5fbfc' : activeColor}
                          strokeWidth={hoveredTrack?.track.id === track.id ? '2.7' : '1.8'}
                          strokeOpacity="0.94"
                          strokeLinecap="round"
                          vectorEffect="non-scaling-stroke"
                        />
                        <path
                          d={trackPath(track)}
                          fill="none"
                          stroke="transparent"
                          strokeWidth="16"
                          pointerEvents="stroke"
                          onPointerMove={(event) => updateHoveredTrack(event, track)}
                          onPointerLeave={() => setHoveredTrack(null)}
                        />
                        {layers.observationPoints &&
                          Array.from({ length: 10 }, (_, index) => {
                            const position = track.start + ((track.end - track.start) * index) / 9
                            return (
                              <circle
                                className="observation-point"
                                key={`${track.id}-${index}`}
                                cx={PLOT_LEFT + position * (PLOT_RIGHT - PLOT_LEFT)}
                                cy={frequencyToY(frequencyAt(track, position))}
                                r="2.2"
                              />
                            )
                          })}
                        {layers.trackIds && (
                          <text
                            className="track-id-label"
                            x={PLOT_LEFT + track.start * (PLOT_RIGHT - PLOT_LEFT) + 8}
                            y={frequencyToY(frequencyAt(track, track.start)) - 8}
                          >
                            {track.id.replace('track-', 'T')}
                          </text>
                        )}
                      </g>
                    ))
                  )}
                  {selectedGeometry && (
                    <rect
                      className="region-selection"
                      x={selectedGeometry.x}
                      y={selectedGeometry.y}
                      width={selectedGeometry.width}
                      height={selectedGeometry.height}
                      pointerEvents="none"
                    />
                  )}
                  <line
                    className="canvas-playhead"
                    x1={PLOT_LEFT + playhead * (PLOT_RIGHT - PLOT_LEFT)}
                    x2={PLOT_LEFT + playhead * (PLOT_RIGHT - PLOT_LEFT)}
                    y1={PLOT_TOP}
                    y2={PLOT_BOTTOM}
                  />
                </g>
                {hoveredTrack && layers.pitchLabels && (
                  <g className="hover-label" pointerEvents="none">
                    <rect
                      x={hoverLabelX}
                      y={hoverLabelY - (labelMode === 'pitch' && label && Math.abs(label.cents) > 3 ? 17 : 0)}
                      width={hoverLabelWidth}
                      height={labelMode === 'pitch' && label && Math.abs(label.cents) > 3 ? 40 : 25}
                      rx="5"
                    />
                    {labelMode === 'pitch' && label && Math.abs(label.cents) > 3 ? (
                      <>
                        <text className="hover-label-note" x={hoverLabelX + 10} y={hoverLabelY - 1}>{label.name}</text>
                        <text className="hover-label-cents" x={hoverLabelX + 10} y={hoverLabelY + 13}>
                          {label.cents > 0 ? '+' : ''}{label.cents} cents
                        </text>
                      </>
                    ) : (
                      <text className="hover-label-frequency" x={hoverLabelX + 10} y={hoverLabelY + 16}>
                        {hoverLabelText}
                      </text>
                    )}
                  </g>
                )}
              </svg>
            </div>

            <div className="canvas-caption">
              <span className="caption-mark" />
              <span>Illustrative preview data · trajectories are not connected to an analysis yet</span>
              <span className="caption-separator" />
              <span>{referenceMaterials.length} references</span>
            </div>
          </section>

          <Timeline
            markers={markers}
            playhead={playhead}
            playheadPosition={playheadPosition}
            selection={displayedSelection}
            onSeek={setPlayhead}
          />
        </main>

        {inspectorVisible && (
          <aside className="inspector-panel">
            <div className="panel-heading inspector-heading">
              <div>
                <span className="eyebrow">DETAILS</span>
                <h2>Inspector</h2>
              </div>
              <button
                className="small-icon-button"
                aria-label="Hide inspector"
                title="Hide Inspector · I"
                onClick={() => setInspectorVisible(false)}
              >
                ×
              </button>
            </div>
            <div className="inspector-content">
              <div className="inspector-material-icon">
                {activeMaterial.kind === 'morph' ? '⇄' : activeMaterial.kind === 'frame' ? '◇' : '∿'}
              </div>
              <span className="inspector-type">{activeMaterial.kind}</span>
              <h3>{activeMaterial.name}</h3>
              <p className="inspector-source">{activeMaterial.source}</p>

              {regionSelection && (
                <>
                  <div className="inspector-divider" />
                  <div className="metadata-section selection-metadata">
                    <span className="eyebrow">SELECTION</span>
                    <MetadataRow label="Start Time" value={`${regionSelection.startTimeSeconds.toFixed(2)} s`} />
                    <MetadataRow label="End Time" value={`${regionSelection.endTimeSeconds.toFixed(2)} s`} />
                    <MetadataRow label="Min Frequency" value={`${regionSelection.minFrequencyHz.toFixed(1)} Hz`} />
                    <MetadataRow label="Max Frequency" value={`${regionSelection.maxFrequencyHz.toFixed(1)} Hz`} />
                    <MetadataRow label="Tracks Intersecting" value="TODO" />
                    <MetadataRow label="Observations Intersecting" value="TODO" />
                    <p className="selection-metadata-note">Intersection counts require analysis data.</p>
                  </div>
                </>
              )}

              <div className="inspector-divider" />
              <div className="metadata-section">
                <span className="eyebrow">MATERIAL</span>
                <MetadataRow label="Type" value={activeMaterial.kind} />
                <MetadataRow label="Tracks" value={`${activeMaterial.tracks.length} (preview)`} />
                <MetadataRow
                  label="Duration"
                  value={activeMaterial.kind === 'frame' ? 'Single frame' : `${activeMaterial.durationSeconds.toFixed(1)} s`}
                />
              </div>
              <div className="inspector-divider" />
              <div className="metadata-section">
                <span className="eyebrow">REFERENCES</span>
                {referenceMaterials.length ? (
                  referenceMaterials.map((material, index) => (
                    <div className="reference-chip" key={material.id}>
                      <span className="reference-swatch" style={{ backgroundColor: referenceColors[index % referenceColors.length] }} />
                      <span>{material.name}</span>
                      <span className="reference-opacity">25%</span>
                    </div>
                  ))
                ) : (
                  <p className="empty-note">No reference materials selected.</p>
                )}
              </div>
              <div className="inspector-note">
                <span className="note-icon">i</span>
                <p>Preview metadata only. Select a material in the browser to make it active.</p>
              </div>
            </div>
          </aside>
        )}
      </div>

      <footer className="statusbar">
        <div className="status-left">
          <span className="status-indicator" />
          <span>Preview workspace</span>
          <span className="status-dot">·</span>
          <span>Changes are not saved</span>
        </div>
        <div className="keyboard-hints">
          <span><kbd>Space</kbd> Play</span>
          <span><kbd>F</kbd> Freeze</span>
          <span><kbd>M</kbd> Mark</span>
          <span><kbd>X</kbd> Extract</span>
          <span><kbd>Esc</kbd> Clear region</span>
          <span><kbd>I</kbd> Inspector</span>
        </div>
      </footer>

      {notice && <div className="toast-notice" role="status">{notice}</div>}
    </div>
  )
}

function MetadataRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="metadata-row">
      <span>{label}</span>
      <span>{value}</span>
    </div>
  )
}

function Timeline({
  markers,
  playhead,
  playheadPosition,
  selection,
  onSeek,
}: {
  markers: Marker[]
  playhead: number
  playheadPosition: string
  selection: RegionSelection | null
  onSeek: (position: number) => void
}) {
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
        <div className="timeline-title">
          <span className="eyebrow">ARRANGEMENT</span>
          <span>Timeline</span>
        </div>
        <div className="timeline-readout">{(playhead * PREVIEW_DURATION).toFixed(2)} <span>/ 8.00 s</span></div>
      </div>
      <div className="timeline-ruler" onPointerDown={seek} role="slider" aria-label="Playhead position" aria-valuemin={0} aria-valuemax={8} aria-valuenow={Number((playhead * PREVIEW_DURATION).toFixed(2))} tabIndex={0}>
        {selection && (
          <span
            className="timeline-region-selection"
            style={{
              left: `calc(8.5% + ${(selection.startTimeSeconds / PREVIEW_DURATION) * 89.5}%)`,
              width: `${((selection.endTimeSeconds - selection.startTimeSeconds) / PREVIEW_DURATION) * 89.5}%`,
            }}
            aria-hidden="true"
          />
        )}
        <div className="timeline-track" />
        {[0, 0.25, 0.5, 0.75, 1].map((position) => (
          <span className="timeline-tick" key={position} style={{ left: `calc(8.5% + ${position * 89.5}%)` }}>
            <span>{(position * PREVIEW_DURATION).toFixed(position === 0 || position === 1 ? 0 : 1)}s</span>
          </span>
        ))}
        {markers.map((marker) => (
          <span
            className="timeline-marker"
            key={marker.id}
            style={{ left: `calc(8.5% + ${marker.position * 89.5}%)` }}
            title={`Marker ${marker.label} · ${(marker.position * PREVIEW_DURATION).toFixed(2)} s`}
          >
            <span className="marker-stem" />
            <span className="marker-label">{marker.label}</span>
          </span>
        ))}
        <span className="timeline-playhead" style={{ left: playheadPosition }} aria-hidden="true">
          <span />
        </span>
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
