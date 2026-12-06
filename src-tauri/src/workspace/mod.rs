use crate::domain::*;
use crate::session::{SessionError, Validate};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub min_hz: f64,
    pub max_hz: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WorkspaceState {
    pub selected_layer_id: Option<LayerId>,
    pub selected_node_id: Option<NodeId>,
    pub selected_selection_id: Option<SelectionId>,
    pub active_branch_id: Option<BranchId>,
    pub comparison_slot: Option<ComparisonSide>,
    pub viewport: Option<Viewport>,
    pub zoom: Option<f64>,
    pub audition_mode: Option<PlaybackMode>,
    pub inspector_target: Option<InspectorTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InspectorTarget {
    Layer(LayerId),
    Node(NodeId),
    Selection(SelectionId),
}

impl WorkspaceState {
    pub fn validate(&self) -> Result<(), WorkspaceError> {
        if self
            .zoom
            .is_some_and(|zoom| !zoom.is_finite() || zoom <= 0.0)
            || self.viewport.as_ref().is_some_and(|view| {
                !view.start_seconds.is_finite()
                    || view.start_seconds < 0.0
                    || !view.end_seconds.is_finite()
                    || view.end_seconds <= view.start_seconds
                    || !view.min_hz.is_finite()
                    || view.min_hz <= 0.0
                    || !view.max_hz.is_finite()
                    || view.max_hz <= view.min_hz
            })
        {
            return Err(WorkspaceError::InvalidInteractionState);
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("there is no command to {0}")]
    EmptyHistory(&'static str),
    #[error("history references missing command {0}")]
    MissingCommand(CommandId),
    #[error("command does not start at the current workspace")]
    WrongWorkspace,
    #[error("workspace transaction is invalid: {0}")]
    Invalid(#[from] SessionError),
    #[error("invalid transient workspace state")]
    InvalidInteractionState,
    #[error("transaction modified an existing immutable project object")]
    ModifiedImmutableObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceTransition {
    pub playback_cleared: bool,
}

pub fn commit(
    session: &mut Session,
    workspace: WorkspaceRevision,
    command: Command,
) -> Result<WorkspaceTransition, WorkspaceError> {
    if command.before_workspace_id != session.history.current_workspace
        || command.after_workspace_id != workspace.id
    {
        return Err(WorkspaceError::WrongWorkspace);
    }
    let mut candidate = session.clone();
    candidate.workspace_revisions.push(workspace);
    candidate.commands.push(command.clone());
    candidate.history.current_workspace = command.after_workspace_id;
    candidate.history.undo.push(command.id);
    candidate.history.redo.clear();
    let transition = validate_transition(&mut candidate)?;
    *session = candidate;
    Ok(transition)
}

pub fn transact<F>(session: &mut Session, create: F) -> Result<WorkspaceTransition, WorkspaceError>
where
    F: FnOnce(&mut Session) -> Result<(WorkspaceRevision, Command), WorkspaceError>,
{
    let mut candidate = session.clone();
    let (workspace, command) = create(&mut candidate)?;
    if candidate.format != session.format
        || candidate.version != session.version
        || candidate.session != session.session
        || candidate.history != session.history
        || candidate.workspace_revisions != session.workspace_revisions
        || candidate.commands != session.commands
        || !candidate.sources.starts_with(&session.sources)
        || !candidate.analyses.starts_with(&session.analyses)
        || !candidate.nodes.starts_with(&session.nodes)
        || !candidate.selections.starts_with(&session.selections)
        || !candidate
            .layer_revisions
            .starts_with(&session.layer_revisions)
        || !candidate
            .project_revisions
            .starts_with(&session.project_revisions)
    {
        return Err(WorkspaceError::ModifiedImmutableObject);
    }
    let transition = commit(&mut candidate, workspace, command)?;
    *session = candidate;
    Ok(transition)
}

pub fn undo(session: &mut Session) -> Result<WorkspaceTransition, WorkspaceError> {
    let id = session
        .history
        .undo
        .last()
        .ok_or(WorkspaceError::EmptyHistory("undo"))?;
    let command = session
        .commands
        .iter()
        .find(|c| &c.id == id)
        .ok_or_else(|| WorkspaceError::MissingCommand(id.clone()))?;
    if command.after_workspace_id != session.history.current_workspace {
        return Err(WorkspaceError::WrongWorkspace);
    }
    let mut candidate = session.clone();
    candidate.history.current_workspace = command.before_workspace_id.clone();
    let id = candidate
        .history
        .undo
        .pop()
        .ok_or(WorkspaceError::EmptyHistory("undo"))?;
    candidate.history.redo.push(id);
    let transition = validate_transition(&mut candidate)?;
    *session = candidate;
    Ok(transition)
}

pub fn redo(session: &mut Session) -> Result<WorkspaceTransition, WorkspaceError> {
    let id = session
        .history
        .redo
        .last()
        .ok_or(WorkspaceError::EmptyHistory("redo"))?;
    let command = session
        .commands
        .iter()
        .find(|c| &c.id == id)
        .ok_or_else(|| WorkspaceError::MissingCommand(id.clone()))?;
    if command.before_workspace_id != session.history.current_workspace {
        return Err(WorkspaceError::WrongWorkspace);
    }
    let mut candidate = session.clone();
    candidate.history.current_workspace = command.after_workspace_id.clone();
    let id = candidate
        .history
        .redo
        .pop()
        .ok_or(WorkspaceError::EmptyHistory("redo"))?;
    candidate.history.undo.push(id);
    let transition = validate_transition(&mut candidate)?;
    *session = candidate;
    Ok(transition)
}

fn validate_transition(candidate: &mut Session) -> Result<WorkspaceTransition, WorkspaceError> {
    let playback = candidate.playback.take();
    candidate.validate()?;
    candidate.playback = playback;
    let playback_cleared = candidate.validate().is_err();
    if playback_cleared {
        candidate.playback = None;
    }
    Ok(WorkspaceTransition { playback_cleared })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch_command(
        session: &Session,
        workspace_id: &str,
        branch_id: &str,
        command_id: &str,
    ) -> (WorkspaceRevision, Command) {
        let mut workspace = session
            .workspace_revisions
            .iter()
            .find(|workspace| workspace.id == session.history.current_workspace)
            .expect("current workspace")
            .clone();
        workspace.id = WorkspaceRevisionId::new(workspace_id).expect("workspace ID");
        workspace.branches.push(Branch {
            id: BranchId::new(branch_id).expect("branch ID"),
            name: branch_id.into(),
            head_project_revision_id: workspace.project_revision_id.clone(),
            extensions: Extensions::new(),
        });
        let command = Command {
            id: CommandId::new(command_id).expect("command ID"),
            kind: "create_branch".into(),
            kind_version: 1,
            description: "Create branch".into(),
            created_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z").expect("date"),
            before_workspace_id: session.history.current_workspace.clone(),
            after_workspace_id: workspace.id.clone(),
            extensions: Extensions::new(),
        };
        (workspace, command)
    }

    #[test]
    fn branch_commit_undo_redo_restores_workspace() {
        let (mut session, _) = crate::session::tests::example();
        let initial = session.history.current_workspace.clone();
        let (workspace, command) = branch_command(&session, "workspace2", "branch2", "command1");
        commit(&mut session, workspace.clone(), command).expect("commit");
        assert_eq!(session.history.current_workspace, workspace.id);
        undo(&mut session).expect("undo");
        assert_eq!(session.history.current_workspace, initial);
        redo(&mut session).expect("redo");
        assert_eq!(session.history.current_workspace, workspace.id);
    }

    #[test]
    fn edit_after_undo_retains_old_history_and_clears_active_redo() {
        let (mut session, _) = crate::session::tests::example();
        let (workspace, command) = branch_command(&session, "workspace2", "branch2", "command1");
        commit(&mut session, workspace, command).expect("first branch");
        undo(&mut session).expect("undo");
        let (alternative, command) = branch_command(&session, "workspace3", "branch3", "command2");
        commit(&mut session, alternative, command).expect("alternative branch");
        assert!(session.history.redo.is_empty());
        assert!(session
            .commands
            .iter()
            .any(|command| command.id.as_str() == "command1"));
        assert!(session
            .workspace_revisions
            .iter()
            .any(|workspace| workspace.id.as_str() == "workspace2"));
    }

    #[test]
    fn failed_commit_leaves_original_session_unchanged() {
        let (mut session, _) = crate::session::tests::example();
        let original = session.clone();
        let (mut workspace, command) =
            branch_command(&session, "workspace2", "branch2", "command1");
        workspace.project_revision_id = ProjectRevisionId::new("missing").expect("project ID");
        assert!(commit(&mut session, workspace, command).is_err());
        assert_eq!(session, original);
    }

    #[test]
    fn transaction_can_commit_new_graph_and_project_atomically() {
        let (mut session, _) = crate::session::tests::example();
        let (mut workspace, command) =
            branch_command(&session, "workspace2", "branch2", "command1");
        let previous_project = session.project_revisions[0].clone();
        let previous_layer = session.layer_revisions[0].clone();
        let previous_node = session.nodes[2].clone();
        let transition = transact(&mut session, |candidate| {
            let mut node = previous_node;
            node.id = NodeId::new("node_new").expect("node ID");
            node.inputs = vec![NodeId::new("node_transpose").expect("node ID")];
            candidate.nodes.push(node);

            let mut layer = previous_layer;
            layer.id = LayerRevisionId::new("layer_rev2").expect("layer ID");
            layer.output_node_id = NodeId::new("node_new").expect("node ID");
            candidate.layer_revisions.push(layer);

            let mut project = previous_project;
            project.id = ProjectRevisionId::new("project2").expect("project ID");
            project.layer_revision_ids =
                vec![LayerRevisionId::new("layer_rev2").expect("layer ID")];
            workspace.project_revision_id = project.id.clone();
            workspace.branches[0].head_project_revision_id = project.id.clone();
            candidate.project_revisions.push(project);
            Ok((workspace, command))
        })
        .expect("transaction");
        assert!(!transition.playback_cleared);
        assert_eq!(session.history.current_workspace.as_str(), "workspace2");
        assert_eq!(session.nodes[2].id.as_str(), "node_transpose");
        assert_eq!(session.nodes[3].id.as_str(), "node_new");
        undo(&mut session).expect("undo");
        assert_eq!(session.history.current_workspace.as_str(), "workspace1");
        redo(&mut session).expect("redo");
        assert_eq!(session.history.current_workspace.as_str(), "workspace2");
    }

    #[test]
    fn transaction_rejects_mutation_of_existing_objects() {
        let (mut session, _) = crate::session::tests::example();
        let original = session.clone();
        let (workspace, command) = branch_command(&session, "workspace2", "branch2", "command1");
        let result = transact(&mut session, |candidate| {
            candidate.nodes[0].enabled = false;
            Ok((workspace, command))
        });
        assert!(matches!(
            result,
            Err(WorkspaceError::ModifiedImmutableObject)
        ));
        assert_eq!(session, original);
    }

    #[test]
    fn empty_undo_does_not_change_session() {
        let (mut session, _) = crate::session::tests::example();
        let before = session.clone();
        assert!(matches!(
            undo(&mut session),
            Err(WorkspaceError::EmptyHistory("undo"))
        ));
        assert_eq!(session, before);
    }

    #[test]
    fn empty_redo_does_not_change_session() {
        let (mut session, _) = crate::session::tests::example();
        let before = session.clone();
        assert!(matches!(
            redo(&mut session),
            Err(WorkspaceError::EmptyHistory("redo"))
        ));
        assert_eq!(session, before);
    }

    #[test]
    fn multiple_undo_redo_steps_restore_exact_snapshots() {
        let (mut session, _) = crate::session::tests::example();
        let initial = session.history.current_workspace.clone();
        let (first, command) = branch_command(&session, "workspace2", "branch2", "command1");
        commit(&mut session, first.clone(), command).unwrap();
        let (second, command) = branch_command(&session, "workspace3", "branch3", "command2");
        commit(&mut session, second.clone(), command).unwrap();
        undo(&mut session).unwrap();
        assert_eq!(session.history.current_workspace, first.id);
        undo(&mut session).unwrap();
        assert_eq!(session.history.current_workspace, initial);
        redo(&mut session).unwrap();
        assert_eq!(session.history.current_workspace, first.id);
        redo(&mut session).unwrap();
        assert_eq!(session.history.current_workspace, second.id);
    }

    #[test]
    fn failed_transaction_closure_is_atomic() {
        let (mut session, _) = crate::session::tests::example();
        let before = session.clone();
        let result = transact(&mut session, |candidate| {
            candidate.nodes.clear();
            Err(WorkspaceError::InvalidInteractionState)
        });
        assert!(matches!(
            result,
            Err(WorkspaceError::InvalidInteractionState)
        ));
        assert_eq!(session, before);
    }

    #[test]
    fn command_from_wrong_workspace_is_atomic() {
        let (mut session, _) = crate::session::tests::example();
        let before = session.clone();
        let (workspace, mut command) =
            branch_command(&session, "workspace2", "branch2", "command1");
        command.before_workspace_id = WorkspaceRevisionId::new("missing").unwrap();
        assert!(matches!(
            commit(&mut session, workspace, command),
            Err(WorkspaceError::WrongWorkspace)
        ));
        assert_eq!(session, before);
    }
}
