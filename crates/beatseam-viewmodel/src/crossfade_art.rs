//! Crossfade art geometry and spin rates - the numbers `CrossfadeArt.tsx` and `spinConstants.ts` compute, so the
//! GPUI, web and Compose renderers do not each re-derive the tonearm arc or the disc angle.

/// Full turns a disc makes over an entire track (progress 0 -> 1).
pub const TURNS_PER_SONG: f64 = 30.0;
/// Disc spin rate while a track is loading and its real duration is not known yet.
pub const LOADING_TURNS_PER_SECOND: f64 = TURNS_PER_SONG / 180.0;
/// How long the settled title/"up next" text debounces a track change.
pub const CROSSFADE_ART_TRANSITION_MS: u32 = 450;
/// Default placeholder art size.
pub const DEFAULT_ART_SIZE: f32 = 84.0;
/// The Now Playing screen's art size.
pub const NOW_PLAYING_ART_SIZE: f32 = 190.0;

const LABEL_FRACTION: f64 = 0.5;
const HOLE_FRACTION: f64 = 0.09;
const GROOVE_RING_COUNT: usize = 3;
pub const TONEARM_ARM_LENGTH_FRACTION: f64 = std::f64::consts::FRAC_1_SQRT_2;
pub const TONEARM_LIFT_FRACTION: f32 = 0.06;
/// How long the tonearm takes to react to a progress/lift change.
pub const TONEARM_MOVE_MS: u32 = 220;

/// The record's label diameter as a fraction of the disc size.
pub const LABEL_DIAMETER_FRACTION: f32 = LABEL_FRACTION as f32;
/// The spindle hole diameter as a fraction of the disc size.
pub const HOLE_DIAMETER_FRACTION: f32 = HOLE_FRACTION as f32;
/// Number of decorative groove rings on the vinyl body.
pub const GROOVE_RINGS: usize = GROOVE_RING_COUNT;
/// Upward translation of the tonearm when lifted, as a fraction of the disc size.
pub const TONEARM_LIFT: f32 = TONEARM_LIFT_FRACTION;

/// Diameter fraction (of disc size) of groove ring `index` (0 = innermost, evenly spaced out to the disc edge).
pub fn groove_ring_diameter_fraction(index: usize) -> f32 {
    let t = (index + 1) as f64 / (GROOVE_RING_COUNT + 1) as f64;
    (LABEL_FRACTION + (1.0 - LABEL_FRACTION) * t) as f32
}

/// Diameter fraction of the outermost decorative groove ring - the tonearm's outer resting position.
pub fn outer_groove_diameter_fraction() -> f32 {
    groove_ring_diameter_fraction(GROOVE_RING_COUNT - 1)
}

/// Rotation (in degrees, around the disc's top-right pivot) that puts the needle tip on the circle of the given
/// radius fraction - the near/first crossing while sweeping in from the outer edge.
pub fn tonearm_angle_for_radius(radius_fraction: f32) -> f32 {
    let r = radius_fraction as f64;
    let a = 1.0 + r * r;
    let b = 0.25 + 0.5 * r.powi(4);
    let x = (a - (a * a - 4.0 * b).sqrt()) / 2.0;
    let y = x - r * r;
    ((-y).atan2(1.0 - x) * 180.0 / std::f64::consts::PI) as f32
}

/// Resting angle over the outermost visible groove ring (progress 0).
pub fn tonearm_angle_outer_deg() -> f32 {
    tonearm_angle_for_radius(outer_groove_diameter_fraction() / 2.0)
}

/// Angle over the label edge (progress 1).
pub fn tonearm_angle_inner_deg() -> f32 {
    tonearm_angle_for_radius(LABEL_FRACTION as f32 / 2.0)
}

/// The tonearm's rotation for a progress value. Eased with a cubic curve; while crossfading it is forced back to
/// the outer edge (a real tonearm swings out before the next record starts).
pub fn tonearm_rotation_deg(progress: f32, crossfading: bool) -> f32 {
    let clamped = if crossfading { 0.0 } else { progress.clamp(0.0, 1.0) };
    let eased = clamped * clamped * clamped;
    tonearm_angle_outer_deg() + (tonearm_angle_inner_deg() - tonearm_angle_outer_deg()) * eased
}

/// Is the tonearm lowered onto the record? Once the outgoing track is genuinely audible (`currentGain > 0 || nextGain > 0`).
pub fn tonearm_lifted(current_gain: f32, next_gain: f32) -> bool {
    !(current_gain > 0.0 || next_gain > 0.0)
}

/// Full turns per second the disc spins at: `TURNS_PER_SONG / duration` while playing, `0` while paused/idle.
pub fn turns_per_second(duration_seconds: f64, is_playing: bool) -> f64 {
    if !is_playing || duration_seconds <= 0.0 || !duration_seconds.is_finite() { 0.0 } else { TURNS_PER_SONG / duration_seconds }
}

/// The disc's rotation anchor angle in degrees for a moment-in-time progress value (0 -> 1).
pub fn disc_angle_deg(progress: f32) -> f32 {
    progress.clamp(0.0, 1.0) * TURNS_PER_SONG as f32 * 360.0
}

/// Everything a renderer needs for one visual `CrossfadeArt`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CrossfadeArtModel {
    pub size: f32,
    pub current_art_uri: Option<String>,
    pub next_art_uri: Option<String>,
    /// How audible the current/outgoing track is right now (0-1) - drives the tonearm lift.
    pub current_gain: f32,
    /// How audible the incoming track is right now (0-1) - cross-dissolve opacity over the current art.
    pub next_gain: f32,
    /// How far into the current/outgoing track playback has reached (0-1) - anchors the disc rotation and tonearm.
    pub current_progress: f32,
    /// Real full turns per second the disc should spin at right now (0 while paused).
    pub current_turns_per_second: f64,
    /// Disc rotation anchor angle in degrees.
    pub disc_angle_deg: f32,
    /// Tonearm rotation in degrees.
    pub tonearm_rotation_deg: f32,
    /// True when the tonearm is off the record (not audible).
    pub tonearm_lifted: bool,
    /// True while a crossfade is in flight (tonearm swung out at the outer edge).
    pub crossfading: bool,
    pub label_diameter_fraction: f32,
    pub hole_diameter_fraction: f32,
    pub groove_ring_diameters: Vec<f32>,
    pub tonearm_lift: f32,
}

impl CrossfadeArtModel {
    pub fn new(
        size: f32,
        current_art_uri: Option<String>,
        next_art_uri: Option<String>,
        current_gain: f32,
        next_gain: f32,
        current_progress: f32,
        current_turns_per_second: f64,
    ) -> Self {
        let crossfading = next_gain > 0.0;
        Self {
            size,
            current_art_uri,
            next_art_uri,
            current_gain,
            next_gain,
            current_progress,
            current_turns_per_second,
            disc_angle_deg: disc_angle_deg(current_progress),
            tonearm_rotation_deg: tonearm_rotation_deg(current_progress, crossfading),
            tonearm_lifted: tonearm_lifted(current_gain, next_gain),
            crossfading,
            label_diameter_fraction: LABEL_DIAMETER_FRACTION,
            hole_diameter_fraction: HOLE_DIAMETER_FRACTION,
            groove_ring_diameters: (0..GROOVE_RING_COUNT).map(groove_ring_diameter_fraction).collect(),
            tonearm_lift: TONEARM_LIFT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groove_rings_are_evenly_spaced_from_label_to_edge() {
        let rings: Vec<f32> = (0..GROOVE_RING_COUNT).map(groove_ring_diameter_fraction).collect();
        assert_eq!(rings.len(), 3);
        assert!((rings[0] - 0.625).abs() < 1e-6);
        assert!((rings[1] - 0.75).abs() < 1e-6);
        assert!((rings[2] - 0.875).abs() < 1e-6);
        assert_eq!(outer_groove_diameter_fraction(), rings[2]);
    }

    #[test]
    fn tonearm_angles_bracket_the_playable_band() {
        let outer = tonearm_angle_outer_deg();
        let inner = tonearm_angle_inner_deg();
        assert!(outer < 0.0 && inner < outer, "outer {outer} inner {inner}");
        assert!((tonearm_rotation_deg(0.0, false) - outer).abs() < 1e-4);
        assert!((tonearm_rotation_deg(1.0, false) - inner).abs() < 1e-4);
        assert!((tonearm_rotation_deg(0.7, true) - outer).abs() < 1e-4, "crossfade forces outer edge");
        // Cubic easing: 0.5 -> 0.125 of the way from outer to inner.
        let mid = outer + (inner - outer) * 0.125;
        assert!((tonearm_rotation_deg(0.5, false) - mid).abs() < 1e-3);
    }

    #[test]
    fn spin_rate_follows_duration_and_playing_state() {
        assert_eq!(turns_per_second(120.0, true), 0.25);
        assert_eq!(turns_per_second(120.0, false), 0.0);
        assert_eq!(turns_per_second(0.0, true), 0.0);
        assert!((LOADING_TURNS_PER_SECOND - TURNS_PER_SONG / 180.0).abs() < 1e-12);
        assert_eq!(disc_angle_deg(0.5), 30.0 * 360.0 * 0.5);
        assert_eq!(disc_angle_deg(2.0), 30.0 * 360.0);
    }

    #[test]
    fn art_model_derives_tonearm_and_crossfade_state() {
        let art = CrossfadeArtModel::new(190.0, Some("a".into()), Some("b".into()), 0.6, 0.4, 0.25, 0.1);
        assert!(art.crossfading && !art.tonearm_lifted);
        assert_eq!(art.tonearm_rotation_deg, tonearm_angle_outer_deg());
        let paused = CrossfadeArtModel::new(84.0, None, None, 0.0, 0.0, 0.5, 0.0);
        assert!(!paused.crossfading && paused.tonearm_lifted);
        assert!((paused.disc_angle_deg - disc_angle_deg(0.5)).abs() < 1e-6);
    }
}
