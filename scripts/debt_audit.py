#!/usr/bin/env python3
"""Audit debt markers in production Rust code (rough baseline).

Counts: #[allow(dead_code)], TODO/FIXME/todo!/unimplemented! outside tests/benches/examples.
"""
from __future__ import annotations
import pathlib, re
from collections import Counter, defaultdict

ROOT = pathlib.Path(__file__).resolve().parents[1]
PATTERNS = {
    'allow_dead_code': re.compile(r"#\s*\[\s*allow\s*\(\s*dead_code\s*\)\s*\]"),
    'todo_fixme': re.compile(r"\b(?:TODO|FIXME)\b"),
    'todo_unimplemented_macro': re.compile(r"\b(?:todo!|unimplemented!)\s*\("),
}

def is_test_path(p: pathlib.Path) -> bool:
    s = p.as_posix()
    name = p.name
    return (
        "/tests/" in s or "/benches/" in s or "/examples/" in s
        or name == "tests.rs" or name.endswith("_tests.rs") or name.endswith("_test.rs") or name.startswith("test_")
    )

def main():
    totals = Counter()
    by_crate = defaultdict(Counter)
    rows = []
    for p in sorted(ROOT.glob("crates/*/src/**/*.rs")):
        if is_test_path(p):
            continue
        crate = p.parts[len(ROOT.parts)+1]
        for i, line in enumerate(p.read_text(errors='ignore').splitlines(), 1):
            for kind, pat in PATTERNS.items():
                if pat.search(line):
                    totals[kind] += 1
                    by_crate[crate][kind] += 1
                    rows.append((kind, crate, p.relative_to(ROOT).as_posix(), i, line.strip()))
    print('# dead_code/TODO/FIXME 基线（粗略）')
    print()
    print('- 生成时间: 2026-12-31')
    print('- 口径: 排除 `*/tests/*` `*/benches/*` `*/examples/*` `*_test*.rs` `tests.rs`')
    print('- 注意: 粗略文本扫描，仅用于优先级排序')
    print()
    print(f'## 总计: {sum(totals.values())}')
    print()
    for k,v in totals.most_common():
        print(f'- {k}: {v}')
    print()
    print('## 按 crate 排序（总命中）')
    print()
    crate_totals = [(c,sum(v.values()),v) for c,v in by_crate.items()]
    for crate,total,kinds in sorted(crate_totals, key=lambda x:(-x[1],x[0])):
        detail = ', '.join(f'{k}={n}' for k,n in kinds.most_common())
        print(f'- {crate}: {total} ({detail})')
    print()
    print('## 明细（前 200 条）')
    print()
    for kind,crate,file,ln,text in rows[:200]:
        print(f'- [{kind}] `{file}:{ln}` {text[:180]}')
    if len(rows) > 200:
        print(f'\n... 其余 {len(rows)-200} 条省略')

if __name__ == '__main__':
    main()
