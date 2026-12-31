#!/usr/bin/env python3
"""Rough-but-useful audit: unwrap()/expect() in production Rust code.

Heuristics:
- skip files under */tests/*, */benches/*, *test*.rs, */examples/*
- skip lines inside #[cfg(test)] mod blocks (brace-depth tracking)
- count .unwrap() / .expect( occurrences

This is NOT a proof of production usage; inline test helpers may still leak.
"""
from __future__ import annotations
import pathlib, re, sys
from collections import Counter

ROOT = pathlib.Path(__file__).resolve().parents[1]
PAT = re.compile(r"\b(?:unwrap|expect)\s*\(")
ATTR = re.compile(r"^\s*#\s*\[")
CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")

def is_test_path(p: pathlib.Path) -> bool:
    s = p.as_posix()
    name = p.name
    return (
        "/tests/" in s
        or "/benches/" in s
        or "/examples/" in s
        or name == "tests.rs"
        or name.endswith("_tests.rs")
        or name.endswith("_test.rs")
        or name.startswith("test_")
    )

def scan_file(p: pathlib.Path):
    lines = p.read_text(errors="ignore").splitlines()
    hits = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if CFG_TEST.search(line):
            # skip until matching mod block ends (best effort)
            # find following '{'
            rest = "\n".join(lines[i:])
            brace = rest.find('{')
            if brace == -1:
                i += 1
                continue
            depth = 0
            started = False
            j = i
            # walk chars from brace position
            pos = 0
            # compute absolute char offset of brace
            abs_pos = sum(len(l)+1 for l in lines[:i]) + brace
            text = "\n".join(lines)
            k = abs_pos
            while k < len(text):
                ch = text[k]
                if ch == '{':
                    depth += 1; started = True
                elif ch == '}':
                    depth -= 1
                    if started and depth == 0:
                        # advance i to line after this char
                        consumed = text[:k+1].count('\n')
                        i = consumed + 1
                        break
                k += 1
            else:
                i = len(lines)
            continue
        if PAT.search(line):
            if ATTR.search(line):
                i += 1
                continue
            hits.append((i + 1, line.rstrip()))
        i += 1
    return hits

def main():
    per_crate = Counter()
    per_file = []
    total = 0
    for p in sorted(ROOT.glob("crates/*/src/**/*.rs")):
        if is_test_path(p):
            continue
        # skip mod tests files by common names
        if p.name in {"tests.rs"}:
            # keep? tests.rs may be test module file; treat as test-like when path contains tests
            pass
        hits = scan_file(p)
        if not hits:
            continue
        crate = p.parts[len(ROOT.parts)+1]  # crates/<crate>/...
        per_crate[crate] += len(hits)
        total += len(hits)
        for ln, text in hits:
            per_file.append((crate, p.relative_to(ROOT).as_posix(), ln, text.strip()))

    print('# unwrap/expect 生产路径基线（粗略）')
    print()
    print('- 生成时间: 2026-12-31')
    print('- 口径: 排除 `*/tests/*` `*/benches/*` `*/examples/*` `*_test*.rs`，并跳过 `#[cfg(test)]` 块（启发式）')
    print('- 注意: 仍可能包含少量非生产路径；用于排序优先级，不作为“零容忍”精确证明')
    print()
    print(f'## 总计: {total}')
    print()
    print('## 按 crate 排序')
    print()
    for crate, n in per_crate.most_common():
        print(f'- {crate}: {n}')
    print()
    print('## 明细（前 200 条）')
    print()
    for crate, file, ln, text in per_file[:200]:
        print(f'- `{file}:{ln}` {text[:160]}')
    if len(per_file) > 200:
        print()
        print(f'... 其余 {len(per_file)-200} 条省略')

if __name__ == '__main__':
    main()
