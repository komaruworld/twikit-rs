#!/usr/bin/env python3
import ast
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[1]


def python_methods():
    out = {}
    for path in (ROOT / "twikit" / "twikit").rglob("*.py"):
        tree = ast.parse(path.read_text())
        rel = path.relative_to(ROOT / "twikit" / "twikit").as_posix()
        for node in tree.body:
            if isinstance(node, ast.ClassDef):
                methods = []
                for item in node.body:
                    if isinstance(item, (ast.FunctionDef, ast.AsyncFunctionDef)):
                        if item.name.startswith("__") and item.name not in {"__aiter__"}:
                            continue
                        methods.append(item.name)
                if methods:
                    out[f"{rel}:{node.name}"] = sorted(set(methods))
    return out


def rust_methods():
    out = {}
    for path in (ROOT / "src").glob("*.rs"):
        text = path.read_text()
        for impl_match in re.finditer(r"impl(?:\s*<[^>]+>)?\s+([A-Za-z0-9_]+)(?:\s*<[^>]+>)?\s*\{", text):
            name = impl_match.group(1)
            start = impl_match.end()
            brace = 1
            i = start
            while i < len(text) and brace:
                if text[i] == "{":
                    brace += 1
                elif text[i] == "}":
                    brace -= 1
                i += 1
            body = text[start:i]
            methods = [
                name
                for _raw_prefix, name in re.findall(
                    r"pub\s+(?:async\s+)?fn\s+(r#)?([A-Za-z0-9_]+)", body
                )
            ]
            if methods:
                out.setdefault(name, set()).update(methods)
    return {k: sorted(v) for k, v in out.items()}


def main():
    py = python_methods()
    rs = rust_methods()
    for cls, methods in py.items():
        py_cls = cls.rsplit(":", 1)[1]
        rust = set(rs.get(py_cls, []))
        missing = [m for m in methods if m not in rust]
        print(f"{cls}")
        print(f"  python_methods={len(methods)} rust_public={len(rust)} missing={len(missing)}")
        if missing:
            print("  missing=" + ", ".join(missing))


if __name__ == "__main__":
    main()
