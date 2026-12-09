use chrono::{DateTime, FixedOffset};
use serde::{de::Error as _, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("invalid {kind} identifier: {value}")]
pub struct InvalidId {
    kind: &'static str,
    value: String,
}

macro_rules! id_type {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, InvalidId> {
                let value = value.into();
                let mut bytes = value.bytes();
                let valid = value.len() <= 64
                    && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
                    && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
                if valid {
                    Ok(Self(value))
                } else {
                    Err(InvalidId { kind: stringify!($name), value })
                }
            }

            pub fn generate() -> Self {
                Self(format!("id_{}", uuid::Uuid::new_v4().simple()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::new(String::deserialize(deserializer)?).map_err(D::Error::custom)
            }
        }
    )+};
}

id_type!(
    SessionId,
    SourceId,
    AnalysisId,
    CorrespondenceSetId,
    RegionMatchId,
    ObservationId,
    TrackId,
    NodeId,
    SelectionId,
    LayerId,
    LayerRevisionId,
    ProjectRevisionId,
    WorkspaceRevisionId,
    BranchId,
    CommandId
);

pub type Extensions = BTreeMap<String, Value>;

pub(crate) fn valid_integer(value: u64) -> bool {
    value <= 9_007_199_254_740_991
}

fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub id: ObservationId,
    pub frequency_hz: f64,
    pub amplitude: f64,
    #[serde(deserialize_with = "required_option")]
    pub phase_radians: Option<f64>,
    #[serde(deserialize_with = "required_option")]
    pub track_id: Option<TrackId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisFrame {
    pub frame_index: u64,
    pub sample_index: u64,
    pub timestamp_seconds: f64,
    pub observations: Vec<Observation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backend {
    pub id: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameReference {
    Start,
    Center,
    Explicit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisTiming {
    pub sample_rate_hz: u64,
    pub frame_reference: FrameReference,
    #[serde(deserialize_with = "required_option")]
    pub source_offset_seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkDescriptor {
    pub path: String,
    pub first_frame: u64,
    pub frame_count: u64,
    pub byte_length: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub id: AnalysisId,
    pub source_id: SourceId,
    pub backend: Backend,
    pub parameters: BTreeMap<String, Value>,
    pub amplitude_convention: String,
    pub timing: AnalysisTiming,
    pub frame_count: u64,
    pub track_ids: Vec<TrackId>,
    pub chunks: Vec<ChunkDescriptor>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackMatch {
    pub source_track_id: TrackId,
    pub target_track_id: TrackId,
    pub confidence_score: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackCorrespondence {
    pub source_analysis_id: AnalysisId,
    pub target_analysis_id: AnalysisId,
    pub matches: Vec<TrackMatch>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrespondenceSet {
    pub id: CorrespondenceSetId,
    pub correspondence: TrackCorrespondence,
    pub max_mean_frequency_difference_hz: f64,
    pub max_duration_ratio: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackCorrespondenceRef {
    pub source_track_id: TrackId,
    pub target_track_id: TrackId,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionMatchStatistics {
    #[serde(deserialize_with = "required_option")]
    pub average_frequency_difference_hz: Option<f64>,
    #[serde(deserialize_with = "required_option")]
    pub average_duration_ratio: Option<f64>,
    pub matched_duration_seconds: f64,
    pub matched_observation_count: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionMatch {
    pub id: RegionMatchId,
    pub source_analysis_id: AnalysisId,
    pub target_analysis_id: AnalysisId,
    pub correspondence_set_id: CorrespondenceSetId,
    pub track_correspondences: Vec<TrackCorrespondenceRef>,
    pub matched_track_count: u64,
    pub unmatched_source_track_count: u64,
    pub unmatched_target_track_count: u64,
    pub statistics: RegionMatchStatistics,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceLocation {
    Embedded {
        path: String,
        byte_length: u64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Relative {
        uri: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    AbsoluteFile {
        uri: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioSource {
    pub id: SourceId,
    pub name: String,
    pub sample_rate_hz: u64,
    pub channels: u64,
    pub duration_samples: u64,
    pub sha256: String,
    pub location: SourceLocation,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ElementRef {
    Observation {
        analysis_id: AnalysisId,
        observation_id: ObservationId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Track {
        analysis_id: AnalysisId,
        track_id: TrackId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionDomain {
    Observations,
    Tracks,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SelectionRule {
    FrequencyRange {
        version: u64,
        min_hz: f64,
        max_hz: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    AmplitudeThreshold {
        version: u64,
        min_amplitude: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    TimeRange {
        version: u64,
        start_seconds: f64,
        end_seconds: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    TopN {
        version: u64,
        count: u64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    PaintedRegion {
        version: u64,
        vertices: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    HarmonicParity {
        version: u64,
        fundamental_hz: f64,
        parity: HarmonicParity,
        max_deviation_cents: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarmonicParity {
    Odd,
    Even,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    content = "definition",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum SelectionDefinition {
    Captured {
        members: Vec<ElementRef>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Live {
        rule: SelectionRule,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub id: SelectionId,
    pub name: String,
    pub anchor_node_id: NodeId,
    pub domain: SelectionDomain,
    #[serde(flatten)]
    pub definition: SelectionDefinition,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    Temporal,
    Static,
    Correspondence,
    RegionMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransposeUnit {
    Hertz,
    Ratio,
    Semitones,
    Cents,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum FrequencyTransformMode {
    Additive { delta_hz: f64 },
    Multiplicative { ratio: f64 },
    MultiplicativeAroundPivot { ratio: f64, pivot_hz: f64 },
    Exponential { exponent: f64, pivot_hz: f64 },
    Invert { pivot_hz: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantizationScale {
    #[serde(rename = "chromatic_12_tet")]
    Chromatic12Tet,
    #[serde(rename = "chromatic_24_tet")]
    Chromatic24Tet,
    Major,
    NaturalMinor,
    PentatonicMajor,
    PentatonicMinor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    KeepSelected,
    RemoveSelected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieRule {
    Lower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreezeResolution {
    NearestEarlierOnTie,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "params",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Transformation {
    Source {
        analysis_id: AnalysisId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Freeze {
        requested_seconds: f64,
        resolved_frame_index: u64,
        resolved_seconds: f64,
        resolution: FreezeResolution,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Transpose {
        unit: TransposeUnit,
        amount: f64,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    FrequencyTransform {
        mode: FrequencyTransformMode,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    HarmonicStretch {
        fundamental_hz: f64,
        ratio: f64,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    ExtractRegion {
        time_start_seconds: f64,
        time_end_seconds: f64,
        min_frequency_hz: f64,
        max_frequency_hz: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    CreateCorrespondence {
        correspondence_set_id: CorrespondenceSetId,
        max_mean_frequency_difference_hz: f64,
        max_duration_ratio: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    CreateRegionMatch {
        region_match_id: RegionMatchId,
        correspondence_set_id: CorrespondenceSetId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    CreateSpectralMorph {
        region_match_id: RegionMatchId,
        morph_amount: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Gain {
        multiplier: f64,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Filter {
        mode: FilterMode,
        selection_id: SelectionId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    Quantize {
        base_hz: f64,
        period_ratio: f64,
        degrees_cents: Vec<f64>,
        tie: TieRule,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    QuantizeToScale {
        root_frequency_hz: f64,
        scale: QuantizationScale,
        tolerance_cents: f64,
        #[serde(deserialize_with = "required_option")]
        selection_id: Option<SelectionId>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    SetFrequency {
        frequency_hz: f64,
        selection_id: SelectionId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
    SetAmplitude {
        amplitude: f64,
        selection_id: SelectionId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        extensions: Extensions,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransformationNode {
    pub id: NodeId,
    pub kind_version: u64,
    pub inputs: Vec<NodeId>,
    pub enabled: bool,
    pub output_kind: MaterialKind,
    #[serde(flatten)]
    pub operation: Transformation,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerRevision {
    pub id: LayerRevisionId,
    pub layer_id: LayerId,
    pub name: String,
    pub output_node_id: NodeId,
    pub baseline_node_id: NodeId,
    pub visible: bool,
    pub muted: bool,
    pub solo: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

pub type Layer = LayerRevision;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRevision {
    pub id: ProjectRevisionId,
    pub source_ids: Vec<SourceId>,
    pub analysis_ids: Vec<AnalysisId>,
    pub layer_revision_ids: Vec<LayerRevisionId>,
    pub selection_ids: Vec<SelectionId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub id: BranchId,
    pub name: String,
    pub head_project_revision_id: ProjectRevisionId,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonSlot {
    pub project_revision_id: ProjectRevisionId,
    pub layer_revision_id: LayerRevisionId,
    pub output_node_id: NodeId,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonSlots {
    #[serde(rename = "A")]
    #[serde(deserialize_with = "required_option")]
    pub a: Option<ComparisonSlot>,
    #[serde(rename = "B")]
    #[serde(deserialize_with = "required_option")]
    pub b: Option<ComparisonSlot>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRevision {
    pub id: WorkspaceRevisionId,
    pub project_revision_id: ProjectRevisionId,
    #[serde(deserialize_with = "required_option")]
    pub active_branch_id: Option<BranchId>,
    pub branches: Vec<Branch>,
    pub comparison_slots: ComparisonSlots,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub id: CommandId,
    pub kind: String,
    pub kind_version: u64,
    pub description: String,
    pub created_at: DateTime<FixedOffset>,
    pub before_workspace_id: WorkspaceRevisionId,
    pub after_workspace_id: WorkspaceRevisionId,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub current_workspace: WorkspaceRevisionId,
    pub undo: Vec<CommandId>,
    pub redo: Vec<CommandId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    Original,
    Frozen,
    Trajectory,
    OriginalPlusTransformed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComparisonSide {
    A,
    B,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoopRange {
    pub start_seconds: f64,
    pub end_seconds: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybackState {
    pub mode: PlaybackMode,
    #[serde(deserialize_with = "required_option")]
    pub source_id: Option<SourceId>,
    #[serde(deserialize_with = "required_option")]
    pub layer_id: Option<LayerId>,
    pub cursor_seconds: f64,
    #[serde(rename = "loop")]
    #[serde(deserialize_with = "required_option")]
    pub loop_range: Option<LoopRange>,
    pub speed: f64,
    #[serde(deserialize_with = "required_option")]
    pub comparison_side: Option<ComparisonSide>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormatVersion {
    pub major: u64,
    pub minor: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionMetadata {
    pub id: SessionId,
    pub name: String,
    pub created_at: DateTime<FixedOffset>,
    pub modified_at: DateTime<FixedOffset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub format: String,
    pub version: FormatVersion,
    pub session: SessionMetadata,
    pub sources: Vec<AudioSource>,
    pub analyses: Vec<Analysis>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub correspondence_sets: Vec<CorrespondenceSet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub region_matches: Vec<RegionMatch>,
    pub nodes: Vec<TransformationNode>,
    pub selections: Vec<Selection>,
    pub layer_revisions: Vec<LayerRevision>,
    pub project_revisions: Vec<ProjectRevision>,
    pub workspace_revisions: Vec<WorkspaceRevision>,
    pub commands: Vec<Command>,
    pub history: History,
    #[serde(deserialize_with = "required_option")]
    pub playback: Option<PlaybackState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: Extensions,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_enforce_format() {
        for invalid in ["", "UPPER", "1first", "contains space", "x/y", "é"] {
            assert!(TrackId::new(invalid).is_err(), "{invalid:?}");
        }
        assert!(TrackId::new("a".repeat(65)).is_err());
        assert!(TrackId::new("track_1-example").is_ok());
    }

    #[test]
    fn deserialization_rejects_invalid_identifiers() {
        assert!(serde_json::from_str::<TrackId>("\"BAD\"").is_err());
    }

    #[test]
    fn generated_identifiers_are_valid_and_unique() {
        let first = AnalysisId::generate();
        let second = AnalysisId::generate();
        assert_ne!(first, second);
        assert_eq!(
            AnalysisId::new(first.as_str()).expect("valid generated ID"),
            first
        );
    }
}
