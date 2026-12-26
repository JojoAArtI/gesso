//! The shell, minus Windows and minus windows.
//!
//! [`Shell`] answers API calls and sends events. It talks to the operating system through
//! [`Backend`] and to whatever is drawing the UI through [`Host`], so the same code runs in
//! the real app, in the preview server and in tests.

pub mod backend;
pub mod layout;
pub mod mock;
pub mod package;
pub mod search;
mod shell;
mod state;

pub use backend::{Backend, Signal};
pub use shell::{BuiltIn, Caller, Host, Shell, SurfaceOp};

/// Injected into every page. Expects `window.__GESSO_TRANSPORT__` to be set first.
pub const CLIENT_JS: &str = include_str!("../../../packages/sdk/client.js");
