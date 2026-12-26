//! The contract between the Gesso backend and every UI.
//!
//! This crate is the single source of truth. `cargo run -p gesso-api` turns it into
//! `packages/sdk/gesso.d.ts` and `docs/API.md`, and a test fails if those are stale.
//!
//! Compatibility: within one [`API_VERSION`] we only add things. Renaming or removing
//! a call, event or field means a new version.

mod calls;
mod manifest;
mod types;

pub mod codegen;

pub use calls::*;
pub use manifest::*;
pub use types::*;

/// Bumped only for breaking changes. A UI states the version it was built for.
pub const API_VERSION: u32 = 1;
