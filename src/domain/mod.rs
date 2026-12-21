//! Domain types: manifests, resource kinds and typed specs.

pub mod manifest;

pub use manifest::{
    API_VERSION, Condition, ConsumerSpec, FederationPeerSpec, FlagRule, FlagSpec, GrantSpec,
    ItemSpec, Manifest, McpUpstreamSpec, Metadata, PolicySpec, ResourceKind, Rollout, SourceSpec,
};
