//! Snapshots taken from a tablet, and the clothesline that shows them on this computer.

mod art;
mod clothesline;
mod line;
mod rope;
mod store;
mod theme;
pub mod viewer;

#[cfg(target_os = "linux")]
pub(crate) use clothesline::{drag_item, save_dialog};
pub use clothesline::{Change, Clothesline, Embeds, Host, Stamp};
pub use store::{Kind, Snapshot, Snapshots};
pub use line::{actions, kept};
pub use theme::{BAR, WINDOW};
