//! Geometry kernel of GeoPen.
//!
//! Platform-neutral: it turns pointer events and commands into a construction and a list
//! of drawing commands. A browser canvas, Core Graphics or an SVG file can show the result.

pub mod doc;
pub mod draw;
pub mod engine;
pub mod expr;
pub mod geo;
pub mod hidden;
pub mod json;
pub mod math;
pub mod ops;
pub mod paint;
pub mod relate;
pub mod show;
pub mod tools;
pub mod value;
pub mod view;
pub mod view2;
pub mod view3;
