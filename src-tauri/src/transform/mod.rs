//! Frequency transformation module
//!
//! Implements the mathematical transformations for manipulating frequencies:
//! - Additive shifts (Hz offset)
//! - Multiplicative scaling (frequency ratio)
//! - Pivot-based relative operations
//! - Nonlinear exponent transformations

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformParameters {
    pub pivot_hz: f32,
    pub add_hz: f32,
    pub mult_ratio: f32,
    pub exponent: f32,
}

impl Default for TransformParameters {
    fn default() -> Self {
        Self {
            pivot_hz: 0.0,
            add_hz: 0.0,
            mult_ratio: 1.0,
            exponent: 1.0,
        }
    }
}

/// Transform a frequency using the specified parameters
/// 
/// Order of operations:
/// 1. Add additive offset
/// 2. Subtract pivot (center around pivot)
/// 3. Multiply by ratio
/// 4. Apply exponent
/// 5. Add pivot back
/// 6. Clamp to 0-20000 Hz
#[tauri::command]
pub fn transform_frequency(
    freq: f32,
    pivot: f32,
    add_hz: f32,
    mult_ratio: f32,
    exponent: f32,
) -> f32 {
    if freq <= 0.0 {
        return 0.0;
    }

    let mut val = freq + add_hz;
    val -= pivot;
    val *= mult_ratio;
    
    // Handle sign-preserving exponent
    let val = if val >= 0.0 {
        val.powf(exponent)
    } else {
        -(-val).powf(exponent)
    };
    
    let result = val + pivot;
    result.clamp(0.0, 20000.0)
}

#[tauri::command]
pub fn freq_to_midi(freq: f32) -> f32 {
    if freq <= 0.0 {
        return 0.0;
    }
    69.0 + 12.0 * (freq / 440.0).log2()
}

/// Convert MIDI key number (0-127) to frequency (Hz)
/// Based on: freq = 440 * 2^((MIDI - 69) / 12)
#[tauri::command]
pub fn midi_to_freq(midi: f32) -> f32 {
    440.0 * 2.0_f32.powf((midi - 69.0) / 12.0)
}

/// Convert frequency to note name, octave, and cent deviation
/// Returns tuple: (note_name, octave, cents)
#[tauri::command]
pub fn freq_to_note_name(freq: f32) -> (String, i32, f32) {
    let notes = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
    
    let midi_f = freq_to_midi(freq);
    let midi_int = midi_f.round() as i32;
    
    let note_idx = ((midi_int % 12) + 12) % 12;
    let octave = (midi_int / 12) - 1;
    let cents = 100.0 * (midi_f - midi_int as f32);
    
    (notes[note_idx as usize].to_string(), octave, cents)
}

/// Get scale factor to display frequency on logarithmic scale
/// Used to calculate Y-position for frequency display
#[tauri::command]
pub fn scale_frequency_log(freq: f32) -> f32 {
    if freq > 0.0 {
        freq.log2()
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transform_identity() {
        // With default params, frequency should not change
        let result = transform_frequency(440.0, 0.0, 0.0, 1.0, 1.0);
        assert!((result - 440.0).abs() < 0.01);
    }

    #[test]
    fn test_transform_additive() {
        let result = transform_frequency(440.0, 0.0, 100.0, 1.0, 1.0);
        assert!((result - 540.0).abs() < 0.01);
    }

    #[test]
    fn test_transform_multiplicative() {
        let result = transform_frequency(440.0, 0.0, 0.0, 2.0, 1.0);
        assert!((result - 880.0).abs() < 0.01);
    }

    #[test]
    fn test_freq_to_midi() {
        // 440 Hz should be MIDI 69
        let midi = freq_to_midi(440.0);
        assert!((midi - 69.0).abs() < 0.01);
    }

    #[test]
    fn test_midi_to_freq() {
        // MIDI 69 should be 440 Hz
        let freq = midi_to_freq(69.0);
        assert!((freq - 440.0).abs() < 0.01);
    }

    #[test]
    fn test_freq_note_conversion() {
        let (note, octave, cents) = freq_to_note_name(440.0);
        assert_eq!(note, "A");
        assert_eq!(octave, 4);
        assert!(cents.abs() < 0.01);
    }
}
