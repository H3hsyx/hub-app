//! Moteur de rendu natif du Hub (Direct3D 11 + Direct2D 1.1). Remplace le rendu WPF de `src/Hub/Windows`
//! en reproduisant chaque effet : verre dépoli, réfraction du biseau, reflets, ombres, teinte.
//! Chaque élément est comparé pixel par pixel aux images de référence rendues par la version C#.

pub mod apps;
pub mod background;
pub mod brands;
pub mod calendar;
pub mod capture;
pub mod chrome;
pub mod collection;
pub mod compact;
pub mod compare;
pub mod dialog;
pub mod discord;
pub mod extras;
pub mod forms;
pub mod glass;
pub mod gpu;
pub mod icons;
pub mod image;
pub mod navigation;
pub mod notes;
pub mod pc;
pub mod progress;
pub mod settings;
pub mod sites;
pub mod smoked;
pub mod spotify;
pub mod surface;
pub mod system;
pub mod tapo;
pub mod text;
pub mod timer;
pub mod twitch;
pub mod ui;
pub mod weather;
pub mod widgets;
pub mod youtube;

pub use gpu::Gpu;
pub use image::Image;
