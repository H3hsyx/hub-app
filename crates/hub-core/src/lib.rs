//! Logique pure du Hub, portée depuis `src/Hub/Core` (C#) sans changer de comportement.
//! Aucune dépendance à l'interface : tout est testé par `cargo test`.

pub mod catalog;
pub mod color;
pub mod geometry;
pub mod gesture;
pub mod history;
pub mod icons;
pub mod layout;
mod lenient;
pub mod motion;
pub mod ops;
pub mod primitives;
pub mod search;
pub mod secret;
pub mod shape;
pub mod snapping;
pub mod store;
pub mod templates;
pub mod text_style;
pub mod theme;
pub mod update;

pub use layout::{HubLayout, HubSettings, TextStyle, WidgetInstance, WidgetPlacement, WidgetStyle};
pub use primitives::{Point, Rect, Size, Vector};
pub use store::LayoutStore;
