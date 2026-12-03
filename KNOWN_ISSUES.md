# Known issues

Places where a program the compiler accepts can do something C doesn't guarantee, or
the design doesn't promise, and that aren't fixed yet. Each says what triggers it, what
happens, why it isn't fixed, and how to avoid it meanwhile.

What isn't built yet is in [`docs/15-not-yet.md`](docs/15-not-yet.md). The memory-safety
audit of 2026-11-25, and what it fixed, is in [`TODO.md`](TODO.md).

## A reference to a struct inside a variable-size record's array is misaligned

*Found 2026-11-30, while fixing the audit's misaligned accesses. Undefined behavior in C;
the output is right with today's GCC and Clang on x86-64 and AArch64.*

```java
class Point {
    i64 x;
    i64 y;
}

class Shape {
    u8[.*] name;        // a variable-size field, so Shape is a variable-size record
    Point[.] pts;       // an array of a class, stored inside the record
}

void main() {
    Shape[..>] shapes = [];
    shapes +> new Shape("tri", [new Point(1, 2), new Point(3, 4)]);
    for (Shape& s : shapes) {
        for (Point& p : s.pts) {    // p refers to an element of the record's array
            p.x += 10;              // a misaligned access
            println("${s.name}: ${p.x} ${p.y}");
        }
    }
}
```

It prints `tri: 11 2` and `tri: 13 4`, as it should. Built with UBSan
(`zink c shapes.zn > shapes.c`, then `cc -fsanitize=undefined ...`), it stops:

```
shapes.zn:17:44: runtime error: member access within misaligned address 0x77a6afe0000d
for type 'struct zc0_Point', which requires 8 byte alignment
```

**What happens.** A variable-size record is packed: its parts are stored end to end,
with no padding ([DESIGN §11](DESIGN.md#11-memory-layout-decided)). After `"tri"` and
its length, `pts` starts at an odd address, but a `Point` holds `i64`s, which C expects
at a multiple of 8.

Code that reaches into such an array is generated through a copy of the element type
aligned to 1 (`typedef ... zuN __attribute__((aligned(1)))`), which C reads and writes
unaligned. So `s.pts[i].x` is fine.

`Point& p`, though, is a plain `Point*` in C, and binding it converts the element's
1-aligned address into a pointer that promises 8-byte alignment:

```c
zc0_Point* _l_p_20 = &((zu0*)_ap18->p)[_i19];
```

Reading `p.x` through it is undefined behavior. It works today only because both
architectures load unaligned data in hardware, and GCC and Clang compile this to
ordinary loads. Nothing in C promises that a later compiler, or another flag, won't
assume the alignment, for example by using instructions that require it.

**What triggers it**, all three together:
1. a variable-size class, with a field such as `u8[.*]` or `T[.]`;
2. an array of a class type in it, such as `Point[.] pts`;
3. a reference to one of that array's elements: `for (Point& p : s.pts)`,
   `Point& p = s.pts[i]`, or the same in another function through a slice of `s.pts`.

Reading elements and their fields by index is fine, and so are references to numbers
(`i64& r = s.nums[i]`), which are 1-aligned pointers already.

**Avoiding it.** Index instead of binding a reference. This is clean under UBSan:

```java
for (i64 i = 0; i < s.pts.len; i++) {
    s.pts[i].x += 10;
}
```

Or keep the points outside the record, in an array of their own, which is aligned.

**Why it isn't fixed.**
- References to numbers were fixed by making every `i64&` a pointer to the 1-aligned
  type, which compiles to the same machine code on every benchmark.
- The same for a struct needs its 1-aligned type defined after the struct.
- GCC ignores the reduced alignment on a `typedef` made while the struct is still
  incomplete (Clang honors it).
- A struct often refers to its own type, as `Node&? next` does inside `Node`, so the
  reference type is needed inside the struct's own definition, before the struct is
  complete. No order of definitions satisfies both.

**Ways to fix it**, none of them small:
- **Refuse it, as `packed` does** ([DESIGN §6.1](DESIGN.md#61-classes-decided)): an
  element of a record's array can sit at any address, so a reference can't point at one.
  That covers the direct cases, but not a slice of the array passed elsewhere, unless
  every struct reference taken from a slice were refused too.
- **Pad records**, so that each array inside one starts aligned. That costs bytes,
  changes the record layout, and a record could no longer be copied to an arbitrary
  address without being re-encoded.
- **Spell struct references differently in C**, for example as pointers to a packed
  wrapper. That changes every member access through a reference, so it would need the
  benchmarks measured again.

A test for whichever fix is chosen: the program above, built with
`-fsanitize=undefined`, should run clean, as the tests in `compiler/tests/run.rs` do for
records' arrays of numbers (`packed_fields_and_record_arrays_have_no_misaligned_access`).

## Arguments run in the C compiler's order, so a reference can outlive a removal

*Found 2026-12-02, while testing `BigIntArray`. A stale reference, which rule R exists to
rule out; it happens when zink compiles with GCC, and not with Clang, which it prefers.*

```java
void show(i64 removed, i64& kept) {
    println("removed ${removed}, kept ${kept}");
}

void main() {
    i64[..~] xs = [10, 20, 30, 40];
    show(xs.pop(), xs[3]);
    println("${xs}");
}
```

The checker accepts it. Built with Clang, as `zink run` does when Clang is installed, it
stops, as it should:

```
example.zn:7: index 3 is out of range for length 3
```

Built with GCC (`CC=gcc zink run example.zn`), it runs, and reads the element the pop
removed:

```
removed 40, kept 40
[10, 20, 30]
```

**What happens.** Zinkite doesn't say in what order a call's arguments are evaluated, so
the C compiler decides, and C leaves it unspecified. Clang evaluates these left to right:
the pop, then `xs[3]`, which is out of range. GCC on x86-64 evaluates them right to left:
it takes the reference to `xs[3]` while the element is there, then pops it, and `show`
reads a slot the array no longer has. A view is the same: `sum(xs.pop(), xs[0:4])` stops
under Clang, and under GCC passes `sum` a view of four elements, the popped 40 among them.

Rule R's check follows the program's order
([REFERENCES §5.2](REFERENCES.md#52-the-rule)), which inside an expression it takes to be
source order. In that order the reference is taken after the removal, so it's either in
range or stops, and the check accepts the program. GCC's order breaks that assumption.
ASan and UBSan don't notice: the removed slot is still mapped memory on the array's data
stack.

**What triggers it**, all three together:
1. a call with an argument that removes from an array and returns a value: `xs.pop()`,
   `xs ->` or another remove operator, or a method of the program's that removes;
2. a later argument that refers into the same array: a `&` parameter given `xs[i]`, or a
   view such as `xs[0:n]`;
3. a C compiler that evaluates arguments right to left, as GCC does on x86-64.

Without a reference, the order changes only the result: with effects in two arguments,
`pair(next(), next())` is `pair(1, 2)` under Clang and `pair(2, 1)` under GCC.

**Avoiding it.** Give the removal a statement of its own, before the call:

```java
i64 removed = xs.pop();
show(removed, xs[3]);    // stops: index 3 is out of range for length 3
```

**Why it isn't fixed.** The fix is a language rule, evaluation order, which is a
proposal and not yet a decision.

**The fix** is [DESIGN §9.6](DESIGN.md#96-evaluation-order-proposed-2026-12-02)
(Proposed): operands are evaluated left to right, and the C backend puts each one into
a temporary, in order, at the expression's own place, so the C compiler has no order to
choose. Rule R's check is then right for every C compiler. Its tests are DESIGN §18,
144 to 147: the program above stops under Clang and GCC alike.

## Also known

These are listed in [`docs/15-not-yet.md`](docs/15-not-yet.md), where they're tracked
with what isn't built:

- **No guard pages.** A recursion too deep ends in a segmentation fault with no message,
  and growth past the end of a data stack's 8 GB reservation isn't stopped. Hashmaps and
  cursor arrays stop before they outgrow their reservation, but other arrays don't.
- **`#max_memory_mb` isn't enforced.**
