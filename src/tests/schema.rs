use schemars::JsonSchema;
use serde_json::Value;

/// `file` is the text of `schemas/<command>.schema.json`, pretty-printed with a final LF.
#[track_caller]
pub(crate) fn assert_matches<T: JsonSchema>(command: &str, file: &str) {
    let schema = schemars::schema_for!(T);
    let generated = format!("{}\n", serde_json::to_string_pretty(&schema).unwrap());
    assert!(
        file == generated,
        "schemas/{command}.schema.json differs from the schema the report types give. Copy this into it:\n{generated}"
    );
}

pub(crate) fn validator(file: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(file).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}
