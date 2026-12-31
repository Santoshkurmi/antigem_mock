"""Read the externally pinned Draft 7 document as data in an offline namespace.

This independent reader implements the assertion keywords present in this pin.
It makes no claim about the rest of Draft 7 or the Postman application.
"""
from hashlib import sha256
import json
from pathlib import Path
import sys

PIN = "90a81dbfd6aae2b1605f5d987d08a2bdab51a68c2a027ecffc52b11656ef7d8b"


def verify(document, schema):
    def matches(rule, value):
        if type(rule) is bool:
            return rule
        assert set(rule).issubset({"$schema","$id","type","description","title","items","properties","definitions",
               "$ref","anyOf","oneOf","minimum","enum","const","default","required","maxLength"}), "unknown schema keyword"
        if "$ref" in rule:
            ref = rule["$ref"]
            assert ref.startswith("#/definitions/") and ref.count("/")==2
            return matches(schema["definitions"][ref.rsplit("/",1)[-1]],value)
        allowed = rule.get("type")
        if allowed:
            allowed = allowed if isinstance(allowed,list) else [allowed]
            if not any({"boolean":type(value) is bool,"number":type(value) in [float,int],
                    "integer":type(value) is int,"null":value is None,"string":isinstance(value,str),
                    "array":isinstance(value,list),"object":isinstance(value,dict)}[k] for k in allowed):
                return False
        if "oneOf" in rule and sum(matches(v,value) for v in rule["oneOf"]) != 1:
            return False
        if "anyOf" in rule and not any(matches(v,value) for v in rule["anyOf"]):
            return False
        if "enum" in rule and value not in rule["enum"]:
            return False
        if "const" in rule and value != rule["const"]:
            return False
        if type(value) in [float,int] and "minimum" in rule and value < rule["minimum"]:
            return False
        if isinstance(value,str) and "maxLength" in rule and len(value)>rule["maxLength"]:
            return False
        if isinstance(value,dict):
            if any(k not in value for k in rule.get("required",[])):
                return False
            for name,field in rule.get("properties",{}).items():
                if name in value and not matches(field,value[name]):
                    return False
        if isinstance(value,list) and "items" in rule:
            return all(matches(rule["items"],v) for v in value)
        return True
    return matches(schema, document)


if __name__=="__main__":
    data=Path(sys.argv[1]).read_bytes()
    assert sha256(data).hexdigest()==PIN
    schema=json.loads(data)
    for filename in sys.argv[2:]:
        parsed=json.loads(Path(filename).read_text())
        assert verify(parsed,schema),filename
        assert not verify(dict(parsed,info={}),schema)
        assert not verify(dict(parsed,item=[dict(name="missing_request")]),schema)
    print("M54B: pinned Postman 2.1.0 assertions passed for",len(sys.argv)-2,"documents and detected invalid controls")
