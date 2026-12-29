pub mod collab;
pub mod craft;
pub mod parser;
pub mod rendering;

#[cfg(not(target_arch = "wasm32"))]
pub mod interop;
#[cfg(not(target_arch = "wasm32"))]
pub mod studio;

// Backward-compatible public crate module aliases.
pub use collab::{crdt, wasm_api};
pub use craft::{analytics, lookup, names};
pub use parser::{fountain, templates};
pub use rendering::{layout, pdf, ttf_img};
#[cfg(not(target_arch = "wasm32"))]
pub use studio::{server, store, workspace};
