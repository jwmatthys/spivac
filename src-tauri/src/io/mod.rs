//! File I/O module
//!
//! Handles importing and exporting analysis data in various formats:
//! - Sigmund/SPEAR format (original)
//! - SpIVAC export format (re-importable)
//! - Pure Data format (pd-spivac)

use crate::analysis::{Analysis, AnalysisFrame, AnalysisMetadata, AnalysisParameters, Partial};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportOptions {
    pub path: String,
    pub num_partials: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportOptions {
    pub analysis_data: Vec<ExportFrame>,
    pub output_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportFrame {
    pub timestamp: f32,
    pub transformed_frequencies: Vec<f32>,
    pub amplitudes: Vec<f32>,
    pub parameters: TransformParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformParams {
    pub pivot: f32,
    pub add_hz: f32,
    pub mult_ratio: f32,
    pub exponent: f32,
}

/// Import a legacy SPEAR/Sigmund analysis file
#[tauri::command]
pub async fn import_legacy_file(options: ImportOptions) -> Result<Analysis, String> {
    let path = Path::new(&options.path);
    
    if !path.exists() {
        return Err(format!("File not found: {}", options.path));
    }

    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {}", e))?;

    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return Err("Empty file".to_string());
    }

    let first_line = lines[0];
    
    if first_line.starts_with("SpIVAC:") {
        import_spivac_format(&lines, options.num_partials)
    } else if first_line.starts_with("pd-spivac") {
        import_pd_format(&lines, options.num_partials)
    } else {
        import_sigmund_format(&lines, options.num_partials, path)
    }
}

/// Import Sigmund/SPEAR format file
fn import_sigmund_format(
    lines: &[&str],
    num_partials: Option<usize>,
    path: &Path,
) -> Result<Analysis, String> {
    log::info!("Importing Sigmund format");
    
    // Parse header to find dataSize
    let data_size_line = lines.iter()
        .find(|line| line.contains("dataSize"))
        .ok_or("Could not find dataSize in header")?;
    
    let data_size: usize = data_size_line
        .split_whitespace()
        .nth(1)
        .ok_or("Invalid dataSize format")?
        .parse()
        .map_err(|_| "dataSize is not a number")?;

    log::info!("Found {} frames", data_size);

    // Parse frame data (starting after header)
    let mut frames = Vec::new();
    let frame_data_start = lines.iter().position(|line| {
        // Frame data typically starts 5 lines after header
        lines.len() - data_size <= lines.iter().position(|l| l == line).unwrap_or(0)
    }).unwrap_or(5);

    for (idx, line) in lines[frame_data_start..].iter().enumerate() {
        if idx >= data_size {
            break;
        }

        if let Ok(frame) = parse_sigmund_frame(line, idx as f32 / 44100.0, num_partials) {
            frames.push(frame);
        }
    }

    let duration = if !frames.is_empty() {
        frames.last().unwrap().timestamp_seconds
    } else {
        0.0
    };

    Ok(Analysis {
        frames,
        sample_rate: 44100,
        duration_seconds: duration,
        metadata: AnalysisMetadata {
            source_file: path.to_string_lossy().to_string(),
            analysis_date: chrono::Local::now().to_string(),
            algorithm: "Sigmund/SPEAR".to_string(),
            parameters: AnalysisParameters {
                num_partials: num_partials.unwrap_or(30),
                ..Default::default()
            },
        },
    })
}

/// Parse a single Sigmund frame line
fn parse_sigmund_frame(
    line: &str,
    timestamp: f32,
    num_partials: Option<usize>,
) -> Result<AnalysisFrame, String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    
    if parts.len() < 2 {
        return Err("Invalid frame format".to_string());
    }

    let time: f32 = parts[0].parse().map_err(|_| "Invalid timestamp")?;
    let num_partials_in_frame: usize = parts[1].parse().map_err(|_| "Invalid partial count")?;

    let mut partials = Vec::new();
    let mut total_energy = 0.0;

    // Parse partials (triplets: freq, amp, confidence)
    for i in 0..num_partials_in_frame {
        let freq_idx = 2 + (i * 3);
        let amp_idx = freq_idx + 1;
        let conf_idx = freq_idx + 2;

        if freq_idx < parts.len() && amp_idx < parts.len() {
            if let (Ok(freq), Ok(amp)) = (parts[freq_idx].parse(), parts[amp_idx].parse()) {
                let confidence = parts.get(conf_idx)
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(1.0);

                total_energy += amp;
                
                partials.push(Partial {
                    frequency_hz: freq,
                    amplitude: amp,
                    phase_radians: None,
                    confidence,
                    partial_number: Some(i as u32),
                });
            }
        }
    }

    // Sort by amplitude descending (like original SPIVAC)
    partials.sort_by(|a, b| b.amplitude.partial_cmp(&a.amplitude).unwrap_or(std::cmp::Ordering::Equal));

    // Limit to requested number of partials
    if let Some(limit) = num_partials {
        partials.truncate(limit);
    }

    Ok(AnalysisFrame {
        timestamp_seconds: time,
        sample_index: (time * 44100.0) as usize,
        partials,
        total_energy,
    })
}

/// Import SpIVAC format (re-importable exported file)
fn import_spivac_format(
    _lines: &[&str],
    _num_partials: Option<usize>,
) -> Result<Analysis, String> {
    log::info!("Importing SpIVAC format");
    // TODO: Implement SpIVAC format import
    Err("SpIVAC format import not yet implemented".to_string())
}

/// Import Pure Data format
fn import_pd_format(
    _lines: &[&str],
    _num_partials: Option<usize>,
) -> Result<Analysis, String> {
    log::info!("Importing Pure Data format");
    // TODO: Implement PD format import
    Err("Pure Data format import not yet implemented".to_string())
}

/// Export analysis data in SpIVAC format
#[tauri::command]
pub async fn export_analysis(options: ExportOptions) -> Result<String, String> {
    log::info!("Exporting analysis to: {}", options.output_path);
    
    let mut content = String::new();
    content.push_str("SpIVAC analysis export\n");
    content.push_str("\n");

    for frame in &options.analysis_data {
        content.push_str(&format!("TIME: {} sec\n", frame.timestamp));
        content.push_str("  Frequencies: ");
        for freq in &frame.transformed_frequencies {
            content.push_str(&format!("{:.2} ", freq));
        }
        content.push_str("\n");
        
        content.push_str("  Amplitudes: ");
        for amp in &frame.amplitudes {
            content.push_str(&format!("{:.4} ", amp));
        }
        content.push_str("\n");
        content.push_str("\n");
    }

    fs::write(&options.output_path, content)
        .map_err(|e| format!("Failed to write export file: {}", e))?;

    Ok(format!("Exported to {}", options.output_path))
}

// Add chrono dependency for timestamps
// For now, we'll implement a simple version
mod chrono {
    pub struct Local;
    impl Local {
        pub fn now() -> String {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| format!("{}", d.as_secs()))
                .unwrap_or_else(|_| "unknown".to_string())
        }
    }
}
