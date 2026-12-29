"""Independent schema check. The external validator is a test-only dependency."""
import json
from pathlib import Path

from jsonschema import Draft202012Validator

schema = json.loads(Path("schemas/v1.json").read_text())
Draft202012Validator.check_schema(schema)
validator = Draft202012Validator(schema)
samples = [Path("fixtures/turn.json").read_text(),
           *Path("fixtures/expected.jsonl").read_text().splitlines()]
for sample in samples:
    value = json.loads(sample)
    validator.validate(value)
    assert not validator.is_valid(dict(value, extra=1))
    assert not validator.is_valid(dict(value, schema="2"))
print("v1 schema and negative controls passed")

from structured import schema as output_schema, value as expected
validator=Draft202012Validator(output_schema)
validator.check_schema(output_schema)
validator.validate(expected)
assert not validator.is_valid({"rank":"wrong"})
print("Independent structured output reference passed")
