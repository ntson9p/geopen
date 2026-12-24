//! Geometry kernel of GeoPen.
//!
//! Platform-neutral: it turns pointer events and commands into a construction and a list
//! of drawing commands. A browser canvas, Core Graphics or an SVG file can show the result.

pub mod geo;
pub mod math;
pub mod ops;
pub mod value;
