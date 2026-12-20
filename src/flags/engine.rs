//! Feature flag evaluation with deterministic percentage bucketing.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::domain::manifest::{FlagRule, FlagSpec, Rollout};

#[derive(Debug, Clone, Default)]
pub struct EvalContext {
    pub consumer: String,
    pub kind: String,
    pub namespace: String,
    pub attributes: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Evaluation {
    pub flag: String,
    pub value: Value,
    pub variant: Option<String>,
    pub reason: String,
}

pub fn evaluate(name: &str, spec: &FlagSpec, ctx: &EvalContext) -> Evaluation {
    if !spec.enabled {
        return Evaluation {
            flag: name.into(),
            value: spec.default.clone(),
            variant: variant_for(spec, &spec.default),
            reason: "disabled".into(),
        };
    }

    for (index, rule) in spec.rules.iter().enumerate() {
        if rule_matches(rule, ctx) {
            return Evaluation {
                flag: name.into(),
                value: rule.value.clone(),
                variant: variant_for(spec, &rule.value),
                reason: format!("rule:{index}"),
            };
        }
    }

    if let Some(rollout) = &spec.rollout {
        let bucket = bucket_for(rollout, ctx);
        let threshold = (rollout.percentage.clamp(0.0, 100.0) * 100.0) as u64;
        if bucket < threshold {
            return Evaluation {
                flag: name.into(),
                value: rollout.value.clone(),
                variant: variant_for(spec, &rollout.value),
                reason: format!("rollout:{}%", rollout.percentage),
            };
        }
    }

    Evaluation {
        flag: name.into(),
        value: spec.default.clone(),
        variant: variant_for(spec, &spec.default),
        reason: "default".into(),
    }
}

fn rule_matches(rule: &FlagRule, ctx: &EvalContext) -> bool {
    let when = &rule.when;
    if let Some(kind) = &when.consumer_kind
        && kind != &ctx.kind
    {
        return false;
    }
    if let Some(namespace) = &when.namespace
        && namespace != &ctx.namespace
    {
        return false;
    }
    when.attributes
        .iter()
        .all(|(key, value)| ctx.attributes.get(key) == Some(value))
}

fn bucket_for(rollout: &Rollout, ctx: &EvalContext) -> u64 {
    let key = match rollout.bucket_by.as_deref().unwrap_or("consumer.id") {
        "consumer.id" => ctx.consumer.clone(),
        "consumer.kind" => ctx.kind.clone(),
        "namespace" => ctx.namespace.clone(),
        other => other
            .strip_prefix("attribute.")
            .and_then(|name| ctx.attributes.get(name))
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_else(|| ctx.consumer.clone()),
    };
    let salt = rollout.salt.as_deref().unwrap_or("");
    let digest = Sha256::digest(format!("{salt}:{key}").as_bytes());
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&digest[..8]);
    u64::from_be_bytes(bytes) % 10_000
}

fn variant_for(spec: &FlagSpec, value: &Value) -> Option<String> {
    spec.variants
        .iter()
        .find(|(_, v)| *v == value)
        .map(|(k, _)| k.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::manifest::RuleWhen;

    fn context(consumer: &str) -> EvalContext {
        EvalContext {
            consumer: consumer.into(),
            kind: "service".into(),
            namespace: "prod".into(),
            attributes: BTreeMap::from([("region".into(), Value::String("us-east-1".into()))]),
        }
    }

    #[test]
    fn disabled_returns_default() {
        let spec = FlagSpec {
            enabled: false,
            ..Default::default()
        };
        let eval = evaluate("f", &spec, &context("a"));
        assert_eq!(eval.value, Value::Bool(false));
        assert_eq!(eval.reason, "disabled");
    }

    #[test]
    fn first_matching_rule_wins() {
        let spec = FlagSpec {
            rules: vec![
                FlagRule {
                    when: RuleWhen {
                        consumer_kind: Some("service".into()),
                        ..Default::default()
                    },
                    value: Value::String("service".into()),
                },
                FlagRule {
                    when: RuleWhen {
                        attributes: BTreeMap::from([(
                            "region".into(),
                            Value::String("us-east-1".into()),
                        )]),
                        ..Default::default()
                    },
                    value: Value::String("region".into()),
                },
            ],
            ..Default::default()
        };
        let eval = evaluate("f", &spec, &context("a"));
        assert_eq!(eval.value, Value::String("service".into()));
        assert_eq!(eval.reason, "rule:0");
    }

    #[test]
    fn rollout_is_stable_and_bounded() {
        let spec = FlagSpec {
            default: Value::Bool(false),
            rollout: Some(Rollout {
                percentage: 50.0,
                value: Value::Bool(true),
                bucket_by: Some("consumer.id".into()),
                salt: Some("v1".into()),
            }),
            ..Default::default()
        };
        let a = evaluate("f", &spec, &context("consumer-a"));
        let b = evaluate("f", &spec, &context("consumer-a"));
        assert_eq!(a.value, b.value);
        let on = (0..1000)
            .filter(|i| evaluate("f", &spec, &context(&format!("c{i}"))).value == Value::Bool(true))
            .count();
        assert!((400..600).contains(&on), "expected roughly half, got {on}");
    }
}
