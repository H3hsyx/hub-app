//! Moteur de rendu natif du Hub (Direct3D 11 + Direct2D 1.1). Remplace le rendu WPF de `src/Hub/Windows`
//! en reproduisant chaque effet : verre dépoli, réfraction du biseau, reflets, ombres, teinte.
//! Chaque élément est comparé pixel par pixel aux images de référence rendues par la version C#.

pub mod background;
pub mod capture;
pub mod chrome;
pub mod compare;
pub mod dialog;
pub mod forms;
pub mod glass;
pub mod gpu;
pub mod icons;
pub mod image;
pub mod progress;
pub mod surface;
pub mod text;
pub mod ui;

pub use gpu::Gpu;
pub use image::Image;
