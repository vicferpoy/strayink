//! Snapshots taken from a tablet, and the clothesline that shows them on this computer.

mod art;
mod clothesline;
mod line;
mod rope;
mod store;
mod theme;

pub use clothesline::{Change, Clothesline, Embeds, Host};
pub use store::{Kind, Snapshot, Snapshots};
