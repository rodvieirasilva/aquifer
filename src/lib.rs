//! Aquifer library: domain, storage, sources, policy, flags, server, CLI and MCP.
//!
//! The binary is a thin shell over this crate; integration tests and future
//! SDKs use the same public surface.

pub mod auth;
pub mod cli;
pub mod config;
pub mod domain;
pub mod error;
pub mod flags;
pub mod mcp;
pub mod policy;
pub mod protocols;
pub mod schema;
pub mod server;
pub mod sources;
pub mod store;
pub mod tls;
