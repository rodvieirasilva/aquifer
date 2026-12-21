//! Protocol gating: the global matrix plus per-resource narrowing lists.
//!
//! A protocol is usable when the instance enables it globally *and* every
//! non-empty specific list (consumer, source, item) contains it. Empty
//! specific lists inherit the global setting; an empty global list enables
//! nothing.

/// Known protocol names. Lists stay free-form so new transports can be added
/// without a schema change, but these are the names the server emits today.
pub const PROTOCOLS: &[&str] = &[
    "http",
    "sse",
    "websocket",
    "mcp-http",
    "mcp-stdio",
    "federation",
    "cli",
];

/// `global` must enable `protocol`; a non-empty `specific` list must too.
pub fn allowed(global: &[String], specific: &[String], protocol: &str) -> bool {
    let globally = global.iter().any(|p| p == protocol);
    let specifically = specific.is_empty() || specific.iter().any(|p| p == protocol);
    globally && specifically
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn empty_specific_list_inherits_global() {
        assert!(allowed(&list(&["http", "sse"]), &[], "http"));
        assert!(allowed(&list(&["http", "sse"]), &[], "sse"));
    }

    #[test]
    fn specific_list_narrows() {
        let global = list(&["http", "sse", "websocket"]);
        assert!(allowed(&global, &list(&["sse"]), "sse"));
        assert!(!allowed(&global, &list(&["sse"]), "http"));
        assert!(!allowed(&global, &list(&["sse"]), "websocket"));
    }

    #[test]
    fn global_disables_everything() {
        assert!(!allowed(&[], &[], "http"));
        assert!(!allowed(&[], &list(&["http"]), "http"));
        assert!(!allowed(&list(&["sse"]), &[], "http"));
    }

    #[test]
    fn unknown_protocols_are_denied() {
        let global = list(&["http", "sse"]);
        assert!(!allowed(&global, &[], "carrier-pigeon"));
        assert!(!allowed(
            &global,
            &list(&["carrier-pigeon"]),
            "carrier-pigeon"
        ));
        assert!(PROTOCOLS.contains(&"websocket"));
    }
}
