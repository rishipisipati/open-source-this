//! Pure domain rules (no IO): windowing, matrix, sorter, simulator, practice scoring, code window
//! documents and playlist clips. `store/` loads and writes rows; `http/` maps errors.
pub mod clips;
pub mod codewin;
pub mod matrix;
pub mod scoring;
pub mod sim;
pub mod sorter;
pub mod windowing;
