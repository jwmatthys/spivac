use serde::Serialize;
use spivac::analysis::AnalysisStore;
use spivac::domain::{
    Analysis, AnalysisId, Command, CommandId, Extensions, MaterialKind, NodeId, ProjectRevisionId,
    Session, SourceId, Transformation, TransformationNode, WorkspaceRevisionId,
};
use spivac::evaluation::{ComputedView, Evaluator};
use spivac::session::{save, ArchiveAssets, AssetSource, LoadedSession, SessionError, Validate};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::State;

#[derive(Default)]
pub struct UiState(Mutex<Option<OpenSession>>);

struct OpenSession {
    path: PathBuf,
    loaded: LoadedSession,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOverview {
    pub session_name: String,
    pub path: String,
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
    pub creation_method: String,
    pub provenance: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialView {
    pub time_start_seconds: f64,
    pub time_end_seconds: f64,
    pub duration_seconds: f64,
    pub min_frequency_hz: f64,
    pub max_frequency_hz: f64,
    pub track_count: usize,
    pub observation_count: usize,
    pub frames: Vec<ViewFrame>,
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractionResult {
    pub overview: SessionOverview,
    pub material_id: String,
}

#[tauri::command]
pub fn open_session(path: String, state: State<'_, UiState>) -> Result<SessionOverview, String> {
    let path = PathBuf::from(path);
    let loaded = LoadedSession::open(&path).map_err(display_error)?;
    let overview = session_overview(&loaded, &path).map_err(display_error)?;
    *state.0.lock().map_err(display_error)? = Some(OpenSession { path, loaded });
    Ok(overview)
}

#[tauri::command]
pub fn reload_session(state: State<'_, UiState>) -> Result<SessionOverview, String> {
    let mut guard = state.0.lock().map_err(display_error)?;
    let open = guard.as_mut().ok_or("no session is open")?;
    let loaded = LoadedSession::open(&open.path).map_err(display_error)?;
    let overview = session_overview(&loaded, &open.path).map_err(display_error)?;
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
    let extraction_node_id = NodeId::generate();
    let analysis_id = AnalysisId::generate();
    session.nodes.push(TransformationNode {
        id: extraction_node_id.clone(),
        kind_version: 1,
        inputs: vec![input_node],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::ExtractRegion {
            time_start_seconds,
            time_end_seconds,
            min_frequency_hz,
            max_frequency_hz,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });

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
    let overview = session_overview(&loaded, &open.path).map_err(display_error)?;
    open.loaded = loaded;

    Ok(ExtractionResult {
        overview,
        material_id: format!("analysis:{analysis_id}"),
    })
}

fn display_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn session_overview(loaded: &LoadedSession, path: &Path) -> Result<SessionOverview, SessionError> {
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

    for analysis in &session.analyses {
        let source = sources.get(&analysis.source_id).ok_or_else(|| {
            SessionError::Validation(format!("missing source {}", analysis.source_id))
        })?;
        let (category, creation_method, provenance) =
            analysis_presentation(analysis, &sources, &analyses);
        let name = analysis
            .parameters
            .get("display_name")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| match category.as_str() {
                "region" => format!("{} Region", source.name),
                "morph" => format!("{} Morph", source.name),
                _ => format!("{} Analysis", source.name),
            });
        materials.push(MaterialSummary {
            id: format!("analysis:{}", analysis.id),
            name,
            category,
            source_name: source.name.clone(),
            duration_seconds: source.duration_samples as f64 / source.sample_rate_hz as f64,
            track_count: analysis.track_ids.len(),
            observation_count: None,
            creation_method,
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
    let mut graph_nodes: Vec<_> = session.nodes.iter().collect();
    graph_nodes.sort_by(|left, right| left.id.cmp(&right.id));
    for node in graph_nodes {
        if matches!(
            node.operation,
            Transformation::Source { .. } | Transformation::Freeze { .. }
        ) || !matches!(
            node.output_kind,
            MaterialKind::Temporal | MaterialKind::Static
        ) || materialized_region_nodes.contains(node.id.as_str())
        {
            continue;
        }
        let (category, creation_method) = node_presentation(&node.operation);
        let source_analysis = source_analysis_for_node(session, node)?;
        let source = sources.get(&source_analysis.source_id).ok_or_else(|| {
            SessionError::Validation(format!("missing source {}", source_analysis.source_id))
        })?;
        let parent_name = node
            .inputs
            .first()
            .and_then(|input| session.nodes.iter().find(|candidate| &candidate.id == input))
            .map(|parent| {
                session
                    .analyses
                    .iter()
                    .find(|analysis| {
                        matches!(&parent.operation, Transformation::Source { analysis_id, .. } if analysis_id == &analysis.id)
                    })
                    .and_then(|analysis| analysis.parameters.get("display_name"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{} Analysis", source.name))
            })
            .unwrap_or_else(|| format!("{} Analysis", source.name));
        materials.push(MaterialSummary {
            id: format!("node:{}", node.id),
            name: format!("{parent_name} · {creation_method}"),
            category,
            source_name: source.name.clone(),
            duration_seconds: source.duration_samples as f64 / source.sample_rate_hz as f64,
            track_count: source_analysis.track_ids.len(),
            observation_count: None,
            creation_method: creation_method.clone(),
            provenance: vec![parent_name, creation_method],
        });
    }

    materials.sort_by(|left, right| {
        category_order(&left.category)
            .cmp(&category_order(&right.category))
            .then_with(|| left.name.cmp(&right.name))
    });

    Ok(SessionOverview {
        session_name: session.session.name.clone(),
        path: path.to_string_lossy().into_owned(),
        materials,
        frame_extraction_supported: false,
    })
}

fn category_order(category: &str) -> u8 {
    match category {
        "analysis" => 0,
        "region" => 1,
        "frame" => 2,
        "morph" => 3,
        _ => 4,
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
                            .map(|audio| format!("{} Analysis", audio.name))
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

fn analysis_name(
    id: &str,
    analyses: &BTreeMap<AnalysisId, &Analysis>,
    sources: &BTreeMap<SourceId, &spivac::domain::AudioSource>,
) -> Option<String> {
    let analysis_id = AnalysisId::new(id.to_owned()).ok()?;
    let analysis = analyses.get(&analysis_id)?;
    analysis
        .parameters
        .get("display_name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            sources
                .get(&analysis.source_id)
                .map(|source| format!("{} Analysis", source.name))
        })
}

fn node_presentation(operation: &Transformation) -> (String, String) {
    match operation {
        Transformation::ExtractRegion { .. } => ("region".into(), "Region Selection".into()),
        Transformation::Freeze { .. } => ("frame".into(), "Freeze Frame".into()),
        Transformation::Transpose { .. } => ("derived".into(), "Transpose".into()),
        Transformation::FrequencyTransform { .. } => {
            ("derived".into(), "Frequency Transform".into())
        }
        Transformation::HarmonicStretch { .. } => ("derived".into(), "Harmonic Stretch".into()),
        Transformation::Gain { .. } => ("derived".into(), "Gain".into()),
        Transformation::Filter { .. } => ("derived".into(), "Filter".into()),
        Transformation::Quantize { .. } | Transformation::QuantizeToScale { .. } => {
            ("derived".into(), "Quantize".into())
        }
        Transformation::SetFrequency { .. } => ("derived".into(), "Set Frequency".into()),
        Transformation::SetAmplitude { .. } => ("derived".into(), "Set Amplitude".into()),
        Transformation::Source { .. }
        | Transformation::CreateCorrespondence { .. }
        | Transformation::CreateRegionMatch { .. }
        | Transformation::CreateSpectralMorph { .. } => ("derived".into(), "Material".into()),
    }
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
    Ok(adapt_view(&computed))
}

fn adapt_view(view: &ComputedView) -> MaterialView {
    let mut observations = 0usize;
    let mut tracks = BTreeSet::new();
    let mut min_frequency_hz = f64::INFINITY;
    let mut max_frequency_hz = 0.0_f64;
    let frames: Vec<_> = view
        .frames
        .iter()
        .map(|frame| {
            let frame_observations = frame
                .observations
                .iter()
                .map(|computed| {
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
    MaterialView {
        time_start_seconds,
        time_end_seconds,
        duration_seconds: (time_end_seconds - time_start_seconds).max(0.0),
        min_frequency_hz,
        max_frequency_hz,
        track_count: tracks.len(),
        observation_count: observations,
        frames,
    }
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
    project.analysis_ids.push(analysis_id.clone());
    if !project.source_ids.contains(source_id) {
        project.source_ids.push(source_id.clone());
    }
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
        kind: "extract_region".into(),
        kind_version: 1,
        description: format!("Extract {material_name}"),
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
        let material = session_overview(&loaded, &path)
            .expect("catalog fixture session")
            .materials
            .into_iter()
            .find(|material| material.category == "analysis")
            .expect("source analysis");
        let mut open = OpenSession { path, loaded };
        let duration = open.loaded.session.sources[0].duration_samples as f64
            / open.loaded.session.sources[0].sample_rate_hz as f64;

        let extraction =
            extract_region_from_open_session(&mut open, &material.id, 0.0, duration, 0.0, 20_000.0)
                .expect("extract and persist region");

        let extracted = extraction
            .overview
            .materials
            .iter()
            .find(|material| material.id == extraction.material_id)
            .expect("extracted material appears in refreshed catalog");
        assert_eq!(extracted.category, "region");
        assert_eq!(extracted.creation_method, "Extract Region");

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
}
