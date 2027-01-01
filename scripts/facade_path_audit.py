#!/usr/bin/env python3
"""Baseline: old facade path usage outside sisyphus-types/tools-llm crates."""
from __future__ import annotations
import pathlib, collections
ROOT=pathlib.Path(__file__).resolve().parents[1]
paths=[]
for p in ROOT.glob('crates/**/*.rs'):
    s=p.as_posix()
    if s.startswith(str(ROOT/'crates/sisyphus-types/').as_posix()) or s.startswith(str(ROOT/'crates/sisyphus-tools-llm/').as_posix()):
        continue
    t=p.read_text(errors='ignore')
    if 'sisyphus_types::' in t or 'sisyphus_tools_llm::' in t:
        for i,line in enumerate(t.splitlines(),1):
            if 'sisyphus_types::' in line or 'sisyphus_tools_llm::' in line:
                paths.append((p.relative_to(ROOT).as_posix(),i,line.strip()))
by=collections.Counter(p.split('/')[1] for p,_,_ in paths)
print('# 旧 facade 路径使用基线')
print()
print(f'- 命中总行数：{len(paths)}')
print()
for c,n in by.most_common():
    print(f'- {c}: {n}')
