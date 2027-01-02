use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::Value;

/// `file` is the text of `schemas/<command>.schema.json`, pretty-printed with a final LF.
pub(crate) fn assert_matches<T: JsonSchema>(command: &str, file: &str) {
    // `fam` only writes a report, so the schema doesn't require a field that may be skipped.
    let settings = SchemaSettings::default().for_serialize();
    let schema = settings.into_generator().into_root_schema_for::<T>();
    let generated = format!("{}\n", serde_json::to_string_pretty(&schema).unwrap());
    assert!(
        file == generated,
        "schemas/{command}.schema.json differs from the schema the report types give. Copy this into it:\n{generated}"
    );
    // `fam` leaves a field out where it has no value, and a later `fam` may add fields.
    for word in ["null", "additionalProperties"] {
        assert!(
            !file.contains(word),
            "`{word}` is in schemas/{command}.schema.json"
        );
    }
}

pub(crate) fn validator(file: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(file).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}
