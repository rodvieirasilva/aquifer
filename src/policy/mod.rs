//! Policy decision point: grants (RBAC) + conditional policies (ABAC).

pub mod engine;

pub use engine::{
    AccessRequest, Context, Decision, Principal, ResourceRef, authorize, evaluate, path_allows,
};
