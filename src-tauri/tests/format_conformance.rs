use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use spivac::domain::{AnalysisFrame, Session};
use spivac::session::{save, LoadedSession};
use std::collections::BTreeMap;
use std::io::Write;

#[path = "support/session_example.rs"]
mod session_example;

fn example() -> (Value, Vec<u8>) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    (serde_json::from_str(&manifest).unwrap(), chunk.into_bytes())
}

fn assert_required_fields(value: &Value, pointer: &str, fields: &[&str]) {
    for field in fields {
        let mut mutated = value.clone();
        mutated
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(*field);
        assert!(
            serde_json::from_value::<Session>(mutated).is_err(),
            "missing required field {pointer}/{field}"
        );
    }
}

#[test]
fn unsupported_format_versions_and_kinds_are_rejected() {
    let (value, _) = example();
    for (major, minor) in [(2, 0), (1, 1), (0, 0)] {
        let mut manifest = value.clone();
        manifest["version"] = json!({"major":major,"minor":minor});
        let session: Session = serde_json::from_value(manifest).unwrap();
        assert!(spivac::session::Validate::validate(&session).is_err());
    }
    let mut manifest = value;
    manifest["nodes"][0]["kind_version"] = json!(2);
    let session: Session = serde_json::from_value(manifest).unwrap();
    assert!(spivac::session::Validate::validate(&session).is_err());
}

#[test]
fn all_documented_manifest_record_fields_are_required() {
    let (mut value, _) = example();
    value["commands"] = json!([{
        "id":"command1", "kind":"edit", "kind_version":1,
        "description":"edit", "created_at":"2026-01-01T00:00:00Z",
        "before_workspace_id":"workspace1", "after_workspace_id":"workspace2"
    }]);
    value["playback"]["loop"] = json!({"start_seconds":0.0,"end_seconds":1.0});
    for (pointer, fields) in [
        (
            "",
            &[
                "format",
                "version",
                "session",
                "sources",
                "analyses",
                "nodes",
                "selections",
                "layer_revisions",
                "project_revisions",
                "workspace_revisions",
                "commands",
                "history",
                "playback",
            ][..],
        ),
        ("/version", &["major", "minor"]),
        ("/session", &["id", "name", "created_at", "modified_at"]),
        (
            "/sources/0",
            &[
                "id",
                "name",
                "sample_rate_hz",
                "channels",
                "duration_samples",
                "sha256",
                "location",
            ],
        ),
        ("/sources/0/location", &["kind", "uri"]),
        (
            "/analyses/0",
            &[
                "id",
                "source_id",
                "backend",
                "parameters",
                "amplitude_convention",
                "timing",
                "frame_count",
                "track_ids",
                "chunks",
            ],
        ),
        ("/analyses/0/backend", &["id", "version"]),
        (
            "/analyses/0/timing",
            &["sample_rate_hz", "frame_reference", "source_offset_seconds"],
        ),
        (
            "/analyses/0/chunks/0",
            &[
                "path",
                "first_frame",
                "frame_count",
                "byte_length",
                "sha256",
            ],
        ),
        (
            "/nodes/0",
            &[
                "id",
                "kind",
                "kind_version",
                "inputs",
                "enabled",
                "output_kind",
                "params",
            ],
        ),
        (
            "/selections/0",
            &[
                "id",
                "name",
                "anchor_node_id",
                "domain",
                "mode",
                "definition",
            ],
        ),
        ("/selections/0/definition", &["members"]),
        (
            "/selections/0/definition/members/0",
            &["kind", "analysis_id", "observation_id"],
        ),
        (
            "/layer_revisions/0",
            &[
                "id",
                "layer_id",
                "name",
                "output_node_id",
                "baseline_node_id",
                "visible",
                "muted",
                "solo",
            ],
        ),
        (
            "/project_revisions/0",
            &[
                "id",
                "source_ids",
                "analysis_ids",
                "layer_revision_ids",
                "selection_ids",
            ],
        ),
        (
            "/workspace_revisions/0",
            &[
                "id",
                "project_revision_id",
                "active_branch_id",
                "branches",
                "comparison_slots",
            ],
        ),
        (
            "/workspace_revisions/0/branches/0",
            &["id", "name", "head_project_revision_id"],
        ),
        ("/workspace_revisions/0/comparison_slots", &["A", "B"]),
        (
            "/workspace_revisions/0/comparison_slots/A",
            &["project_revision_id", "layer_revision_id", "output_node_id"],
        ),
        (
            "/commands/0",
            &[
                "id",
                "kind",
                "kind_version",
                "description",
                "created_at",
                "before_workspace_id",
                "after_workspace_id",
            ],
        ),
        ("/history", &["current_workspace", "undo", "redo"]),
        (
            "/playback",
            &[
                "mode",
                "source_id",
                "layer_id",
                "cursor_seconds",
                "loop",
                "speed",
                "comparison_side",
            ],
        ),
        ("/playback/loop", &["start_seconds", "end_seconds"]),
    ] {
        assert_required_fields(&value, pointer, fields);
    }
}

#[test]
fn operation_and_selection_variant_fields_are_required() {
    let (value, _) = example();
    for (kind, params) in [
        ("source", json!({"analysis_id":"an1"})),
        (
            "freeze",
            json!({"requested_seconds":0.0,"resolved_frame_index":0,"resolved_seconds":0.0,"resolution":"nearest_earlier_on_tie"}),
        ),
        (
            "transpose",
            json!({"unit":"semitones","amount":7.0,"selection_id":null}),
        ),
        ("gain", json!({"multiplier":1.0,"selection_id":null})),
        (
            "filter",
            json!({"mode":"keep_selected","selection_id":"sel1"}),
        ),
        (
            "quantize",
            json!({"base_hz":440.0,"period_ratio":2.0,"degrees_cents":[0.0],"tie":"lower","selection_id":null}),
        ),
        (
            "create_correspondence",
            json!({
                "correspondence_set_id":"correspondence_1",
                "max_mean_frequency_difference_hz":50.0,
                "max_duration_ratio":2.0
            }),
        ),
        (
            "create_region_match",
            json!({
                "region_match_id":"region_match_1",
                "correspondence_set_id":"correspondence_1"
            }),
        ),
        (
            "set_frequency",
            json!({"frequency_hz":440.0,"selection_id":"sel1"}),
        ),
        (
            "set_amplitude",
            json!({"amplitude":1.0,"selection_id":"sel1"}),
        ),
    ] {
        let mut manifest = value.clone();
        manifest["nodes"][2]["kind"] = json!(kind);
        manifest["nodes"][2]["params"] = params;
        let fields: Vec<_> = manifest["nodes"][2]["params"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let fields: Vec<_> = fields.iter().map(String::as_str).collect();
        assert_required_fields(&manifest, "/nodes/2/params", &fields);
        manifest["nodes"][2]["params"]["extensions"] = json!({"org.example.operation":[1,2]});
        let parsed: Session = serde_json::from_value(manifest.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), manifest);
    }
    for rule in [
        json!({"kind":"frequency_range","version":1,"min_hz":0.0,"max_hz":1000.0}),
        json!({"kind":"time_range","version":1,"start_seconds":0.0,"end_seconds":1.0}),
        json!({"kind":"top_n","version":1,"count":3}),
        json!({"kind":"painted_region","version":1,"vertices":[[0.0,1.0],[1.0,1.0],[0.0,2.0]]}),
        json!({"kind":"harmonic_parity","version":1,"fundamental_hz":440.0,"parity":"odd","max_deviation_cents":10.0}),
    ] {
        let mut manifest = value.clone();
        manifest["selections"][0]["mode"] = json!("live");
        manifest["selections"][0]["definition"] = json!({"rule": rule});
        let fields: Vec<_> = manifest["selections"][0]["definition"]["rule"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let fields: Vec<_> = fields.iter().map(String::as_str).collect();
        assert_required_fields(&manifest, "/selections/0/definition/rule", &fields);
        manifest["selections"][0]["definition"]["extensions"] =
            json!({"org.example.definition":true});
        manifest["selections"][0]["definition"]["rule"]["extensions"] =
            json!({"org.example.rule":[null]});
        let parsed: Session = serde_json::from_value(manifest.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), manifest);
    }
    for location in [
        json!({"kind":"relative","uri":"audio/example.wav"}),
        json!({"kind":"absolute_file","uri":"file:///audio/example.wav"}),
        json!({"kind":"embedded","path":"audio/source1/a.wav","byte_length":1}),
    ] {
        let mut manifest = value.clone();
        manifest["sources"][0]["location"] = location;
        let fields: Vec<_> = manifest["sources"][0]["location"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let fields: Vec<_> = fields.iter().map(String::as_str).collect();
        assert_required_fields(&manifest, "/sources/0/location", &fields);
        manifest["sources"][0]["location"]["extensions"] = json!({"org.example.location":42});
        let parsed: Session = serde_json::from_value(manifest.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), manifest);
    }
    let mut tracks = value.clone();
    tracks["selections"][0]["domain"] = json!("tracks");
    tracks["selections"][0]["definition"]["members"][0] = json!({"kind":"track","analysis_id":"an1","track_id":"track1","extensions":{"org.example.member":true}});
    assert_required_fields(
        &tracks,
        "/selections/0/definition/members/0",
        &["kind", "analysis_id", "track_id"],
    );
    let parsed: Session = serde_json::from_value(tracks.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), tracks);
}

#[test]
fn documented_nullable_fields_accept_null_but_nonnullable_fields_do_not() {
    let (value, _) = example();
    for pointer in [
        "/playback",
        "/analyses/0/timing/source_offset_seconds",
        "/nodes/2/params/selection_id",
        "/workspace_revisions/0/active_branch_id",
        "/workspace_revisions/0/comparison_slots/A",
        "/workspace_revisions/0/comparison_slots/B",
        "/playback/source_id",
        "/playback/layer_id",
        "/playback/loop",
        "/playback/comparison_side",
    ] {
        let mut mutated = value.clone();
        *mutated.pointer_mut(pointer).unwrap() = Value::Null;
        assert!(
            serde_json::from_value::<Session>(mutated).is_ok(),
            "{pointer}"
        );
    }
    for pointer in ["/sources/0/name", "/nodes/0/enabled", "/history/undo"] {
        let mut mutated = value.clone();
        *mutated.pointer_mut(pointer).unwrap() = Value::Null;
        assert!(
            serde_json::from_value::<Session>(mutated).is_err(),
            "{pointer}"
        );
    }
}

#[test]
fn frame_and_observation_fields_are_required_and_nullable_fields_are_explicit() {
    let (_, bytes) = example();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    for (pointer, fields) in [
        (
            "",
            &[
                "frame_index",
                "sample_index",
                "timestamp_seconds",
                "observations",
            ][..],
        ),
        (
            "/observations/0",
            &[
                "id",
                "frequency_hz",
                "amplitude",
                "phase_radians",
                "track_id",
            ],
        ),
    ] {
        for field in fields {
            let mut mutated = value.clone();
            mutated
                .pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(*field);
            assert!(
                serde_json::from_value::<AnalysisFrame>(mutated).is_err(),
                "{pointer}/{field}"
            );
        }
    }
    for field in ["phase_radians", "track_id"] {
        let mut mutated = value.clone();
        mutated["observations"][0][field] = Value::Null;
        assert!(
            serde_json::from_value::<AnalysisFrame>(mutated).is_ok(),
            "{field}"
        );
    }
}

#[test]
fn relationship_registries_default_empty_for_older_manifests() {
    let (value, _) = example();
    assert!(value.get("correspondence_sets").is_none());
    assert!(value.get("region_matches").is_none());
    let session: Session = serde_json::from_value(value).expect("legacy manifest");
    assert!(session.correspondence_sets.is_empty());
    assert!(session.region_matches.is_empty());
    let serialized = serde_json::to_value(session).expect("serialize session");
    assert!(serialized.get("correspondence_sets").is_none());
    assert!(serialized.get("region_matches").is_none());
}

#[test]
fn nested_manifest_and_frame_extensions_survive_save_load() {
    let (mut value, bytes) = example();
    value["playback"]["loop"] = json!({"start_seconds":0.0,"end_seconds":1.0});
    for pointer in [
        "",
        "/version",
        "/session",
        "/sources/0",
        "/sources/0/location",
        "/analyses/0",
        "/analyses/0/backend",
        "/analyses/0/timing",
        "/analyses/0/chunks/0",
        "/nodes/0",
        "/nodes/0/params",
        "/selections/0",
        "/selections/0/definition",
        "/selections/0/definition/members/0",
        "/layer_revisions/0",
        "/project_revisions/0",
        "/workspace_revisions/0",
        "/workspace_revisions/0/branches/0",
        "/workspace_revisions/0/comparison_slots",
        "/workspace_revisions/0/comparison_slots/A",
        "/history",
        "/playback",
        "/playback/loop",
    ] {
        value.pointer_mut(pointer).unwrap()["extensions"] =
            json!({"org.example.unknown":{"nested":[null,true,42]}});
    }
    let mut frame: Value = serde_json::from_slice(&bytes).unwrap();
    frame["extensions"] = json!({"org.example.frame":[1,2]});
    frame["observations"][0]["extensions"] = json!({"org.example.observation":{"x":true}});
    let mut chunk = serde_json::to_vec(&frame).unwrap();
    chunk.push(b'\n');
    value["analyses"][0]["chunks"][0]["byte_length"] = json!(chunk.len());
    value["analyses"][0]["chunks"][0]["sha256"] = json!(format!("{:x}", Sha256::digest(&chunk)));
    let session: Session = serde_json::from_value(value.clone()).unwrap();
    let assets = BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk)]);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("extensions.spivac");
    save(&path, &session, &assets).unwrap();
    let loaded = LoadedSession::open(path).unwrap();
    assert_eq!(serde_json::to_value(&loaded.session).unwrap(), value);
    let mut store = loaded.analysis_store(&session.analyses[0].id).unwrap();
    assert_eq!(
        serde_json::to_value(store.frame(0).unwrap()).unwrap(),
        frame
    );
}

fn cross_chunk_archive(duplicate: bool) -> (tempfile::TempDir, LoadedSession) {
    let (mut value, bytes) = example();
    let mut first: Value = serde_json::from_slice(&bytes).unwrap();
    let mut second = first.clone();
    second["frame_index"] = json!(1);
    second["sample_index"] = json!(512);
    second["timestamp_seconds"] = json!(if duplicate { 1.0 } else { 0.0 });
    if !duplicate {
        first["timestamp_seconds"] = json!(1.0);
        second["observations"][0]["id"] = json!("obs2");
    }
    let make_chunk = |frame: &Value| {
        let mut bytes = serde_json::to_vec(frame).unwrap();
        bytes.push(b'\n');
        bytes
    };
    let first_bytes = make_chunk(&first);
    let second_bytes = make_chunk(&second);
    let descriptor = |path: &str, first_frame: u64, bytes: &[u8]| {
        json!({
            "path":path, "first_frame":first_frame, "frame_count":1,
            "byte_length":bytes.len(), "sha256":format!("{:x}", Sha256::digest(bytes))
        })
    };
    value["analyses"][0]["frame_count"] = json!(2);
    value["analyses"][0]["chunks"] = json!([
        descriptor("analyses/an1/chunk-0.jsonl", 0, &first_bytes),
        descriptor("analyses/an1/chunk-1.jsonl", 1, &second_bytes),
    ]);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("cross-chunk.spivac");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut writer, &value).unwrap();
    writer
        .start_file("analyses/an1/chunk-0.jsonl", options)
        .unwrap();
    writer.write_all(&first_bytes).unwrap();
    writer
        .start_file("analyses/an1/chunk-1.jsonl", options)
        .unwrap();
    writer.write_all(&second_bytes).unwrap();
    writer.finish().unwrap();
    let loaded = LoadedSession::open(path).unwrap();
    (directory, loaded)
}

#[test]
fn full_integrity_check_rejects_cross_chunk_duplicate_observation() {
    let (_directory, loaded) = cross_chunk_archive(true);
    let mut store = loaded
        .analysis_store(&loaded.session.analyses[0].id)
        .unwrap();
    assert!(store.frame(1).is_ok());
    let error = store.verify_all().unwrap_err().to_string();
    assert!(
        error.contains("duplicate observation across chunks"),
        "{error}"
    );
}

#[test]
fn full_integrity_check_rejects_cross_chunk_timestamp_reversal() {
    let (_directory, loaded) = cross_chunk_archive(false);
    let mut store = loaded
        .analysis_store(&loaded.session.analyses[0].id)
        .unwrap();
    assert!(store.frame(1).is_ok());
    let error = store.verify_all().unwrap_err().to_string();
    assert!(
        error.contains("timestamps decrease across chunks"),
        "{error}"
    );
}
