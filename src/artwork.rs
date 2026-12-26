//! Artwork mode catalog, presets and random selection.
//!
//! This module is the single native source of truth for the artwork picker:
//! which modes exist, what their mode-specific parameters mean and how
//! presets are composed. The renderer lives in the chrome UI
//! (`src/ui/assets/app.js`); every mode id and parameter bound is validated
//! here before it can reach the config file or a snapshot.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

/// Bounds and default of one mode-specific parameter.
#[derive(Clone, Copy, Debug)]
pub struct ParamSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// Suggested increment for the settings input (also sent to the UI).
    pub step: f64,
}

/// Metadata for one procedural artwork mode.
#[derive(Clone, Copy, Debug)]
pub struct ModeInfo {
    pub id: &'static str,
    pub label: &'static str,
    /// Picker group: "3D forms", "Landscapes", "Cosmos", "Systems" or "Patterns".
    pub category: &'static str,
    pub description: &'static str,
    pub params: &'static [ParamSpec],
}

/// Every picker category, in the order the chips are shown.
pub const CATEGORIES: &[&str] = &["3D forms", "Landscapes", "Cosmos", "Systems", "Patterns"];

/// Every supported mode id. Order is the picker order.
pub const MODES: &[ModeInfo] = &[
    ModeInfo {
        id: "horizon",
        label: "Horizon",
        category: "Landscapes",
        description:
            "Layered mountain ranges under a low sun, with ridge parallax, haze and drifting cloud.",
        params: &[ParamSpec {
            id: "mist",
            label: "Haze",
            min: 0.0,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "radar",
        label: "Radar",
        category: "Systems",
        description:
            "Pixel-round scope with range rings, a rotating sweep beam and fading contacts.",
        params: &[ParamSpec {
            id: "sweep",
            label: "Sweep speed",
            min: 0.3,
            max: 2.5,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "stars",
        label: "Stars",
        category: "Cosmos",
        description: "Milky Way haze with parallax star layers and soft twinkle.",
        params: &[ParamSpec {
            id: "twinkle",
            label: "Twinkle strength",
            min: 0.2,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "static",
        label: "Static",
        category: "Patterns",
        description: "Still zone-plate test card on a terminal grid. Never animates.",
        params: &[],
    },
    ModeInfo {
        id: "matrix",
        label: "Matrix",
        category: "Systems",
        description:
            "Falling glyph columns with flickering ramp characters and bright leading heads.",
        params: &[ParamSpec {
            id: "fall",
            label: "Fall speed",
            min: 0.2,
            max: 3.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "hyperspace",
        label: "Hyperspace",
        category: "Cosmos",
        description: "Perspective star streaks accelerating out from a glowing vanishing point.",
        params: &[ParamSpec {
            id: "stretch",
            label: "Streak length",
            min: 0.4,
            max: 3.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "torus",
        label: "Torus",
        category: "3D forms",
        description: "Ray-marched 3D torus with diffuse, specular and rim lighting.",
        params: &[ParamSpec {
            id: "twist",
            label: "Tumble speed",
            min: 0.3,
            max: 2.5,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "waves",
        label: "Waves",
        category: "Landscapes",
        description: "Layered rolling swells with bright foam crests.",
        params: &[ParamSpec {
            id: "frequency",
            label: "Frequency",
            min: 0.3,
            max: 3.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "terrain",
        label: "Terrain",
        category: "Landscapes",
        description: "Perspective flyover of a procedural mountain terrain with lit ridges.",
        params: &[ParamSpec {
            id: "roughness",
            label: "Roughness",
            min: 0.2,
            max: 2.5,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "vortex",
        label: "Vortex",
        category: "Cosmos",
        description:
            "Tilted spiral arms and orbiting particles falling into a glowing accretion ring.",
        params: &[ParamSpec {
            id: "twist",
            label: "Spiral twist",
            min: 0.3,
            max: 2.5,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "rain",
        label: "Rain",
        category: "Landscapes",
        description:
            "Slanted depth rain over a rooftop skyline with ripples spreading in a puddle.",
        params: &[ParamSpec {
            id: "slant",
            label: "Slant",
            min: 0.0,
            max: 2.0,
            default: 0.5,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "fire",
        label: "Fire",
        category: "Landscapes",
        description: "Simulated heat flow forming licking flames and a glowing core.",
        params: &[ParamSpec {
            id: "heat",
            label: "Heat",
            min: 0.3,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "plasma",
        label: "Plasma",
        category: "Patterns",
        description: "Interfering wave field with bright contour bands drifting through it.",
        params: &[ParamSpec {
            id: "scale",
            label: "Scale",
            min: 0.3,
            max: 3.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "life",
        label: "Life",
        category: "Systems",
        description: "Conway's Game of Life with fading trails, reseeding when it settles.",
        params: &[ParamSpec {
            id: "density",
            label: "Seed density",
            min: 0.1,
            max: 0.9,
            default: 0.3,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "glitch",
        label: "Glitch",
        category: "Patterns",
        description: "Torn slices, inverted datamosh bands and travelling scanline corruption.",
        params: &[ParamSpec {
            id: "chaos",
            label: "Chaos",
            min: 0.2,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "orbit",
        label: "Orbit",
        category: "Cosmos",
        description: "Tilted ellipses around a glowing sun with planets, trailing arcs and moons.",
        params: &[ParamSpec {
            id: "tilt",
            label: "Tilt",
            min: 0.2,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "fractal",
        label: "Fractal",
        category: "Patterns",
        description: "Breathing, drifting Mandelbrot set shaded with bright escape bands.",
        params: &[ParamSpec {
            id: "zoom",
            label: "Zoom",
            min: 0.4,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "tunnel",
        label: "Tunnel",
        category: "3D forms",
        description: "Perspective rings and spokes rushing outward from a bright core.",
        params: &[ParamSpec {
            id: "depth",
            label: "Depth",
            min: 0.3,
            max: 2.5,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "aurora",
        label: "Aurora",
        category: "Landscapes",
        description: "Layered curtains of light folding across a starry sky above dark ridges.",
        params: &[ParamSpec {
            id: "curtain",
            label: "Curtain width",
            min: 0.3,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "moire",
        label: "Moiré",
        category: "Patterns",
        description:
            "Drifting ring gratings and a rotating line grating that beat into moiré bands.",
        params: &[ParamSpec {
            id: "interference",
            label: "Interference",
            min: 0.3,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "wireframe",
        label: "Wireframe",
        category: "3D forms",
        description: "Nested solids tumbling in perspective with depth-shaded, dashed back edges.",
        params: &[ParamSpec {
            id: "solids",
            label: "Solids",
            min: 1.0,
            max: 3.0,
            default: 2.0,
            step: 1.0,
        }],
    },
    ModeInfo {
        id: "sphere",
        label: "Sphere",
        category: "3D forms",
        description: "Ray-traced glossy spheres drifting over a moving perspective grid.",
        params: &[ParamSpec {
            id: "count",
            label: "Spheres",
            min: 2.0,
            max: 6.0,
            default: 4.0,
            step: 1.0,
        }],
    },
    ModeInfo {
        id: "ocean",
        label: "Ocean",
        category: "Landscapes",
        description: "Perspective ocean swell with foam crests and a sun glitter path.",
        params: &[ParamSpec {
            id: "swell",
            label: "Swell",
            min: 0.3,
            max: 2.0,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "city",
        label: "City",
        category: "Landscapes",
        description: "Layered night skyline with lit windows and shimmering harbour reflections.",
        params: &[ParamSpec {
            id: "height",
            label: "Skyline height",
            min: 0.4,
            max: 1.8,
            default: 1.0,
            step: 0.05,
        }],
    },
    ModeInfo {
        id: "pipes",
        label: "Pipes",
        category: "Systems",
        description: "Box-drawing pipes that wander, turn, wrap and split across the terminal.",
        params: &[
            ParamSpec {
                id: "count",
                label: "Pipes",
                min: 1.0,
                max: 6.0,
                default: 3.0,
                step: 1.0,
            },
            ParamSpec {
                id: "turns",
                label: "Turn chance",
                min: 0.05,
                max: 0.55,
                default: 0.28,
                step: 0.01,
            },
        ],
    },
    ModeInfo {
        id: "aquarium",
        label: "Aquarium",
        category: "Systems",
        description: "Fish, a shark, swaying seaweed and rising bubbles above a dune sand bed.",
        params: &[ParamSpec {
            id: "fish",
            label: "Fish",
            min: 3.0,
            max: 18.0,
            default: 9.0,
            step: 1.0,
        }],
    },
];

/// Built-in preset: a named bundle of artwork settings applied in one step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ArtworkPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub mode: &'static str,
    pub speed: f64,
    pub density: f64,
    pub glyphs: &'static str,
    pub accent: bool,
    pub fps: u32,
}

pub const PRESETS: &[ArtworkPreset] = &[
    ArtworkPreset {
        id: "terminal",
        label: "Terminal",
        description: "Classic amber terminal with falling matrix glyphs.",
        mode: "matrix",
        speed: 0.8,
        density: 1.0,
        glyphs: " .:-=+*#%@",
        accent: true,
        fps: 12,
    },
    ArtworkPreset {
        id: "neon",
        label: "Neon",
        description: "Fast, dense tunnel with a brighter glyph ramp.",
        mode: "tunnel",
        speed: 1.5,
        density: 1.4,
        glyphs: " .:+*#@",
        accent: true,
        fps: 18,
    },
    ArtworkPreset {
        id: "minimal",
        label: "Minimal",
        description: "Quiet rain with sparse characters and no accent colour.",
        mode: "rain",
        speed: 0.6,
        density: 0.7,
        glyphs: " .:-=",
        accent: false,
        fps: 10,
    },
    ArtworkPreset {
        id: "chaos",
        label: "Chaos",
        description: "High-rate glitch at the fastest safe frame rate.",
        mode: "glitch",
        speed: 2.0,
        density: 1.5,
        glyphs: " .:-=+*#%@",
        accent: true,
        fps: 24,
    },
];

pub const MAX_PARAM_KEYS: usize = 64;

pub fn mode(id: &str) -> Option<&'static ModeInfo> {
    MODES.iter().find(|mode| mode.id == id)
}

pub fn valid_mode(id: &str) -> bool {
    mode(id).is_some()
}

pub fn preset(id: &str) -> Option<&'static ArtworkPreset> {
    PRESETS.iter().find(|preset| preset.id == id)
}

/// Property key used in `config.artwork.params`: `<mode>.<param>`.
pub fn param_key(mode_id: &str, param_id: &str) -> String {
    format!("{mode_id}.{param_id}")
}

/// Validate one mode-specific parameter and its bounds. Returns the
/// canonical key and clamped-valid value or an explanation.
pub fn validate_param(key: &str, value: f64) -> Result<(), String> {
    let Some((mode_id, param_id)) = key.split_once('.') else {
        return Err(format!(
            "artwork parameter `{key}` must look like `<mode>.<parameter>`"
        ));
    };
    let Some(mode) = mode(mode_id) else {
        return Err(format!(
            "artwork parameter `{key}` names unknown mode `{mode_id}`"
        ));
    };
    let Some(spec) = mode.params.iter().find(|spec| spec.id == param_id) else {
        return Err(format!(
            "artwork mode `{mode_id}` has no parameter `{param_id}`"
        ));
    };
    if !value.is_finite() || value < spec.min || value > spec.max {
        return Err(format!(
            "artwork parameter `{key}` must be between {} and {}",
            spec.min, spec.max
        ));
    }
    Ok(())
}

/// Default value for every mode-specific parameter, keyed `<mode>.<param>`.
pub fn default_params() -> std::collections::BTreeMap<String, f64> {
    let mut out = std::collections::BTreeMap::new();
    for mode in MODES {
        for param in mode.params {
            out.insert(param_key(mode.id, param.id), param.default);
        }
    }
    out
}

fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = u64::from(std::process::id());
    let mut x = nanos ^ (pid << 32) ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Pick a random animated mode, avoiding `exclude` when possible and never
/// choosing the never-animating `static` mode.
pub fn random_mode(exclude: Option<&str>) -> &'static str {
    let candidates: Vec<&'static ModeInfo> = MODES
        .iter()
        .filter(|mode| mode.id != "static" && Some(mode.id) != exclude)
        .collect();
    if candidates.is_empty() {
        return "horizon";
    }
    let index = (random_u64() % candidates.len() as u64) as usize;
    candidates[index].id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_twenty_six_distinct_modes_and_keeps_every_original_id() {
        assert_eq!(MODES.len(), 26);
        let mut ids: Vec<&str> = MODES.iter().map(|m| m.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MODES.len(), "duplicate mode id");
        // Every id shipped in earlier releases must keep working so existing
        // config files and stored params stay valid.
        for original in [
            "horizon",
            "radar",
            "stars",
            "static",
            "matrix",
            "hyperspace",
            "torus",
            "waves",
            "terrain",
            "vortex",
            "rain",
            "fire",
            "plasma",
            "life",
            "glitch",
            "orbit",
            "fractal",
            "tunnel",
            "aurora",
            "moire",
        ] {
            assert!(valid_mode(original), "missing original mode {original}");
        }
        for added in ["wireframe", "sphere", "ocean", "city", "pipes", "aquarium"] {
            assert!(valid_mode(added), "missing new mode {added}");
        }
        for mode in MODES {
            assert!(!mode.label.is_empty() && !mode.description.is_empty());
            assert!(
                CATEGORIES.contains(&mode.category),
                "mode {} has unknown category {}",
                mode.id,
                mode.category
            );
            for param in mode.params {
                assert!(
                    param.min < param.max,
                    "bad bounds on {}.{}",
                    mode.id,
                    param.id
                );
                assert!(param.default >= param.min && param.default <= param.max);
                assert!(param.step > 0.0, "step on {}.{}", mode.id, param.id);
            }
            let mut seen = std::collections::HashSet::new();
            for param in mode.params {
                assert!(seen.insert(param.id), "duplicate param on {}", mode.id);
            }
        }
    }

    #[test]
    fn every_category_has_modes_and_new_modes_validate_their_parameters() {
        for category in CATEGORIES {
            assert!(
                MODES.iter().any(|m| m.category == *category),
                "empty category {category}"
            );
        }
        // Mode-specific parameters for the modes added in Phase 3.1.
        assert!(validate_param("pipes.count", 3.0).is_ok());
        assert!(validate_param("pipes.count", 7.0).is_err());
        assert!(validate_param("pipes.turns", 0.28).is_ok());
        assert!(validate_param("pipes.turns", 0.02).is_err());
        assert!(validate_param("aquarium.fish", 9.0).is_ok());
        assert!(validate_param("aquarium.fish", 19.0).is_err());
        assert!(validate_param("wireframe.solids", 2.0).is_ok());
        assert!(validate_param("wireframe.solids", 0.0).is_err());
        assert!(validate_param("sphere.count", 4.0).is_ok());
        assert!(validate_param("sphere.count", 7.0).is_err());
        assert!(validate_param("ocean.swell", 1.0).is_ok());
        assert!(validate_param("ocean.swell", 2.5).is_err());
        assert!(validate_param("city.height", 1.0).is_ok());
        assert!(validate_param("city.height", 0.1).is_err());
        assert!(validate_param("horizon.mist", 0.0).is_ok());
        assert!(validate_param("horizon.mist", -0.1).is_err());
        assert!(validate_param("radar.sweep", 2.5).is_ok());
        assert!(validate_param("stars.twinkle", 0.2).is_ok());
        // Static stays parameter-free and is never returned by random selection.
        assert!(mode("static").unwrap().params.is_empty());
        // Integer-stepped params advertise step 1.0.
        assert_eq!(mode("pipes").unwrap().params[0].step, 1.0);
        assert_eq!(mode("aquarium").unwrap().params[0].step, 1.0);
        // Default params cover every declared parameter and only those.
        let defaults = default_params();
        let declared: usize = MODES.iter().map(|m| m.params.len()).sum();
        assert_eq!(defaults.len(), declared);
    }

    #[test]
    fn parameter_validation_rejects_unknown_and_out_of_range_values() {
        assert!(validate_param("matrix.fall", 1.0).is_ok());
        assert!(validate_param("matrix.fall", 0.1).is_err());
        assert!(validate_param("matrix.fall", f64::NAN).is_err());
        assert!(validate_param("matrix.nope", 1.0).is_err());
        assert!(validate_param("nope.amount", 1.0).is_err());
        assert!(validate_param("nodot", 1.0).is_err());
        assert!(validate_param("horizon.amount", 1.0).is_err());
        for (key, value) in default_params() {
            assert!(
                validate_param(&key, value).is_ok(),
                "default for {key} must validate"
            );
        }
    }

    #[test]
    fn presets_and_random_modes_are_valid() {
        let mut mode_ids = std::collections::HashSet::new();
        for preset in PRESETS {
            assert!(mode_ids.insert(preset.id), "duplicate preset id");
            assert!(valid_mode(preset.mode), "preset {} has bad mode", preset.id);
            assert!((0.0..=4.0).contains(&preset.speed));
            assert!((0.3..=2.5).contains(&preset.density));
            let glyphs = preset.glyphs.chars().count();
            assert!((2..=32).contains(&glyphs));
            assert!((1..=30).contains(&preset.fps));
        }
        for _ in 0..50 {
            let chosen = random_mode(Some("matrix"));
            assert!(valid_mode(chosen));
            assert_ne!(chosen, "static");
            assert_ne!(chosen, "matrix");
        }
        assert_ne!(random_mode(None), "static");
        for _ in 0..50 {
            let chosen = random_mode(Some("radar"));
            assert!(valid_mode(chosen));
            assert_ne!(chosen, "radar");
            assert_ne!(chosen, "static");
        }
    }
}
