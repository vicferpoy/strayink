//! Snapshots taken from a tablet, and the clothesline that shows them on this computer.

mod art;
mod clothesline;
mod layout;
mod line;
mod overlay;
mod scroll;
mod store;
mod theme;
mod viewer;

pub use overlay::LineOverlay;
pub use store::{Kind, Snapshot, Snapshots};
