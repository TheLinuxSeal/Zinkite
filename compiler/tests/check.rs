//! Type checker tests: programs that must check cleanly, and one test per
//! rule that must be rejected, with the message it gives.

use zink::diag::{Severity, render};
use zink::source::SourceFile;

fn diags(text: &str) -> Vec<(Severity, String)> {
    let file = SourceFile::new("test.zn", text);
    let out = zink::check(std::slice::from_ref(&file));
    out[0]
        .iter()
        .map(|d| {
            (
                d.severity,
                format!(
                    "{}{}",
                    d.message,
                    d.help
                        .as_ref()
                        .map_or(String::new(), |h| format!(" | {}", h))
                ),
            )
        })
        .collect()
}

fn errors(text: &str) -> Vec<String> {
    diags(text)
        .into_iter()
        .filter(|d| d.0 == Severity::Error)
        .map(|d| d.1)
        .collect()
}

fn warnings(text: &str) -> Vec<String> {
    diags(text)
        .into_iter()
        .filter(|d| d.0 == Severity::Warning)
        .map(|d| d.1)
        .collect()
}

/// Wraps statements in `void main()`.
fn body(stmts: &str) -> String {
    format!("void main() {{\n{}\n}}\n", stmts)
}

#[track_caller]
fn ok(text: &str) {
    let file = SourceFile::new("test.zn", text);
    let out = zink::check(std::slice::from_ref(&file));
    if !out[0].is_empty() {
        let shown: String = out[0].iter().map(|d| render(&file, d)).collect();
        panic!("expected no diagnostics, got:\n{}", shown);
    }
}

#[track_caller]
fn rejects(text: &str, needle: &str) {
    let errs = errors(text);
    assert!(
        errs.iter().any(|e| e.contains(needle)),
        "expected an error containing {:?}, got {:#?}",
        needle,
        errs
    );
}

#[track_caller]
fn warns(text: &str, needle: &str) {
    let ws = warnings(text);
    assert!(
        ws.iter().any(|e| e.contains(needle)),
        "expected a warning containing {:?}, got {:#?}",
        needle,
        ws
    );
    assert!(
        errors(text).is_empty(),
        "expected no errors, got {:#?}",
        errors(text)
    );
}

// ---------------------------------------------------------------- whole programs

/// A value with self-relative links is measured from where it sits, so it is built in its
/// array and never copied (REFERENCES §7.4, L2), and a link can't refer to an interface.
#[test]
fn self_relative_links() {
    let node = "class Node { i32 key; Node&<i32>? left; }\n";
    let with = |main: &str| format!("{}void main() {{ Node[..>] tree = []; Node& root = tree.push(new Node(5, null)); {} }}\n", node, main);
    ok(&with("root.left .= tree.push(new Node(3, root)); tree +> new Node(1, null); Node[..>] whole = tree; Node&? l = root.left;"));
    rejects(&with("Node copy = tree[0];"), "`Node` holds self-relative links, so it can't be kept in a local by value");
    rejects(&with("var v = tree[0];"), "can't be kept in a local by value");
    rejects(&with("Node fresh = new Node(2, null);"), "can't be kept in a local by value");
    rejects(&with("for (Node n : tree) { }"), "`Node` holds self-relative links, so it can't be copied");
    rejects(&with("tree +> tree[0];"), "`Node` holds self-relative links, so it can't be copied");
    rejects(&with("tree[0] = new Node(2, null);"), "can't be copied");
    rejects(&with("tree.reverse();"), "`reverse` moves or copies elements");
    rejects(&with("tree.sortBy((Node& n) => n.key);"), "`sortBy` moves or copies elements");
    rejects(&format!("{}Node make() {{ return new Node(1, null); }}\nvoid main() {{}}\n", node), "so it can't be returned by value");
    rejects(&format!("{}void take(Node n) {{}}\nvoid main() {{}}\n", node), "so it can't be passed by value");
    rejects(
        "interface Shape { f64 area(); }\nclass Bad { Shape&<i32>? s; }\nvoid main() {}\n",
        "a link can't refer to an interface",
    );
    // A pool link is measured from a static grow-only array of what it refers to (§7.3).
    ok("class N { i32 v; N&<u32 in nodes>? next; }\nN[..>] nodes = [];\nvoid main() { N a = nodes.push(new N(1, null)); }\n");
    rejects("class N { i32 v; N&<u32 in missing>? next; }\nvoid main() {}\n", "there is no static `missing`");
    rejects("class N { i32 v; N&<u32 in nodes>? next; }\nN[..~] nodes = [];\nvoid main() {}\n", "a pool link is measured from a grow-only array, whose elements never move, and `nodes` is N[..~]");
    rejects("class N { i32 v; N&<u32 in ints>? next; }\ni32[..>] ints = [];\nvoid main() {}\n", "a pool link to N must be measured from an array of N, and `ints` holds i32");
}

/// A `packed` class has no padding, so its fields may sit at any address (DESIGN §6.1):
/// a reference can point at the whole value, or at a field that is `packed` itself, but
/// not at any other field, by a local, `var&`, an argument, a result, or rebinding a
/// reference field. Its fields are numbers, enums, references, links, slices,
/// functions and `packed` values, and it has no type parameters.
#[test]
fn packed_classes() {
    let defs = "packed Node {\n    u8 tag;\n    i32 a;\n    mut void m() { i32 c = a; a += 1; }\n}\npacked Outer { Node node; Node&<i32>? link; string label; Node&? ref; func(i32 => i32)? f; }\nclass Holder { i32&? r; }\nNode[..>] nodes = [];\nOuter[..>] outers = [];\nvoid bump(i32& x) { x += 10; }\n";
    let with = |body: &str| format!("{}void main() {{ Node& n = nodes.push(new Node(1, 2)); {} }}\n", defs, body);
    ok(&with("i32 c = n.a; n.a += 1; bump(c); Node& same = nodes[0]; Outer& o = outers.push(new Outer(n, null, \"x\", n, null)); Node& inner = o.node; string l = o.label; i32 packed = 2;"));
    let referred = "`a` is a field of `Node`, which is `packed`, so it may sit at any address and a reference can't point at it";
    rejects(&with("i32& r = n.a;"), referred);
    rejects(&with("var& r = nodes[0].a;"), referred);
    rejects(&with("bump(n.a);"), referred);
    rejects(&with("Holder h = new Holder(null); h.r .= n.a;"), referred);
    rejects(&format!("{}i32& pick(Node& n) {{ return n.a; }}\nvoid main() {{}}\n", defs), referred);
    rejects("packed N { u8 tag; i32 a; mut void m() { i32& r = a; r += 1; } }\nvoid main() {}\n", "`a` is a field of `N`, which is `packed`");
    let field = |decl: &str| format!("class Plain {{ i32 v; }}\npacked P {{ {} }}\nvoid main() {{}}\n", decl);
    let kinds = "`P` is `packed`, so a field of it is a number, `bool`, an enum, a reference, a link, a slice, a function or another `packed` type";
    rejects(&field("i32[..~4] xs;"), kinds);
    rejects(&field("i32[.4] xs;"), kinds);
    rejects(&field("Plain p;"), kinds);
    rejects(&field("u8[.*] sku;"), kinds);
    rejects("packed P<T> { T x; }\nvoid main() {}\n", "`P` is `packed`, and a `packed` type can't have type parameters yet");
}

/// An array of self-relative links is a capped array that grows at its end, in a field
/// of an instance; a value holding one is never copied (L2), like one holding a link;
/// and a link written anywhere else is an error, where it was taken for a reference.
#[test]
fn arrays_of_links() {
    let node = "class Node { i32 key; Node&<i32>[..~4] kids; Node&<i32>?[..~2] maybe; }\n";
    let with = |main: &str| format!("{}void main() {{ Node[..>] tree = []; Node& root = tree.push(new Node(5, [], [])); {} }}\n", node, main);
    ok(&with("root.kids +> tree.push(new Node(3, [], [])); for (Node& k : root.kids) { } Node& first = root.kids[0]; i64 n = root.kids.len;"));
    rejects(&with("Node copy = tree[0];"), "`Node` holds self-relative links, so it can't be kept in a local by value");
    rejects(&with("tree.reverse();"), "`reverse` moves or copies elements");
    let kind = "an array of links is a capped array that grows at its end, `T&<i32>[..~k]`";
    rejects("class N { N&<i32>[..>] all; }\nvoid main() {}\n", kind);
    rejects("class N { N&<i32>[>.~4] ring; }\nvoid main() {}\n", kind);
    rejects("class N { N&<i32>[.4] fixed; }\nvoid main() {}\n", kind);
    rejects(
        "class N { i32 v; static N&<i32>[..~4] top; }\nvoid main() {}\n",
        "an array of links is a field of a value that is in an array",
    );
    rejects(
        "interface Shape { f64 area(); }\nclass Bad { Shape&<i32>[..~2] s; }\nvoid main() {}\n",
        "a link can't refer to an interface",
    );
    let elsewhere = "a link is stored only in a field, `T&<i32>` or `T&<u32 in arr>`, or as the elements of a capped array field, `T&<i32>[..~k]`";
    rejects(&with("Node&<i32> r = root;"), elsewhere);
    rejects(&with("Node&<i32>[..>] rs = [];"), elsewhere);
    rejects(&format!("{}void f(Node&<i32> p) {{}}\nvoid main() {{}}\n", node), elsewhere);
    rejects(&format!("{}Node&<i32>? g() {{ return null; }}\nvoid main() {{}}\n", node), elsewhere);
    rejects("class N { N&<i32>[..~4][..~2] nested; }\nvoid main() {}\n", elsewhere);
    rejects("class N { i32 v; N&<u32 in ns>[..~4] pooled; }\nN[..>] ns = [];\nvoid main() {}\n", elsewhere);
}

#[test]
fn example_programs_check() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "zn") {
            let text = std::fs::read_to_string(&path).unwrap();
            let errs = errors(&text);
            assert!(
                errs.is_empty(),
                "{} had errors: {:#?}",
                path.display(),
                errs
            );
            // The only warning allowed is the one about unwritten library packages.
            for w in warnings(&text) {
                assert!(
                    w.contains("isn't written yet") || w.contains("aren't written yet"),
                    "{}: {}",
                    path.display(),
                    w
                );
            }
        }
    }
}

#[test]
fn grammar_complete_example_checks() {
    let grammar =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../GRAMMAR.md")).unwrap();
    let section = grammar.find("## 7. A complete example").unwrap();
    let start = grammar[section..].find("```\n").unwrap() + section + 4;
    let end = grammar[start..].find("\n```").unwrap() + start;
    ok(&grammar[start..end]);
}

// ---------------------------------------------------------------- literals and numbers (DESIGN §9.1, §9.2)

#[test]
fn literals_take_their_type_from_where_they_are_used() {
    ok(&body(
        "u8 b = 200; f64 x = 0.5; var i = 0; i64 big = 100000 * 100000; u32 c = 'a'; u8 comma = ','; f32 h = 1.5f32; i64 m = -1;",
    ));
    rejects(&body("u8 b = 300;"), "300 doesn't fit in u8");
    // 128-bit literals (DESIGN §9.1): above `i128.MAX`, only a `u128` holds one.
    ok(&body(
        "u128 a = 340282366920938463463374607431768211455; i128 b = -170141183460469231731687303715884105728; i128 c = 18446744073709551616; u128 d = 7u128;",
    ));
    rejects(
        &body("u8 a = 340282366920938463463374607431768211455;"),
        "340282366920938463463374607431768211455 doesn't fit in u8",
    );
    rejects(
        &body("i128 b = 170141183460469231731687303715884105728;"),
        "170141183460469231731687303715884105728 doesn't fit in i128",
    );
    rejects(
        &body("i128 b = 170141183460469231731687303715884105728i128;"),
        "doesn't fit in i128",
    );
    rejects(
        &body("i64 e = 18446744073709551616;"),
        "18446744073709551616 doesn't fit in i64",
    );
    // Widening to 128 bits is implicit; a third, wider type is never chosen.
    ok(&body(
        "i64 x = 1; u64 y = 2; i128 a = x; i128 b = y; u128 c = y; i128 s = a + y;",
    ));
    rejects(
        &body("i64 x = 1; u64 y = 2; var s = x + y;"),
        "neither i64 nor u64 holds every value of the other",
    );
    rejects(
        &body("i64[~.~2] q = [1, 2, 3];"),
        "this literal has 3 elements, and the array holds 2",
    );
    rejects(
        &body("u8[~4] g = \"hello\";"),
        "this literal has 5 bytes, and the array holds 4",
    );
    ok(&body("u8[~5] g = \"hello\"; i64[..~2] p = [1, 2];"));
    // `+#` checks integer overflow; floats have none to check (DESIGN §9.2).
    rejects(&body("f64 x = 1.5; f64 y = x +# 2.0;"), "+#");
    ok(&body("i64 a = 5; i64 b = a +# 3; b *#= 2; b -#= 1;"));
    // A fixed array always has exactly its length (DESIGN §4.2): `[]` is that many zeros.
    rejects(
        &body("i32[.4] u = [1, 2];"),
        "an array of type `i32[.4]` holds exactly 4 elements, and this literal has 2",
    );
    rejects(&body("i32[.2] u = [1, 2, 3];"), "holds exactly 2 elements, and this literal has 3");
    rejects(
        &body("u8[.4] g = \"ab\";"),
        "an array of type `u8[.4]` holds exactly 4 bytes, and this literal has 2",
    );
    rejects(&body("u8[.4] g = \"\";"), "holds exactly 4 bytes, and this literal has 0");
    ok(&body("i32[.4] a = []; i32[.4] b = [1, 2, 3, 4]; u8[.2] g = \"ok\"; i32[.2][.3] grid = [];"));
    ok(&body(
        "i64[~.~4] q = [1, 2]; i64[:] a = q; i64[:] b = q[1:]; u8[~8] g = \"ab\"; string t = g; bool s = g.startsWith(\"a\");",
    ));
    rejects(
        &body("i64[.~.] c = []; i64[:] d = c;"),
        "doesn't keep its elements in order in one block",
    );
    rejects(&body("u8 b = 200 + 100;"), "300 doesn't fit in u8");
    rejects(&body("u8 b = -1;"), "-1 doesn't fit in u8");
    rejects(&body("u8 e = 'é';"), "isn't ASCII");
    rejects(&body("u16 c = '\\u{1F600}';"), "doesn't fit in u16");
    rejects(&body("i64 x = 1.5;"), "expected i64");
    rejects(&body("i64 x = 300u8;"), "");
    ok(&body("i64 x = 300i64;"));
}

#[test]
fn implicit_conversions_never_lose_information() {
    ok(&body(
        "i8 a = 1; i32 b = a; u8 c = 1; i32 d = c; u32 e = 1; i64 f = e; f64 g = e; f32 h = 1.0f32; f64 k = h;",
    ));
    rejects(
        &body("i64 x = 1; i32 y = x;"),
        "i64 doesn't convert to i32 implicitly",
    );
    rejects(
        &body("i32 x = 1; u32 y = x;"),
        "i32 doesn't convert to u32 implicitly",
    );
    rejects(&body("u64 x = 1; i64 y = x;"), "u64 doesn't convert to i64");
    rejects(&body("f64 x = 1.0; i64 y = x;"), "truncates toward zero");
    rejects(&body("i64 n = 1; f64 x = n;"), "i64 doesn't convert to f64");
}

#[test]
fn mixed_integer_arithmetic() {
    ok(&body(
        "u8 b = 1; i32 n = 2; i32 r = n + b; u32 c = 3; i64 len = 4; i64 s = len - c; u32 d = c - 1; u8 e = b + 1;",
    ));
    rejects(
        &body("u32 c = 1; i32 d = 2; var x = c + d;"),
        "neither u32 nor i32 holds every value of the other",
    );
    rejects(
        &body("u64 h = 1; i64 len = 2; var x = h % len;"),
        "neither u64 nor i64 holds every value of the other",
    );
    rejects(
        &body("i32 n = 1; i64 len = 2; n += len;"),
        "i64 doesn't convert to i32 implicitly",
    );
    rejects(
        &body("i64 n = 1; f64 x = 2.0; var y = n * x;"),
        "neither i64 nor f64 holds every value of the other",
    );
    ok(&body("i32 n = 1; f64 x = 2.0; f64 y = n * x;"));
    rejects(
        &body("i64 n = 1; var y = n * 2.5;"),
        "a float literal with an integer",
    );
    rejects(&body("f64 x = 1.0; var y = x % 2.0;"), "needs integers");
    rejects(&body("i64 n = 1; var y = n / 0;"), "divides by zero");
    rejects(&body("u8 b = 1; var y = b + 300;"), "300 doesn't fit in u8");
}

#[test]
fn comparisons() {
    ok(&body(
        "u32 c = 0; i32 d = -1; bool x = d < c; u64 h = 1; i64 n = 2; bool y = h == n; u8 b = 1; bool z = b == ',';",
    ));
    rejects(
        &body("u8 b = 1; bool x = b == 300;"),
        "300 doesn't fit in u8",
    );
    rejects(&body("u8 b = 1; bool x = b == 'é';"), "isn't ASCII");
    rejects(&body("bool x = \"a\" == 1;"), "can't compare");
    ok(&body(
        "string a = \"x\"; u8[..>] buf = []; bool x = a == buf; bool y = a < \"y\";",
    ));
}

#[test]
fn casts() {
    ok(&body(
        "i64 n = 300; u8 a = (u8) n; u8 b = (u8%) n; u8 c = (u8|) n; u8 d = (u8%) 300; f64 x = (f64) n; i64 t = (i64) 3.7; u8 s = (u8|) x;",
    ));
    rejects(&body("u8 a = (u8) 300;"), "300 doesn't fit in u8");
    rejects(&body("f64 x = 1.5; u8 a = (u8%) x;"), "a float can't wrap");
    rejects(
        &body("i64 n = 1; f64 x = (f64%) n;"),
        "don't apply to a float target",
    );
    rejects(
        &body("string s = \"a\"; i64 n = (i64) s;"),
        "casts exist only for numbers",
    );
    rejects(&body("i64 n = 1; bool b = (bool) n;"), "no cast to bool");
}

#[test]
fn bounds_are_not_types() {
    rejects(&body("int x = 5;"), "write `i64` or `i32`");
    rejects(&body("float x = 5.0;"), "write `f64`");
    rejects("class number { }\n", "built-in name");
    rejects(&body("bits64 x = 5;"), "write `i64`, `u64` or `f64`");
    rejects("class bits32 { }\n", "built-in name");
}

/// The width bounds, `bits8` to `bits128` (DESIGN §10.1): which types they take, what a
/// `T` under one converts to, and what they don't allow on their own.
#[test]
fn width_bounds() {
    // Membership, and `&` narrowing it.
    ok("<T implements bits64> T f(T x) { return x; }\nvoid main() { f(1); f(1u64); f(1.5); }\n");
    rejects(
        "<T implements bits64> T f(T x) { return x; }\nvoid main() { f((i32) 1); }\n",
        "needs a type that is `bits64` for `T`, and i32 isn't",
    );
    rejects(
        "<T implements bits64 & sint> T f(T x) { return x; }\nvoid main() { f(1u64); }\n",
        "and u64 isn't",
    );
    rejects(
        "<T implements bits8 & float> T f(T x) { return x; }\n",
        "no number type is `bits8` and `float` at once",
    );
    rejects(
        "<T implements sint & uint> T f(T x) { return x; }\n",
        "no number type is `sint` and `uint` at once",
    );
    // A width gives what `number` does; the kind comes from `int` or `float`.
    rejects(
        "<T implements bits8> T f(T x) { return x % 2; }\n",
        "needs `T` to be `int`",
    );
    ok("<T implements bits8 & int> T f(T x) { return x % 2; }\n");
    rejects(
        "<T implements bits8> void f(T x) { hashset<T> s = []; }\n",
        "hashable",
    );
    // Conversions: to a type that holds every type T can be, and from one each holds.
    ok("<T implements bits32 & int> i64 f(T x) { return x; }\n");
    ok("<T implements bits32> f64 f(T x) { return x; }\n");
    ok("<T implements bits64 & int> T f(T x, u8 b) { T t = b; return x + t; }\n");
    rejects(
        "<T implements bits64 & int> i64 f(T x) { return x; }\n",
        "`T` can be u64, and i64 can't hold every value of it",
    );
    rejects(
        "<T implements int> i64 f(T x) { return x; }\n",
        "`T` can be i128, u64 or u128",
    );
    rejects(
        "<T implements bits8 & int> T f(i16 a) { T t = a; return t; }\n",
        "`T` can be i8 or u8, which can't hold every i16",
    );
    // Arithmetic and comparison with a number type follow the same rule.
    ok(
        "<T implements bits32 & int> i64 f(T x, i64 n) { i64 y = x + n; y += x; return x < n ? y : n; }\n",
    );
    rejects(
        "<T implements bits32 & int> T f(T x, i32 n) { return x + n; }\n",
        "neither `T` nor i32 holds every value of the other",
    );
    rejects(
        "<T implements int> T f(T x, i32 n) { return x + n; }\n",
        "give `T` a width",
    );
    // Literals fit every type T can be.
    ok("<T implements bits32 & int> T f(T x) { return x + 2147483647; }\n");
    rejects(
        "<T implements bits32 & int> T f(T x) { return x + 2147483648; }\n",
        "0 to 2147483647 under `bits32 & int`",
    );
    rejects(
        "<T implements bits64> T f(T x) { return x + 0.5; }\n",
        "needn't be a float",
    );
    ok("<T implements bits64 & float> T f(T x) { return x + 0.5; }\n");
}

/// Overloads that differ in a width bound, and the narrower winning (DESIGN §6.5).
#[test]
fn overloads_by_width() {
    rejects(
        "<T implements int> i64 k(T x) { return 1; }\n<T implements int> i64 k(T x) { return 2; }\n",
        "declared twice with the same parameter types",
    );
    ok(
        "<T implements int> i64 k(T x) { return 1; }\n<T implements bits64 & int> i64 k(T x) { return 2; }\nvoid main() { k(1); k((u8) 1); }\n",
    );
    // Neither of `bits32` and `int` takes only types the other does.
    rejects(
        "<T implements int> i64 k(T x) { return 1; }\n<T implements bits32> i64 k(T x) { return 2; }\nvoid main() { k((i32) 1); }\n",
        "the call to `k` is ambiguous",
    );
}

// ---------------------------------------------------------------- conditions and statements (DESIGN §9.4)

#[test]
fn conditions() {
    ok(&body(
        "u8 err = 0; if (err) { } bool b = true; while (!b) { } u64 n = 1; var x = n ? 1 : 2;",
    ));
    rejects(
        &body("i32 n = 1; if (n) { }"),
        "a signed integer (i32) isn't a condition",
    );
    rejects(
        &body("f64 x = 1.0; if (x) { }"),
        "a condition is a bool or an unsigned integer",
    );
    rejects(
        &body("i64 x = 0; if (x = 0) { }"),
        "an assignment can't be a condition",
    );
    rejects(
        &body("u8 err = 0; bool b = err;"),
        "expected bool, found u8",
    );
    rejects(&body("while (1) { }"), "a number isn't a condition");
}

#[test]
fn statements_that_do_nothing() {
    rejects(&body("i64 a = 1; a + 1;"), "does nothing");
    rejects(&body("break;"), "`break` is only for loops");
    rejects(
        &body("for (;;) { continue nope; }"),
        "no enclosing loop is labeled `nope`",
    );
    ok(&body(
        "outer: for (var i = 0; i < 3; i++) { for (;;) { break outer; } }",
    ));
}

#[test]
fn names() {
    rejects(&body("x = 1;"), "unknown name `x`");
    rejects(&body("foo(1);"), "unknown function `foo`");
    rejects(
        &body("i64 a = 1; i64 a = 2;"),
        "already declared in this block",
    );
    rejects(&body("i64 x = _;"), "`_` can't be read");
    rejects(&body("_ += 1;"), "compound assignment");
    rejects(
        "class C { i64 n; static i64 f() { return n; } }\n",
        "`f` is static",
    );
    rejects(
        "class C { static void f() { var c = this; } }\n",
        "`this` is only in",
    );
    ok("class Item { i64 n; }\nvoid main() { i64 Item = 3; i64 y = Item + 1; }\n");
}

#[test]
fn missing_returns() {
    rejects(
        "i64 f(bool b) { if (b) { return 1; } }\n",
        "can reach its end without returning",
    );
    ok("i64 f(bool b) { if (b) { return 1; } else { return 2; } }\n");
    ok("i64 f() { while (true) { } }\n");
    ok("i64 f(i64 n) { for (;;) { if (n > 0) { return n; } } }\n");
    rejects("i64 f() { while (true) { break; } }\n", "can reach its end");
    rejects("i64 f() { fail(\"never\"); }\n", "there is no `fail`");
    rejects("void f() { exit(2); }\n", "there is no `exit`");
    ok("i64 f(i64 n) { switch (n) { case 0 => { return 1; } default => { return 2; } } }\n");
    rejects("void f() { return 1; }\n", "returns nothing");
    rejects("i64 f() { return; }\n", "needs a value");
    rejects(
        "i64 f() { return #1; }\n",
        "needs a value, even with a status",
    );
}

#[test]
fn var_needs_a_type_to_copy() {
    rejects(&body("var x = null;"), "doesn't say which type");
    rejects(
        &body("var a = [];"),
        "`[]` takes its type from where it's used",
    );
    rejects(&body("var x;"), "needs an initializer");
    ok(&body("var a = [1, 2, 3]; i64 first = a[0];"));
}

// ---------------------------------------------------------------- arrays (DESIGN §4)

#[test]
fn array_capabilities() {
    ok(&body(
        "i64[..>] a = []; a +> 1 +> 2; a.push(3); i64[..~] b = []; @_ = b ->; u32[.~.] t = []; t +^ 5; t.seek(0); i64 c = t.cursor;",
    ));
    rejects(
        &body("i64[.] a = [1, 2]; a.push(3);"),
        "`push` needs an array that can insert at the end",
    );
    rejects(
        &body("i64[.] a = [1, 2]; a +> 3;"),
        "`+>` needs an array that can insert at the end",
    );
    rejects(
        &body("i64[..>] a = []; @_ = a ->;"),
        "`->` needs an array that can remove at the end",
    );
    rejects(&body("i64[..>] a = []; a.seek(0);"), "needs a cursor");
    rejects(
        &body("i64[..>] a = []; i64 c = a.cursor;"),
        "`cursor` needs a cursor",
    );
    rejects(
        &body("string s = \"abc\"; s.sort();"),
        "needs an array or a writable view",
    );
    rejects(
        &body("string s = \"abc\"; s +> 'x';"),
        "a slice can't change its length",
    );
    rejects(&body("i64[..>] a = []; i64 x = a[^0];"), "past the end");
    rejects(
        &body("i64[..>] a = []; string s = \"x\"; i64 x = a[s];"),
        "an index is an integer",
    );
}

#[test]
fn slices_and_views() {
    ok(&body(
        "u8[..>] buf = []; string s = buf; string t = buf[1:]; u8[:]& w = buf[0:2]; w .= buf[2:4]; i64[..>] xs = []; xs[1:].sort();",
    ));
    rejects(
        &body("u8[:]& w = \"text\";"),
        "a read-only slice can't become a writable view",
    );
    rejects(
        &body("u32[.~.] t = []; u32[:] s = t[0:1];"),
        "can't be sliced",
    );
    rejects(
        &body("u32[.~.] t = []; u32[:] s = t;"),
        "can't be viewed as a slice",
    );
}

#[test]
fn sorting_needs_ordered_elements() {
    let row = "class Row { string key; f64 num; }\n";
    ok(&format!(
        "{}{}",
        row,
        body(
            "Row[..>] rows = []; rows.sort((Row a, Row b) => a.key < b.key); rows.sortBy((Row r) => r.key); rows.radixSortBy((Row r) => r.num);"
        )
    ));
    rejects(
        &format!("{}{}", row, body("Row[..>] rows = []; rows.sort();")),
        "needs elements that are `ordered`",
    );
    rejects(
        &format!(
            "{}{}",
            row,
            body("Row[..>] rows = []; rows.radixSortBy((Row r) => r);")
        ),
        "a radix sort's key is a number or a string",
    );
    rejects(
        &body("u8[..>] bytes = []; bytes.sort((i64 a, i64 b) => a < b);"),
        "expected func(u8, u8 => bool)",
    );
}

// ---------------------------------------------------------------- functions and overloading (DESIGN §6.5)

#[test]
fn overloads_are_ranked() {
    let defs = "i64 f(i64 x) { return x; }\nstring f(u64 x) { return \"u\"; }\nf64 f(f64 x) { return x; }\n";
    ok(&format!(
        "{}{}",
        defs,
        body("i64 a = f(42); u32 c = 1; string b = f(c); f32 r = 1.0f32; f64 d = f(r);")
    ));
    rejects(
        &format!("{}{}", defs, body("u32 c = 1; i64 a = f(c);")),
        "expected i64, found string",
    );
    let amb = "void g(i32 a, i64 b) { }\nvoid g(i64 a, i32 b) { }\n";
    rejects(
        &format!("{}{}", amb, body("i32 x = 1; g(x, x);")),
        "is ambiguous",
    );
}

#[test]
fn overload_declarations_must_differ_in_a_type() {
    rejects(
        "class Item { i64 n; }\nvoid f(Item x) { }\nvoid f(Item& x) { }\n",
        "declared twice with the same parameter types",
    );
    ok(
        "void f(string s) { }\nvoid f(u8[..>]& b) { }\nvoid main() { u8[..>] buf = []; f(buf); f(\"x\"); }\n",
    );
}

#[test]
fn arguments() {
    let f = "i64 f(i64 x) { return x; }\n";
    rejects(
        &format!("{}{}", f, body("f(1, 2);")),
        "`f` takes 1 argument, not 2",
    );
    rejects(
        &format!("{}{}", f, body("f(\"x\");")),
        "expected i64, found string",
    );
    rejects(
        "class Item { i64 n; }\nItem make() { return new Item(1); }\nvoid touch(Item& i) { }\nvoid main() { touch(make()); }\n",
        "temporary value",
    );
    warns(
        "void touch(i64& n) { }\nvoid main() { i64 n = 1; touch(&n); }\n",
        "`&` isn't needed",
    );
}

#[test]
fn lambdas_carry_their_types() {
    ok(&body(
        "func(i32, i32 => i32) add = (i32 a, i32 b) => a + b; i32 x = add(2, 3); func(i64, i64 => i64) first = (i64 a, i64 _) => a;",
    ));
    rejects(
        &body("func(i32, i32 => i32) add = (i64 a, i64 b) => a + b;"),
        "expected func(i32, i32 => i32)",
    );
    rejects(
        &body("func(i64 => i64)? f = null; i64 y = f(1);"),
        "may be null",
    );
}

// ---------------------------------------------------------------- generics (DESIGN §10)

#[test]
fn generic_inference() {
    let sum = "<T implements number> T sum(T[:] xs) { T total = 0; for (T x : xs) { total += x; } return total; }\n";
    ok(&format!(
        "{}{}",
        sum,
        body(
            "i64[..>] ints = []; i64 a = sum(ints); f64[..>] fs = []; f64 b = sum(fs); i64 m = max(3, 5); u8 x = 1; u8 y = max(x, 2);"
        )
    ));
    rejects(
        &body("u8 a = 1; u32 b = 2; var m = max(a, b);"),
        "would be both u8 and u32",
    );
    rejects(
        "class Row { i64 n; }\nvoid main() { Row a = new Row(1); Row b = new Row(2); var m = max(a, b); }\n",
        "and Row isn't",
    );
}

#[test]
fn generic_bodies_use_only_their_bounds() {
    rejects(
        "<T implements number> T f(T x) { T k = 1000; return k; }\n",
        "doesn't fit every type `T` can be",
    );
    ok("<T implements number> T f(T x) { T k = 100; return (T) 1000 + x * 2; }\n");
    rejects(
        "<T implements ordered> T f(T x) { return x * 2; }\n",
        "needs `T` to be `number`",
    );
    rejects(
        "<T implements number> T f(T x) { return x % 2; }\n",
        "needs `T` to be `int`",
    );
    rejects(
        "<T> bool f(T a, T b) { return a < b; }\n",
        "`T` isn't `ordered`",
    );
    ok("<T implements sint> T neg(T x) { return x * -1; }\n");
    ok(
        "<K implements hashable> i64 distinct(K[:] xs) { hashset<K> seen = []; for (K x : xs) { seen.add(x); } return seen.len; }\n",
    );
    rejects(
        "<K> i64 distinct(K[:] xs) { hashset<K> seen = []; return seen.len; }\n",
        "a hashset element must be hashable",
    );
}

#[test]
fn ordered_classes() {
    let v = "class V implements ordered { u32 major; i32 compareTo(V o) { return major < o.major ? -1 : (major > o.major ? 1 : 0); } }\n";
    ok(&format!(
        "{}{}",
        v,
        body("V a = new V(1); V b = new V(2); bool x = a < b; var m = max(a, b);")
    ));
    rejects(
        "class V { u32 major; }\nvoid main() { V a = new V(1); bool x = a < a; }\n",
        "`V` isn't ordered",
    );
    rejects(
        "class V implements ordered { u32 major; }\n",
        "needs a `compareTo` method",
    );
}

// ---------------------------------------------------------------- classes and interfaces (DESIGN §6)

#[test]
fn interfaces() {
    let shape = "interface Shape { f64 area(); }\n";
    ok(&format!(
        "{}class Circle implements Shape {{ f64 r; f64 area() {{ return r * r; }} }}\n{}",
        shape,
        body(
            "Circle[..>] cs = []; Shape&[..>] shapes = []; shapes.push(cs.push(new Circle(1.0))); f64 t = 0.0; for (Shape& s : shapes) { t += s.area(); if (s instanceof Circle c && c.r > 1.0) { } }"
        )
    ));
    rejects(
        &format!("{}class Sq implements Shape {{ f64 side; }}\n", shape),
        "has no method `area`",
    );
    rejects(
        &format!(
            "{}class Sq implements Shape {{ f64 side; i64 area() {{ return 1; }} }}\n",
            shape
        ),
        "doesn't match",
    );
    rejects(
        &format!("{}{}", shape, body("Shape s;")),
        "is an interface, which isn't a value type",
    );
    rejects(
        &format!("{}{}", shape, body("var s = new Shape();")),
        "can't be constructed",
    );
    rejects(
        "class Item { i64 n; }\nvoid main() { Item i = new Item(1); bool b = i instanceof Item; }\n",
        "tests an interface reference",
    );
}

#[test]
fn constructors() {
    let rect = "class Rect { f64 w; f64 h; new(f64 w, f64 h) { this.w = w; this.h = h; } new(f64 side) { this.new(side, side); } }\n";
    ok(&format!(
        "{}{}",
        rect,
        body(
            "Rect a = new Rect(1.0, 2.0); Rect b = new Rect(3.0); Rect[..>] rs = []; rs.push(new(1.0, 1.0));"
        )
    ));
    rejects(
        &format!("{}{}", rect, body("Rect a = new Rect(\"x\");")),
        "expected f64, found string",
    );
    ok(
        "class Row { string line; f64 num; }\nclass Opts { bool on = false; i64 n = 0; }\nclass Words { string[..>] list; }\nvoid main() { var r = new Row(\"a\", 1.0); var o = new Opts(); var w = new Words(); }\n",
    );
    rejects(
        "class Row { string line; f64 num; }\nvoid main() { var r = new Row(\"a\"); }\n",
        "takes 2 arguments, not 1",
    );
    rejects(
        &body("var x = new(1);"),
        "takes its class from where the value goes",
    );
    rejects(
        "class C { i64 n; void f() { this.new(1); } }\n",
        "only in a constructor",
    );
}

#[test]
fn fields() {
    rejects(
        "class C { i64[..>] a; i64[..>] b; }\n",
        "only one growable field",
    );
    rejects("class C { u32[.~.] text; }\n", "only a root can hold one");
    ok("root R { i64[..>] a; i64[..>] b; u32[.~.] text; }\n");
    rejects(
        "class C { private i64 n; }\nvoid main() { C c = new C(1); i64 x = c.n; }\n",
        "private to `C`",
    );
    rejects(
        "class C { i64 n; }\nvoid main() { C c = new C(1); i64 x = c.m; }\n",
        "has no field `m`",
    );
    rejects(
        "class C { i64 n; }\nvoid main() { C c = new C(1); i64 x = c.n(); }\n",
        "`n` isn't a function; it is i64",
    );
    rejects("class C { i64 n; void delete() { } }\n", "use `defer`");
    rejects(
        &body("hashmap<f64, i64> m = [];"),
        "a hashmap key must be hashable",
    );
    rejects(
        &body("hashmap<string, i64[..>]> m = [];"),
        "hashmap values can't grow",
    );
    rejects(
        &body("i64[..>][..>] m = [];"),
        "an array of growable arrays",
    );
}

#[test]
fn enums_and_switch() {
    let color = "enum Color { RED, GREEN, BLUE }\n";
    ok(&format!(
        "{}{}",
        color,
        body(
            "Color c = Color.RED; string s = switch (c) { case RED => \"r\"; case GREEN, BLUE => \"gb\"; }; switch (c) { case RED => println(\"r\"); default => { } }"
        )
    ));
    rejects(
        &format!(
            "{}{}",
            color,
            body("Color c = Color.RED; string s = switch (c) { case RED => \"r\"; };")
        ),
        "must cover every case",
    );
    rejects(
        &format!("{}{}", color, body("Color c = Color.PINK;")),
        "has no constant `PINK`",
    );
    rejects(
        &format!(
            "{}{}",
            color,
            body("Color c = Color.RED; switch (c) { case PINK => { } default => { } }")
        ),
        "isn't a constant of `Color`",
    );
    rejects(
        &body("i64 n = 1; switch (n) { case 1 => { } case 1 => { } default => { } }"),
        "already covered",
    );
    rejects(
        &body("u8 b = 1; switch (b) { case 300 => { } default => { } }"),
        "300 doesn't fit in u8",
    );
    rejects(
        &body("string s = \"x\"; switch (s) { case 1 => { } default => { } }"),
        "this label is an integer, and the switch is on a string",
    );
    ok(&body(
        "i64 n = 2; string s = switch (n) { case 0 => \"none\"; case 1, 2 => { yield \"few\"; } default => \"many\"; };",
    ));
    rejects(&body("yield 1;"), "`yield` gives the value of a block arm");
}

// ---------------------------------------------------------------- references and null (DESIGN §5)

#[test]
fn null_narrowing() {
    let node = "class Node { i64 value; Node&? next; }\n";
    ok(&format!(
        "{}i64 sum(Node& head) {{ i64 t = 0; Node&? cur = head; while (cur != null) {{ t += cur.value; cur .= cur.next; }} return t; }}\n",
        node
    ));
    ok(&format!(
        "{}i64 f(Node&? n) {{ if (n == null) {{ return 0; }} return n.value; }}\n",
        node
    ));
    ok(&format!(
        "{}i64 f(Node&? n) {{ if (n != null && n.value > 0) {{ return n.value; }} return 0; }}\n",
        node
    ));
    rejects(
        &format!("{}i64 f(Node&? n) {{ return n.value; }}\n", node),
        "may be null",
    );
    rejects(
        &format!("{}i64 f(Node& n) {{ return n.next.value; }}\n", node),
        "narrowing doesn't apply to fields",
    );
    rejects(
        &format!(
            "{}i64 f(Node&? n) {{ if (n != null) {{ n .= n.next; return n.value; }} return 0; }}\n",
            node
        ),
        "may be null",
    );
    rejects(
        &format!("{}void f(Node&? n, Node& m) {{ n = m; }}\n", node),
        "`=` writes through it",
    );
    rejects(
        &body("i64 x = null;"),
        "`null` is only for nullable references",
    );
    rejects(
        &body("i64 x = 1; i64 y = 2; x .= y;"),
        "`.=` rebinds a reference",
    );
}

#[test]
fn references_need_places() {
    ok(
        "class Item { i64 n; }\nvoid main() { Item[..>] items = []; items +> new Item(1); Item& r = items[0]; r .= items[0]; var& v = items[0]; for (Item& it : items) { it.n++; } }\n",
    );
    rejects(
        "class Item { i64 n; }\nItem make() { return new Item(1); }\nvoid main() { Item& r = make(); }\n",
        "temporary value",
    );
    rejects(&body("var& x = 1 + 2;"), "temporary value");
    rejects(
        &body("string s = \"ab\"; for (u8& b : s) { }"),
        "can't be referred to with `&`",
    );
}

// ---------------------------------------------------------------- statuses (DESIGN §7)

#[test]
fn status_writes() {
    ok(
        "i64 f(i64 x) { if (x < 0) { return #status.INVALID 0; } u8 why = 1; if (x == 0) { return #why 0; } return #(x > 9) x; }\n",
    );
    rejects("void f() { return #300; }\n", "a status is a u8");
    rejects(
        "void f() { i64 n = 1; return #n; }\n",
        "`#` takes a u8 or bool variable",
    );
    rejects(
        "void f() { i64 n = 1; return #(n); }\n",
        "`#( ... )` takes a u8 or a bool",
    );
    rejects(
        "void f() { return #status.not_found; }\n",
        "isn't a status code",
    );
    // `main`'s status is the exit status (DESIGN §8.6).
    ok("void main() { return #1; }\n");
    rejects(
        "void main() { return 1; }\n",
        "`main` returns nothing, so `return` takes no value | the exit status is the status `main` returns: `return #1;`",
    );
    rejects(
        &body("i64 x = 0; u8 e = @x;"),
        "`@` reads the status of something that can fail",
    );
    // Anything that can fail can be read: an index, arithmetic, a cast (DESIGN §7.6).
    ok(&body(
        "i64[..>] a = []; i64 n = 2; u8 e = @a[0]; u8 f = @(a.len / n); u8 g = @((u8) n); i64 x @h = a[1] + 1;",
    ));
    rejects(
        "void f() { return #status.EWHATEVER; }\n",
        "isn't a status code",
    );
    ok("void f() { return #status.DOMAIN; }\n");
}

#[test]
fn unread_statuses_draw_no_warning() {
    // A status nothing reads stops the program when it's nonzero (DESIGN §7.6), so
    // leaving it unread is no mistake, and draws no warning.
    ok(&body("i64[..~] a = []; i64 x = a.pop();"));
    ok(&body("i64[..~] a = []; a ->;"));
    ok("i64 f() { return #1 0; }\nvoid main() { i64 x = f(); }\n");
    ok(&body("i64 n = i64.parse(\"1\");"));
    ok(&body(
        "i64[..~] a = []; i64 x @e = a.pop(); i64 y @_ = a.pop(); @_ = a.pop(); u8 s = @a.pop(); if (@a.pop()) { } x @e = a.pop();",
    ));
    ok(&body(
        "i64[..>] a = []; a.push(1); u8[..>] t = []; t.append(\"x\");",
    ));
    ok(&body("i64[..>16] a = []; a.push(1);"));
    rejects(
        &body("i64 n @e = i64.parse(\"1\"); @nope = i64.parse(\"2\");"),
        "`nope` isn't declared",
    );
    rejects(
        &body("i64 n = 0; @n = i64.parse(\"2\");"),
        "a status goes into a u8",
    );
}

/// `@a` and `@^b` are `u8`s, `@|c` is a `u8[..~32]`, and `@*t` is a `Failure[..~32]`
/// (DESIGN §7.3). Each appears at most once, `@|` and `@*` only as destinations, and `@^`
/// only on something that can fail. `@@` and `@@@` were `@^` and `@*`.
#[test]
fn deep_status_destinations() {
    let f = "i64 f() { return #1 0; }\n";
    ok(&format!(
        "{}void main() {{ i64 p @a @^b @|c @*t = f(); u8 x = a + b; u8 last = c[^1]; Failure first = t[0]; string w = first.function; i64 n = t.len + c.len; }}\n",
        f
    ));
    ok(&format!(
        "{}void main() {{ u8 a = 0; u8[..~32] c = []; Failure[..~32] t = []; i64 p = 0; p @a @|c @*t = f(); @^a = f(); @|c = f(); u8 s = @^f(); }}\n",
        f
    ));
    rejects(
        &format!("{}void main() {{ i64 p @a @a = f(); }}\n", f),
        "this call already has a `@` destination",
    );
    rejects(
        &format!("{}void main() {{ i64 p @|c @|d = f(); }}\n", f),
        "this call already has a `@|` destination",
    );
    rejects(
        &format!("{}void main() {{ i64 p @@b = f(); }}\n", f),
        "`@@` is now `@^`",
    );
    rejects(
        &format!("{}void main() {{ i64 p @@@t = f(); }}\n", f),
        "`@@@` is now `@*`",
    );
    rejects(
        &format!("{}void main() {{ u8 s = @@f(); }}\n", f),
        "`@@` is now `@^`",
    );
    rejects(
        &format!("{}void main() {{ i64 p @@@@t = f(); }}\n", f),
        "`@@@@` isn't a status destination",
    );
    rejects(
        &format!("{}void main() {{ u8 s = @*f(); }}\n", f),
        "`@*` can't read a status here",
    );
    rejects(
        &format!("{}void main() {{ u8 s = @|f(); }}\n", f),
        "`@|` can't read a status here",
    );
    rejects(
        &format!("{}void main() {{ i64[..>] t = []; i64 p = 0; p @*t = f(); }}\n", f),
        "a trail goes into a Failure[..~32], and `t` is i64[..>]",
    );
    rejects(
        &format!("{}void main() {{ u8 c = 0; i64 p = 0; p @|c = f(); }}\n", f),
        "the codes go into a u8[..~32], and `c` is u8",
    );
    rejects(
        &format!("{}void main() {{ i64 t = 0; i64 p = 0; p @^t = f(); }}\n", f),
        "a status goes into a u8, and `t` is i64",
    );
    rejects(
        &body("u8 s = @^5;"),
        "`@^` reads the status of something that can fail, and this can't",
    );
}

/// `return ## e;` (DESIGN §7.2): `e` can fail and has the function's result type, or is a
/// call that returns nothing in a function or constructor that returns nothing. It makes the
/// function one that can fail.
#[test]
fn return_pass_on() {
    let f = "i64 f(i64 x) { return #1 x; }\nvoid v(i64 x) { if (x < 0) { return #1; } }\ni64 twice(i64 x) { return x * 2; }\n";
    ok(&format!(
        "{}i64 g(i64 x) {{ return ## f(x); }}\nvoid w(i64 x) {{ return ## v(x); }}\ni64[..>] a = [];\ni64 h(i64 i) {{ return ## a[i]; }}\nclass B {{ i64 n; new(i64 x) {{ n = x; return ## v(x); }} }}\nvoid main() {{ i64 y @e = g(1); @e = w(1); i64 z @e2 = h(0); B b @e3 = new B(1); }}\n",
        f
    ));
    rejects(
        &format!("{}i64 g(i64 x) {{ return ## x; }}\nvoid main() {{ }}\n", f),
        "`##` passes on the status of something that can fail, and this can't",
    );
    rejects(
        &format!("{}i64 g(i64 x) {{ return ## twice(x); }}\nvoid main() {{ }}\n", f),
        "this never sets a status, so `##` has nothing to pass on",
    );
    rejects(
        &format!("{}void g(i64 x) {{ return ## f(x); }}\nvoid main() {{ }}\n", f),
        "`g` returns nothing, so `return ##` takes a call that returns nothing",
    );
    rejects(
        &format!("{}string g(i64 x) {{ return ## f(x); }}\nvoid main() {{ }}\n", f),
        "expected string, found i64",
    );
    // A lambda can fail too, so it can pass a status on (DESIGN §9.3).
    ok(&format!(
        "{}i64 g(i64 x) {{ func(i64 => i64) h = (i64 y) => {{ return ## f(y); }}; return ## h(x); }}\nvoid main() {{ i64 y @e = g(1); }}\n",
        f
    ));
    // From `main`, the call's status is the exit status (DESIGN §8.6).
    ok(&format!("{}void main() {{ return ## v(1); }}\n", f));
    rejects(
        &format!("{}i64 g(i64 x) {{ return ##; }}\nvoid main() {{ }}\n", f),
        "`##` passes on a call's value and status, so a call comes after it",
    );
}

#[test]
fn repeat_loops() {
    ok(&body(
        "i64[..~] todo = []; while (i64 t : todo ->) { todo +> t - 1; }",
    ));
    ok(
        "i64 next() { return #1 0; }\nvoid main() { while (i64 x : next()) @why { } if (why != status.END) { } }\n",
    );
    rejects(
        "i64 next() { return 0; }\nvoid main() { while (i64 x : next()) { } }\n",
        "never sets a status, so the loop would never end",
    );
    rejects(
        "void next() { return #1; }\nvoid main() { while (i64 x : next()) { } }\n",
        "returns nothing",
    );
    ok(
        "(string, string) pair() { return #1 (\"a\", \"b\"); }\nvoid main() { while ((string k, string v) : pair()) { } }\n",
    );
}

#[test]
fn iterators() {
    let cd = "class Countdown { i64 n; mut i64 next() { if (n == 0) { return #status.END 0; } n--; return n + 1; } }\n";
    ok(&format!(
        "{}{}",
        cd,
        body(
            "for (i64 x : new Countdown(3)) { } Countdown c = new Countdown(2); while (i64 x : c.next()) { }"
        )
    ));
    rejects(
        &format!(
            "{}{}",
            cd,
            body("Countdown c = new Countdown(3); for (i64 x : c) { }")
        ),
        "a for-each over an iterator variable isn't allowed",
    );
    ok(&body(
        "string text = \"a b\"; for (string l : text.lines()) { } for (u32 c : text.codePoints()) { } hashmap<string, i64> m = []; for (var& e : m) { e.value++; }",
    ));
    rejects(
        &body("hashmap<string, i64> m = []; for (var& e : m) { e.key = \"x\"; }"),
        "a hashmap entry's key can't be changed",
    );
}

// ---------------------------------------------------------------- tuples and text (DESIGN §9.5, §4.11)

#[test]
fn tuples() {
    let split = "(string, string) split(string s) { return (s, \"\"); }\n";
    ok(&format!(
        "{}{}",
        split,
        body(
            "(string a, string b) = split(\"x\"); (a, b) = split(\"y\"); (string w, _) = split(\"z\"); (a, b) = (b, a); _ = split(\"q\");"
        )
    ));
    rejects(
        &format!("{}{}", split, body("var t = split(\"x\");")),
        "must be destructured",
    );
    rejects(
        &format!(
            "{}{}",
            split,
            body("(string a, string b, string c) = split(\"x\");")
        ),
        "this gives 2 results, and there are 3 targets",
    );
    rejects(
        &body("(i64 a, i64 b) = 5;"),
        "only a call with several results",
    );
}

#[test]
fn text() {
    ok(&body(
        "string s = \"a,b\"; i64 n = 1; f64 x = 2.0; println(\"${n} ${x.fixed(2)} ${n.pad(4)} ${s.trim()} ${n.hex()}\"); var parts = s.split(\",\"); (string a, string b) = s.splitFirst(\",\"); bool c = s.startsWith(\"a\");",
    ));
    rejects(
        "class P { i64 x; }\nvoid main() { P p = new P(1); println(\"${p}\"); }\n",
        "a class value can't be printed",
    );
    rejects(
        &body("string a = \"x\"; var b = a + \"y\";"),
        "there's no `+` on strings",
    );
    rejects(
        &body("i64 n = 1; var s = n.fixed(2);"),
        "has no method `fixed`",
    );
    rejects(
        &body("string s = \"a\"; s.nope();"),
        "string has no method `nope`",
    );
}

#[test]
fn main_signature() {
    ok("void main(string[.] args) { if (args.len == 0) { return #2; } }\n");
    // The exit status is the status `main` returns, not a value (DESIGN §8.6).
    rejects(
        "u8 main(string[.] args) { return 0; }\n",
        "`main` returns `void`: the status it returns is the exit status | write `void main`, and return the exit status as a status: `return #1;`",
    );
    rejects("i64 main() { return 0; }\n", "`main` returns `void`");
    rejects(
        "void main(i64 n) { }\n",
        "`main` takes no parameters, or `string[.] args`",
    );
}

#[test]
fn defer_rules() {
    rejects(
        &body("defer { return; }"),
        "a deferred statement can't `return`",
    );
    rejects(
        &body("for (;;) { defer { break; } }"),
        "can't `return`, `break` or `continue`",
    );
    ok(&body("defer { for (;;) { break; } }"));
    ok(&body("i64[..~] a = []; defer @_ = a.pop();"));
}

/// Each example with one line deleted, then with one line duplicated: whatever
/// still parses must type-check to completion, with errors rather than a panic.
#[test]
fn edited_examples_never_panic() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "zn") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        // Every line of a short example; about 200 spread through a long one, since each
        // edit checks the whole file again.
        let stride = lines.len().div_ceil(200);
        for i in (0..lines.len()).step_by(stride) {
            for dup in [false, true] {
                let mut edited: Vec<&str> = lines.clone();
                if dup {
                    edited.insert(i, lines[i]);
                } else {
                    edited.remove(i);
                }
                let file = SourceFile::new("edited.zn", edited.join("\n"));
                let _ = zink::check(std::slice::from_ref(&file));
                checked += 1;
            }
        }
    }
    assert!(checked > 1000);
}

// ---------------------------------------------------------------- definite assignment (DESIGN §6.2)

/// A class `R` with fields `w` and `h`, and the given constructor.
fn rect(ctor: &str) -> String {
    format!(
        "class R {{\n    f64 w;\n    f64 h;\n    {}\n    void show() {{ }}\n}}\n",
        ctor
    )
}

#[test]
fn constructors_assign_every_field() {
    ok(&rect("new(f64 w, f64 h) { this.w = w; this.h = h; }"));
    ok(&rect("new() { w = 1.0; h = 2.0; }"));
    rejects(
        &rect("new(f64 w) { this.w = w; }"),
        "the constructor can end here without assigning `h`",
    );
    rejects(&rect("new() { }"), "without assigning `w` and `h`");
    // Fields that start assigned: initializers, editable arrays, hashmaps.
    ok(
        "root C { i64 n = 0; i64[..>] xs; hashmap<string, i64> m; i64 k; new(i64 k) { this.k = k; } }\n",
    );
    ok("class C { static i64 count; i64 k; new() { k = 1; } }\n");
}

#[test]
fn the_worst_path_counts() {
    // An `if` may go either way.
    rejects(
        &rect("new(bool b) { if (b) { w = 1.0; } h = 2.0; }"),
        "without assigning `w`",
    );
    ok(&rect(
        "new(bool b) { if (b) { w = 1.0; } else { w = 2.0; } h = 2.0; }",
    ));
    // A loop may run zero times, except `while (true)` and `for (;;)`, which end by `break`.
    rejects(
        &rect("new(i64 n) { for (var i = 0; i < n; i++) { w = 1.0; } h = 2.0; }"),
        "without assigning `w`",
    );
    rejects(
        &rect("new(bool b) { while (b) { w = 1.0; } h = 2.0; }"),
        "without assigning `w`",
    );
    ok(&rect("new() { while (true) { w = 1.0; break; } h = 2.0; }"));
    ok(&rect("new() { for (;;) { w = 1.0; break; } h = 2.0; }"));
    rejects(
        &rect("new(bool b) { while (true) { if (b) { break; } w = 1.0; } h = 2.0; }"),
        "without assigning `w`",
    );
    // A `do` loop runs at least once.
    ok(&rect("new(bool b) { do { w = 1.0; } while (b); h = 2.0; }"));
    // `&&` may skip its right side.
    rejects(
        &rect("new(bool b) { if (b && (w = 1.0) > 0.0) { } h = 2.0; }"),
        "without assigning `w`",
    );
    // Only the active branch of an `#if` is checked.
    ok(&rect(
        "new() {\n#if debug\nw = 1.0;\n#else\nw = 2.0;\n#endif\nh = 2.0; }",
    ));
    rejects(
        &rect("new() {\n#if debug\nw = 1.0;\n#endif\nh = 2.0; }"),
        "without assigning `w`",
    );
}

#[test]
fn switches_count_when_every_arm_assigns() {
    ok(&rect(
        "new(i64 n) { switch (n) { case 0 => w = 1.0; default => w = 2.0; } h = 1.0; }",
    ));
    rejects(
        &rect("new(i64 n) { switch (n) { case 0 => w = 1.0; case 1 => w = 2.0; } h = 1.0; }"),
        "without assigning `w`",
    );
    rejects(
        &rect("new(i64 n) { switch (n) { case 0 => w = 1.0; default => { } } h = 1.0; }"),
        "without assigning `w`",
    );
    let e = "enum E { A, B }\n";
    ok(&format!(
        "{}{}",
        e,
        rect("new(E k) { switch (k) { case A => w = 1.0; case B => w = 2.0; } h = 1.0; }")
    ));
    rejects(
        &format!(
            "{}{}",
            e,
            rect("new(E k) { switch (k) { case A => w = 1.0; } h = 1.0; }")
        ),
        "without assigning `w`",
    );
}

#[test]
fn every_successful_exit_counts() {
    rejects(
        &rect("new(bool b) { w = 1.0; if (b) { return; } h = 2.0; }"),
        "the constructor can end here without assigning `h`",
    );
    // A failing `return #code;` needn't assign anything (DESIGN §6.2's example).
    ok(
        "class R {\n    i64 w; i64 h;\n    new(string spec) {\n        i64 v @bad = i64.parse(spec);\n        if (bad) { return #status.INVALID; }\n        w = v; h = v;\n    }\n}\n",
    );
    ok(&rect(
        "new(bool b) { if (b) { return #1; } w = 1.0; h = 2.0; }",
    ));
    // A status that isn't a constant may be 0, which would be a success.
    rejects(
        &rect("new(bool b) { if (b) { return #(b); } w = 1.0; h = 2.0; }"),
        "without assigning `w` and `h`",
    );
    rejects(
        &rect("new(bool b) { if (b) { return #0; } w = 1.0; h = 2.0; }"),
        "without assigning `w` and `h`",
    );
}

#[test]
fn references_have_no_zero_value() {
    let node = "class Node { i64 v; }\n";
    rejects(
        &format!(
            "{}class Link {{ Node& to; i64 n; new(Node& t, bool b) {{ if (b) {{ return #1; }} to = t; n = 1; }} }}\n",
            node
        ),
        "`to` has no zero value, so it must be assigned even when the constructor fails",
    );
    ok(&format!(
        "{}class Link {{ Node& to; i64 n; new(Node& t, bool b) {{ to = t; if (b) {{ return #1; }} n = 1; }} }}\n",
        node
    ));
    // A value holding a reference has none either.
    rejects(
        &format!(
            "{}class Link {{ Node& to; }}\nclass Pair {{ Link a; i64 n; new(Link l, bool b) {{ if (b) {{ return #1; }} a = l; n = 1; }} }}\n",
            node
        ),
        "`a` has no zero value",
    );
    // A nullable reference has one: null.
    ok(&format!(
        "{}class Link {{ Node&? to; i64 n; new(bool b) {{ if (b) {{ return #1; }} to = null; n = 1; }} }}\n",
        node
    ));
}

#[test]
fn a_reference_field_is_bound_by_its_first_assignment() {
    let node = "class Node { i64 v; }\nNode make() { return new Node(1); }\n";
    ok(&format!(
        "{}class Link {{ Node& to; Node&? prev; new(Node& n) {{ this.to = n; this.prev = null; to = n; }} }}\n",
        node
    ));
    rejects(
        &format!(
            "{}class Link {{ Node& to; new() {{ to = make(); }} }}\n",
            node
        ),
        "temporary value",
    );
}

#[test]
fn fields_cant_be_read_before_they_are_assigned() {
    rejects(
        &rect("new() { h = w; w = 1.0; }"),
        "`w` is read before it is assigned",
    );
    rejects(
        &rect("new() { this.h = this.w; this.w = 1.0; }"),
        "`w` is read before it is assigned",
    );
    rejects(
        &rect("new(bool b) { if (b) { w = 1.0; } h = w; w = 2.0; }"),
        "`w` may be read before it is assigned",
    );
    rejects(
        &rect("new() { w += 1.0; h = 1.0; }"),
        "`w` is read before it is assigned",
    );
    ok(&rect("new() { w = 1.0; h = w * 2.0; }"));
    ok(&rect("new() { w = 1.0; h = this.w * 2.0; }"));
}

#[test]
fn this_waits_for_every_field() {
    rejects(
        &rect("new() { w = 1.0; this.show(); h = 2.0; }"),
        "`this` can't be used until every field is assigned, and `h` isn't yet",
    );
    rejects(
        &rect("new() { w = 1.0; show(); h = 2.0; }"),
        "`show` can't be called until every field is assigned",
    );
    rejects(
        &rect("new() { var me = this; w = 1.0; h = 2.0; }"),
        "and `w` and `h` aren't yet",
    );
    ok(&rect("new() { w = 1.0; h = 2.0; this.show(); show(); }"));
}

#[test]
fn this_new_delegates() {
    let base = "new(f64 w, f64 h) { this.w = w; this.h = h; }";
    ok(&rect(&format!(
        "{} new(f64 s) {{ f64 side = s * 2.0; this.new(side, side); show(); }}",
        base
    )));
    ok(&rect(&format!(
        "{} new(string spec) {{ f64 v @bad = f64.parse(spec); if (bad) {{ return #1; }} this.new(v, v); }}",
        base
    )));
    rejects(
        &rect(&format!("{} new(f64 s) {{ w = s; this.new(s, s); }}", base)),
        "`w` is assigned before `this.new(...)`",
    );
    rejects(
        &rect(&format!(
            "{} new(f64 s) {{ this.new(s, s); this.new(s, s); }}",
            base
        )),
        "may already have run",
    );
    rejects(
        &rect(&format!(
            "{} new(f64 s, bool b) {{ if (b) {{ this.new(s, s); }} this.new(s, 1.0); }}",
            base
        )),
        "may already have run",
    );
    rejects(
        &rect(&format!(
            "{} new(f64 s) {{ for (;;) {{ this.new(s, s); break; }} }}",
            base
        )),
        "is inside a loop",
    );
    rejects(
        &rect(&format!("{} new(f64 s) {{ this.new(this.w, s); }}", base)),
        "`w` is read before it is assigned",
    );
    rejects(
        &rect(&format!(
            "{} new(f64 s, bool b) {{ if (b) {{ this.new(s, s); }} }}",
            base
        )),
        "without assigning `w` and `h`",
    );
}

#[test]
fn locals_are_assigned_before_they_are_read() {
    rejects(
        &body("i64 x; println(\"${x}\");"),
        "`x` is read before it is assigned",
    );
    rejects(
        &body("bool c = true; i64 x; if (c) { x = 1; } println(\"${x}\");"),
        "`x` may be read before it is assigned",
    );
    ok(&body(
        "bool c = true; i64 x; if (c) { x = 1; } else { x = 2; } println(\"${x}\");",
    ));
    rejects(
        &body("bool c = true; i64 x; while (c) { x = 1; } println(\"${x}\");"),
        "`x` may be read",
    );
    ok(&body(
        "i64 x; for (;;) { x = 1; break; } println(\"${x}\");",
    ));
    ok(&body(
        "i64 x; outer: for (;;) { for (;;) { x = 1; break outer; } } println(\"${x}\");",
    ));
    rejects(
        &body(
            "i64 x; for (var i = 0; i < 3; i++) { if (i == 0) { continue; } x = i; } println(\"${x}\");",
        ),
        "`x` may be read",
    );
    ok(&body(
        "i64 n = 1; i64 x; switch (n) { case 0 => x = 1; default => x = 2; } println(\"${x}\");",
    ));
    rejects(
        &body("i64 n = 1; i64 x; switch (n) { case 0 => x = 1; } println(\"${x}\");"),
        "`x` may be read",
    );
    ok(&body(
        "i64 n = 1; i64 x; string s = switch (n) { case 0 => { x = 1; yield \"a\"; } default => { x = 2; yield \"b\"; } }; println(\"${x} ${s}\");",
    ));
    rejects(&body("i64 x; x += 1;"), "`x` is read before it is assigned");
    ok(&body(
        "bool c = true; f64 x; var y = c ? (x = 1.0) : (x = 2.0); println(\"${x} ${y}\");",
    ));
    rejects(
        &body("bool c = true; f64 x; var y = c ? (x = 1.0) : 2.0; println(\"${x} ${y}\");"),
        "`x` may be read",
    );
}

#[test]
fn returns_end_a_path() {
    ok("void f(bool c) { i64 x; if (c) { return; } else { x = 1; } println(\"${x}\"); }\n");
    ok(
        "void f(bool c) { i64 x; if (c) { x = 1; } else { return #status.INVALID; } println(\"${x}\"); }\n",
    );
    ok(
        "void f(i64 n) { i64 x; switch (n) { case 0 => x = 1; default => { return; } } println(\"${x}\"); }\n",
    );
}

#[test]
fn other_ways_of_assigning() {
    let split = "(string, string) split(string s) { return (s, \"\"); }\n";
    ok(&format!(
        "{}{}",
        split,
        body("string a; string b; (a, b) = split(\"x\"); println(\"${a}${b}\");")
    ));
    ok(&body("u8 err; @err = i64.parse(\"1\"); if (err) { }"));
    ok(&body(
        "i64 v; u8 err; v @err = i64.parse(\"1\"); println(\"${v}\");",
    ));
    rejects(
        &body("i64 x; defer x = 1; println(\"${x}\");"),
        "`x` is read before it is assigned",
    );
    rejects(
        &body("i64 x; func(i64 => i64) f = (i64 a) => a + x; x = 1;"),
        "`x` is read before it is assigned",
    );
}

#[test]
fn reference_locals_are_bound_by_their_first_assignment() {
    let item = "class Item { i64 n; }\n";
    ok(&format!(
        "{}{}",
        item,
        body(
            "Item[..>] items = []; items +> new Item(1); Item& r; r = items[0]; r.n++; r = new Item(2);"
        )
    ));
    rejects(
        &format!(
            "{}{}",
            item,
            body(
                "Item[..>] items = []; items +> new Item(1); bool c = true; Item& r; if (c) { r = items[0]; } r = items[0];"
            )
        ),
        "could bind it or write through it",
    );
    rejects(
        &format!(
            "{}Item make() {{ return new Item(1); }}\n{}",
            item,
            body("Item& r; r = make();")
        ),
        "temporary value",
    );
}

#[test]
fn functions_have_no_zero_value() {
    rejects(
        "class Op { func(i64 => i64) f; i64 n; new(bool b) { if (b) { return #1; } f = (i64 x) => x; n = 1; } }\n",
        "`f` has no zero value",
    );
    ok(
        "class Op { func(i64 => i64) f; i64 n; new(bool b) { f = (i64 x) => x; if (b) { return #1; } n = 1; } }\n",
    );
    ok(
        "class Op { func(i64 => i64)? f; i64 n; new(bool b) { if (b) { return #1; } f = null; n = 1; } }\n",
    );
    rejects(
        "class Op { func(i64 => i64) f; }\nclass Holder { Op op; i64 n; new(Op o, bool b) { if (b) { return #1; } op = o; n = 1; } }\n",
        "`op` has no zero value",
    );
}

// ---------------------------------------------------------------- mut and read-only (DESIGN §5.1, §6.1, §4.10, §9.3)

#[test]
fn plain_parameters_are_read_only_copies() {
    rejects(
        "void f(i64 n) { n = 1; }\n",
        "`n` is a plain parameter, which is a read-only copy",
    );
    rejects("void f(i64 n) { n = 1; }\n", "declare it `i64& n`");
    rejects("void f(i64 n) { n++; }\n", "can't change this");
    rejects("void f(string s) { s = \"x\"; }\n", "declare it `u8[:]& s`");
    rejects(
        "void f(i64[..>] xs) { xs.push(1); }\n",
        "can't call `push` here, since it changes what it's called on: `xs` is a plain parameter",
    );
    rejects("void f(i64[..>] xs) { xs +> 1; }\n", "can't use `+>` here");
    rejects(
        "void f(i64[..~] xs) { @_ = xs ->; }\n",
        "can't use `->` here",
    );
    rejects(
        "class P { i64 x; }\nvoid f(P p) { p.x = 1; }\n",
        "`p` is a plain parameter",
    );
    rejects(
        "void main(string[.] args) { args[1:].sort(); }\n",
        "`args` is a plain parameter",
    );
    rejects(
        "void f(u8 err) { @err = i64.parse(\"1\"); }\n",
        "can't assign to `err`",
    );
    rejects(
        &body("func(i64 => i64) g = (i64 a) => { a = 2; return a; };"),
        "`a` is a plain parameter",
    );
    ok(
        "void f(i64& n) { n = 1; n++; }\nvoid g(i64[..>]& xs) { xs.push(1); xs +> 2; }\nvoid h(i64 n) { i64 m = n; m++; }\n",
    );
}

#[test]
fn only_mut_methods_change_their_object() {
    rejects(
        "class C { i64 n; void bump() { n++; } }\n",
        "`n` is a field, and `bump` isn't `mut`, so it can't change its object",
    );
    rejects(
        "class C { i64 n; void set() { this.n = 1; } }\n",
        "`set` isn't `mut`",
    );
    rejects(
        "class C { i64[..>] xs; void add() { xs.push(1); } }\n",
        "can't call `push` here",
    );
    rejects(
        "class C { i64 n; mut void inc() { n++; } void f() { inc(); } }\n",
        "can't call `inc` here, since it changes its object: `f` isn't `mut`",
    );
    rejects(
        "class C { i64 n; mut void inc() { n++; } void f() { this.inc(); } }\n",
        "can't call `inc` here",
    );
    rejects(
        "void touch(i64& x) { }\nclass C { i64 n; void f() { touch(n); } }\n",
        "can't pass this to `touch`, which may change it",
    );
    rejects(
        "class C { i64 n; void f() { g(this); } static void g(C& c) { } }\n",
        "can't pass this to `g`",
    );
    rejects(
        &format!(
            "{}{}",
            "class C { hashmap<string, i64> m; void f() { m.put(\"a\", 1); } }\n", ""
        ),
        "can't call `put` here",
    );
    ok(
        "class C { i64 n; mut void inc() { n++; this.n += 1; } mut void g() { inc(); this.inc(); } i64 get() { i64 m = n; m++; return m + n; } }\n",
    );
    ok(
        "class C { static i64 count = 0; void f() { count++; } }\ni64 total = 0;\nvoid main() { total = 1; }\n",
    );
    rejects(
        "class C { static mut void f() { } }\n",
        "`f` is static, so it has no object for `mut` to change",
    );
    rejects("mut void f() { }\n", "no object for `mut` to change");
}

#[test]
fn read_only_is_deep() {
    let node = "class Node {\n  i64 v;\n  Node&? next;\n";
    rejects(
        &format!(
            "{}  void f() {{ Node&? n = next; if (n != null) {{ n.v = 1; }} }}\n}}\n",
            node
        ),
        "`n` refers to something that can't be changed here",
    );
    rejects(
        &format!(
            "{}  void f() {{ Node&? n = next; if (n != null) {{ n.v = 1; }} }}\n}}\n",
            node
        ),
        "`next` is a field, and `f` isn't `mut`",
    );
    ok(&format!(
        "{}  mut void f() {{ Node&? n = next; if (n != null) {{ n.v = 1; }} }}\n}}\n",
        node
    ));
    // Walking a list in a method that only reads it.
    ok(&format!(
        "{}  i64 sum() {{ i64 t = v; Node&? cur = next; while (cur != null) {{ t += cur.v; cur .= cur.next; }} return t; }}\n}}\n",
        node
    ));
    // A reference written through can't later be bound to read-only data, whatever the order.
    rejects(
        &format!(
            "{}  void f(Node& a) {{ Node&? r = a; if (r != null) {{ r.v = 1; }} r .= next; }}\n}}\n",
            node
        ),
        "this binds `r` to something that can't be changed here, and `r` is written through elsewhere",
    );
    let item = "class Item { i64 n; }\n";
    rejects(
        &format!(
            "{}void f(Item[..>] items) {{ Item& r = items[0]; r.n = 2; }}\n",
            item
        ),
        "`r` refers to something that can't be changed here",
    );
    rejects(
        &format!(
            "{}void f(Item[..>] items) {{ for (Item& it : items) {{ it.n++; }} }}\n",
            item
        ),
        "`it` refers to something",
    );
    ok(&format!(
        "{}void f(Item[..>]& items) {{ for (Item& it : items) {{ it.n++; }} Item& r = items[0]; r.n = 2; }}\n",
        item
    ));
    rejects(
        &format!(
            "{}void bump(Item& i) {{ i.n++; }}\nvoid f(Item[..>] items) {{ Item& r = items[0]; bump(r); }}\n",
            item
        ),
        "can't pass this to `bump`",
    );
}

#[test]
fn writable_views_need_changeable_arrays() {
    let up = "void up(u8[:]& s) { }\n";
    rejects(
        "void f(u8[..>] buf) { u8[:]& w = buf[0:2]; }\n",
        "can't take a writable view of this: `buf` is a plain parameter",
    );
    ok(&format!(
        "{}void main() {{ u8[..>] b = []; up(b); up(b[1:]); u8[:]& w = b[0:1]; w[0] = 1; }}\n",
        up
    ));
    rejects(
        &format!("{}void g(u8[..>] b) {{ up(b); }}\n", up),
        "can't pass this to `up`",
    );
    rejects(
        &body("string s = \"x\"; s[0] = 1;"),
        "a `string` is a read-only view",
    );
    rejects(
        "class C { u8[..>] buf; void f() { buf[0:2].fill(0); } }\n",
        "can't call `fill` here",
    );
    rejects(
        "void f(u8[..>] a) { u8[..>] b = []; u8[:]& w = b[0:1]; w .= a[0:1]; }\n",
        "can't make this a writable view",
    );
}

#[test]
fn captures_are_read_only() {
    rejects(
        &body("i64 x = 1; i64[..~] xs = []; xs.retain((i64 v) => { x = 2; return true; });"),
        "`x` is captured by this lambda, and captures are read-only",
    );
    rejects(
        &body(
            "i64[..>] seen = []; i64[..~] xs = []; xs.retain((i64 v) => { seen.push(v); return true; });",
        ),
        "can't call `push` here",
    );
    // A captured variable never changes after it's initialized (DESIGN §9.3).
    rejects(
        &body("i64 lim = 1; i64[..~] xs = []; xs.retain((i64 v) => v < lim); lim = 2;"),
        "`lim` is assigned again after a lambda captured it",
    );
    rejects(
        &body("i64 lim = 1; lim = 2; i64[..~] xs = []; xs.retain((i64 v) => v < lim);"),
        "this lambda captures `lim`, which is assigned again",
    );
    rejects(
        &body(
            "i64 lim; for (;;) { lim = 1; break; } i64[..~] xs = []; xs.retain((i64 v) => v < lim);",
        ),
        "assigned again",
    );
    ok(&body(
        "bool c = true; i64 lim; if (c) { lim = 1; } else { lim = 2; } i64[..~] xs = []; xs.retain((i64 v) => v < lim);",
    ));
    // Writing through a captured reference changes what it refers to, not the capture.
    ok(
        "class Item { i64 n; }\nvoid main() { Item[..>] items = []; items +> new Item(1); Item& r = items[0]; i64 k = items.count((Item i) => { r.n++; return true; }); }\n",
    );
}

#[test]
fn returned_references() {
    let item = "class Item { i64 n; }\n";
    rejects(
        &format!(
            "{}Item& first(Item[..>] items) {{ return items[0]; }}\n",
            item
        ),
        "can't return a reference to this: `items` is a plain parameter",
    );
    // A reference into a method's own object is as changeable as the object it's called on.
    let holder = "class Holder { Item[..>] items; Item& first() { return items[0]; } }\n";
    ok(&format!(
        "{}{}void main() {{ Holder h = new Holder(); h.first().n = 1; }}\n",
        item, holder
    ));
    rejects(
        &format!(
            "{}{}void f(Holder h) {{ h.first().n = 1; }}\n",
            item, holder
        ),
        "can't assign to this: `h` is a plain parameter",
    );
    rejects(
        &format!(
            "{}root R {{ pool<Item> p; void f(Handle<Item> h) {{ Item& i @_ = p.get(h); i.n = 1; }} }}\n",
            item
        ),
        "`i` refers to something that can't be changed here",
    );
}

fn has_clang() -> bool {
    std::process::Command::new("clang")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn calling_c_checks() {
    if !has_clang() {
        eprintln!("skipped: no clang to read C headers");
        return;
    }
    // A header that isn't there.
    rejects(
        "extern import nope/missing.h;\nvoid main() {}\n",
        "can't read the C headers: 'nope/missing.h' file not found",
    );
    // What the header can't say gets an error that suggests a declaration.
    rejects(
        "extern import stdio.h;\nvoid main() { printf(\"x\"); }\n",
        "`printf` can't be called as its C header declares it: it takes a variable number of arguments",
    );
    rejects(
        "extern import string.h;\nvoid main() { u8[..>] b = []; memset(b, 0, 4); }\n",
        "`memset` can't be called as its C header declares it: it returns a `void *`",
    );
    // Handles compare with null; C constants are literals of the type they're used as.
    ok(
        "extern import stdio.h;\nvoid main() { FILE f = fopen(\"x\", \"r\"); bool none = f == null; i64 e = EOF; u8 seek = SEEK_SET; }\n",
    );
    // `__attribute__((noreturn))` in a C type changes nothing that crosses.
    ok(
        "extern import stdlib.h;\nextern import unistd.h;\nvoid main() { if (false) { abort(); exit(1); _exit(2); } }\n",
    );
    // Explicit declarations: static, with types that cross.
    rejects(
        "class K { extern i32 abs(i32 x); }\nvoid main() {}\n",
        "a C function is `static`",
    );
    rejects(
        "class Row { i64 n; }\nextern i32 f(Row r);\nvoid main() {}\n",
        "Row can't cross into C",
    );
    rejects(
        "extern string g();\nvoid main() {}\n",
        "a C function can't return string",
    );
    ok(
        "extern(\"write\") i64 writeBytes(i32 fd, u8[:] data, u64 n);\nextern(\"read\") i64 readInto(i32 fd, u8[:]& buf, u64 n);\nvoid main() {}\n",
    );
}

/// `zink.*` packages and the runtime's `zr_` functions belong to the standard library.
#[test]
fn the_library_reserves_its_names() {
    let e = errors("package zink.mine;\n\npublic class X { i64 a; }\n");
    assert_eq!(
        e,
        vec!["`zink.*` is reserved for the standard library (DESIGN §8.4)"]
    );
    let e = errors(
        "class C {\n    static extern(\"zr_io_open\") i64 sneak(string p, i32 how);\n}\nvoid main() {}\n",
    );
    assert_eq!(
        e,
        vec![
            "`zr_` functions are the runtime's, which only the standard library calls | declare the C function under its own name (DESIGN §12.7)"
        ]
    );
    // The library's own packages check, with nothing reported against the program.
    assert!(diags("import zink.io.*;\nimport zink.cli.*;\nvoid main() {}\n").is_empty());
}

/// A member with no visibility written is package-private (DESIGN §6.1), and a default
/// constructor is as visible as the fields it sets.
#[test]
fn package_private_members() {
    let lib = SourceFile::new(
        "Shapes.zn",
        "package shapes;\n\npublic class Box {\n    public i64 w;\n    i64 h;\n    public i64 area() { return w * h; }\n    i64 secret() { return h; }\n    public static Box square(i64 s) { return new Box(s, s); }\n}\n",
    );
    let user = SourceFile::new(
        "main.zn",
        "import shapes.*;\n\nvoid main() {\n    Box b = Box.square(3);\n    println(\"${b.w} ${b.area()}\");\n    println(\"${b.h} ${b.secret()}\");\n    Box c = new Box(1, 2);\n}\n",
    );
    let out = zink::check(&[lib, user]);
    assert!(
        out[0].is_empty(),
        "{:?}",
        out[0].iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    let msgs: Vec<&str> = out[1].iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        msgs,
        vec![
            "`h` is package-private to `shapes`",
            "`secret` is package-private to `shapes`",
            "`Box`'s implicit constructor, which sets its package-private fields, can't be used here",
        ]
    );
    // The library keeps its handles to itself.
    let e = errors(
        "import zink.io.*;\n\nvoid main() {\n    File f = new File(5);\n    File g = File.adopt(5);\n}\n",
    );
    assert_eq!(
        e,
        vec![
            "`File`'s implicit constructor, which sets its private fields, can't be used here | a class that keeps its fields to itself is made by its own static functions, such as `File.open` (DESIGN §6.1)",
            "`adopt` is package-private to `zink.io`",
        ]
    );
}

/// Interfaces (DESIGN §6.3): what can't be done with an interface reference, a slot that
/// holds one, and an interface method that can fail because an implementation can.
#[test]
fn interface_rules() {
    let e = errors(
        r##"interface Shape { f64 area(); mut void grow(); }
interface Source<T> { mut T next(); }
class Circle implements Shape {
    f64 r;
    f64 area() { return r; }
    mut void grow() { r += 1.0; }
}
class Count implements Source<i64> {
    i64 n;
    mut i64 next() {
        if (n == 0) { return #status.END 0; }
        n--;
        return n;
    }
}

void rebind(Shape&[:] all, Shape& o) {
    all[0] .= o;
}

void through(Shape&[:] all) {
    for (Shape& s : all) { s.grow(); }
    Shape& first = all[0];
    first.grow();
}

void main() {
    Circle a = new Circle(1.0);
    Circle b = new Circle(2.0);
    Shape& s = a;
    Shape& t = b;
    s = t;
    bool same = s == t;
    s.area();
    Count c = new Count(3);
    Source<i64>& src = c;
    while (i64 x : src.next()) {}
    Source<string>& wrong = c;
}
"##,
    );
    let want = [
        "can't rebind this: a `Shape&[:]` is a read-only view",
        "`=` writes through a reference, and an interface reference's value has no known class to copy",
        "can't compare interface references: their values' classes aren't known here",
        "`Count` doesn't implement `Source<string>`",
    ];
    assert_eq!(e.len(), want.len(), "{:#?}", e);
    for (got, w) in e.iter().zip(want) {
        assert!(got.contains(w), "{} / {}", got, w);
    }
    // No implementation of `area` fails, so dropping its result draws no warning.
    assert!(
        warnings(
            r##"interface Shape { f64 area(); mut void grow(); }
interface Source<T> { mut T next(); }
class Circle implements Shape {
    f64 r;
    f64 area() { return r; }
    mut void grow() { r += 1.0; }
}
class Count implements Source<i64> {
    i64 n;
    mut i64 next() {
        if (n == 0) { return #status.END 0; }
        n--;
        return n;
    }
}

void rebind(Shape&[:] all, Shape& o) {
    all[0] .= o;
}

void through(Shape&[:] all) {
    for (Shape& s : all) { s.grow(); }
    Shape& first = all[0];
    first.grow();
}

void main() {
    Circle a = new Circle(1.0);
    Circle b = new Circle(2.0);
    Shape& s = a;
    Shape& t = b;
    s = t;
    bool same = s == t;
    s.area();
    Count c = new Count(3);
    Source<i64>& src = c;
    while (i64 x : src.next()) {}
    Source<string>& wrong = c;
}
"##
        )
        .is_empty()
    );
}

/// Rule V (REFERENCES §6): a variable-size field isn't assigned (V1), though a fixed one
/// of the same record is; an array of variable-size values isn't indexed, popped, sorted
/// or given a cursor (V3); and its elements are looped over by reference.
#[test]
fn variable_size_rules() {
    let e = errors(
        r##"class Order { i32 id; u8[.*] customer; }

void main() {
    Order o = new Order(1, "alice");
    string name = o.customer;
    o.customer = "bob";
    o.id = 7;
    o = new Order(2, "alexander");
    println(name);
    Order[..~] book = [];
    book +> new Order(3, "cy");
    Order& first = book[0];
    @_ = book ->;
    book.sort((Order& a, Order& b) => a.id < b.id);
    Order[.~.] cur = [];
    for (Order x : book) {}
    for (Order& x : book) { println("${x.id}"); }
    book.clear();
}
"##,
    );
    let want = [
        "a variable-size field can't be assigned",
        "Order[..~] can't be indexed",
        "Order[..~] can't be removed from with `->`",
        "Order[..~] can't be given `sort`",
        "expected func(Order, Order => bool)",
        "an array of Order can't have a cursor",
        "the elements are variable-size records of Order",
    ];
    assert_eq!(e.len(), want.len(), "{:#?}", e);
    for (got, w) in e.iter().zip(want) {
        assert!(got.contains(w), "{} / {}", got, w);
    }
}

/// A record's constructor writes it from its start: its variable-size fields are assigned
/// in declaration order, each by a statement of its own, and none after `this.new`.
#[test]
fn record_constructors_write_in_order() {
    let e = errors(
        r##"class A {
    u8[.*] first;
    i32 n;
    u8[.*] second;

    new(string x) {
        second = x;
        first = x;
        n = 1;
    }

    new(string x, bool flag) {
        n = 2;
        if (flag) { first = x; } else { first = "no"; }
        second = x;
    }

    new(string x, i32 k) {
        this.new(x);
        second = "again";
    }
}

void main() {}
"##,
    );
    let want = [
        "`first` is assigned after `second`, which is declared after it",
        "`first` is variable-size, so it's assigned by a statement of its own",
        "`first` is variable-size, so it's assigned by a statement of its own",
        "`second` was already written by `this.new(...)`",
    ];
    assert_eq!(e.len(), want.len(), "{:#?}", e);
    for (got, w) in e.iter().zip(want) {
        assert!(got.contains(w), "{} / {}", got, w);
    }
}

/// `simd` goes on functions and methods with a body (DESIGN §12.8); anywhere else it is
/// a name, of a variable or a class.
#[test]
fn simd_goes_on_functions() {
    ok("simd i64 twice(i64 x) { return x * 2; }\nvoid main() { i64 simd = twice(3); println(\"${simd}\"); }\n");
    ok("class C { i64 v; simd mut void bump(i64 by) { v += by; } }\nvoid main() { C c = new C(1); c.bump(2); }\n");
    ok("class simd { i64 v; }\nsimd one = new simd(1);\nsimd make() { return new simd(2); }\nvoid main() { simd x = make(); println(\"${x.v} ${one.v}\"); }\n");
    rejects("simd i64 count = 3;\nvoid main() {}\n", "`simd` goes on functions and methods");
    rejects("simd void main() {}\n", "`simd` can't go on `main`");
    rejects("class C { i64 v; simd new(i64 v) { this.v = v; } }\nvoid main() {}\n", "not constructors");
}

// ---------------------------------------------------------------- threads (STDLIB §10.3)

/// What a spawned lambda takes with it, and what a queue holds, is copied between threads,
/// so it must be flat: no views, references, growable arrays, Files or `this`.
#[test]
fn workers_take_only_flat_values() {
    let t = "import zink.thread.*;\nimport zink.io.*;\nclass Named { string name; i64 n; }\nclass Pair { i64 a; i64[..~4] b; }\n";
    ok(&format!(
        "{}void main() {{\n    Pair p = new Pair(1, [1, 2]);\n    queue<Pair> q = [];\n    for (i64 i = 0; i < 3; i++) {{\n        Worker w = thread.spawn(() => q.put(new Pair(i, p.b)));\n        w.join();\n    }}\n}}\n",
        t
    ));
    rejects(
        &format!(
            "{}void main() {{\n    string s = \"x\";\n    Worker w = thread.spawn(() => println(s));\n}}\n",
            t
        ),
        "a worker can't take `s` with it: `string` is a view into this thread's memory",
    );
    rejects(
        &format!(
            "{}void main() {{\n    u8[..>] b = [];\n    Worker w = thread.spawn(() => println(\"${{b.len}}\"));\n}}\n",
            t
        ),
        "a worker can't take `b` with it: `u8[..>]` is on one of this thread's data stacks",
    );
    rejects(
        &format!(
            "{}void main() {{\n    File f = stdout;\n    Worker w = thread.spawn(() => f.println(\"x\"));\n}}\n",
            t
        ),
        "a `File` belongs to the thread that opened it",
    );
    rejects(
        &format!("{}void main() {{\n    queue<Named> q = [];\n}}\n", t),
        "a queue's values must be flat, and `Named`'s field `name`: `string` is a view",
    );
    rejects(
        &format!(
            "{}class S {{\n    i64 port;\n    void start() {{\n        Worker w = thread.spawn(() => println(\"${{port}}\"));\n    }}\n}}\nvoid main() {{}}\n",
            t
        ),
        "a worker can't take `this` with it",
    );
    rejects(
        &format!(
            "{}void main() {{\n    Worker w = thread.spawn(main);\n}}\n",
            t
        ),
        "`thread.spawn` takes one lambda with no parameters",
    );
    rejects(
        "void main() { queue<i64> q = []; }\n",
        "`queue` is a type of `zink.thread`",
    );
    rejects(
        "import zink.thread.*;\nclass queue { }\nvoid main() {}\n",
        "`queue` is a built-in name",
    );
}

// ---------------------------------------------------------------- bugs the documentation found

/// A field initializer runs before the constructor, in declaration order, so it reads
/// only fields set before it, by their own initializers or by starting empty; and it
/// can't use `this` or call the class's methods, which could read the rest. One once read
/// such a field before anything set it.
#[test]
fn field_initializers_read_only_fields_set_before_them() {
    ok(
        "class C { i64 a = 1; i64 b = a + 1; u8[..>] t; i64 n = t.len; i64 k = this.a; }\nvoid main() { }\n",
    );
    rejects(
        "class D { i64 w; i64 area = w * 2; }\nvoid main() { }\n",
        "`w` can't be read in `area`'s initializer: it has no initializer, so it isn't set until the constructor runs",
    );
    rejects(
        "class D { i64 x = this.y; i64 y = 5; }\nvoid main() { }\n",
        "`y` can't be read in `x`'s initializer: it is declared after `x`",
    );
    rejects(
        "class E { i64 x = 1; i64 twice() { return x * 2; } i64 y = twice(); }\nvoid main() { }\n",
        "`twice` can't be called in `y`'s initializer, which runs before the constructor",
    );
}

/// An integer literal nothing gives a type is an `i64`, so one too large for it is an
/// error, not a wrapped value; and `-128i8` is `i8.MIN`, though `128i8` doesn't fit.
#[test]
fn literals_fit_the_type_they_take() {
    rejects(
        &body("var m = 9223372036854775808;"),
        "this literal doesn't fit in i64, the type a literal takes when nothing else gives it one | write the variable's type, such as `u64`",
    );
    rejects(&body("var m = 18446744073709551616;"), "such as `u128`");
    ok(&body(
        "var a = -9223372036854775808; i8 b = -128i8; i64 c = -9223372036854775808i64; i16 d = -32768i16;",
    ));
    rejects(&body("i8 b = 128i8;"), "128 doesn't fit in i8");
}

/// A block-bodied lambda may return several results, as an expression body may.
#[test]
fn block_lambdas_return_tuples() {
    ok(&body(
        "func(i64 => (i64, i64)) f = (i64 x) => { if (x > 2) { return (x, 1); } return (0, x); };\n(i64 a, i64 b) = f(3);",
    ));
}

/// An array's `len` is worked out, not stored: assigning it was accepted, and made C
/// that didn't compile.
#[test]
fn built_in_properties_cant_be_assigned() {
    rejects(
        &body("i64[..>] a = [];\na.len = 2;"),
        "`len` is worked out from the value, so it can't be assigned | `truncate(n)` shortens an array",
    );
}

/// Static methods in interfaces are undecided, and refused where they're declared, not
/// asked of every class that implements the interface.
#[test]
fn interfaces_have_no_static_methods() {
    let errs = errors(
        "interface Shape { static i64 count(); f64 area(); }\nclass Sq implements Shape { f64 s; f64 area() { return s * s; } }\nvoid main() { }\n",
    );
    assert_eq!(
        errs,
        vec!["static methods in interfaces are undecided (DESIGN §6.3, §17)".to_string()]
    );
}

/// A capacity is at least 1.
#[test]
fn arrays_have_room_for_something() {
    rejects(
        &body("i64[..~0] a = [];"),
        "an array's capacity is at least 1, and this one is 0",
    );
    rejects(
        &body("i64[.0] a = [];"),
        "an array's capacity is at least 1",
    );
}

/// Messages read as they're said: "an `i64[:]`", and an enum isn't called a class value.
#[test]
fn messages_name_types_as_theyre_said() {
    rejects(
        &body("i64[:] xs = [1, 2];\nxs[0] = 3;"),
        "an `i64[:]` is a read-only view",
    );
    rejects(
        &body("u16[:] xs = [1, 2];\nxs[0] = 3;"),
        "a `u16[:]` is a read-only view",
    );
    rejects(
        "enum Color { RED }\nvoid main() { Color c = Color.RED; println(\"${c}\"); }\n",
        "an enum value can't be printed until default formatting is decided",
    );
}

/// A `final` field is set when its value is made: by its initializer, or else by its
/// class's constructors, through `this`. After that nothing changes it, as nothing changes
/// a plain parameter, though the whole value can still be replaced (DESIGN §6.1).
#[test]
fn final_fields_are_set_when_the_value_is_made() {
    let item = "class Item {\n    final i64 id;\n    final i64[..>] log;\n    final i64 kind = 3;\n    final Item&? next;\n    i64 w;\n    new(i64 id) { this.id = id; log +> id; w = 0; next = null; }\n    mut void heavier() { w += 1; }\n    i64 code() { return id * 10 + kind; }\n}\n";
    ok(&format!(
        "{}void main() {{\n    Item a = new Item(1);\n    a.heavier();\n    Item[..~2] items = [];\n    items +> new Item(2);\n    items[0] = new Item(3);\n    a = new Item(4);\n    i64& r = a.id;\n    println(\"${{a.code()}} ${{r}} ${{a.log.len}}\");\n}}\n",
        item
    ));
    let only_ctor = "`id` is `final`, so only a constructor sets it | make a new value with the one it should have, or drop `final` (DESIGN §6.1)";
    for (stmt, needle) in [
        ("a.id = 2;", only_ctor),
        ("a.id++;", "can't change this: `id` is `final`"),
        (
            "a.log +> 5;",
            "since it inserts into the array: `log` is `final`",
        ),
        (
            "a.log.clear();",
            "can't call `clear` here, since it changes what it's called on: `log` is `final`",
        ),
        (
            "i64[:]& v = a.log;",
            "can't take a writable view of this: `log` is `final`",
        ),
        (
            "i64& r = a.id;\n    r = 9;",
            "`r` refers to something that can't be changed here",
        ),
        (
            "Item b = new Item(2);\n    a.next .= b;",
            "can't rebind this: `next` is `final`",
        ),
    ] {
        rejects(
            &format!(
                "{}void main() {{\n    Item a = new Item(1);\n    {}\n}}\n",
                item, stmt
            ),
            needle,
        );
    }
    let class = |members: &str| {
        format!(
            "class Item {{\n    final i64 id;\n    {}\n}}\nvoid main() {{ }}\n",
            members
        )
    };
    rejects(
        &class("new(i64 n) { id = n; }\n    mut void bump() { id += 1; }"),
        only_ctor,
    );
    rejects(
        &class("new(i64 n) { id = n; Item t = new Item(0); t.id = 5; }"),
        only_ctor,
    );
    rejects(
        &class("new(i64 n) { id = n; func(void => void) f = () => { this.id = 3; }; }"),
        "`id` is `final`, so only a constructor sets it, not a lambda inside one",
    );
    rejects(
        "class Item {\n    final i64 kind = 3;\n    new() { kind = 4; }\n}\nvoid main() { }\n",
        "`kind` is `final`, and its initializer sets it for good | drop the initializer to set it in the constructors instead (DESIGN §6.1)",
    );
    // A reference field's referent can still change; only `.=` is stopped.
    ok(
        "class Node {\n    i64 v;\n    final Node&? up;\n    new(i64 v, Node&? up) { this.v = v; this.up = up; }\n}\nvoid main() {\n    Node[..>] nodes = [];\n    Node& root = nodes.push(new Node(1, null));\n    Node& kid = nodes.push(new Node(2, root));\n    Node&? u = kid.up;\n    if (u != null) { u.v = 5; }\n    println(\"${root.v}\");\n}\n",
    );
}

/// `final` goes on fields only (DESIGN §6.1).
#[test]
fn final_goes_on_fields() {
    rejects(
        "final class Item { i64 x; }\nvoid main() { }\n",
        "every class is final already: there are no subclasses (DESIGN §6.1)",
    );
    rejects(
        "class Item { i64 x; final i64 get() { return x; } }\nvoid main() { }\n",
        "`final` goes on fields: there are no subclasses, so nothing could override a method",
    );
    rejects(
        "class Item { i64 x; final new() { x = 0; } }\nvoid main() { }\n",
        "`final` goes on fields, not constructors",
    );
    rejects(
        &body("final i64 x = 2;\nprintln(\"${x}\");"),
        "`final` goes on fields: a local needs no mark, and one a lambda captures is checked without it",
    );
    rejects(
        "void f(final i64 x) { println(\"${x}\"); }\nvoid main() { f(1); }\n",
        "`final` goes on fields: a plain parameter is already a read-only copy",
    );
}

/// A `static final` is set only by its initializer, which it must have; an integer,
/// `bool` or `string` one set by a constant expression is a constant, worked out when the
/// program is compiled (DESIGN §6.1).
#[test]
fn static_finals_and_constants() {
    ok(
        "class Limits {\n    public static final i64 MAX = 8;\n    public static final u8 GRASS = 1;\n    public static final u8 STONE = GRASS + 1;\n    static final u32 ALL = ~0;\n    static final u64 TOP = u64.MAX >> 1;\n    static final bool BIG = MAX * 2 > 10 && true;\n    static final string NAME = \"limits\";\n}\nstatic final i64 TWICE = Limits.MAX * 2;\nvoid main() { println(\"${TWICE} ${Limits.STONE}\"); }\n",
    );
    rejects(
        "static final i64 LIMIT = 3;\nvoid main() { LIMIT = 4; }\n",
        "can't assign to this: `LIMIT` is `final`, so only its initializer sets it | drop `final` if it should change (DESIGN §6.1)",
    );
    rejects(
        "class Limits { public static final i64 MAX = 4; }\nvoid main() { Limits.MAX = 5; }\n",
        "`MAX` is `final`, so only its initializer sets it",
    );
    rejects(
        "class Limits { static final i64 NONE; }\nvoid main() { }\n",
        "`NONE` is a `static final` with no initializer, and nothing else can set it",
    );
    rejects(
        "final i64 NONE;\nvoid main() { }\n",
        "`NONE` is a top-level `final` with no initializer, and nothing else can set it",
    );
    rejects(
        "static final u8 BASE = 200;\nstatic final u8 OVER = BASE + BASE;\nvoid main() { }\n",
        "this constant is 400, which doesn't fit in u8 | a constant is worked out when the program is compiled, exactly, and must fit its type (DESIGN §6.1)",
    );
    rejects(
        "static final i64 BITS = 64;\nstatic final i64 TOO_FAR = 1 << BITS;\nvoid main() { }\n",
        "this shifts by 64, and i64 has 64 bits",
    );
}

/// A cap may be a constant (DESIGN §4.2, §6.1).
#[test]
fn caps_may_be_constants() {
    ok(
        "class Limits { public static final i64 NAME = 8; }\nstatic final i64 THREE = 3;\nvoid main() {\n    u8[..~Limits.NAME] a = [];\n    i64[.THREE] b = [];\n    println(\"${a.len} ${b.len}\");\n}\n",
    );
    rejects(
        "static i64 n = 4;\nvoid main() { u8[..~n] a = []; }\n",
        "`n` isn't a constant, so it can't give an array's capacity",
    );
    rejects(
        "static final i64 N = twice(2);\ni64 twice(i64 x) { return x * 2; }\nvoid main() { u8[..~N] a = []; }\n",
        "`N` isn't an integer constant, so it can't give an array's capacity",
    );
    rejects(
        "static final i64 N = 1 - 1;\nvoid main() { u8[..~N] a = []; }\n",
        "an array's capacity is at least 1, and `N` is 0",
    );
}

/// A case label is a literal, an enum constant or a constant, compared by its value; a
/// variable or another static is an error (DESIGN §9.4).
#[test]
fn case_labels_are_constants() {
    ok(
        "class Blocks { public static final u8 GRASS = 1; public static final u8 STONE = 2; }\nstatic final string HELLO = \"hi\";\nenum Color { RED, GREEN }\nvoid main() {\n    u8 b = 2;\n    switch (b) {\n        case Blocks.GRASS => println(\"grass\");\n        case Blocks.STONE, 3 => println(\"stone\");\n        default => println(\"other\");\n    }\n    switch (\"hi\") {\n        case HELLO => println(\"hello\");\n        default => println(\"?\");\n    }\n    Color c = Color.RED;\n    switch (c) {\n        case Color.RED => println(\"red\");\n        case GREEN => println(\"green\");\n    }\n}\n",
    );
    rejects(
        "static u8 GRASS = 1;\nvoid main() {\n    u8 b = 1;\n    switch (b) { case GRASS => println(\"g\"); default => println(\"o\"); }\n}\n",
        "`GRASS` isn't a constant, and a case label is a literal, an enum constant or a constant",
    );
    rejects(
        &body(
            "i64 k = 3;\ni64 v = 3;\nswitch (v) { case k => println(\"k\"); default => println(\"o\"); }",
        ),
        "`k` is a variable, and a case label is a constant",
    );
    rejects(
        "static final i64 THREE = 3;\nvoid main() {\n    i64 v = 3;\n    switch (v) { case THREE => println(\"a\"); case 3 => println(\"b\"); default => println(\"c\"); }\n}\n",
        "this case is already covered by an earlier label",
    );
    rejects(
        "static final i64 BIG = 300;\nvoid main() {\n    u8 v = 3;\n    switch (v) { case BIG => println(\"a\"); default => println(\"c\"); }\n}\n",
        "`BIG` is 300, which doesn't fit in u8, the type of the switch",
    );
    rejects(
        "enum Color { RED }\nenum Size { BIG }\nvoid main() {\n    Color c = Color.RED;\n    switch (c) { case Size.BIG => println(\"a\"); default => println(\"c\"); }\n}\n",
        "`Size.BIG` isn't a constant of `Color`",
    );
}

#[test]
fn an_operator_method_is_declared_as_its_operator_takes() {
    let class = |m: &str| format!("class V {{\n    i64 a;\n    {}\n}}\n", m);
    rejects(
        &class("overload(operators.FOO) V foo(V o) { return o; }"),
        "there's no `operators.FOO`",
    );
    rejects(
        &class("overload(operators.NEGATE) V neg(V o) { return o; }"),
        "`NEGATE` is a method with no parameter",
    );
    rejects(
        &class("overload(operators.EQUALS) i64 eq(V o) { return 0; }"),
        "`EQUALS` is a method with one parameter of `V`, returning `bool`",
    );
    rejects(
        &class("overload(operators.ADD) static V add(i64 x, i64 y) { return new V(x + y); }"),
        "a `static` `ADD` has two parameters, the operands, one of them a `V`",
    );
    rejects(
        &class("overload(operators.ADD) mut V add(V o) { return o; }"),
        "its method isn't `mut`",
    );
    rejects(
        &class("overload(operators.SUBTRACT) V sub(V& o) { return o; }"),
        "an operator's parameters are plain values",
    );
    rejects(
        &class("overload(operators.MULTIPLY) V mul(V o, V p) { return o; }"),
        "`MULTIPLY` is a method with one parameter, the right operand",
    );
    rejects(
        &class("overload(operators.ADD) <T> V add(T o) { return this; }"),
        "an operator's method isn't generic",
    );
    rejects(
        "root R {\n    i64 a;\n    new() { a = 0; }\n    overload(operators.ADD) i64 add(i64 o) { return a + o; }\n}\n",
        "a class declares operators, not a root, an interface or an enum",
    );
}

#[test]
fn an_operator_a_class_doesnt_declare_is_an_error() {
    let v = "class V {\n    i64 a;\n    overload(operators.ADD) V plus(V o) { return new V(a + o.a); }\n}\n";
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nV w = v + \"x\";")),
        "no `+` takes V + string",
    );
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nV w = v / v;")),
        "`V` declares no `/`",
    );
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nV w = -v;")),
        "`V` declares no `-`",
    );
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nV w = v +# v;")),
        "`+#` is for numbers only",
    );
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nv |= v;")),
        "`|=` is for numbers only",
    );
    rejects(
        &format!("{}{}", v, body("V v = new V(1);\nV w = 2 + v;")),
        "with `i64` on the left, `+` needs a `static` method",
    );
    rejects(
        &format!(
            "{}V pick(i64 i) {{ return new V(i); }}\n{}",
            v,
            body("V[..>] vs = [];\nvs +> new V(1);\nvs[pick(0).a] += new V(1);")
        ),
        "`+=` on a class needs a target that's only names",
    );
    // Without `EQUALS`, `==` compares fields, as before.
    ok(&format!(
        "{}{}",
        v,
        body("V v = new V(1);\nbool same = v == new V(1);")
    ));
}

#[test]
fn a_class_declaring_equals_isnt_hashable_by_its_fields() {
    rejects(
        "class V {\n    i64 a;\n    overload(operators.EQUALS) bool same(V o) { return a == o.a; }\n}\nvoid main() {\n    hashset<V> seen = [];\n}\n",
        "a hashset element must be hashable, and `V` isn't",
    );
}

#[test]
fn overload_and_operators_are_still_names() {
    ok(
        "i64 overload(i64 x) { return x; }\nvoid main() {\n    i64 operators = 1;\n    i64 y = overload(operators);\n}\n",
    );
}
