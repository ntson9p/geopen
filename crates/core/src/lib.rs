//! Geometry kernel of GeoPen.
//!
//! Platform-neutral: it turns pointer events and commands into a construction and a list
//! of drawing commands. A browser canvas, Core Graphics or an SVG file can show the result.

pub mod doc;
pub mod expr;
pub mod geo;
pub mod json;
pub mod math;
pub mod ops;
pub mod show;
pub mod value;
