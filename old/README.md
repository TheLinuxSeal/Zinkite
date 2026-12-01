# Old designs

Zinkite's first design, superseded on 2026-11-18 and 19 by the one in
[`DESIGN.md`](../DESIGN.md) and [`GRAMMAR.md`](../GRAMMAR.md). It managed memory by
reference counting, with `owned`, `owner` and `weak` references, borrows, destructors
and exceptions. The compiler doesn't follow it.

It's kept because `DESIGN.md` cites it for the reasoning behind later decisions: why
exceptions and a VM were rejected, the prior art for reference counting, and the
alternatives its Appendix A weighed.

| File | What it holds |
|---|---|
| [`DESIGN-refcount.md`](DESIGN-refcount.md) | the design, last updated 2026-11-15 |
| [`GRAMMAR-refcount.md`](GRAMMAR-refcount.md) | its grammar, version 1 |
| [`bench/a2_vs_current.c`](bench/a2_vs_current.c) | two ways of counting references in that design, compared in C |
| [`bench/records.c`](bench/records.c) | a CLI workload in that design and in the data-stack model that replaced it; the numbers in `DESIGN.md` §15 |

Inside them, `DESIGN.md` and `GRAMMAR.md` mean each other, the old pair, not the files
at the top of the repository.
