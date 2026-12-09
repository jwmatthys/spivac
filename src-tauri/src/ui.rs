use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use spivac::analysis::AnalysisStore;
use spivac::analysis_engine::{
    convert_to_persistable_analysis, detect_peaks, load_wav, track_peaks,
    AnalysisConversionParameters, AnalysisEngine, AnalysisParameters as EngineAnalysisParameters,
    PeakDetectionParameters, TrackingParameters, WindowFunction,
};
use spivac::domain::{
    Analysis, AnalysisId, AudioSource, Branch, BranchId, Command, CommandId, ComparisonSlots,
    Extensions, FormatVersion, FreezeResolution, FrequencyTransformMode, History, LayerId,
    LayerRevision, LayerRevisionId, MaterialKind, NodeId, PlaybackMode, PlaybackState,
    ProjectRevision, ProjectRevisionId, QuantizationScale, Session, SessionId, SessionMetadata,
    SourceId, SourceLocation, Transformation, TransformationNode, WorkspaceRevision,
    WorkspaceRevisionId,
};
use spivac::evaluation::{ComputedView, Evaluator};
use spivac::exposure;
use spivac::session::{save, ArchiveAssets, AssetSource, LoadedSession, SessionError, Validate};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;
use tempfile::TempDir;

#[derive(Default)]
pub struct UiState(Arc<Mutex<Option<OpenSession>>>);

struct OpenSession {
    path: PathBuf,
    temporary_directory: Option<TempDir>,
    loaded: LoadedSession,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOverview {
    pub session_name: String,
    pub path: String,
    pub is_saved: bool,
    pub materials: Vec<MaterialSummary>,
    pub frame_extraction_supported: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialSummary {
    pub id: String,
    pub name: String,
    pub category: String,
    pub source_name: String,
    pub duration_seconds: f64,
    pub track_count: usize,
    pub observation_count: Option<usize>,
    pub frame_time_seconds: Option<f64>,
    pub creation_method: String,
    pub created_from: Vec<String>,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialView {
    pub is_static: bool,
    pub time_start_seconds: f64,
    pub time_end_seconds: f64,
    pub duration_seconds: f64,
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
    pub track_count: usize,
    pub observation_count: usize,
    pub exposure_max: usize,
    pub frames: Vec<ViewFrame>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedAudition {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub frozen_view: Option<MaterialView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewFrame {
    pub time_seconds: f64,
    pub observations: Vec<ViewObservation>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewObservation {
    pub frequency_hz: f64,
    pub amplitude: f64,
    pub track_id: Option<String>,
    pub exposure_id: Option<String>,
    pub exposure_rank: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractionResult {
    pub overview: SessionOverview,
    pub material_id: String,
}

const DELETED_MATERIALS: &str = "spivac.ui.deleted_materials";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionBounds {
    pub time_start_seconds: f64,
    pub time_end_seconds: f64,
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RegionOperation {
    FrequencyTransform {
        mode: RegionFrequencyMode,
        amount: f64,
        pivot_hz: Option<f64>,
    },
    QuantizeToScale {
        scale: QuantizationScale,
        root_frequency_hz: f64,
    },
    HarmonicStretch {
        fundamental_hz: f64,
        stretch_ratio: f64,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionFrequencyMode {
    Additive,
    Multiplicative,
    Exponential,
}

#[tauri::command]
pub fn open_session(path: String, state: State<'_, UiState>) -> Result<SessionOverview, String> {
    let path = PathBuf::from(path);
    let loaded = LoadedSession::open(&path).map_err(display_error)?;
    let overview = session_overview(&loaded, &path, true).map_err(display_error)?;
    *state.0.lock().map_err(display_error)? = Some(OpenSession {
        path,
        temporary_directory: None,
        loaded,
    });
    Ok(overview)
}

#[tauri::command]
pub async fn open_audio(
    path: String,
    state: State<'_, UiState>,
) -> Result<SessionOverview, String> {
    let audio_path = PathBuf::from(path);
    let (temporary_directory, session_path, loaded, overview) =
        tauri::async_runtime::spawn_blocking(move || create_audio_workspace(&audio_path))
            .await
            .map_err(display_error)??;
    *state.0.lock().map_err(display_error)? = Some(OpenSession {
        path: session_path,
        temporary_directory: Some(temporary_directory),
        loaded,
    });
    Ok(overview)
}

#[tauri::command]
pub fn save_session_as(path: String, state: State<'_, UiState>) -> Result<SessionOverview, String> {
    let path = session_file_path(PathBuf::from(path))?;
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    save_open_session_as(open, path)
}

#[tauri::command]
pub fn reload_session(state: State<'_, UiState>) -> Result<SessionOverview, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    open.loaded = loaded;
    Ok(overview)
}

#[tauri::command]
pub fn delete_material(
    material_id: String,
    state: State<'_, UiState>,
) -> Result<SessionOverview, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    delete_material_from_open_session(open, &material_id)
}

fn delete_material_from_open_session(
    open: &mut OpenSession,
    material_id: &str,
) -> Result<SessionOverview, String> {
    let overview = session_overview(&open.loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    if !overview
        .materials
        .iter()
        .any(|material| material.id == material_id)
    {
        return Err("material is not present in the workspace".into());
    }

    let mut session = open.loaded.session.clone();
    let mut deleted = deleted_materials(&session).map_err(display_error)?;
    deleted.insert(material_id.to_owned());
    session
        .extensions
        .insert(DELETED_MATERIALS.into(), serde_json::json!(deleted));
    session.session.modified_at = chrono::Utc::now().fixed_offset();
    session.validate().map_err(display_error)?;
    save(&open.path, &session, &open.loaded.assets()).map_err(display_error)?;
    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    open.loaded = loaded;
    Ok(overview)
}

#[tauri::command]
pub fn get_material_view(
    material_id: String,
    state: State<'_, UiState>,
) -> Result<MaterialView, String> {
    let guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_ref().ok_or("no session is open")?;
    let mut session = open.loaded.session.clone();
    let target = resolve_material_node(&mut session, &material_id).map_err(display_error)?;
    evaluate_material(&open.loaded, &session, &target).map_err(display_error)
}

#[tauri::command]
pub async fn render_material(
    material_id: String,
    start_seconds: f64,
    freeze: bool,
    exposure_count: usize,
    state: State<'_, UiState>,
) -> Result<RenderedAudition, String> {
    let open_state = Arc::clone(&state.0);
    tauri::async_runtime::spawn_blocking(move || {
        let (computed, source_kind) = {
            let guard = open_state.lock().map_err(display_error)?;
            let open = guard.as_ref().ok_or("no session is open")?;
            evaluate_exposed_for_audition(
                open,
                &material_id,
                start_seconds,
                freeze,
                exposure_count,
            )?
        };
        let pcm = spivac::rendering::render_material(&computed, start_seconds)?;
        Ok(RenderedAudition {
            sample_rate: pcm.sample_rate,
            samples: pcm.samples,
            frozen_view: if freeze {
                Some(adapt_view_for_source(&computed, source_kind)?)
            } else {
                None
            },
        })
    })
    .await
    .map_err(display_error)?
}

fn evaluate_exposed_for_audition(
    open: &OpenSession,
    material_id: &str,
    start_seconds: f64,
    freeze: bool,
    exposure_count: usize,
) -> Result<(ComputedView, MaterialKind), String> {
    let source = evaluate_for_audition(open, material_id, start_seconds, false)?;
    exposure::validate_count(&source, exposure_count)?;
    let audition = if freeze && source.kind == MaterialKind::Temporal {
        evaluate_for_audition(open, material_id, start_seconds, true)?
    } else {
        Arc::clone(&source)
    };
    Ok((
        exposure::filter(&audition, source.kind, exposure_count)?,
        source.kind,
    ))
}

fn evaluate_for_audition(
    open: &OpenSession,
    material_id: &str,
    start_seconds: f64,
    freeze: bool,
) -> Result<Arc<ComputedView>, String> {
    let mut session = open.loaded.session.clone();
    let input = resolve_material_node(&mut session, material_id).map_err(display_error)?;
    let input_kind = session
        .nodes
        .iter()
        .find(|node| node.id == input)
        .ok_or("material node not found")?
        .output_kind;
    let target = if freeze && input_kind == MaterialKind::Temporal {
        add_freeze_node(&open.loaded, &mut session, input, start_seconds, None)?
    } else {
        input
    };
    let stores = analysis_stores(&open.loaded, &session).map_err(display_error)?;
    let mut evaluator = Evaluator::new(&session, stores).map_err(display_error)?;
    evaluator.evaluate(&target).map_err(display_error)
}

#[tauri::command]
pub fn apply_region_operation(
    material_id: String,
    selection: Option<RegionBounds>,
    operation: RegionOperation,
    state: State<'_, UiState>,
) -> Result<ExtractionResult, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    apply_region_operation_to_session(open, &material_id, selection, operation)
}

#[tauri::command]
pub fn freeze_material(
    material_id: String,
    requested_seconds: f64,
    state: State<'_, UiState>,
) -> Result<MaterialView, String> {
    if !requested_seconds.is_finite() || requested_seconds < 0.0 {
        return Err("freeze time must be finite and non-negative".into());
    }
    let guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_ref().ok_or("no session is open")?;
    let mut session = open.loaded.session.clone();
    let input_node = resolve_material_node(&mut session, &material_id).map_err(display_error)?;
    let freeze_node_id = add_freeze_node(
        &open.loaded,
        &mut session,
        input_node,
        requested_seconds,
        None,
    )?;
    let stores = analysis_stores(&open.loaded, &session).map_err(display_error)?;
    let mut evaluator = Evaluator::new(&session, stores).map_err(display_error)?;
    let view = evaluator.evaluate(&freeze_node_id).map_err(display_error)?;
    adapt_view(&view)
}

fn add_freeze_node(
    loaded: &LoadedSession,
    session: &mut Session,
    input_node: NodeId,
    requested_seconds: f64,
    name: Option<String>,
) -> Result<NodeId, String> {
    if !requested_seconds.is_finite() || requested_seconds < 0.0 {
        return Err("frame time must be finite and non-negative".into());
    }
    if !session
        .nodes
        .iter()
        .any(|node| node.id == input_node && node.output_kind == MaterialKind::Temporal)
    {
        return Err("frame extraction requires a temporal material".into());
    }
    let stores = analysis_stores(loaded, session).map_err(display_error)?;
    let frame = {
        let mut evaluator = Evaluator::new(session, stores).map_err(display_error)?;
        evaluator
            .evaluate(&input_node)
            .map_err(display_error)?
            .frames
            .iter()
            .min_by(|left, right| {
                (left.timestamp_seconds - requested_seconds)
                    .abs()
                    .total_cmp(&(right.timestamp_seconds - requested_seconds).abs())
                    .then_with(|| left.timestamp_seconds.total_cmp(&right.timestamp_seconds))
                    .then_with(|| left.frame_index.cmp(&right.frame_index))
            })
            .map(|frame| (frame.frame_index, frame.timestamp_seconds))
            .ok_or_else(|| "cannot freeze a material with no frames".to_owned())?
    };
    let freeze_node_id = NodeId::generate();
    let mut extensions = Extensions::new();
    if let Some(name) = name {
        extensions.insert("spivac.ui.frame_name".into(), serde_json::json!(name));
    }
    session.nodes.push(TransformationNode {
        id: freeze_node_id.clone(),
        kind_version: 1,
        inputs: vec![input_node],
        enabled: true,
        output_kind: MaterialKind::Static,
        operation: Transformation::Freeze {
            requested_seconds,
            resolved_frame_index: frame.0,
            resolved_seconds: frame.1,
            resolution: FreezeResolution::NearestEarlierOnTie,
            extensions: Extensions::new(),
        },
        extensions,
    });
    Ok(freeze_node_id)
}

#[tauri::command]
pub fn extract_frame(
    material_id: String,
    requested_seconds: f64,
    state: State<'_, UiState>,
) -> Result<ExtractionResult, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    extract_frame_from_open_session(open, &material_id, requested_seconds)
}

fn extract_frame_from_open_session(
    open: &mut OpenSession,
    material_id: &str,
    requested_seconds: f64,
) -> Result<ExtractionResult, String> {
    let mut session = open.loaded.session.clone();
    let input = resolve_material_node(&mut session, material_id).map_err(display_error)?;
    // Choose the first unused name from the persisted catalog, including renamed materials.
    let existing_names: BTreeSet<_> =
        session_overview(&open.loaded, &open.path, open.temporary_directory.is_none())
            .map_err(display_error)?
            .materials
            .into_iter()
            .map(|material| material.name)
            .collect();
    let name = (1..)
        .map(|number| format!("Extracted Frame {number:02}"))
        .find(|candidate| !existing_names.contains(candidate))
        .ok_or("could not allocate a frame name")?;
    let target = add_freeze_node(
        &open.loaded,
        &mut session,
        input,
        requested_seconds,
        Some(name.clone()),
    )?;
    evaluate_material(&open.loaded, &session, &target)?;
    let now = chrono::Utc::now().fixed_offset();
    session.session.modified_at = now;
    advance_workspace_revision(
        &mut session,
        "extract_frame",
        format!("Extract {name}"),
        now,
        |_| {},
    )
    .map_err(display_error)?;
    session.validate().map_err(display_error)?;
    save(&open.path, &session, &open.loaded.assets()).map_err(display_error)?;
    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    open.loaded = loaded;
    Ok(ExtractionResult {
        overview,
        material_id: format!("node:{target}"),
    })
}

#[tauri::command]
pub fn extract_region(
    material_id: String,
    time_start_seconds: f64,
    time_end_seconds: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
    state: State<'_, UiState>,
) -> Result<ExtractionResult, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    extract_region_from_open_session(
        open,
        &material_id,
        time_start_seconds,
        time_end_seconds,
        min_frequency_hz,
        max_frequency_hz,
    )
}

fn extract_region_from_open_session(
    open: &mut OpenSession,
    material_id: &str,
    time_start_seconds: f64,
    time_end_seconds: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
) -> Result<ExtractionResult, String> {
    let mut session = open.loaded.session.clone();
    let input_node = resolve_material_node(&mut session, material_id).map_err(display_error)?;
    let input_kind = session
        .nodes
        .iter()
        .find(|node| node.id == input_node)
        .ok_or("material node not found")?
        .output_kind;
    let extraction_node_id = NodeId::generate();
    let mut node_extensions = Extensions::new();
    if input_kind == MaterialKind::Static {
        node_extensions.insert("spivac.ui.material_region".into(), serde_json::json!(true));
    }
    session.nodes.push(TransformationNode {
        id: extraction_node_id.clone(),
        kind_version: 1,
        inputs: vec![input_node],
        enabled: true,
        output_kind: input_kind,
        operation: Transformation::ExtractRegion {
            time_start_seconds,
            time_end_seconds,
            min_frequency_hz,
            max_frequency_hz,
            extensions: Extensions::new(),
        },
        extensions: node_extensions,
    });

    if input_kind == MaterialKind::Static {
        evaluate_material(&open.loaded, &session, &extraction_node_id)?;
        let now = chrono::Utc::now().fixed_offset();
        session.session.modified_at = now;
        advance_workspace_revision(
            &mut session,
            "extract_region",
            "Extract region".into(),
            now,
            |_| {},
        )
        .map_err(display_error)?;
        session.validate().map_err(display_error)?;
        save(&open.path, &session, &open.loaded.assets()).map_err(display_error)?;
        let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
        let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
            .map_err(display_error)?;
        open.loaded = loaded;
        return Ok(ExtractionResult {
            overview,
            material_id: format!("node:{extraction_node_id}"),
        });
    }

    let analysis_id = AnalysisId::generate();
    let extracted = {
        let stores = analysis_stores(&open.loaded, &session).map_err(display_error)?;
        let mut evaluator = Evaluator::new(&session, stores).map_err(display_error)?;
        evaluator
            .extract_region(&extraction_node_id, analysis_id.clone())
            .map_err(display_error)?
    };

    let material_name = next_region_name(&session, &extracted.analysis);
    let mut extracted_analysis = extracted.analysis;
    extracted_analysis
        .parameters
        .insert("display_name".into(), serde_json::json!(material_name));
    if let Some(region_parameters) = extracted_analysis
        .parameters
        .get_mut("region_extraction")
        .and_then(serde_json::Value::as_object_mut)
    {
        region_parameters.insert(
            "extraction_node_id".into(),
            serde_json::json!(extraction_node_id),
        );
    }
    let source_node_id = NodeId::generate();
    let analysis_source_id = extracted_analysis.source_id.clone();
    session.analyses.push(extracted_analysis);
    session.nodes.push(TransformationNode {
        id: source_node_id,
        kind_version: 1,
        inputs: Vec::new(),
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Source {
            analysis_id: analysis_id.clone(),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });

    let now = chrono::Utc::now().fixed_offset();
    session.session.modified_at = now;
    advance_project_revision(
        &mut session,
        &analysis_id,
        &analysis_source_id,
        material_name,
        now,
    )
    .map_err(display_error)?;
    session.validate().map_err(display_error)?;

    let existing_assets = open.loaded.assets();
    let combined_assets = CombinedAssets {
        existing: existing_assets,
        additional: &extracted.assets,
    };
    save(&open.path, &session, &combined_assets).map_err(display_error)?;

    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    open.loaded = loaded;

    Ok(ExtractionResult {
        overview,
        material_id: format!("analysis:{analysis_id}"),
    })
}

fn apply_region_operation_to_session(
    open: &mut OpenSession,
    material_id: &str,
    selection: Option<RegionBounds>,
    requested_operation: RegionOperation,
) -> Result<ExtractionResult, String> {
    let mut session = open.loaded.session.clone();
    let input_node = resolve_material_node(&mut session, material_id).map_err(display_error)?;
    let input_kind = session
        .nodes
        .iter()
        .find(|node| node.id == input_node)
        .ok_or("material node not found")?
        .output_kind;
    let operation_input = if let Some(selection) = selection {
        let region_node_id = NodeId::generate();
        session.nodes.push(TransformationNode {
            id: region_node_id.clone(),
            kind_version: 1,
            inputs: vec![input_node],
            enabled: true,
            output_kind: input_kind,
            operation: Transformation::ExtractRegion {
                time_start_seconds: selection.time_start_seconds,
                time_end_seconds: selection.time_end_seconds,
                min_frequency_hz: selection.min_frequency_hz,
                max_frequency_hz: selection.max_frequency_hz,
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        });
        region_node_id
    } else {
        input_node
    };

    let (operation, operation_name, command_kind) = match requested_operation {
        RegionOperation::FrequencyTransform {
            mode,
            amount,
            pivot_hz,
        } => {
            let mode = match mode {
                RegionFrequencyMode::Additive => {
                    FrequencyTransformMode::Additive { delta_hz: amount }
                }
                RegionFrequencyMode::Multiplicative => match pivot_hz {
                    None | Some(0.0) => FrequencyTransformMode::Multiplicative { ratio: amount },
                    Some(pivot_hz) => FrequencyTransformMode::MultiplicativeAroundPivot {
                        ratio: amount,
                        pivot_hz,
                    },
                },
                RegionFrequencyMode::Exponential => FrequencyTransformMode::Exponential {
                    exponent: amount,
                    pivot_hz: pivot_hz.unwrap_or(0.0),
                },
            };
            (
                Transformation::FrequencyTransform {
                    mode,
                    selection_id: None,
                    extensions: Extensions::new(),
                },
                "Frequency Transform",
                "frequency_transform",
            )
        }
        RegionOperation::QuantizeToScale {
            scale,
            root_frequency_hz,
        } => (
            Transformation::QuantizeToScale {
                root_frequency_hz,
                scale,
                tolerance_cents: 100.0,
                selection_id: None,
                extensions: Extensions::new(),
            },
            "Quantize To Scale",
            "quantize_to_scale",
        ),
        RegionOperation::HarmonicStretch {
            fundamental_hz,
            stretch_ratio,
        } => (
            Transformation::HarmonicStretch {
                fundamental_hz,
                ratio: stretch_ratio,
                selection_id: None,
                extensions: Extensions::new(),
            },
            "Harmonic Stretch",
            "harmonic_stretch",
        ),
    };

    let operation_node_id = NodeId::generate();
    session.nodes.push(TransformationNode {
        id: operation_node_id.clone(),
        kind_version: 1,
        inputs: vec![operation_input],
        enabled: true,
        output_kind: input_kind,
        operation,
        extensions: Extensions::new(),
    });
    let stores = analysis_stores(&open.loaded, &session).map_err(display_error)?;
    let mut evaluator = Evaluator::new(&session, stores).map_err(display_error)?;
    evaluator
        .evaluate(&operation_node_id)
        .map_err(display_error)?;
    drop(evaluator);

    let now = chrono::Utc::now().fixed_offset();
    session.session.modified_at = now;
    advance_workspace_revision(
        &mut session,
        command_kind,
        format!("Apply {operation_name}"),
        now,
        |_| {},
    )
    .map_err(display_error)?;
    session.validate().map_err(display_error)?;
    save(&open.path, &session, &open.loaded.assets()).map_err(display_error)?;

    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path, open.temporary_directory.is_none())
        .map_err(display_error)?;
    open.loaded = loaded;
    Ok(ExtractionResult {
        overview,
        material_id: format!("node:{operation_node_id}"),
    })
}

fn display_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn save_open_session_as(open: &mut OpenSession, path: PathBuf) -> Result<SessionOverview, String> {
    save(&path, &open.loaded.session, &open.loaded.assets()).map_err(display_error)?;
    let loaded = LoadedSession::open(&path).map_err(display_error)?;
    let overview = session_overview(&loaded, &path, true).map_err(display_error)?;
    open.path = path;
    open.temporary_directory = None;
    open.loaded = loaded;
    Ok(overview)
}

fn session_file_path(mut path: PathBuf) -> Result<PathBuf, String> {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some(extension) if extension.eq_ignore_ascii_case("spivac") => Ok(path),
        Some(_) => Err("Session files must use the .spivac extension.".into()),
        None => {
            path.set_extension("spivac");
            Ok(path)
        }
    }
}

fn create_audio_workspace(
    audio_path: &Path,
) -> Result<(TempDir, PathBuf, LoadedSession, SessionOverview), String> {
    let audio_path = audio_path.canonicalize().map_err(display_error)?;
    let audio = load_wav(&audio_path).map_err(display_error)?;
    if audio.samples.len() < 2 {
        return Err("Audio must contain at least two samples.".into());
    }

    let fft_size = (2..=audio.samples.len().min(4096))
        .rev()
        .find(|size| size.is_power_of_two())
        .ok_or("Audio is too short to analyze.")?;
    let analysis_parameters = EngineAnalysisParameters {
        fft_size,
        hop_size: 512.min(fft_size),
        window_function: WindowFunction::Hann,
    };
    let max_frequency_hz = (audio.sample_rate_hz as f32 / 2.0).min(20_000.0);
    let peak_parameters = PeakDetectionParameters {
        min_magnitude: 1.0,
        min_frequency_hz: 20.0_f32.min(max_frequency_hz),
        max_frequency_hz,
    };
    let tracking_parameters = TrackingParameters::default();
    let mut engine = AnalysisEngine::default();
    let frames = engine
        .generate_frames(&audio, analysis_parameters)
        .map_err(display_error)?;
    let peaks = frames
        .iter()
        .map(|frame| detect_peaks(frame, peak_parameters).map_err(display_error))
        .collect::<Result<Vec<_>, _>>()?;
    let tracks = track_peaks(&frames, &peaks, tracking_parameters).map_err(display_error)?;

    let source_id = SourceId::generate();
    let analysis_id = AnalysisId::generate();
    let persistable = convert_to_persistable_analysis(
        AnalysisConversionParameters {
            analysis_id: analysis_id.clone(),
            source_id: source_id.clone(),
            sample_rate_hz: audio.sample_rate_hz,
            analysis_parameters,
            peak_detection_parameters: peak_parameters,
            tracking_parameters,
        },
        &frames,
        &peaks,
        &tracks.tracks,
    )
    .map_err(display_error)?;
    let mut audio_file = File::open(&audio_path).map_err(display_error)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = audio_file.read(&mut buffer).map_err(display_error)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let source_hash = format!("{:x}", hasher.finalize());
    let source_name = audio_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Audio filename must be valid Unicode.")?
        .to_owned();
    let session_name = audio_path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Untitled")
        .to_owned();
    let source = AudioSource {
        id: source_id.clone(),
        name: source_name,
        sample_rate_hz: u64::from(audio.sample_rate_hz),
        channels: u64::from(audio.source_channels),
        duration_samples: u64::try_from(audio.samples.len()).map_err(display_error)?,
        sha256: source_hash,
        location: SourceLocation::AbsoluteFile {
            uri: absolute_file_uri(&audio_path)?,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    };
    let mut analysis = persistable.analysis;
    analysis.parameters.insert(
        "display_name".into(),
        serde_json::json!(source.name.clone()),
    );

    let source_node_id = NodeId::generate();
    let layer_id = LayerId::generate();
    let layer_revision_id = LayerRevisionId::generate();
    let project_id = ProjectRevisionId::generate();
    let workspace_id = WorkspaceRevisionId::generate();
    let branch_id = BranchId::generate();
    let now = chrono::Utc::now().fixed_offset();
    let session = Session {
        format: "spivac-session".into(),
        version: FormatVersion {
            major: 1,
            minor: 0,
            extensions: Extensions::new(),
        },
        session: SessionMetadata {
            id: SessionId::generate(),
            name: session_name,
            created_at: now.clone(),
            modified_at: now,
            extensions: Extensions::new(),
        },
        sources: vec![source],
        analyses: vec![analysis],
        correspondence_sets: Vec::new(),
        region_matches: Vec::new(),
        nodes: vec![TransformationNode {
            id: source_node_id.clone(),
            kind_version: 1,
            inputs: Vec::new(),
            enabled: true,
            output_kind: MaterialKind::Temporal,
            operation: Transformation::Source {
                analysis_id: analysis_id.clone(),
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        }],
        selections: Vec::new(),
        layer_revisions: vec![LayerRevision {
            id: layer_revision_id.clone(),
            layer_id,
            name: "Audio Analysis".into(),
            output_node_id: source_node_id.clone(),
            baseline_node_id: source_node_id.clone(),
            visible: true,
            muted: false,
            solo: false,
            extensions: Extensions::new(),
        }],
        project_revisions: vec![ProjectRevision {
            id: project_id.clone(),
            source_ids: vec![source_id.clone()],
            analysis_ids: vec![analysis_id],
            layer_revision_ids: vec![layer_revision_id.clone()],
            selection_ids: Vec::new(),
            extensions: Extensions::new(),
        }],
        workspace_revisions: vec![WorkspaceRevision {
            id: workspace_id.clone(),
            project_revision_id: project_id.clone(),
            active_branch_id: Some(branch_id.clone()),
            branches: vec![Branch {
                id: branch_id,
                name: "Main".into(),
                head_project_revision_id: project_id.clone(),
                extensions: Extensions::new(),
            }],
            comparison_slots: ComparisonSlots {
                a: None,
                b: None,
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        }],
        commands: Vec::new(),
        history: History {
            current_workspace: workspace_id,
            undo: Vec::new(),
            redo: Vec::new(),
            extensions: Extensions::new(),
        },
        playback: Some(PlaybackState {
            mode: PlaybackMode::Original,
            source_id: Some(source_id),
            layer_id: None,
            cursor_seconds: 0.0,
            loop_range: None,
            speed: 1.0,
            comparison_side: None,
            extensions: Extensions::new(),
        }),
        extensions: Extensions::new(),
    };
    session.validate().map_err(display_error)?;

    let temporary_directory = tempfile::Builder::new()
        .prefix("spivac-workspace-")
        .tempdir()
        .map_err(display_error)?;
    let session_path = temporary_directory.path().join("workspace.spivac");
    save(&session_path, &session, &persistable.assets).map_err(display_error)?;
    let loaded = LoadedSession::open(&session_path).map_err(display_error)?;
    let overview = session_overview(&loaded, &session_path, false).map_err(display_error)?;
    Ok((temporary_directory, session_path, loaded, overview))
}

fn absolute_file_uri(path: &Path) -> Result<String, String> {
    let path = path.to_str().ok_or("Audio path must be valid Unicode.")?;
    #[cfg(windows)]
    let path = normalize_windows_audio_path(path)?;
    let path = path.replace('\\', "/");
    #[cfg(windows)]
    let path = format!("/{path}");
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(uri)
}

#[cfg(any(windows, test))]
fn normalize_windows_audio_path(path: &str) -> Result<&str, String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let bytes = path.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'\\' | b'/'))
    {
        Ok(path)
    } else {
        Err(
            "Audio must be on a local Windows drive; network and device paths are unsupported."
                .into(),
        )
    }
}

fn session_overview(
    loaded: &LoadedSession,
    path: &Path,
    is_saved: bool,
) -> Result<SessionOverview, SessionError> {
    let session = &loaded.session;
    let sources: BTreeMap<_, _> = session
        .sources
        .iter()
        .map(|source| (source.id.clone(), source))
        .collect();
    let analyses: BTreeMap<_, _> = session
        .analyses
        .iter()
        .map(|analysis| (analysis.id.clone(), analysis))
        .collect();
    let mut materials = Vec::new();

    // Materials have no per-item creation timestamp; preserve serialized order
    // within the session's analysis and graph-node collections.
    for analysis in &session.analyses {
        let source = sources.get(&analysis.source_id).ok_or_else(|| {
            SessionError::Validation(format!("missing source {}", analysis.source_id))
        })?;
        let (category, creation_method, provenance) =
            analysis_presentation(analysis, &sources, &analyses);
        let name = analysis_material_name(analysis, &category, &source.name);
        materials.push(MaterialSummary {
            id: format!("analysis:{}", analysis.id),
            name,
            category,
            source_name: source.name.clone(),
            duration_seconds: source.duration_samples as f64 / source.sample_rate_hz as f64,
            track_count: analysis.track_ids.len(),
            observation_count: None,
            frame_time_seconds: None,
            creation_method,
            created_from: provenance[..provenance.len().saturating_sub(1)].to_vec(),
            provenance,
        });
    }

    let materialized_region_nodes: BTreeSet<&str> = session
        .analyses
        .iter()
        .filter_map(|analysis| {
            analysis
                .parameters
                .get("region_extraction")?
                .get("extraction_node_id")?
                .as_str()
        })
        .collect();
    let analysis_names: BTreeMap<_, _> = session
        .analyses
        .iter()
        .filter_map(|analysis| {
            materials
                .iter()
                .find(|material| material.id == format!("analysis:{}", analysis.id))
                .map(|material| (analysis.id.clone(), material.name.clone()))
        })
        .collect();
    let region_operation_inputs: BTreeSet<&str> = session
        .nodes
        .iter()
        .filter(|node| {
            matches!(
                &node.operation,
                Transformation::FrequencyTransform { .. }
                    | Transformation::QuantizeToScale { .. }
                    | Transformation::HarmonicStretch { .. }
            )
        })
        .filter_map(|node| node.inputs.first().map(NodeId::as_str))
        .collect();
    for node in &session.nodes {
        if matches!(node.operation, Transformation::Source { .. })
            || (matches!(node.operation, Transformation::Freeze { .. })
                && frame_name(node).is_none())
            || !matches!(
                node.output_kind,
                MaterialKind::Temporal | MaterialKind::Static
            )
            || materialized_region_nodes.contains(node.id.as_str())
            || (is_internal_region(node) && region_operation_inputs.contains(node.id.as_str()))
        {
            continue;
        }
        let (category, creation_method) = node_presentation(&node.operation);
        let source_analysis = source_analysis_for_node(session, node)?;
        let source = sources.get(&source_analysis.source_id).ok_or_else(|| {
            SessionError::Validation(format!("missing source {}", source_analysis.source_id))
        })?;
        let parent_node = node
            .inputs
            .first()
            .and_then(|input| {
                session
                    .nodes
                    .iter()
                    .find(|candidate| &candidate.id == input)
            })
            .filter(|parent| !is_internal_region(parent))
            .or_else(|| {
                node.inputs
                    .first()
                    .and_then(|input| {
                        session
                            .nodes
                            .iter()
                            .find(|candidate| &candidate.id == input)
                    })
                    .and_then(|region| region.inputs.first())
                    .and_then(|input| {
                        session
                            .nodes
                            .iter()
                            .find(|candidate| &candidate.id == input)
                    })
            });
        let parent_name = parent_node
            .map(|parent| material_name_for_node(session, parent, &analysis_names))
            .unwrap_or_else(|| source.name.clone());
        materials.push(MaterialSummary {
            id: format!("node:{}", node.id),
            name: frame_name(node)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{parent_name} · {creation_method}")),
            category,
            source_name: source.name.clone(),
            // A static frame is a zero-duration spectral state, not an audio segment.
            duration_seconds: if node.output_kind == MaterialKind::Static {
                0.0
            } else {
                source.duration_samples as f64 / source.sample_rate_hz as f64
            },
            track_count: source_analysis.track_ids.len(),
            observation_count: None,
            frame_time_seconds: if node.output_kind == MaterialKind::Static {
                frame_time_for_node(session, node)
            } else {
                None
            },
            creation_method: creation_method.clone(),
            created_from: vec![parent_name.clone()],
            provenance: if node.output_kind == MaterialKind::Static && frame_name(node).is_none() {
                let mut history = parent_node
                    .map(|parent| static_provenance(session, parent, &analysis_names))
                    .unwrap_or_default();
                history.push(creation_method);
                history
            } else {
                vec![parent_name, creation_method]
            },
        });
    }

    let deleted = deleted_materials(session)?;
    materials.retain(|material| !deleted.contains(&material.id));
    Ok(SessionOverview {
        session_name: session.session.name.clone(),
        path: if is_saved {
            path.to_string_lossy().into_owned()
        } else {
            "Unsaved workspace".into()
        },
        is_saved,
        materials,
        frame_extraction_supported: true,
    })
}

fn deleted_materials(session: &Session) -> Result<BTreeSet<String>, SessionError> {
    match session.extensions.get(DELETED_MATERIALS) {
        Some(value) => serde_json::from_value(value.clone()).map_err(|error| {
            SessionError::Validation(format!("invalid deleted material catalog: {error}"))
        }),
        None => Ok(BTreeSet::new()),
    }
}

fn analysis_presentation(
    analysis: &Analysis,
    sources: &BTreeMap<SourceId, &spivac::domain::AudioSource>,
    analyses: &BTreeMap<AnalysisId, &Analysis>,
) -> (String, String, Vec<String>) {
    if analysis.backend.id == "spivac.region_extraction" {
        let source_analysis_id = analysis
            .parameters
            .get("region_extraction")
            .and_then(|value| value.get("source_analysis_id"))
            .and_then(serde_json::Value::as_str);
        let parent_name = source_analysis_id
            .and_then(|id| AnalysisId::new(id.to_owned()).ok())
            .and_then(|id| analyses.get(&id).copied())
            .map(|source| {
                source
                    .parameters
                    .get("display_name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| {
                        sources
                            .get(&source.source_id)
                            .map(|audio| audio.name.clone())
                    })
            })
            .flatten()
            .unwrap_or_else(|| {
                sources
                    .get(&analysis.source_id)
                    .map(|source| source.name.clone())
                    .unwrap_or_else(|| "Source".into())
            });
        return (
            "region".into(),
            "Extract Region".into(),
            vec![parent_name, "Extract Region".into()],
        );
    }
    if analysis.backend.id == "spivac.spectral_morph" {
        let parameters = analysis.parameters.get("spectral_morph");
        let source = parameters
            .and_then(|value| value.get("source_analysis_id"))
            .and_then(serde_json::Value::as_str);
        let target = parameters
            .and_then(|value| value.get("target_analysis_id"))
            .and_then(serde_json::Value::as_str);
        let source_name = source.and_then(|id| analysis_name(id, analyses, sources));
        let target_name = target.and_then(|id| analysis_name(id, analyses, sources));
        let parents = [source_name, target_name]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let mut provenance = parents.clone();
        provenance.push("Spectral Morph".into());
        return ("morph".into(), "Spectral Morph".into(), provenance);
    }
    let source_name = sources
        .get(&analysis.source_id)
        .map(|source| source.name.clone())
        .unwrap_or_else(|| "Source".into());
    (
        "analysis".into(),
        "Analysis".into(),
        vec![source_name, "Analysis".into()],
    )
}

fn analysis_material_name(analysis: &Analysis, category: &str, source_name: &str) -> String {
    let display_name = analysis
        .parameters
        .get("display_name")
        .and_then(serde_json::Value::as_str);
    let legacy_analysis_name = Path::new(source_name)
        .file_stem()
        .and_then(|name| name.to_str())
        .map(|stem| format!("{stem} Analysis"));

    match display_name {
        Some(name) if category == "analysis" && legacy_analysis_name.as_deref() == Some(name) => {
            source_name.to_owned()
        }
        Some(name) => name.to_owned(),
        None if category == "morph" => format!("{source_name} Morph"),
        None => source_name.to_owned(),
    }
}

fn analysis_name(
    id: &str,
    analyses: &BTreeMap<AnalysisId, &Analysis>,
    sources: &BTreeMap<SourceId, &spivac::domain::AudioSource>,
) -> Option<String> {
    let analysis_id = AnalysisId::new(id.to_owned()).ok()?;
    let analysis = analyses.get(&analysis_id)?;
    let source = sources.get(&analysis.source_id)?;
    let category = match analysis.backend.id.as_str() {
        "spivac.region_extraction" => "region",
        "spivac.spectral_morph" => "morph",
        _ => "analysis",
    };
    Some(analysis_material_name(analysis, category, &source.name))
}

fn node_presentation(operation: &Transformation) -> (String, String) {
    match operation {
        Transformation::ExtractRegion { .. } => ("region".into(), "Region Selection".into()),
        Transformation::Freeze { .. } => ("frame".into(), "Extract Frame".into()),
        Transformation::Transpose { .. } => ("derived".into(), "Transpose".into()),
        Transformation::FrequencyTransform { .. } => {
            ("derived".into(), "Frequency Transform".into())
        }
        Transformation::HarmonicStretch { .. } => ("derived".into(), "Harmonic Stretch".into()),
        Transformation::Gain { .. } => ("derived".into(), "Gain".into()),
        Transformation::Filter { .. } => ("derived".into(), "Filter".into()),
        Transformation::Quantize { .. } => ("derived".into(), "Quantize".into()),
        Transformation::QuantizeToScale { .. } => ("derived".into(), "Quantize To Scale".into()),
        Transformation::SetFrequency { .. } => ("derived".into(), "Set Frequency".into()),
        Transformation::SetAmplitude { .. } => ("derived".into(), "Set Amplitude".into()),
        Transformation::Source { .. }
        | Transformation::CreateCorrespondence { .. }
        | Transformation::CreateRegionMatch { .. }
        | Transformation::CreateSpectralMorph { .. } => ("derived".into(), "Material".into()),
    }
}

fn material_name_for_node(
    session: &Session,
    node: &TransformationNode,
    analysis_names: &BTreeMap<AnalysisId, String>,
) -> String {
    if let Some(name) = frame_name(node) {
        return name.to_owned();
    }
    if let Transformation::Source { analysis_id, .. } = &node.operation {
        return analysis_names
            .get(analysis_id)
            .cloned()
            .unwrap_or_else(|| "Analysis".into());
    }
    let parent_name = node
        .inputs
        .first()
        .and_then(|input| {
            session
                .nodes
                .iter()
                .find(|candidate| &candidate.id == input)
        })
        .map(|parent| material_name_for_node(session, parent, analysis_names))
        .unwrap_or_else(|| "Material".into());
    if is_internal_region(node) {
        return parent_name;
    }
    let (_, operation_name) = node_presentation(&node.operation);
    format!("{parent_name} · {operation_name}")
}

fn frame_name(node: &TransformationNode) -> Option<&str> {
    if !matches!(node.operation, Transformation::Freeze { .. }) {
        return None;
    }
    node.extensions.get("spivac.ui.frame_name")?.as_str()
}

fn is_internal_region(node: &TransformationNode) -> bool {
    matches!(node.operation, Transformation::ExtractRegion { .. })
        && node
            .extensions
            .get("spivac.ui.material_region")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
}

fn frame_time_for_node(session: &Session, node: &TransformationNode) -> Option<f64> {
    match &node.operation {
        Transformation::Freeze {
            resolved_seconds, ..
        } => Some(*resolved_seconds),
        _ => node
            .inputs
            .first()
            .and_then(|id| session.nodes.iter().find(|candidate| &candidate.id == id))
            .and_then(|parent| frame_time_for_node(session, parent)),
    }
}

fn static_provenance(
    session: &Session,
    node: &TransformationNode,
    analysis_names: &BTreeMap<AnalysisId, String>,
) -> Vec<String> {
    if matches!(node.operation, Transformation::Source { .. }) {
        return vec![material_name_for_node(session, node, analysis_names)];
    }
    let mut history = node
        .inputs
        .first()
        .and_then(|id| session.nodes.iter().find(|candidate| &candidate.id == id))
        .map(|parent| static_provenance(session, parent, analysis_names))
        .unwrap_or_default();
    if !is_internal_region(node) {
        history.push(node_presentation(&node.operation).1);
    }
    if let Some(name) = frame_name(node) {
        history.push(name.to_owned());
    }
    history
}

fn source_analysis_for_node<'a>(
    session: &'a Session,
    node: &'a TransformationNode,
) -> Result<&'a Analysis, SessionError> {
    let mut current = node;
    loop {
        if let Transformation::Source { analysis_id, .. } = &current.operation {
            return session
                .analyses
                .iter()
                .find(|analysis| &analysis.id == analysis_id)
                .ok_or_else(|| {
                    SessionError::Validation(format!("missing analysis {analysis_id}"))
                });
        }
        let input = current.inputs.first().ok_or_else(|| {
            SessionError::Validation(format!("material node {} has no source", current.id))
        })?;
        current = session
            .nodes
            .iter()
            .find(|candidate| &candidate.id == input)
            .ok_or_else(|| SessionError::Validation(format!("missing node {input}")))?;
    }
}

fn resolve_material_node(session: &mut Session, material_id: &str) -> Result<NodeId, SessionError> {
    if let Some(id) = material_id.strip_prefix("node:") {
        let id = NodeId::new(id.to_owned())
            .map_err(|error| SessionError::Validation(error.to_string()))?;
        if session.nodes.iter().any(|node| node.id == id) {
            return Ok(id);
        }
        return Err(SessionError::Validation(format!(
            "missing material node {id}"
        )));
    }
    let id = material_id
        .strip_prefix("analysis:")
        .ok_or_else(|| SessionError::Validation("invalid material identifier".into()))?;
    let analysis_id = AnalysisId::new(id.to_owned())
        .map_err(|error| SessionError::Validation(error.to_string()))?;
    if !session
        .analyses
        .iter()
        .any(|analysis| analysis.id == analysis_id)
    {
        return Err(SessionError::Validation(format!(
            "missing analysis {analysis_id}"
        )));
    }
    if let Some(node) = session.nodes.iter().find(|node| {
        matches!(&node.operation, Transformation::Source { analysis_id: source_id, .. } if source_id == &analysis_id)
    }) {
        return Ok(node.id.clone());
    }
    let node_id = NodeId::generate();
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: Vec::new(),
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Source {
            analysis_id,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    Ok(node_id)
}

fn analysis_stores(
    loaded: &LoadedSession,
    session: &Session,
) -> Result<BTreeMap<AnalysisId, AnalysisStore>, SessionError> {
    session
        .analyses
        .iter()
        .map(|analysis| Ok((analysis.id.clone(), loaded.analysis_store(&analysis.id)?)))
        .collect()
}

fn evaluate_material(
    loaded: &LoadedSession,
    session: &Session,
    target: &NodeId,
) -> Result<MaterialView, String> {
    let stores = analysis_stores(loaded, session).map_err(display_error)?;
    let mut evaluator = Evaluator::new(session, stores).map_err(display_error)?;
    let computed = evaluator.evaluate(target).map_err(display_error)?;
    adapt_view(&computed)
}

fn adapt_view(view: &ComputedView) -> Result<MaterialView, String> {
    adapt_view_for_source(view, view.kind)
}

fn adapt_view_for_source(
    view: &ComputedView,
    source_kind: MaterialKind,
) -> Result<MaterialView, String> {
    let ranks = exposure::ranks(view, source_kind)?;
    let exposure_max = exposure::maximum(&ranks);
    let mut observations = 0usize;
    let mut tracks = BTreeSet::new();
    let mut min_frequency_hz = f64::INFINITY;
    let mut max_frequency_hz = 0.0_f64;
    let frames: Vec<_> = view
        .frames
        .iter()
        .zip(ranks)
        .map(|(frame, frame_ranks)| {
            let frame_observations = frame
                .observations
                .iter()
                .zip(frame_ranks)
                .map(|(computed, exposure_rank)| {
                    let observation = &computed.observation;
                    observations += 1;
                    min_frequency_hz = min_frequency_hz.min(observation.frequency_hz);
                    max_frequency_hz = max_frequency_hz.max(observation.frequency_hz);
                    if let Some(track_id) = &observation.track_id {
                        tracks.insert(track_id.as_str().to_owned());
                    }
                    ViewObservation {
                        frequency_hz: observation.frequency_hz,
                        amplitude: observation.amplitude,
                        track_id: observation.track_id.as_ref().map(ToString::to_string),
                        exposure_id: exposure::observation_key(computed, source_kind),
                        exposure_rank,
                    }
                })
                .collect();
            ViewFrame {
                time_seconds: frame.timestamp_seconds,
                observations: frame_observations,
            }
        })
        .collect();
    let time_start_seconds = frames
        .first()
        .map(|frame| frame.time_seconds)
        .unwrap_or(0.0);
    let time_end_seconds = frames
        .last()
        .map(|frame| frame.time_seconds)
        .unwrap_or(time_start_seconds);
    let frequency_padding = if min_frequency_hz.is_finite() {
        (max_frequency_hz - min_frequency_hz).max(min_frequency_hz * 0.1)
    } else {
        1_000.0
    };
    let min_frequency_hz = if min_frequency_hz.is_finite() {
        (min_frequency_hz - frequency_padding * 0.1).max(1.0)
    } else {
        20.0
    };
    let max_frequency_hz = if max_frequency_hz > 0.0 {
        max_frequency_hz + frequency_padding * 0.1
    } else {
        20_000.0
    };
    Ok(MaterialView {
        is_static: view.kind == MaterialKind::Static,
        time_start_seconds,
        time_end_seconds,
        duration_seconds: (time_end_seconds - time_start_seconds).max(0.0),
        min_frequency_hz,
        max_frequency_hz,
        track_count: tracks.len(),
        observation_count: observations,
        exposure_max,
        frames,
    })
}

fn next_region_name(session: &Session, analysis: &Analysis) -> String {
    let source_name = session
        .sources
        .iter()
        .find(|source| source.id == analysis.source_id)
        .map(|source| source.name.as_str())
        .unwrap_or("Material");
    let existing = session
        .analyses
        .iter()
        .filter(|item| item.backend.id == "spivac.region_extraction")
        .count()
        + 1;
    format!("{source_name} Region {existing:02}")
}

fn advance_project_revision(
    session: &mut Session,
    analysis_id: &AnalysisId,
    source_id: &SourceId,
    material_name: String,
    now: chrono::DateTime<chrono::FixedOffset>,
) -> Result<(), SessionError> {
    advance_workspace_revision(
        session,
        "extract_region",
        format!("Extract {material_name}"),
        now,
        |project| {
            project.analysis_ids.push(analysis_id.clone());
            if !project.source_ids.contains(source_id) {
                project.source_ids.push(source_id.clone());
            }
        },
    )
}

fn advance_workspace_revision(
    session: &mut Session,
    command_kind: &str,
    description: String,
    now: chrono::DateTime<chrono::FixedOffset>,
    update_project: impl FnOnce(&mut ProjectRevision),
) -> Result<(), SessionError> {
    let before_workspace_id = session.history.current_workspace.clone();
    let current_workspace = session
        .workspace_revisions
        .iter()
        .find(|workspace| workspace.id == before_workspace_id)
        .cloned()
        .ok_or_else(|| SessionError::Validation("missing current workspace".into()))?;
    let mut project = session
        .project_revisions
        .iter()
        .find(|project| project.id == current_workspace.project_revision_id)
        .cloned()
        .ok_or_else(|| SessionError::Validation("missing current project".into()))?;
    let project_id = ProjectRevisionId::generate();
    project.id = project_id.clone();
    update_project(&mut project);
    session.project_revisions.push(project);

    let workspace_id = WorkspaceRevisionId::generate();
    let mut workspace = current_workspace;
    workspace.id = workspace_id.clone();
    workspace.project_revision_id = project_id.clone();
    if let Some(active_branch_id) = &workspace.active_branch_id {
        let active_branch = workspace
            .branches
            .iter_mut()
            .find(|branch| &branch.id == active_branch_id)
            .ok_or_else(|| SessionError::Validation("active branch is missing".into()))?;
        active_branch.head_project_revision_id = project_id;
    }
    session.workspace_revisions.push(workspace);

    let command_id = CommandId::generate();
    session.commands.push(Command {
        id: command_id.clone(),
        kind: command_kind.into(),
        kind_version: 1,
        description,
        created_at: now,
        before_workspace_id,
        after_workspace_id: workspace_id.clone(),
        extensions: Extensions::new(),
    });
    session.history.current_workspace = workspace_id;
    session.history.undo.push(command_id);
    session.history.redo.clear();
    Ok(())
}

struct CombinedAssets<'a> {
    existing: ArchiveAssets,
    additional: &'a BTreeMap<String, Vec<u8>>,
}

impl AssetSource for CombinedAssets<'_> {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError> {
        if let Some(bytes) = self.additional.get(name) {
            output.write_all(bytes)?;
            return Ok(());
        }
        self.existing.copy_asset(name, output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod session_example {
        include!("../tests/support/session_example.rs");
    }

    #[test]
    fn deletion_persists_without_breaking_dependent_materials() {
        let directory = tempfile::tempdir().unwrap();
        let audio_path = directory.path().join("source.wav");
        let mut writer = hound::WavWriter::create(
            &audio_path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for index in 0..12_000 {
            let t = index as f32 / 48_000.0;
            writer
                .write_sample((12_000.0 * (std::f32::consts::TAU * 440.0 * t).sin()) as i16)
                .unwrap();
        }
        writer.finalize().unwrap();
        let (temporary_directory, path, loaded, overview) =
            create_audio_workspace(&audio_path).unwrap();
        let source_id = overview.materials[0].id.clone();
        let mut open = OpenSession {
            path,
            temporary_directory: Some(temporary_directory),
            loaded,
        };
        let derived = apply_region_operation_to_session(
            &mut open,
            &source_id,
            None,
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Additive,
                amount: 10.0,
                pivot_hz: None,
            },
        )
        .unwrap()
        .material_id;
        let descendant = extract_frame_from_open_session(&mut open, &derived, 0.1)
            .unwrap()
            .material_id;

        let overview = delete_material_from_open_session(&mut open, &source_id).unwrap();
        assert_eq!(overview.materials.len(), 2);
        assert_eq!(overview.materials[0].id, derived);
        assert!(!evaluate_for_audition(&open, &derived, 0.0, false)
            .unwrap()
            .frames
            .is_empty());
        assert!(delete_material_from_open_session(&mut open, &source_id).is_err());
        let saved = directory.path().join("saved.spivac");
        save_open_session_as(&mut open, saved.clone()).unwrap();
        let reloaded = LoadedSession::open(&saved).unwrap();
        assert_eq!(
            session_overview(&reloaded, &saved, true).unwrap().materials[0].id,
            derived
        );

        let remaining = delete_material_from_open_session(&mut open, &derived).unwrap();
        assert_eq!(remaining.materials.len(), 1);
        assert_eq!(remaining.materials[0].id, descendant);
        assert!(!evaluate_for_audition(&open, &descendant, 0.0, false)
            .unwrap()
            .frames
            .is_empty());
        assert!(delete_material_from_open_session(&mut open, &descendant)
            .unwrap()
            .materials
            .is_empty());
        let reloaded = LoadedSession::open(&saved).unwrap();
        assert!(session_overview(&reloaded, &saved, true)
            .unwrap()
            .materials
            .is_empty());
        assert!(reloaded.session.validate().is_ok());
    }

    #[test]
    fn exposure_uses_the_same_frame_ranking_for_playback_and_freeze() {
        let directory = tempfile::tempdir().unwrap();
        let audio_path = directory.path().join("two-tones.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&audio_path, spec).unwrap();
        for index in 0..24_000 {
            let t = index as f32 / 48_000.0;
            let sample = 12_000.0 * (std::f32::consts::TAU * 440.0 * t).sin()
                + 6_000.0 * (std::f32::consts::TAU * 880.0 * t).sin();
            writer.write_sample(sample as i16).unwrap();
        }
        writer.finalize().unwrap();
        let (temporary_directory, path, loaded, overview) =
            create_audio_workspace(&audio_path).unwrap();
        let open = OpenSession {
            path,
            temporary_directory: Some(temporary_directory),
            loaded,
        };
        let source_id = &overview.materials[0].id;
        let mut session = open.loaded.session.clone();
        let target = resolve_material_node(&mut session, source_id).unwrap();
        let view = evaluate_material(&open.loaded, &session, &target).unwrap();
        assert!(view.exposure_max >= 2);
        let time = view.frames[view.frames.len() / 2].time_seconds;
        let before = serde_json::to_string(&open.loaded.session).unwrap();
        for freeze in [false, true] {
            let (filtered, source_kind) =
                evaluate_exposed_for_audition(&open, source_id, time, freeze, 1).unwrap();
            let adapted = adapt_view_for_source(&filtered, source_kind).unwrap();
            for frame in &adapted.frames {
                let source_frame = view
                    .frames
                    .iter()
                    .find(|item| item.time_seconds == frame.time_seconds)
                    .unwrap();
                let expected: Vec<_> = source_frame
                    .observations
                    .iter()
                    .filter(|observation| observation.exposure_rank == Some(0))
                    .map(|observation| &observation.exposure_id)
                    .collect();
                let actual: Vec<_> = frame
                    .observations
                    .iter()
                    .map(|observation| &observation.exposure_id)
                    .collect();
                assert_eq!(actual, expected);
            }
            assert!(filtered
                .frames
                .iter()
                .any(|frame| !frame.observations.is_empty()));
            let pcm = spivac::rendering::render_material(&filtered, time).unwrap();
            assert!(pcm.samples.iter().any(|sample| sample.abs() > 0.01));
        }
        assert_eq!(serde_json::to_string(&open.loaded.session).unwrap(), before);
    }

    #[test]
    fn region_operation_request_deserializes_frontend_field_names() {
        let selection: RegionBounds = serde_json::from_value(serde_json::json!({
            "timeStartSeconds": 0.1,
            "timeEndSeconds": 0.8,
            "minFrequencyHz": 100.0,
            "maxFrequencyHz": 1000.0,
        }))
        .expect("frontend region bounds");
        assert_eq!(selection.time_start_seconds, 0.1);

        let operation: RegionOperation = serde_json::from_value(serde_json::json!({
            "kind": "harmonic_stretch",
            "fundamentalHz": 220.0,
            "stretchRatio": 1.5,
        }))
        .expect("frontend harmonic stretch request");
        let RegionOperation::HarmonicStretch {
            fundamental_hz,
            stretch_ratio,
        } = operation
        else {
            panic!("expected harmonic stretch request");
        };
        assert_eq!(fundamental_hz, 220.0);
        assert_eq!(stretch_ratio, 1.5);

        let operation: RegionOperation = serde_json::from_value(serde_json::json!({
            "kind": "frequency_transform",
            "mode": "multiplicative",
            "amount": 0.5,
            "pivotHz": 330.0,
        }))
        .expect("frontend frequency transform request");
        assert!(matches!(
            operation,
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Multiplicative,
                amount: 0.5,
                pivot_hz: Some(330.0)
            }
        ));
    }

    #[test]
    fn material_operations_transform_every_frame_and_survive_reload() {
        let directory = tempfile::tempdir().unwrap();
        let audio_path = directory.path().join("material.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&audio_path, spec).unwrap();
        for index in 0..24_000 {
            let t = index as f32 / 48_000.0;
            writer
                .write_sample((12_000.0 * (std::f32::consts::TAU * 447.0 * t).sin()) as i16)
                .unwrap();
        }
        writer.finalize().unwrap();
        let (temporary_directory, path, loaded, overview) =
            create_audio_workspace(&audio_path).unwrap();
        let source_id = overview.materials[0].id.clone();
        let mut open = OpenSession {
            path,
            temporary_directory: Some(temporary_directory),
            loaded,
        };
        let source = evaluate_for_audition(&open, &source_id, 0.0, false).unwrap();
        assert!(source.frames.len() > 2);
        assert!(
            source
                .frames
                .iter()
                .filter(|frame| !frame.observations.is_empty())
                .count()
                > 2
        );

        let operations: [(RegionOperation, fn(f64) -> f64); 5] = [
            (
                RegionOperation::FrequencyTransform {
                    mode: RegionFrequencyMode::Multiplicative,
                    amount: 0.5,
                    pivot_hz: Some(300.0),
                },
                |frequency| 300.0 + (frequency - 300.0) * 0.5,
            ),
            (
                RegionOperation::FrequencyTransform {
                    mode: RegionFrequencyMode::Exponential,
                    amount: 1.2,
                    pivot_hz: Some(300.0),
                },
                |frequency| 300.0 * (frequency / 300.0).powf(1.2),
            ),
            (
                RegionOperation::FrequencyTransform {
                    mode: RegionFrequencyMode::Exponential,
                    amount: 0.5,
                    pivot_hz: None,
                },
                |frequency| frequency.sqrt(),
            ),
            (
                RegionOperation::QuantizeToScale {
                    scale: QuantizationScale::Chromatic12Tet,
                    root_frequency_hz: 250.0,
                },
                |frequency| {
                    250.0 * 2.0_f64.powf((12.0 * (frequency / 250.0).log2()).round() / 12.0)
                },
            ),
            (
                RegionOperation::HarmonicStretch {
                    fundamental_hz: 200.0,
                    stretch_ratio: 0.8,
                },
                |frequency| 200.0 + (frequency - 200.0) * 0.8,
            ),
        ];
        let mut derived_id = None;
        for (operation, expected) in operations {
            let result =
                apply_region_operation_to_session(&mut open, &source_id, None, operation).unwrap();
            let reloaded = LoadedSession::open(&open.path).unwrap();
            let mut session = reloaded.session.clone();
            let target = resolve_material_node(&mut session, &result.material_id).unwrap();
            let transformed = evaluate_material(&reloaded, &session, &target).unwrap();
            assert_eq!(transformed.frames.len(), source.frames.len());
            for (before, after) in source.frames.iter().zip(&transformed.frames) {
                assert_eq!(before.timestamp_seconds, after.time_seconds);
                assert_eq!(before.observations.len(), after.observations.len());
                for (before, after) in before.observations.iter().zip(&after.observations) {
                    let expected_frequency = expected(before.observation.frequency_hz);
                    assert!(
                        (after.frequency_hz - expected_frequency).abs()
                            < expected_frequency * 1e-10
                    );
                }
            }
            assert_eq!(
                *evaluate_for_audition(&open, &source_id, 0.0, false).unwrap(),
                *source
            );
            derived_id = Some(result.material_id);
        }
        let result = apply_region_operation_to_session(
            &mut open,
            derived_id.as_deref().unwrap(),
            None,
            RegionOperation::HarmonicStretch {
                fundamental_hz: 200.0,
                stretch_ratio: 1.0,
            },
        )
        .unwrap();
        let derived = evaluate_for_audition(&open, &result.material_id, 0.0, false).unwrap();
        assert_eq!(derived.frames.len(), source.frames.len());

        let region = extract_region_from_open_session(
            &mut open,
            &source_id,
            source.frames.first().unwrap().timestamp_seconds,
            source.frames.last().unwrap().timestamp_seconds,
            20.0,
            20_000.0,
        )
        .unwrap();
        let region_before = evaluate_for_audition(&open, &region.material_id, 0.0, false).unwrap();
        let transformed = apply_region_operation_to_session(
            &mut open,
            &region.material_id,
            None,
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Additive,
                amount: 10.0,
                pivot_hz: None,
            },
        )
        .unwrap();
        let region_after =
            evaluate_for_audition(&open, &transformed.material_id, 0.0, false).unwrap();
        assert_eq!(region_before.frames.len(), region_after.frames.len());
        for (before, after) in region_before.frames.iter().zip(&region_after.frames) {
            assert_eq!(before.observations.len(), after.observations.len());
            for (before, after) in before.observations.iter().zip(&after.observations) {
                assert!(
                    (after.observation.frequency_hz - before.observation.frequency_hz - 10.0).abs()
                        < 1e-8
                );
            }
        }
    }

    #[test]
    fn region_extraction_refreshes_and_persists_a_selectable_material() {
        let (chunk, manifest) =
            session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
        let session: Session = serde_json::from_str(&manifest).expect("documented session");
        let assets = BTreeMap::from([(
            session.analyses[0].chunks[0].path.clone(),
            chunk.into_bytes(),
        )]);
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("ui-session.spivac");
        save(&path, &session, &assets).expect("save fixture session");
        let loaded = LoadedSession::open(&path).expect("load fixture session");
        let material = session_overview(&loaded, &path, true)
            .expect("catalog fixture session")
            .materials
            .into_iter()
            .find(|material| material.category == "analysis")
            .expect("source analysis");
        let mut open = OpenSession {
            path,
            temporary_directory: None,
            loaded,
        };
        let duration = open.loaded.session.sources[0].duration_samples as f64
            / open.loaded.session.sources[0].sample_rate_hz as f64;

        let extraction =
            extract_region_from_open_session(&mut open, &material.id, 0.0, duration, 0.0, 20_000.0)
                .expect("extract and persist region");

        let material_order: Vec<_> = extraction
            .overview
            .materials
            .iter()
            .map(|material| material.id.clone())
            .collect();
        let persisted_analysis_order: Vec<_> = open
            .loaded
            .session
            .analyses
            .iter()
            .map(|analysis| format!("analysis:{}", analysis.id))
            .collect();
        assert!(material_order.len() >= persisted_analysis_order.len());
        assert_eq!(
            &material_order[..persisted_analysis_order.len()],
            persisted_analysis_order
        );
        assert!(material_order[persisted_analysis_order.len()..]
            .iter()
            .all(|id| id.starts_with("node:")));

        let extracted = extraction
            .overview
            .materials
            .iter()
            .find(|material| material.id == extraction.material_id)
            .expect("extracted material appears in refreshed catalog");
        assert_eq!(extracted.category, "region");
        assert_eq!(extracted.creation_method, "Extract Region");
        let region_view = evaluate_for_audition(&open, &extraction.material_id, 0.0, false)
            .expect("evaluate region for audition");
        let audio = spivac::rendering::render_material(&region_view, 0.0).expect("render region");
        assert!(audio.samples.iter().any(|sample| sample.abs() > 0.01));

        let reloaded = LoadedSession::open(&open.path).expect("reopen persisted session");
        let mut session = reloaded.session.clone();
        let target = resolve_material_node(&mut session, &extraction.material_id)
            .expect("resolve extracted material");
        let view =
            evaluate_material(&reloaded, &session, &target).expect("evaluate extracted material");
        assert!(!view.frames.is_empty());
        reloaded
            .analysis_store(
                &AnalysisId::new(
                    extraction
                        .material_id
                        .strip_prefix("analysis:")
                        .expect("analysis material ID"),
                )
                .expect("analysis ID"),
            )
            .expect("extracted analysis store")
            .verify_all()
            .expect("verify persisted analysis");
    }

    #[test]
    fn region_transform_refreshes_catalog_and_persists_evaluated_result() {
        let (chunk, manifest) =
            session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
        let session: Session = serde_json::from_str(&manifest).expect("documented session");
        let assets = BTreeMap::from([(
            session.analyses[0].chunks[0].path.clone(),
            chunk.into_bytes(),
        )]);
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("ui-transform-session.spivac");
        save(&path, &session, &assets).expect("save fixture session");
        let loaded = LoadedSession::open(&path).expect("load fixture session");
        let source_material = session_overview(&loaded, &path, true)
            .expect("catalog fixture session")
            .materials
            .into_iter()
            .find(|material| material.category == "analysis")
            .expect("source analysis");
        let mut open = OpenSession {
            path,
            temporary_directory: None,
            loaded,
        };
        let mut source_session = open.loaded.session.clone();
        let source_node =
            resolve_material_node(&mut source_session, &source_material.id).expect("source node");
        let source_view = evaluate_material(&open.loaded, &source_session, &source_node)
            .expect("evaluate source material");
        let source_frequency = source_view.frames[0].observations[0].frequency_hz;
        let duration = source_view.time_end_seconds;

        let transformed = apply_region_operation_to_session(
            &mut open,
            &source_material.id,
            Some(RegionBounds {
                time_start_seconds: 0.0,
                time_end_seconds: duration,
                min_frequency_hz: 20.0,
                max_frequency_hz: 20_000.0,
            }),
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Additive,
                amount: 10.0,
                pivot_hz: None,
            },
        )
        .expect("apply and persist region transform");

        let catalog_material = transformed
            .overview
            .materials
            .iter()
            .find(|material| material.id == transformed.material_id)
            .expect("transformed material appears in refreshed catalog");
        assert_eq!(catalog_material.category, "derived");
        assert_eq!(catalog_material.creation_method, "Frequency Transform");
        assert_eq!(
            catalog_material.name,
            format!("{} · Frequency Transform", source_material.name)
        );

        let reloaded = LoadedSession::open(&open.path).expect("reopen persisted session");
        let mut transformed_session = reloaded.session.clone();
        let target = resolve_material_node(&mut transformed_session, &transformed.material_id)
            .expect("resolve transformed material");
        let transformed_view = evaluate_material(&reloaded, &transformed_session, &target)
            .expect("evaluate persisted transformed material");
        let transformed_frequency = transformed_view.frames[0].observations[0].frequency_hz;
        assert!((transformed_frequency - source_frequency - 10.0).abs() < 1e-8);
    }

    #[test]
    fn extracted_frames_are_persistent_selectable_and_transformable() {
        let (chunk, manifest) =
            session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
        let session: Session = serde_json::from_str(&manifest).expect("documented session");
        let assets = BTreeMap::from([(
            session.analyses[0].chunks[0].path.clone(),
            chunk.into_bytes(),
        )]);
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("frame-workspace.spivac");
        save(&path, &session, &assets).expect("save fixture");
        let loaded = LoadedSession::open(&path).expect("load fixture");
        let overview = session_overview(&loaded, &path, true).expect("catalog fixture");
        assert!(overview
            .materials
            .iter()
            .all(|material| material.category != "frame"));
        let source = overview
            .materials
            .iter()
            .find(|material| material.category == "analysis")
            .unwrap();
        let source_id = source.id.clone();
        let source_name = source.name.clone();
        let mut open = OpenSession {
            path,
            temporary_directory: None,
            loaded,
        };

        let extracted =
            extract_frame_from_open_session(&mut open, &source_id, 0.0).expect("extract frame");
        let frame = extracted
            .overview
            .materials
            .iter()
            .find(|item| item.id == extracted.material_id)
            .unwrap();
        assert_eq!(frame.name, "Extracted Frame 01");
        assert_eq!(frame.category, "frame");
        assert_eq!(frame.frame_time_seconds, Some(0.0));
        assert_eq!(frame.duration_seconds, 0.0);
        assert_eq!(frame.provenance, [source_name, "Extract Frame".into()]);

        let reopened = LoadedSession::open(&open.path).expect("reopen frame workspace");
        let reopened_overview = session_overview(&reopened, &open.path, true).unwrap();
        assert!(reopened_overview
            .materials
            .iter()
            .any(|item| item.id == extracted.material_id && item.name == "Extracted Frame 01"));
        let mut reopened_session = reopened.session.clone();
        let target = resolve_material_node(&mut reopened_session, &extracted.material_id)
            .expect("select frame");
        let view = evaluate_material(&reopened, &reopened_session, &target)
            .expect("evaluate selected frame");
        assert!(view.is_static);
        assert_eq!(view.duration_seconds, 0.0);
        assert_eq!(view.frames.len(), 1);
        assert_eq!(view.observation_count, 1);
        for freeze in [false, true] {
            let frame_view = evaluate_for_audition(&open, &extracted.material_id, 0.0, freeze)
                .expect("evaluate static frame for audition");
            let audio = spivac::rendering::render_material(&frame_view, 0.0).expect("render frame");
            assert_eq!(audio.samples.len(), 96_000);
            assert!(audio.samples.iter().any(|sample| sample.abs() > 0.01));
        }

        let transforms = [
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Additive,
                amount: 10.0,
                pivot_hz: None,
            },
            RegionOperation::QuantizeToScale {
                scale: QuantizationScale::Chromatic12Tet,
                root_frequency_hz: 261.625565,
            },
            RegionOperation::HarmonicStretch {
                fundamental_hz: 220.0,
                stretch_ratio: 1.5,
            },
        ];
        for (index, operation) in transforms.into_iter().enumerate() {
            let result = apply_region_operation_to_session(
                &mut open,
                &extracted.material_id,
                None,
                operation,
            )
            .expect("transform frame");
            let mut session = open.loaded.session.clone();
            let target = resolve_material_node(&mut session, &result.material_id).unwrap();
            let transformed = evaluate_material(&open.loaded, &session, &target)
                .expect("evaluate transformed frame");
            let audition = evaluate_for_audition(&open, &result.material_id, 0.0, false).unwrap();
            assert!(spivac::rendering::render_material(&audition, 0.0)
                .unwrap()
                .samples
                .iter()
                .any(|sample| sample.abs() > 0.01));
            assert!(transformed.is_static);
            assert_eq!(transformed.observation_count, view.observation_count);
            assert_eq!(transformed.duration_seconds, 0.0);
            if index == 0 {
                assert!(
                    (transformed.frames[0].observations[0].frequency_hz
                        - view.frames[0].observations[0].frequency_hz
                        - 10.0)
                        .abs()
                        < 1e-8
                );
            }
        }
        let region = extract_region_from_open_session(
            &mut open,
            &extracted.material_id,
            0.0,
            0.0,
            400.0,
            500.0,
        )
        .expect("extract a frequency region from the static frame");
        let region_name = region
            .overview
            .materials
            .iter()
            .find(|item| item.id == region.material_id)
            .unwrap()
            .name
            .clone();
        let transformed_region = apply_region_operation_to_session(
            &mut open,
            &region.material_id,
            None,
            RegionOperation::FrequencyTransform {
                mode: RegionFrequencyMode::Additive,
                amount: 10.0,
                pivot_hz: None,
            },
        )
        .expect("transform static region");
        assert!(transformed_region
            .overview
            .materials
            .iter()
            .any(|item| item.id == region.material_id));
        let transformed_summary = transformed_region
            .overview
            .materials
            .iter()
            .find(|item| item.id == transformed_region.material_id)
            .unwrap();
        assert_eq!(transformed_summary.created_from, [region_name]);
        let second = extract_frame_from_open_session(&mut open, &source_id, 0.0)
            .expect("extract second frame");
        assert_eq!(
            second
                .overview
                .materials
                .iter()
                .find(|item| item.id == second.material_id)
                .unwrap()
                .name,
            "Extracted Frame 02"
        );
    }

    #[test]
    fn windows_audio_paths_handle_verbatim_drive_paths() {
        assert_eq!(
            normalize_windows_audio_path(r"\\?\C:\Users\runner\Bell Tone.wav").unwrap(),
            r"C:\Users\runner\Bell Tone.wav"
        );
        assert_eq!(
            normalize_windows_audio_path(r"C:\Users\runner\Bell Tone.wav").unwrap(),
            r"C:\Users\runner\Bell Tone.wav"
        );
        assert!(normalize_windows_audio_path(r"\\?\UNC\server\share\audio.wav").is_err());
        assert!(normalize_windows_audio_path(r"\\server\share\audio.wav").is_err());
    }

    #[test]
    fn opening_audio_creates_an_evaluable_unsaved_workspace_that_can_be_saved() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let audio_path = directory.path().join("Bell Tone.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&audio_path, spec).expect("create test WAV");
        for index in 0..4_800 {
            let sample =
                (16_000.0 * (std::f32::consts::TAU * 440.0 * index as f32 / 48_000.0).sin()) as i16;
            writer.write_sample(sample).expect("write WAV sample");
        }
        writer.finalize().expect("finish test WAV");

        let (temporary_directory, path, loaded, overview) =
            create_audio_workspace(&audio_path).expect("analyze audio into workspace");
        assert!(!overview.is_saved);
        assert_eq!(overview.path, "Unsaved workspace");
        assert_eq!(overview.materials.len(), 1);
        assert_eq!(overview.materials[0].name, "Bell Tone.wav");
        assert_eq!(loaded.session.analyses[0].parameters["fft_size"], 4096);
        assert_eq!(loaded.session.analyses[0].parameters["hop_size"], 512);
        let mut legacy_analysis = loaded.session.analyses[0].clone();
        legacy_analysis.parameters.insert(
            "display_name".into(),
            serde_json::json!("Bell Tone Analysis"),
        );
        assert_eq!(
            analysis_material_name(&legacy_analysis, "analysis", "Bell Tone.wav"),
            "Bell Tone.wav"
        );
        let SourceLocation::AbsoluteFile { uri, .. } = &loaded.session.sources[0].location else {
            panic!("audio source should remain linked to its original file");
        };
        assert!(uri.contains("Bell%20Tone.wav"));

        let mut open = OpenSession {
            path,
            temporary_directory: Some(temporary_directory),
            loaded,
        };
        let mut session = open.loaded.session.clone();
        let target = resolve_material_node(&mut session, &overview.materials[0].id)
            .expect("resolve imported analysis");
        let view =
            evaluate_material(&open.loaded, &session, &target).expect("evaluate imported audio");
        assert!(view.observation_count > 0);

        let midpoint = (view.frames[0].time_seconds + view.frames[1].time_seconds) / 2.0;
        let nodes_before = open.loaded.session.nodes.len();
        let frozen = evaluate_for_audition(&open, &overview.materials[0].id, midpoint, true)
            .expect("evaluate transient freeze for audition");
        let audio = spivac::rendering::render_material(&frozen, midpoint).expect("render freeze");
        assert_eq!(audio.samples.len(), 96_000);
        assert!(audio.samples.iter().any(|sample| sample.abs() > 0.01));
        assert_eq!(open.loaded.session.nodes.len(), nodes_before);
        let temporal =
            evaluate_for_audition(&open, &overview.materials[0].id, midpoint, false).unwrap();
        assert!(
            spivac::rendering::render_material(&temporal, midpoint)
                .unwrap()
                .samples
                .len()
                < 4_800
        );
        let frame = extract_frame_from_open_session(&mut open, &overview.materials[0].id, midpoint)
            .expect("extract frame in unsaved workspace");
        let summary = frame
            .overview
            .materials
            .iter()
            .find(|item| item.id == frame.material_id)
            .unwrap();
        assert_eq!(
            summary.frame_time_seconds,
            Some(view.frames[0].time_seconds)
        );
        assert!(!frame.overview.is_saved);
        let saved_path = directory.path().join("Bell Tone.spivac");
        let saved = save_open_session_as(&mut open, saved_path.clone()).expect("save workspace");
        assert!(saved.is_saved);
        assert_eq!(saved.path, saved_path.to_string_lossy());
        assert!(open.temporary_directory.is_none());
        let reopened = LoadedSession::open(&saved_path).expect("reopen saved workspace");
        assert_eq!(reopened.session.analyses[0].parameters["fft_size"], 4096);
        let reopened_overview = session_overview(&reopened, &saved_path, true).unwrap();
        assert!(reopened_overview
            .materials
            .iter()
            .any(|item| item.id == frame.material_id && item.category == "frame"));
        let mut session = reopened.session.clone();
        let target = resolve_material_node(&mut session, &frame.material_id).unwrap();
        let reopened_frame =
            evaluate_material(&reopened, &session, &target).expect("evaluate reopened frame");
        assert_eq!(
            reopened_frame.frames[0].time_seconds,
            view.frames[0].time_seconds
        );
    }

    #[test]
    fn short_audio_uses_a_smaller_power_of_two_fft() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("short.wav");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for index in 0..3_000 {
            let sample =
                (16_000.0 * (std::f32::consts::TAU * 440.0 * index as f32 / 48_000.0).sin()) as i16;
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
        let (_, _, loaded, _) = create_audio_workspace(&path).unwrap();
        assert_eq!(loaded.session.analyses[0].parameters["fft_size"], 2048);
        assert_eq!(loaded.session.analyses[0].parameters["hop_size"], 512);
    }
}
