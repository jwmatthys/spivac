use crate::domain::{AnalysisId, MaterialKind, TrackId};
use crate::evaluation::{ComputedFrame, ComputedObservation, ComputedView};
use std::collections::BTreeMap;

pub const SAMPLE_RATE: u32 = 48_000;
const STATIC_DURATION_SECONDS: f64 = 2.0;
const ENVELOPE_SECONDS: f64 = 0.020;
const PEAK_LEVEL: f64 = 0.8;

#[derive(Debug)]
pub struct PcmBuffer {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

type TrackKey = (AnalysisId, TrackId);

struct Oscillator {
    key: Option<TrackKey>,
    phase: f64,
    frequency_start: f64,
    frequency_end: f64,
    amplitude_start: f64,
    amplitude_end: f64,
    fade_start: f64,
    fade_end: f64,
}

struct TrackRun {
    first_frame: usize,
    last_frame: usize,
}

fn track_runs(view: &ComputedView) -> BTreeMap<TrackKey, Vec<TrackRun>> {
    let mut tracks: BTreeMap<TrackKey, Vec<TrackRun>> = BTreeMap::new();
    for (index, frame) in view.frames.iter().enumerate() {
        for key in frame.observations.iter().filter_map(track_key) {
            let runs = tracks.entry(key).or_default();
            if let Some(run) = runs.last_mut().filter(|run| run.last_frame + 1 == index) {
                run.last_frame = index;
            } else {
                runs.push(TrackRun {
                    first_frame: index,
                    last_frame: index,
                });
            }
        }
    }
    tracks
}

fn track_key(observation: &ComputedObservation) -> Option<TrackKey> {
    observation
        .observation
        .track_id
        .as_ref()
        .map(|track| (observation.analysis_id.clone(), track.clone()))
}

fn validate_frame(frame: &ComputedFrame) -> Result<(), String> {
    if !frame.timestamp_seconds.is_finite() || frame.timestamp_seconds < 0.0 {
        return Err("material has an invalid frame time".into());
    }
    let mut tracks = BTreeMap::new();
    for observation in &frame.observations {
        let value = &observation.observation;
        if !value.frequency_hz.is_finite()
            || value.frequency_hz <= 0.0
            || !value.amplitude.is_finite()
            || value.amplitude < 0.0
            || value.phase_radians.is_some_and(|phase| !phase.is_finite())
        {
            return Err("material has an invalid spectral observation".into());
        }
        if let Some(key) = track_key(observation) {
            if tracks.insert(key, ()).is_some() {
                return Err("material has duplicate track observations in one frame".into());
            }
        }
    }
    Ok(())
}

fn sample_count(duration: f64, sample_rate: u32) -> Result<usize, String> {
    let count = (duration * f64::from(sample_rate)).ceil();
    if !count.is_finite() || count < 0.0 || count >= usize::MAX as f64 {
        return Err("material duration is too large to render".into());
    }
    Ok(count as usize)
}

fn oscillator(
    left: Option<&ComputedObservation>,
    right: Option<&ComputedObservation>,
    phases: &BTreeMap<TrackKey, f64>,
    runs: &BTreeMap<TrackKey, Vec<TrackRun>>,
    frames: &[ComputedFrame],
    frame_index: usize,
) -> Oscillator {
    let reference = left.or(right).expect("an oscillator has an observation");
    let key = track_key(reference);
    let phase = key
        .as_ref()
        .and_then(|id| phases.get(id).copied())
        .unwrap_or(reference.observation.phase_radians.unwrap_or(0.0));
    let (fade_start, fade_end) =
        if let Some(track_runs) = key.as_ref().and_then(|key| runs.get(key)) {
            let observation_index = frame_index + usize::from(left.is_none());
            let run_index = track_runs.partition_point(|run| run.last_frame < observation_index);
            let run = &track_runs[run_index];
            (
                frames[run.first_frame.saturating_sub(1)].timestamp_seconds,
                frames[(run.last_frame + 1).min(frames.len() - 1)].timestamp_seconds,
            )
        } else {
            (
                frames[frame_index].timestamp_seconds,
                frames[frame_index + 1].timestamp_seconds,
            )
        };
    Oscillator {
        key,
        phase,
        frequency_start: left.unwrap_or(reference).observation.frequency_hz,
        frequency_end: right.unwrap_or(reference).observation.frequency_hz,
        amplitude_start: left.map_or(0.0, |item| item.observation.amplitude),
        amplitude_end: right.map_or(0.0, |item| item.observation.amplitude),
        fade_start,
        fade_end,
    }
}

fn segment_oscillators(
    left: &ComputedFrame,
    right: &ComputedFrame,
    phases: &BTreeMap<TrackKey, f64>,
    runs: &BTreeMap<TrackKey, Vec<TrackRun>>,
    frames: &[ComputedFrame],
    frame_index: usize,
) -> Vec<Oscillator> {
    let mut next: BTreeMap<_, _> = right
        .observations
        .iter()
        .filter_map(|item| track_key(item).map(|key| (key, item)))
        .collect();
    let mut oscillators = Vec::new();
    for item in &left.observations {
        let matched = track_key(item).and_then(|key| next.remove(&key));
        oscillators.push(oscillator(
            Some(item),
            matched,
            phases,
            runs,
            frames,
            frame_index,
        ));
    }
    for item in next.into_values() {
        oscillators.push(oscillator(
            None,
            Some(item),
            phases,
            runs,
            frames,
            frame_index,
        ));
    }
    for item in right
        .observations
        .iter()
        .filter(|item| track_key(item).is_none())
    {
        oscillators.push(oscillator(
            None,
            Some(item),
            phases,
            runs,
            frames,
            frame_index,
        ));
    }
    oscillators
}

/// Render evaluator output to mono PCM; temporal tracks interpolate between observations.
pub fn render_material(view: &ComputedView, start_seconds: f64) -> Result<PcmBuffer, String> {
    if !start_seconds.is_finite() || start_seconds < 0.0 {
        return Err("playhead time must be finite and non-negative".into());
    }

    let first = view
        .frames
        .first()
        .ok_or("material has no frames to audition")?;
    for frame in &view.frames {
        validate_frame(frame)?;
    }
    if view
        .frames
        .windows(2)
        .any(|pair| pair[0].timestamp_seconds > pair[1].timestamp_seconds)
    {
        return Err("material frame times are out of order".into());
    }
    let is_static = view.kind == MaterialKind::Static || view.frames.len() == 1;
    if !matches!(view.kind, MaterialKind::Static | MaterialKind::Temporal) {
        return Err("material cannot be auditioned".into());
    }
    if view.kind == MaterialKind::Static && view.frames.len() != 1 {
        return Err("static material must contain exactly one frame".into());
    }
    let last = view.frames.last().expect("first frame exists");
    let duration = if is_static {
        STATIC_DURATION_SECONDS
    } else {
        last.timestamp_seconds - first.timestamp_seconds
    };
    if !is_static
        && (start_seconds < first.timestamp_seconds || start_seconds >= last.timestamp_seconds)
    {
        return Err("no material audio remains at the playhead".into());
    }
    let length = sample_count(duration, SAMPLE_RATE)?;
    if length == 0 {
        return Err("material has no duration to audition".into());
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(length)
        .map_err(|error| format!("cannot allocate audio buffer: {error}"))?;
    samples.resize(length, 0.0_f64);

    if is_static {
        for item in &first.observations {
            let observation = &item.observation;
            if observation.frequency_hz >= f64::from(SAMPLE_RATE) / 2.0 {
                continue;
            }
            let mut phase = observation.phase_radians.unwrap_or(0.0);
            let step = std::f64::consts::TAU * observation.frequency_hz / f64::from(SAMPLE_RATE);
            for sample in &mut samples {
                *sample += observation.amplitude * phase.sin();
                phase = (phase + step).rem_euclid(std::f64::consts::TAU);
            }
        }
    } else {
        let mut phases = BTreeMap::new();
        let runs = track_runs(view);
        for (frame_index, pair) in view.frames.windows(2).enumerate() {
            let segment_duration = pair[1].timestamp_seconds - pair[0].timestamp_seconds;
            if segment_duration == 0.0 {
                continue;
            }
            let start = sample_count(
                pair[0].timestamp_seconds - first.timestamp_seconds,
                SAMPLE_RATE,
            )?
            .min(length);
            let end = sample_count(
                pair[1].timestamp_seconds - first.timestamp_seconds,
                SAMPLE_RATE,
            )?
            .min(length);
            let mut oscillators = segment_oscillators(
                &pair[0],
                &pair[1],
                &phases,
                &runs,
                &view.frames,
                frame_index,
            );
            for (index, sample) in samples.iter_mut().enumerate().take(end).skip(start) {
                let time = first.timestamp_seconds + index as f64 / f64::from(SAMPLE_RATE);
                let fraction =
                    ((time - pair[0].timestamp_seconds) / segment_duration).clamp(0.0, 1.0);
                for oscillator in &mut oscillators {
                    let frequency = oscillator.frequency_start
                        + fraction * (oscillator.frequency_end - oscillator.frequency_start);
                    let amplitude = oscillator.amplitude_start
                        + fraction * (oscillator.amplitude_end - oscillator.amplitude_start);
                    let attack =
                        ((time - oscillator.fade_start) / ENVELOPE_SECONDS).clamp(0.0, 1.0);
                    let release = ((oscillator.fade_end - time) / ENVELOPE_SECONDS).clamp(0.0, 1.0);
                    if frequency < f64::from(SAMPLE_RATE) / 2.0 {
                        *sample += amplitude * attack.min(release) * oscillator.phase.sin();
                    }
                    oscillator.phase = (oscillator.phase
                        + std::f64::consts::TAU * frequency.rem_euclid(f64::from(SAMPLE_RATE))
                            / f64::from(SAMPLE_RATE))
                    .rem_euclid(std::f64::consts::TAU);
                }
            }
            phases.clear();
            for oscillator in oscillators {
                if oscillator.amplitude_end > 0.0 {
                    if let Some(key) = oscillator.key {
                        phases.insert(key, oscillator.phase);
                    }
                }
            }
        }
    }

    let offset = if is_static {
        0
    } else {
        sample_count(start_seconds - first.timestamp_seconds, SAMPLE_RATE)?.min(length)
    };
    if offset == length {
        return Err("no material audio remains at the playhead".into());
    }
    let samples = &samples[offset..];
    let peak = samples.iter().try_fold(0.0_f64, |peak, sample| {
        if sample.is_finite() {
            Ok(peak.max(sample.abs()))
        } else {
            Err("rendered audio is not finite")
        }
    })?;
    let envelope_samples = sample_count(ENVELOPE_SECONDS, SAMPLE_RATE)?.max(1);
    let mut output = Vec::new();
    output
        .try_reserve_exact(samples.len())
        .map_err(|error| format!("cannot allocate PCM buffer: {error}"))?;
    for (index, sample) in samples.iter().enumerate() {
        let attack = (index as f64 / envelope_samples as f64).min(1.0);
        let release = ((samples.len() - 1 - index) as f64 / envelope_samples as f64).min(1.0);
        let normalized = if peak > 0.0 {
            (sample / peak) * PEAK_LEVEL
        } else {
            0.0
        };
        output.push((normalized * attack.min(release)) as f32);
    }
    Ok(PcmBuffer {
        sample_rate: SAMPLE_RATE,
        samples: output,
    })
}
