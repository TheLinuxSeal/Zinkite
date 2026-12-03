//! Programs compiled to C, built with the system C compiler, and run.

use std::process::Command;

use zink::diag::{Severity, render};
use zink::source::SourceFile;

struct Run {
    stdout: String,
    stderr: String,
    code: i32,
}

/// Compiles and runs a program, failing the test if it doesn't compile.
fn run(text: &str, args: &[&str]) -> Run {
    exec(&build(text), args)
}

/// Compiles a program to an executable, failing the test if it doesn't compile.
fn build(text: &str) -> std::path::PathBuf {
    let file = SourceFile::new("prog.zn", text);
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    let errors: Vec<String> = diags[0]
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| render(&file, d))
        .collect();
    let Some(c) = c else {
        panic!("didn't compile:\n{}", errors.concat())
    };
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let name = format!("prog-{:x}", {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    });
    let exe = dir.join(name);
    zink::driver::compile(&c, &exe, false).unwrap_or_else(|e| panic!("{}", e));
    exe
}

fn exec(exe: &std::path::Path, args: &[&str]) -> Run {
    let out = Command::new(exe)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("ran");
    Run {
        stdout: String::from_utf8_lossy(&out.stdout).into(),
        stderr: String::from_utf8_lossy(&out.stderr).into(),
        code: out.status.code().unwrap_or(-1),
    }
}

#[track_caller]
fn prints(text: &str, expected: &str) {
    let r = run(text, &[]);
    assert_eq!(r.stdout, expected, "stderr: {}", r.stderr);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
}

fn body(stmts: &str) -> String {
    format!("void main() {{\n{}\n}}\n", stmts)
}

#[test]
fn hello() {
    prints(
        "void main() { println(\"hello, world\"); }\n",
        "hello, world\n",
    );
}

#[test]
fn classes_and_methods() {
    prints(
        "class Point {\n  i64 x;\n  i64 y;\n  i64 dist2() { return x * x + y * y; }\n  mut void move(i64 dx) { x += dx; }\n}\nvoid main() {\n  Point p = new Point(3, 4);\n  p.move(1);\n  println(\"${p.x},${p.y} ${p.dist2()}\");\n}\n",
        "4,4 32\n",
    );
    prints(
        "class Rect {\n  f64 w; f64 h;\n  new(f64 w, f64 h) { this.w = w; this.h = h; }\n  new(f64 s) { this.new(s, s); }\n  f64 area() { return w * h; }\n}\nvoid main() { Rect r = new Rect(3.0); Rect q = new Rect(2.0, 5.0); println(\"${r.area()} ${q.area()}\"); }\n",
        "9.0 10.0\n",
    );
}

#[test]
fn numbers() {
    prints(
        &body(
            "u32 c = 3; i32 d = -1; println(\"${d < c} ${(u8%) 300} ${(u8|) -5} ${1 << 40} ${255.hex()} ${7.zeroPad(3)} ${2.5.fixed(3)} ${0.1 + 0.2} ${-7 / 2} ${-7 % 2}\");",
        ),
        "true 44 0 1099511627776 ff 007 2.500 0.30000000000000004 -3 -1\n",
    );
    prints(
        &body(
            "i64 m = i64.MIN; println(\"${m} ${u64.MAX} ${(i64) 3.7} ${(i64) -3.7} ${(f64) 1}\");",
        ),
        "-9223372036854775808 18446744073709551615 3 -3 1.0\n",
    );
    prints(
        &body(
            "u8 b = 250; println(\"${b + 10} ${b +| 10} ${b -| 255} ${max(3, 9)} ${min(-1, 2)}\");",
        ),
        "4 255 0 9 -1\n",
    );
}

/// The C generated for a program, failing the test if it doesn't compile.
fn c_of(text: &str) -> String {
    let file = SourceFile::new("prog.zn", text);
    zink::compile_c(std::slice::from_ref(&file))
        .1
        .expect("compiles")
}

/// How many loops a program's C runs without their index checks (DESIGN §14.2).
fn versioned(text: &str) -> usize {
    c_of(text)
        .matches("/* in range: the loop without its index checks */")
        .count()
}

/// A `for` loop whose indexes move with its counter is generated twice, and runs without
/// its index checks when a test before it shows every index in range (DESIGN §14.2):
/// counting up and down, by a step, with an `i32` counter over a fixed array, through
/// a local computed from the counter, and over views rebound between runs of the loop.
#[test]
fn loops_whose_indexes_are_in_range_run_without_checks() {
    let text = r##"i64 W = 5;

u32 distance(string s1, string s2) {
    string a = s1.len <= s2.len ? s1 : s2;
    string b = s1.len <= s2.len ? s2 : s1;
    i64 m = a.len;
    u32[..>] prevRow = [];
    u32[..>] currRow = [];
    for (i64 i = 0; i <= m; i++) {
        prevRow +> (u32) i;
        currRow +> 0;
    }
    u32[:]& prev = prevRow;
    u32[:]& curr = currRow;
    for (i64 j = 0; j < b.len; j++) {
        u8 c = b[j];
        curr[0] = (u32) (j + 1);
        for (i64 i = 0; i < m; i++) {
            u32 cost = a[i] == c ? 0 : 1;
            curr[i + 1] = min(min(prev[i + 1] + 1, curr[i] + 1), prev[i] + cost);
        }
        u32[:]& t = prev;
        prev .= curr;
        curr .= t;
    }
    return prev[m];
}

void main() {
    println("${distance("kitten", "sitting")} ${distance("", "abc")} ${distance("flaw", "lawn")}");
    i64[..>] a = [];
    for (i64 i = 0; i < 10; i++) { a +> i * i; }
    i64 down = 0;
    for (i64 i = a.len - 1; i >= 0; i--) { down = down * 3 + a[i]; }
    i64 stepped = 0;
    for (i64 j = 2; j < a.len; j += 3) { stepped += a[j]; }
    i32[.8] f = [];
    for (i32 i = 0; i < 7; i++) { f[i + 1] = f[i] + i; }
    u8[..>] img = [];
    for (i64 i = 0; i < W * W; i++) { img +> (u8) (i * i * 13 % 256); }
    i64 edges = 0;
    for (i64 y = 1; y < W - 1; y++) {
        for (i64 x = 1; x < W - 1; x++) {
            i64 k = y * W + x;
            edges += (i64) img[k - W] + img[k + W] - img[k - 1] - img[k + 1];
        }
    }
    println("${down} ${stepped} ${f} ${edges}");
}
"##;
    assert_eq!(versioned(text), 5);
    prints(text, "3 3 2\n2155287 93 [0, 0, 1, 3, 6, 10, 15, 21] -16\n");
}

/// A versioned loop whose test fails runs with its checks, so it fails where it always
/// did, after what came before (DESIGN §14.2). And a loop that could change its bound or
/// its array through a reference, a removal or a call isn't versioned at all.
#[test]
fn a_loop_that_goes_out_of_range_still_fails_where_it_did() {
    let text = r##"i64[..~] shrinking = [];

void shrink() { i64 e @s = shrinking.pop(); }

void main(string[.] args) {
    i64[..>] a = [];
    a +> 10 +> 20 +> 30;
    string mode = args[0];
    if (mode == "over") {
        for (i64 i = 0; i < 5; i++) { println("${a[i]}"); }
    }
    if (mode == "down") {
        for (i64 i = 2; i >= -1; i--) { println("${a[i]}"); }
    }
    if (mode == "caught") {
        for (i64 i = 0; i < 4; i++) {
            u8 st = @(a[i]);
            print("${st} ");
        }
        println("");
    }
    if (mode == "ref") {
        i64 n = 3;
        i64& r = n;
        i64 total = 0;
        for (i64 i = 0; i < n; i++) {
            if (i == 1) { r = 5; }
            total += a[i];
            println("${total}");
        }
    }
    if (mode == "pop") {
        i64[..~] b = [1, 2, 3, 4];
        i64 total = 0;
        for (i64 i = 0; i < 4; i++) {
            total += b[i];
            i64 e = b.pop();
            println("${total}");
        }
    }
    if (mode == "call") {
        shrinking +> 1 +> 2 +> 3 +> 4;
        i64 total = 0;
        for (i64 i = 0; i < 4; i++) {
            total += shrinking[i];
            shrink();
            println("${total}");
        }
    }
}
"##;
    // `over`, `down` and `caught`; the other three loops can't count on their bounds.
    assert_eq!(versioned(text), 3);
    let exe = build(text);
    for (mode, out, err) in [
        ("over", "10\n20\n30\n", "prog.zn:10: index 3 is out of range for length 3"),
        ("down", "30\n20\n10\n", "prog.zn:13: index -1 is out of range for length 3"),
        ("caught", "0 0 0 34 \n", ""),
        ("ref", "10\n30\n60\n", "prog.zn:28: index 3 is out of range for length 3"),
        ("pop", "1\n3\n", "prog.zn:36: index 2 is out of range for length 2"),
        ("call", "1\n3\n", "prog.zn:45: index 2 is out of range for length 2"),
    ] {
        let r = exec(&exe, &[mode]);
        assert_eq!(r.stdout, out, "{}: {}", mode, r.stderr);
        assert!(r.stderr.contains(err), "{}: {}", mode, r.stderr);
        assert_eq!(r.code, if err.is_empty() { 0 } else { 1 }, "{}: {}", mode, r.stderr);
    }
}

/// A function that calls itself at least twice, and starts with a base case, has its
/// calls to itself test that case first and compute its result in place (DESIGN
/// §14.2): a test and a return, locals before tests, a `return switch` whose cases
/// that call nothing are the base case, a `void` function, a method, and a generic
/// function in each instantiation. Only the first test is copied: `weight` has two. A
/// function that calls itself once, `sumTo`, is left alone. An index out of range in
/// the copied part fails where it always did.
#[test]
fn calls_to_itself_copy_a_functions_base_case() {
    let text = r##"enum Kind { NUM, ADD, NEG }

class Node {
    Kind kind;
    i32 a;
    i32 b;
}

Node[..>] pool = [];
i64 visits = 0;

i32 fib(i32 n) {
    if (n < 2) { return n; }
    return fib(n - 1) + fib(n - 2);
}

i64 eval(i32 i) {
    Node& n = pool[i];
    return switch (n.kind) {
        case NUM => n.a;
        case ADD => eval(n.a) + eval(n.b);
        case NEG => 0 - eval(n.a);
    };
}

i64 depth(i32 i) {
    Node& n = pool[i];
    if (n.kind == Kind.NUM) { return 1; }
    i32 l = n.a;
    if (n.kind == Kind.NEG) { return 1 + depth(l); }
    return 1 + max(depth(l), depth(n.b));
}

i64 weight(i32 i) {
    Node& n = pool[i];
    if (n.kind == Kind.NUM) { return 1; }
    if (n.b < 0) { return 0; }
    return weight(n.a) + weight(n.b);
}

void visit(i64 d) {
    if (d == 0) { return; }
    visits++;
    visit(d - 1);
    visit(d - 1);
}

class Stairs {
    i64 calls;
    mut i64 ways(i64 n) {
        if (n < 3) { return n == 0 ? 1 : n; }
        calls++;
        return ways(n - 1) + ways(n - 2) + ways(n - 3);
    }
}

i64 sumTo(i64 n) {
    if (n == 0) { return 0; }
    return n + sumTo(n - 1);
}

<T implements int> T fibT(T n) {
    if (n < 2) { return n; }
    return fibT(n - 1) + fibT(n - 2);
}

void main(string[.] args) {
    pool +> new Node(Kind.NUM, 5, 0);
    pool +> new Node(Kind.NUM, 7, 0);
    pool +> new Node(Kind.ADD, 0, 1);
    pool +> new Node(Kind.NEG, 2, 0);
    pool +> new Node(Kind.ADD, 3, 0);
    if (args.len > 0) {
        pool +> new Node(Kind.ADD, 0, 99);
        println("${eval(5)}");
    }
    visit(10);
    Stairs s = new Stairs(0);
    println("${fib(20)} ${eval(4)} ${depth(4)} ${weight(4)} ${visits} ${s.ways(10)} ${s.calls} ${sumTo(100)} ${fibT((i64) 30)} ${fibT((u8) 13)}");
}
"##;
    let c = c_of(text);
    let weight_copy: String = c
        .split("_weight_base(int32_t p_i_0) {")
        .nth(1)
        .and_then(|b| b.split("\n}\n").next())
        .expect("weight's copy")
        .to_string();
    assert_eq!(weight_copy.matches("if (").count(), 1, "{}", weight_copy);
    let copies: Vec<&str> = c
        .lines()
        .filter(|l| l.contains("_base(") && l.ends_with(" {"))
        .collect();
    // fib, eval, depth, weight, visit, ways, and fibT for i64 and u8.
    assert_eq!(copies.len(), 8, "{:#?}", copies);
    assert!(!c.contains("sumTo_base"));
    prints(text, "6765 -7 4 4 1023 274 96 5050 832040 233\n");
    let r = run(text, &["bad"]);
    assert_eq!(r.stdout, "");
    assert!(
        r.stderr.contains("prog.zn:18: index 99 is out of range for length 6"),
        "{}",
        r.stderr
    );
    assert_eq!(r.code, 1);
}

/// An array of self-relative links holds offsets, each from its own slot (REFERENCES
/// §7.2): appended to by `+>` and its chains, read by index and by `for`, an element
/// rebound or written through, nullable ones, `clear`, and a constructor given
/// references. A full array fails as any capped one does, and a 1-byte link whose
/// target is too far away stops the program.
#[test]
fn arrays_of_links_hold_offsets() {
    let text = r##"class N {
    i32 v;
    N&<i32>[..~3] kids;
    N&<i32>?[..~2] opt;
    N&<i8>[..~2] near;
}

N[..>] pool = [];

i64 sum(N& n) {
    i64 t = n.v;
    for (N& k : n.kids) { t += sum(k); }
    return t;
}

void main(string[.] args) {
    N& root = pool.push(new N(1, [], [], []));
    N& a = pool.push(new N(2, [], [], []));
    N& b = pool.push(new N(3, [], [], []));
    root.kids +> a +> b;
    a.kids +> b;
    root.opt +> null;
    root.opt +> a;
    println("${root.kids.len} ${sum(root)} ${root.kids[1].v} ${a.kids[0].v}");
    root.kids[0] .= b;
    root.kids[1].v = 30;
    println("${sum(root)} ${b.v}");
    i64 nulls = 0;
    for (N&? o : root.opt) {
        if (o == null) { nulls++; } else { print("${o.v} "); }
    }
    println("${nulls}");
    root.kids.clear();
    println("${root.kids.len}");
    N& c = pool.push(new N(4, [a, b], [], []));
    println("${sum(c)}");
    if (args.len > 0 && args[0] == "full") {
        root.kids +> a +> a +> a +> a;
    }
    if (args.len > 0 && args[0] == "far") {
        for (i64 i = 0; i < 10; i++) { pool +> new N(0, [], [], []); }
        N& z = pool[pool.len - 1];
        root.near +> z;
    }
}
"##;
    let c = c_of(text);
    assert!(c.contains("int32_t e[3];"), "the kids are 4-byte offsets");
    assert!(c.contains("int8_t e[2];"), "the near ones are 1-byte offsets");
    let out = "2 9 3 3\n61 30\n2 1\n0\n66\n";
    prints(text, out);
    let exe = build(text);
    for (mode, err) in [
        ("full", "prog.zn:38: `+>` failed with FULL, and nothing read its status"),
        ("far", "prog.zn:43: this link's target is too far away for its 1-byte offset"),
    ] {
        let r = exec(&exe, &[mode]);
        assert_eq!(r.stdout, out, "{}", mode);
        assert!(r.stderr.contains(err), "{}: {}", mode, r.stderr);
        assert_eq!(r.code, 1, "{}", mode);
    }
}

/// A `packed` class is laid out with no padding (DESIGN §6.1): an enum and two `i32`s
/// take 9 bytes, not 12. It has methods, implements interfaces, is referred to whole,
/// holds other `packed` values, slices and references, and its fields are read,
/// written and copied as any class's are.
#[test]
fn packed_classes_have_no_padding() {
    let text = r##"enum Kind { NUM, ADD, NEG }

interface Valued { i64 value(); }

packed Node implements Valued {
    Kind kind;
    i32 a;
    i32 b;
    i64 value() { return a + b; }
    mut void bump() { a += 1; }
}

public packed Tagged {
    u8 tag;
    Node node;
    string label;
    Tagged&? next;
}

class Plain { u8 tag; i32 v; }

Node[..>] nodes = [];
Tagged[..>] tags = [];

void bumpRef(i32& x) { x += 10; }

void main() {
    i32 packed = 3;
    for (i32 i = 0; i < 5; i++) { nodes +> new Node(Kind.ADD, i, i * packed); }
    nodes[1].a += 100;
    nodes[2].bump();
    Node& n = nodes[3];
    n.b = -1;
    i64 t = 0;
    for (Node& x : nodes) { t += x.value(); }
    Valued& v = nodes[4];
    Tagged& first = tags.push(new Tagged(1, nodes[0], "first", null));
    tags +> new Tagged(2, nodes[1], "second", first);
    Tagged&? nx = tags[1].next;
    Node& inner = tags[1].node;
    i32 copied = nodes[0].a;
    bumpRef(copied);
    Plain p = new Plain(1, 2);
    if (nx != null) {
        println("${t} ${v.value()} ${nx.label} ${tags[1].label.len} ${inner.a} ${copied} ${p.v}");
    }
}
"##;
    let c = c_of(text);
    let line = |name: &str| {
        c.lines()
            .find(|l| l.starts_with("struct ") && l.contains(&format!("_{} {{", name)))
            .unwrap_or_else(|| panic!("no struct for {}", name))
            .to_string()
    };
    assert!(line("Node").starts_with("struct __attribute__((packed)) "), "{}", line("Node"));
    assert!(line("Tagged").starts_with("struct __attribute__((packed)) "), "{}", line("Tagged"));
    assert!(!line("Plain").contains("packed"), "{}", line("Plain"));
    // A packed value's alignment is 1, so it goes after the pointer.
    assert!(line("Tagged").contains("f_next; zc"), "{}", line("Tagged"));
    prints(text, "131 16 first 6 101 10 2\n");
}

/// A value with links is built in its slot, but its constructor's arguments are
/// evaluated first, in order, as for any call: one that reads the array's length sees
/// it before the value is added, and one that pushes into the array takes the slot
/// before it. The slot used to be taken first, so `ls.len` read one more.
#[test]
fn a_value_with_links_is_built_after_its_arguments() {
    prints(
        r##"class L {
    i64 n;
    L&<i32>? next;
}
L[..>] ls = [];
void main() {
    L& a = ls.push(new L(ls.len, null));
    ls +> new L(ls.len, a);
    ls +> new L(ls.len, ls.push(new L(100, null)));
    L&? nx = ls[3].next;
    if (nx != null) { println("${ls[0].n} ${ls[1].n} ${ls[2].n} ${ls[3].n} ${nx.n}"); }
}
"##,
        "0 1 100 2 100\n",
    );
}

/// A `simd` function is compiled for AVX2 and AVX-512 too, and runs the version for the
/// widest vector unit the CPU has (DESIGN §12.8). Every version gives the baseline's
/// results: a multiply and an add round twice, where one FMA would round once, so
/// `0.1 * 10.0 - 1.0` is 0, not 5.55e-17. A failure inside one is reported as anywhere.
#[test]
fn simd_functions_give_the_baselines_results() {
    let text = r##"simd void axpy(f64 a, f64[:] x, f64[:]& y) {
    for (i64 i = 0; i < y.len; i++) { y[i] = a * x[i] + y[i]; }
}

simd i64 sumAt(i64[:] v, i64 at) { return v[at] + v[at + 1]; }

simd <T implements number> T total(T[:] v) {
    T t = 0;
    for (T x : v) { t += x; }
    return t;
}

class Acc {
    i64 n;
    simd mut void add(i64[:] v) {
        for (i64 i = 0; i < v.len; i++) { n += v[i] * v[i]; }
    }
}

void main(string[.] args) {
    f64[..>] x = [];
    f64[..>] y = [];
    for (i64 i = 0; i < 100; i++) {
        x +> 0.1;
        y +> -1.0;
    }
    axpy(10.0, x, y);
    f64 worst = 0.0;
    for (f64 v : y) { worst = max(worst, abs(v)); }
    i64[..>] v = [];
    for (i64 i = 1; i <= 10; i++) { v +> i; }
    Acc acc = new Acc(0);
    acc.add(v);
    println("${worst} ${total(v)} ${total(x)} ${acc.n} ${sumAt(v, 3)}");
    if (args.len > 0) { println("${sumAt(v, 9)}"); }
}
"##;
    let c = c_of(text);
    for name in ["axpy", "sumAt", "add"] {
        assert!(c.contains(&format!("_{}_simd2(", name)), "{} has no AVX-512 version", name);
    }
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(r.stdout, "0.0 55 9.99999999999998 385 9\n", "stderr: {}", r.stderr);
    let r = exec(&exe, &["out"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("prog.zn:5: index 10 is out of range for length 10"), "{}", r.stderr);
}

/// `+`, `-`, `*`, unary `-`, `++` and `--` wrap at every width; `+#`, `-#` and `*#`, and
/// their compound forms, fail with RANGE; division by zero fails with DOMAIN and
/// `MIN / -1` wraps (DESIGN §9.2). `sum()` and `abs` still stop on overflow.
#[test]
fn arithmetic_wraps_and_the_hash_forms_check() {
    let exe = build(
        r##"void main(string[.] args) {
    i64 big = i64.MAX;
    u8 b = 250;
    u32 z = 0;
    i32 m = i32.MIN;
    i64 minus = -1;
    i64 lo = i64.MIN;
    u128 top = u128.MAX;
    i64 inc = i64.MAX;
    inc++;
    u8 dec = 0;
    dec--;
    i64 acc = i64.MAX;
    acc += 2;
    println("${big + 1 == i64.MIN} ${b + 10} ${z - 1} ${-m} ${m * 2} ${lo / minus == lo} ${lo % minus} ${top + 1} ${inc == i64.MIN} ${dec} ${acc}");
    i64 a @e1 = big +# 1;
    u8 c @e2 = b +# 10;
    u32 d @e3 = z -# 1;
    i32 f @e4 = m *# 2;
    i64 g @e5 = 3 +# 4;
    i64 h = 10;
    u8 st = @(h +#= big);
    i64 q @e6 = 10 / (minus + 1);
    println("${a} ${e1} ${c} ${e2} ${d} ${e3} ${f} ${e4} ${g} ${e5} ${st} ${h} ${q} ${e6}");
    if (args.len > 0 && args[0] == "sum") {
        i64[..>] xs = [];
        xs +> i64.MAX +> 1;
        println("${xs.sum()}");
    }
    if (args.len > 0 && args[0] == "abs") { println("${abs(lo)}"); }
    if (args.len > 0 && args[0] == "add") { println("${big +# 1}"); }
}
"##,
    );
    let r = exec(&exe, &[]);
    assert_eq!(
        r.stdout,
        "true 4 4294967295 -2147483648 0 true 0 0 true 255 -9223372036854775807\n0 34 0 34 0 34 0 34 7 0 34 10 0 33\n",
        "stderr: {}",
        r.stderr
    );
    for (arg, line) in [("sum", "prog.zn:28: integer overflow"), ("abs", "prog.zn:30: integer overflow"), ("add", "prog.zn:31: integer overflow")] {
        let r = exec(&exe, &[arg]);
        assert_eq!(r.code, 1, "{}", arg);
        assert!(r.stderr.contains(line), "{}: {}", arg, r.stderr);
    }
}

#[test]
fn statuses() {
    let half = "i64 half(i64 n) { if (n % 2 != 0) { return #status.INVALID 0; } return n / 2; }\n";
    prints(
        &format!(
            "{}{}",
            half,
            body(
                "i64 h @err = half(7); println(\"${h} ${err} ${status.message(err)}\"); i64 k @_ = half(8); println(\"${k}\"); u8 s = @half(3); println(\"${s}\");"
            )
        ),
        "0 22 Invalid argument\n4\n22\n",
    );
    prints(
        &body(
            "i64 n @bad = i64.parse(\"12x\"); i64 m @ok = i64.parse(\"-42\"); u8 r = @u8.parse(\"300\"); println(\"${n} ${bad} ${m} ${ok} ${r}\");",
        ),
        "0 22 -42 0 34\n",
    );
}

#[test]
fn strings() {
    prints(
        "(string, string) split2(string s) { for (i64 i = 0; i < s.len; i++) { if (s[i] == ' ') { return (s[:i], s[i + 1:]); } } return (s, \"\"); }\nvoid main() {\n  (string a, string b) = split2(\"hello big world\");\n  println(\"[${a}] [${b}]\");\n  for (string w : \"one two  three\".words()) { print(\"<${w}>\"); }\n  println(\"\");\n  string s = \"  padded  \";\n  println(\"[${s.trim()}] ${s.trim().len} ${s.startsWith(\"  p\")} ${\"abc\" < \"abd\"} ${\"abc\".toUpper()}\");\n  (string k, string v) = \"key=value\".splitFirst(\"=\");\n  println(\"${k}:${v}\");\n}\n",
        "[hello] [big world]\n<one><two><three>\n[padded] 6 true true ABC\nkey:value\n",
    );
    prints(
        &body(
            "u8[..>] out = []; out.append(\"a\"); out +> 'b'; out.append(\"${1 + 2}\"); println(out); u8[.] msg = \"built ${out.len} in place\"; println(msg);",
        ),
        "ab3\nbuilt 3 in place\n",
    );
    prints(
        &body(
            "i64 n = 0; for (u32 c : \"héllo\".codePoints()) { n++; } i64 lines = 0; for (string l : \"a\\nb\\nc\\n\".lines()) { lines++; } println(\"${n} ${lines}\");",
        ),
        "5 3\n",
    );
}

#[test]
fn arrays_and_references() {
    prints(
        "class Node { i64 v; Node&? next; }\nvoid main() {\n  Node[..>] nodes = [];\n  Node& first = nodes.push(new Node(1, null));\n  Node& second = nodes.push(new Node(2, null));\n  first.next .= second;\n  i64 sum = 0;\n  Node&? cur = first;\n  while (cur != null) { sum += cur.v; cur .= cur.next; }\n  println(\"${sum}\");\n}\n",
        "3\n",
    );
    prints(
        &body(
            "u16[..~8] small = []; for (i64 i = 0; i < 10; i++) { if (@(small +> (u16) i)) { println(\"full at ${i}\"); break; } } println(\"${small.len} ${small}\");",
        ),
        "full at 8\n8 [0, 1, 2, 3, 4, 5, 6, 7]\n",
    );
    // A u8 array prints as text (DESIGN §4.13).
    prints(
        &body("u8[..~4] t = []; t +> 'o'; t +> 'k'; println(\"${t}\");"),
        "ok\n",
    );
    prints(
        &body(
            "i64[..~] st = []; st +> 1 +> 2 +> 3; while (i64 x : st ->) { print(\"${x} \"); } println(\"\"); i64[..>] xs = [3, 1, 2]; xs.sort(); xs.reverse(); for (i64& x : xs) { x *= 10; } println(\"${xs} ${xs[^1]} ${xs[%-1]} ${xs[1:]}\");",
        ),
        "3 2 1 \n[30, 20, 10] 10 10 [20, 10]\n",
    );
}

#[test]
fn statements() {
    prints(
        &body(
            "outer: for (i64 i = 0; i < 3; i++) { for (i64 j = 0; j < 3; j++) { if (j == 2) { continue outer; } if (i == 2) { break outer; } print(\"${i}${j} \"); } } println(\"\");",
        ),
        "00 01 10 11 \n",
    );
    prints(
        &body("{ defer println(\"d1\"); defer println(\"d2\"); println(\"in\"); }"),
        "in\nd2\nd1\n",
    );
    prints(
        "enum Color { RED, GREEN, BLUE }\nstring name(Color c) { return switch (c) { case RED => \"red\"; case GREEN => \"green\"; case BLUE => \"blue\"; }; }\nvoid main() { i64 n = 2; string s = switch (n) { case 0 => \"none\"; case 1, 2 => { yield \"few\"; } default => \"many\"; }; switch (\"b\") { case \"a\" => println(\"A\"); case \"b\" => println(\"B\"); default => {} } println(\"${name(Color.BLUE)} ${s}\"); }\n",
        "B\nblue few\n",
    );
    prints(
        "i64 total = 0;\nvoid add(i64 n) { total += n; }\nvoid main() { add(2); add(40); println(\"${total}\"); }\n",
        "42\n",
    );
    prints(
        "i64 fact(i64 n) { return n <= 1 ? 1 : n * fact(n - 1); }\nvoid main() { println(\"${fact(20)}\"); }\n",
        "2432902008176640000\n",
    );
}

/// A computed status runs once, failing or not, whatever the function returns: the trail
/// entry reads it from where it was put.
#[test]
fn a_computed_status_runs_once() {
    let r = run(
        r##"u8 n = 0;

u8 bump(u8 to) {
    n++;
    println("bump ${n}");
    return to;
}

void none(u8 to) {
    return #(bump(to));
}

i64 some(u8 to) {
    return #(bump(to)) 7;
}

void main() {
    @_ = none(3);
    @_ = none(0);
    i64 v @_ = some(5);
    v @_ = some(0);
    return #(bump(4));
}
"##,
        &[],
    );
    assert_eq!(r.stdout, "bump 1\nbump 2\nbump 3\nbump 4\nbump 5\n");
    assert_eq!((r.stderr.as_str(), r.code), ("", 4));
}

/// The status `main` returns is the exit status, with no message; `return ## f();` passes
/// on `f`'s, and falling off the end or `return;` gives 0 (DESIGN §8.6).
#[test]
fn main_gets_arguments_and_gives_the_exit_status() {
    let r = run(
        "void main(string[.] args) { for (string a : args) { println(a); } return #((u8) args.len); }\n",
        &["one", "two"],
    );
    assert_eq!(r.stdout, "one\ntwo\n");
    assert_eq!(r.stderr, "");
    assert_eq!(r.code, 2);
    let prog = "void check(string[.] args) {\n    if (args.len > 1) {\n        return #status.RANGE;\n    }\n}\nvoid main(string[.] args) {\n    if (args.len == 0) {\n        return;\n    }\n    return ## check(args);\n}\n";
    for (args, code) in [(&[][..], 0), (&["a"][..], 0), (&["a", "b"][..], 34)] {
        let r = run(prog, args);
        assert_eq!((r.stderr.as_str(), r.code), ("", code), "{:?}", args);
    }
}

#[test]
fn bugs_stop_the_program_with_their_location() {
    for (stmt, msg) in [
        ("i64 x = i64.MAX; x = x +# 1;", "prog.zn:3: integer overflow"),
        (
            "i64[..>] a = []; a +> 1; i64 y = a[5];",
            "prog.zn:3: index 5 is out of range for length 1",
        ),
        ("i64 z = 0; i64 q = 10 / z;", "prog.zn:3: division by zero"),
        (
            "i64 n = 300; u8 b = (u8) n;",
            "prog.zn:3: the value doesn't fit in u8",
        ),
        (
            "i64[..~] e = []; i64 v = e.pop();",
            "prog.zn:3: `pop` failed with EMPTY, and nothing read its status",
        ),
        (
            "i128 m = i128.MAX; m = m +# 1;",
            "prog.zn:3: integer overflow",
        ),
        (
            "u128 a = u128.MAX; u128 b = a *# 2;",
            "prog.zn:3: integer overflow",
        ),
        (
            "i128 big = i128.MAX; u64 t = (u64) big;",
            "prog.zn:3: the value doesn't fit in u64",
        ),
        (
            "string s = \"abcdef\"; u8[~4] g = s;",
            "prog.zn:3: the value doesn't fit in an array that holds 4",
        ),
        (
            "i64[..>] a = []; string s = \"abc\"; string t = s[2:9];",
            "prog.zn:3: slice 2:9 is out of range for length 3",
        ),
    ] {
        let r = run(
            &format!(
                "void main() {{\n    println(\"before\");\n    {}\n    println(\"after\");\n}}\n",
                stmt
            ),
            &[],
        );
        assert_eq!(r.stdout, "before\n", "{}", stmt);
        assert!(
            r.stderr.contains(msg),
            "{}: expected {:?} in {:?}",
            stmt,
            msg,
            r.stderr
        );
        assert_eq!(r.code, 1, "{}", stmt);
    }
}

#[test]
fn unsupported_features_are_reported_not_miscompiled() {
    let file = SourceFile::new(
        "prog.zn",
        "interface Op { i64 run(func(i64 => i64) f, i64 x); }\nclass P implements Op { new() {} i64 run(func(i64 => i64) f, i64 x) { return f(x); } }\nvoid main() { i64 k = 3; P p = new P(); Op& o = p; println(\"${o.run((i64 x) => x * k, 2)}\"); }\n",
    );
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    assert!(c.is_none());
    assert!(diags[0].iter().any(|d| {
        d.message.contains(
            "the C backend doesn't support a lambda that captures, passed to a method called through an interface or to a constructor yet",
        )
    }));
}

/// A lambda that captures, passed to a function of the program's own (DESIGN §9.3): a
/// copy of the function per lambda, inlining it, for locals, a `string`, an array, a
/// class value and a reference; called twice on its own result; a block body; a generic
/// function and a generic class's method; passed on to a built-in, to another function,
/// and to itself recursively; a new lambda around it; `filter` with it in a function
/// returning an array; a failing lambda whose status the copy reads; and `this` both
/// where the lambda is written and in the function it's passed to.
#[test]
fn lambdas_that_capture_get_a_copy_of_the_function() {
    prints(
        r#"class Box<T> {
    T v;
    new(T v) { this.v = v; }
    T mapped(func(T => T) f) { return f(v); }
}
class Pt { i64 x; i64 y; new(i64 x, i64 y) { this.x = x; this.y = y; } }

i64 twice(i64 x, func(i64 => i64) f) { return f(f(x)); }
<T> T apply(T x, func(T => T) f) { return f(x); }
i64 countIn(i64[:] xs, func(i64 => bool) keep) { return xs.count(keep); }
i64 countVia(i64[:] xs, func(i64 => bool) keep) { return countIn(xs, keep) + countIn(xs, (i64 x) => !keep(x)); }
i64 sumTo(i64 n, func(i64 => i64) f) { if (n == 0) { return 0; } return f(n) + sumTo(n - 1, f); }
i64[..>] keepAll(i64[:] xs, func(i64 => bool) p) { return xs.filter(p); }
i64 checked(i64 x, func(i64 => i64) f) {
    i64 v @st = f(x);
    if (st != 0) { return -1; }
    return v;
}

class Scaler {
    i64 k;
    new(i64 k) { this.k = k; }
    i64 scale(i64 x) { return x * k; }
    i64 run(Box<i64>& b, i64 add) { return b.mapped((i64 v) => scale(v) + add + k); }
}

void main() {
    i64 a = 3;
    string name = "zink";
    i64[..>] xs = [1, 2, 3, 4, 5, 6];
    Pt p = new Pt(10, 20);
    Pt& pr = p;
    println("${twice(1, (i64 x) => x + a)} ${apply("x", (string s) => name)} ${apply(5, (i64 x) => x * xs.len)}");
    println("${apply(1, (i64 x) => x + p.x + pr.y)} ${twice(2, (i64 x) => { if (x > a) { return x * 10; } return x + a; })}");
    println("count ${countIn(xs, (i64 x) => x > a)} via ${countVia(xs, (i64 x) => x > a)} sum ${sumTo(4, (i64 x) => x * a)}");
    println("keep ${keepAll(xs, (i64 x) => x % a == 0)}");
    println("checked ${checked(4, (i64 x) => { if (x > a) { return #status.INVALID 0; } return x; })} ${checked(2, (i64 x) => { if (x > a) { return #status.INVALID 0; } return x; })}");
    Box<i64> b = new Box<i64>(7);
    Box<string> bs = new Box<string>("q");
    println("box ${b.mapped((i64 v) => v + a)} ${bs.mapped((string s) => name)}");
    Scaler sc = new Scaler(2);
    println("scaler ${sc.run(b, a)}");
}
"#,
        "7 zink 30\n31 50\ncount 3 via 6 sum 30\nkeep [3, 6]\nchecked -1 2\nbox 10 zink\nscaler 19\n",
    );
    // A status the copy doesn't read stops the program at the call, as through a pointer.
    let r = run(
        "i64 call(i64 x, func(i64 => i64) f) { return f(x); }\nvoid main() {\n    i64 lim = 3;\n    println(\"${call(2, (i64 x) => { if (x > lim) { return #status.INVALID 0; } return x; })}\");\n    println(\"${call(5, (i64 x) => { if (x > lim) { return #status.INVALID 0; } return x; })}\");\n}\n",
        &[],
    );
    assert_eq!(r.stdout, "2\n");
    assert!(r.stderr.contains("prog.zn:1: `f` failed with INVALID"), "{}", r.stderr);
    // Recursion that wraps the lambda in a new one at every call would need copies
    // without end.
    let file = SourceFile::new(
        "prog.zn",
        "i64 nest(i64 n, func(i64 => i64) f) {\n    if (n == 0) { return f(0); }\n    return nest(n - 1, (i64 y) => f(y) + 1);\n}\nvoid main() { i64 k = 1; println(\"${nest(3, (i64 x) => x + k)}\"); }\n",
    );
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    assert!(c.is_none());
    assert!(diags[0].iter().any(|d| d.message.contains("recursion that wraps a lambda in a new one at every call")));
}

/// `filter`, `map` and `sortedIndexes` (STDLIB §7.1): built where the result goes, a new
/// variable's storage, an existing one's, a function's result or a temporary; on plain,
/// fixed and ring arrays; of classes, `string`s and floats; a lambda that captures, a
/// nested `filter`, and an empty result.
#[test]
fn filter_map_and_sorted_indexes() {
    prints(
        r#"class Dog { string name; i64 age; new(string name, i64 age) { this.name = name; this.age = age; } }

i64[..>] evens(i64[:] xs) { return xs.filter((i64 x) => x % 2 == 0); }

void main() {
    i64[..>] a = [5, 2, 8, 1, 9, 4];
    i64 minAge = 3;
    println("${a.filter((i64 x) => x % 2 == 0)} ${a.map((i64 x) => x * 10)}");
    i64[..>] big = a.filter((i64 x) => x > minAge);
    big +> 100;
    println("big ${big} evens ${evens(a)} len ${a.filter((i64 x) => x > 4).len}");
    big = big.filter((i64 x) => x != 100);
    println("big again ${big}");
    Dog[..>] dogs = [];
    dogs +> new Dog("rex", 5);
    dogs +> new Dog("ada", 2);
    dogs +> new Dog("bo", 7);
    var adults = dogs.filter((Dog d) => d.age >= minAge);
    string[..>] names = dogs.map((Dog d) => d.name);
    f64[..>] halves = a.map((i64 x) => (f64) x / 2.0);
    println("adults ${adults.len} ${adults[0].name} ${adults[1].name}; names ${names}; halves ${halves}");
    i64[..>] order = dogs.sortedIndexesBy((Dog d) => d.age);
    i64[..>] byName = dogs.sortedIndexes((Dog x, Dog y) => x.name < y.name);
    println("by age ${order} by name ${byName} sorted ${a.sortedIndexes()} a unchanged ${a}");
    i64[.4] fixed = [3, 1, 2, 0];
    i64[~.~] ring = [];
    ring +> 7; ring +> 3; ring.pushFront(9);
    println("fixed ${fixed.map((i64 x) => x + 1)} ${fixed.sortedIndexes()} ring ${ring.filter((i64 x) => x > 3)} ${ring.sortedIndexes()}");
    i64 total = 0;
    for (i64 x : a.map((i64 x) => x * x)) { total += x; }
    println("total ${total} nested ${a.filter((i64 x) => a.filter((i64 y) => y < x).len >= 2)}");
    i64[..>] none = a.filter((i64 x) => x > 1000);
    println("none ${none.len} ${none} text ${a.map((i64 x) => "<${x}>")}");
}
"#,
        "[2, 8, 4] [50, 20, 80, 10, 90, 40]
big [5, 8, 9, 4, 100] evens [2, 8, 4] len 3
big again [5, 8, 9, 4]
adults 2 rex bo; names [rex, ada, bo]; halves [2.5, 1.0, 4.0, 0.5, 4.5, 2.0]
by age [1, 0, 2] by name [1, 2, 0] sorted [3, 1, 5, 0, 2, 4] a unchanged [5, 2, 8, 1, 9, 4]
fixed [4, 2, 3, 1] [3, 1, 2, 0] ring [9, 7] [2, 1, 0]
total 191 nested [5, 8, 9, 4]
none 0 [] text [<5>, <2>, <8>, <1>, <9>, <4>]
",
    );
}

/// Each example either compiles to C that the C compiler accepts, or reports what the
/// backend doesn't support yet; never a crash or C that doesn't compile.
#[test]
fn examples_compile_or_say_what_is_missing() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "zn") {
            continue;
        }
        let file = SourceFile::new(
            path.display().to_string(),
            std::fs::read_to_string(&path).unwrap(),
        );
        let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
        match c {
            Some(c) => {
                let exe = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("example");
                zink::driver::compile(&c, &exe, false)
                    .unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
            }
            None => {
                for d in diags[0].iter().filter(|d| d.severity == Severity::Error) {
                    assert!(
                        d.message.contains("the C backend doesn't support"),
                        "{}: {}",
                        path.display(),
                        d.message
                    );
                }
            }
        }
    }
}

/// A number held in a reference is its value wherever a number is used: as an index,
/// in each index mode, as a slice's bounds, as a shift count and as a `switch`'s
/// scrutinee, which once used the pointer itself.
#[test]
fn a_reference_to_a_number_is_its_value() {
    prints(
        r#"void probe(i64& n, string s) {
    i64[..>] a = [10, 20, 30, 40];
    println("${a[n]} ${s[n]} ${a[^n]} ${a[%n]} ${a[|n]}");
    println("${s[n:]} ${s[:n]} ${s[n:^n]} ${a[n:]}");
    i64 x = 6;
    x = x << n;
    println("${1 << n} ${256 >> n} ${x}");
    string word = switch (n) { case 1 => "one"; default => "other"; };
    switch (n) {
        case 1 => println(word);
        default => println("not one");
    }
    while (n < s.len && s[n] != 'd') { n++; }
}

void main() {
    i64 n = 1;
    probe(n, "abcdef");
    println("${n}");
}
"#,
        "20 98 40 20 20\nbcdef a bcde [20, 30, 40]\n2 128 12\none\n3\n",
    );
}

/// An f32 prints as the shortest text that reads back as the same f32, not as the
/// double it widens to.
#[test]
fn f32s_print_their_shortest_text() {
    prints(
        &body(
            r#"f32 a = 0.1f32;
    f32[..>] xs = [0.1, 1.5, 3.4028235e38, 1e-45];
    println("${a} ${math.sin(1.0f32)} ${(f32) 1.0 / 3.0f32} ${xs} ${a.pad(5)}| ${(f64) a}");"#,
        ),
        "0.1 0.84147096 0.33333334 [0.1, 1.5, 3.4028235e38, 1e-45]   0.1| 0.10000000149011612\n",
    );
}

/// `split` (STDLIB §3.2): every part, empty ones included, as a view into the text, so
/// the parts can outlive the call along with the text.
#[test]
fn split_gives_views_into_the_text() {
    prints(
        r#"string[..>] fields(u8[..>]& buf) {
    buf.append("x;y;");
    return buf.split(";");
}

void main() {
    string[..>] parts = "a,,b".split(",");
    println("${parts.len}: [${parts[0]}] [${parts[1]}] [${parts[2]}]");
    string[..>] one = "".split(",");
    string[..>] whole = "abc".split("");
    println("${one.len} [${one[0]}] ${whole.len} [${whole[0]}]");
    u8[..>] buf = [];
    string[..>] f = fields(buf);
    println("${f.len} ${f[0]}${f[1]} [${f[2]}]");
}
"#,
        "3: [a] [] [b]\n1 [] 1 [abc]\n3 xy []\n",
    );
}

#[test]
fn floats_print_their_shortest_text() {
    prints(
        &body(
            "println(\"${10.0} ${0.1} ${1.5e300} ${1e-7} ${100.0 / 3.0} ${-2.5} ${1.0 / 0.0} ${123456789.0}\");",
        ),
        "10.0 0.1 1.5e300 1e-7 33.333333333333336 -2.5 Infinity 123456789.0\n",
    );
}

/// Cursor arrays, deques and windows (DESIGN §4.1–§4.9): the line editor of
/// examples/linebuf.zn, driven by fixed commands, and the other operations.
#[test]
fn cursor_arrays_and_deques() {
    prints(
        r#"root LineBuffer {
    u32[.~.] text;

    mut void type(string s) { for (u32 c : s.codePoints()) { text +^ c; } }
    mut i64 back(i64 n) { for (i64 i = 0; i < n; i++) { if (@(text -^)) { return i; } } return n; }
    mut i64 del(i64 n) { for (i64 i = 0; i < n; i++) { if (@(text ^-)) { return i; } } return n; }
    mut void left(i64 n) { text.move(-n); }
    mut void right(i64 n) { text.move(n); }
    mut void home() { text.seekStart(); }
    mut void end() { text.seekFromEnd(0); }
    void show() {
        u8[..>] out = [];
        for (i64 i = 0; i <= text.len; i++) {
            if (i == text.cursor) { out +> '|'; }
            if (i < text.len) { @_ = out.append("${text[i].utf8()}"); }
        }
        println(out);
    }
}

void main() {
    LineBuffer buf = new LineBuffer();
    buf.type("hello world");
    buf.show();
    buf.left(5);
    buf.type("big ");
    buf.show();
    i64 gone = buf.back(2);
    buf.show();
    buf.home();
    buf.type(">> ");
    buf.end();
    buf.type("!");
    buf.show();
    buf.left(3);
    i64 deleted = buf.del(10);
    buf.show();
    println("back ${gone}, deleted ${deleted}");
    buf.type("héllo ✓");
    buf.show();

    // A cursor array of i64: seek, insertAt, removeAt, indexing, for-each.
    i64[~] xs = [];
    for (i64 i = 0; i < 5; i++) { xs +> i * 10; }
    @_ = xs.seek(2);
    xs +^ 15;
    xs +< -10;
    i64& first = xs[0];
    @_ = xs.insertAt(3, 99);
    println("first ${first}, after inserts and seeks");
    i64 removed @_ = xs.removeAt(1);
    println("${xs} len ${xs.len} cursor ${xs.cursor} removed ${removed}");
    i64 last @_ = xs.pop();
    i64 front @_ = xs.popFront();
    println("${xs} last ${last} front ${front}");
    xs.reverse();
    println("reversed ${xs}");
    xs.sort();
    println("sorted ${xs}, cursor still ${xs.cursor}");
    i64 total = 0;
    for (i64& x : xs) { x += 1; total += x; }
    println("${xs} total ${total} has 100: ${xs.contains(100)}");
    u8 bad = @xs.seek(100);
    println("seek 100: ${bad}");

    // Deques: both ends, and a window that only narrows.
    i64[~.~] q = [];
    q +> 1 +> 2;
    q +< 0;
    q.pushFront(-1);
    i64 a @_ = q.popFront();
    i64 b @_ = q.pop();
    println("deque ${q} took ${a} and ${b}, as a slice ${q[1:]}");
    for (i64 i = 0; i < 100000; i++) { q +> i; @_ = q.popFront(); }
    println("after a long queue: ${q.len}");
    i64[<.<] w = [1, 2, 3, 4, 5];
    @_ = w -<;
    @_ = w ->;
    println("window ${w}");

    // Holes are reused: removing and inserting doesn't grow the data array.
    i64[.~.] h = [];
    for (i64 r = 0; r < 1000; r++) { h +^ r; @_ = h -^; }
    println("holes reused, len ${h.len}");
}
"#,
        r#"hello world|
hello big |world
hello bi|world
>> hello biworld!|
>> hello biwor|
back 2, deleted 3
>> hello biworhéllo ✓|
first -10, after inserts and seeks
[-10, 10, 99, 15, 20, 30, 40] len 7 cursor 1 removed 0
[10, 99, 15, 20, 30] last 40 front -10
reversed [30, 20, 15, 99, 10]
sorted [10, 15, 20, 30, 99], cursor still 0
[11, 16, 21, 31, 100] total 179 has 100: true
seek 100: 196
deque [0, 1] took -1 and 2, as a slice [1]
after a long queue: 2
window [2, 3, 4]
holes reused, len 0
"#,
    );
}

/// examples/linebuf.zn, unchanged, fed commands on stdin.
#[test]
fn linebuf_example_runs() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/linebuf.zn");
    let file = SourceFile::new(path, std::fs::read_to_string(path).unwrap());
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    let Some(c) = c else {
        panic!(
            "didn't compile: {:?}",
            diags[0]
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        )
    };
    let exe = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("linebuf");
    zink::driver::compile(&c, &exe, false).unwrap();
    use std::io::Write;
    let mut child = Command::new(&exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all("type hello world\nshow\nleft 5\ntype big \nshow\nback 2\nhome\nshow\nend\ndel 1\nfrobnicate\ntype  ✓\nshow\n".as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "hello world|\nhello big |world\n|hello biworld\nhello biworld ✓|\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "unknown command: frobnicate\n"
    );
    assert!(out.status.success());
}

/// The same operations on cursor arrays with a chunked index (`$`, DESIGN §4.1).
#[test]
fn chunked_cursor_arrays() {
    prints(
        r#"root LineBuffer {
    u32[.~.$] text;

    mut void type(string s) { for (u32 c : s.codePoints()) { text +^ c; } }
    mut i64 back(i64 n) { for (i64 i = 0; i < n; i++) { if (@(text -^)) { return i; } } return n; }
    mut i64 del(i64 n) { for (i64 i = 0; i < n; i++) { if (@(text ^-)) { return i; } } return n; }
    mut void left(i64 n) { text.move(-n); }
    mut void right(i64 n) { text.move(n); }
    mut void home() { text.seekStart(); }
    mut void end() { text.seekFromEnd(0); }
    void show() {
        u8[..>] out = [];
        for (i64 i = 0; i <= text.len; i++) {
            if (i == text.cursor) { out +> '|'; }
            if (i < text.len) { @_ = out.append("${text[i].utf8()}"); }
        }
        println(out);
    }
}

void main() {
    LineBuffer buf = new LineBuffer();
    buf.type("hello world");
    buf.show();
    buf.left(5);
    buf.type("big ");
    buf.show();
    i64 gone = buf.back(2);
    buf.show();
    buf.home();
    buf.type(">> ");
    buf.end();
    buf.type("!");
    buf.show();
    buf.left(3);
    i64 deleted = buf.del(10);
    buf.show();
    println("back ${gone}, deleted ${deleted}");
    buf.type("héllo ✓");
    buf.show();

    // A cursor array of i64: seek, insertAt, removeAt, indexing, for-each.
    i64[~$] xs = [];
    for (i64 i = 0; i < 5; i++) { xs +> i * 10; }
    @_ = xs.seek(2);
    xs +^ 15;
    xs +< -10;
    i64& first = xs[0];
    @_ = xs.insertAt(3, 99);
    println("first ${first}, after inserts and seeks");
    i64 removed @_ = xs.removeAt(1);
    println("${xs} len ${xs.len} cursor ${xs.cursor} removed ${removed}");
    i64 last @_ = xs.pop();
    i64 front @_ = xs.popFront();
    println("${xs} last ${last} front ${front}");
    xs.reverse();
    println("reversed ${xs}");
    xs.sort();
    println("sorted ${xs}, cursor still ${xs.cursor}");
    i64 total = 0;
    for (i64& x : xs) { x += 1; total += x; }
    println("${xs} total ${total} has 100: ${xs.contains(100)}");
    u8 bad = @xs.seek(100);
    println("seek 100: ${bad}");

    // Deques: both ends, and a window that only narrows.
    i64[~.~] q = [];
    q +> 1 +> 2;
    q +< 0;
    q.pushFront(-1);
    i64 a @_ = q.popFront();
    i64 b @_ = q.pop();
    println("deque ${q} took ${a} and ${b}, as a slice ${q[1:]}");
    for (i64 i = 0; i < 100000; i++) { q +> i; @_ = q.popFront(); }
    println("after a long queue: ${q.len}");
    i64[<.<] w = [1, 2, 3, 4, 5];
    @_ = w -<;
    @_ = w ->;
    println("window ${w}");

    // Holes are reused: removing and inserting doesn't grow the data array.
    i64[.~.$] h = [];
    for (i64 r = 0; r < 1000; r++) { h +^ r; @_ = h -^; }
    println("holes reused, len ${h.len}");
}
"#,
        r#"hello world|
hello big |world
hello bi|world
>> hello biworld!|
>> hello biwor|
back 2, deleted 3
>> hello biworhéllo ✓|
first -10, after inserts and seeks
[-10, 10, 99, 15, 20, 30, 40] len 7 cursor 1 removed 0
[10, 99, 15, 20, 30] last 40 front -10
reversed [30, 20, 15, 99, 10]
sorted [10, 15, 20, 30, 99], cursor still 0
[11, 16, 21, 31, 100] total 179 has 100: true
seek 100: 196
deque [0, 1] took -1 and 2, as a slice [1]
after a long queue: 2
window [2, 3, 4]
holes reused, len 0
"#,
    );
}

/// Random edits at random positions against a plain array: enough for the chunk size
/// to double twice.
#[test]
fn chunked_index_against_a_model() {
    prints(
        r#"u64 seed = 12345;

i64 below(i64 n) {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return (i64) ((seed >> 33) % (u64) n);
}

void main() {
    i64[.~.$] chunked = [];
    i64[..~] model = [];
    i64 next = 0;
    i64 checks = 0;
    for (i64 step = 0; step < 16000; step++) {
        if (below(4) < 3 || model.len == 0) {
            i64 i = below(model.len + 1);
            @_ = chunked.insertAt(i, next);
            model +> 0;
            for (i64 k = model.len - 1; k > i; k--) { model[k] = model[k - 1]; }
            model[i] = next;
            next++;
        } else {
            i64 i = below(model.len);
            i64 got @_ = chunked.removeAt(i);
            if (got != model[i]) { println("wrong element at step ${step}"); return #1; }
            for (i64 k = i; k + 1 < model.len; k++) { model[k] = model[k + 1]; }
            @_ = model ->;
        }
        if (step % 1000 == 0) {
            if (chunked.len != model.len) { println("length ${chunked.len} against ${model.len}"); return #1; }
            for (i64 k = 0; k < model.len; k++) {
                if (chunked[k] != model[k]) { println("mismatch at ${k}, step ${step}"); return #1; }
            }
            checks++;
        }
    }
    i64 sum = 0;
    for (i64 x : chunked) { sum += x; }
    i64 msum = 0;
    for (i64 x : model) { msum += x; }
    println("ok: ${chunked.len} elements after ${next} inserts, ${checks} checks, sums agree: ${sum == msum}");
}
"#,
        "ok: 8008 elements after 12004 inserts, 16 checks, sums agree: true
",
    );
}

/// Capped arrays with a start slot are inline ring buffers, and with a cursor inline gap
/// buffers (DESIGN §4.3): wrapping, FULL, sorting and truncating around the cursor, and
/// both as fields held inside an object.
#[test]
fn capped_ring_and_gap_buffers() {
    prints(
        r#"class Recent {
    i64[~.~4] last = [];
    u8[~8] word = [];


    mut void see(i64 x) {
        if (this.last.len == 4) {
            @_ = this.last -<;
        }
        @_ = this.last +> x;
    }
}

void main() {
    // A ring buffer: pushes and pops at both ends wrap around inside its 4 slots.
    i64[~.~4] q = [];
    @_ = q +> 1;
    @_ = q +> 2;
    @_ = q +< 0;
    i64 a @_ = q -<;
    @_ = q +> 3;
    @_ = q +> 4;
    i64& r @st = q.push(5);
    println("ring ${q} len ${q.len} took ${a}, full: ${st == status.FULL}, last ${r}");
    i64 b @_ = q -<;
    @_ = q +> 6;
    @_ = q +< -1;
    println("ring ${q}, q[0] ${q[0]} q[3] ${q[3]} took ${b}");
    q.sort();
    println("sorted ${q}, then [0]=${q[0]}");
    q.reverse();
    q.swap(0, 3);
    println("reversed and swapped ${q}, sum ${q.sum()} has 6: ${q.contains(6)} index of 3: ${q.indexOf(3)}");
    for (i64 x : q) { print("${x * 10} "); }
    println("");
    q.truncate(2);
    i64 e1 @_ = q ->;
    i64 e2 @_ = q ->;
    i64 e3 @s3 = q ->;
    println("drained ${e1} ${e2}, then ${e3} ${s3 == status.EMPTY}, len ${q.len}");

    // A gap buffer: inserts at the cursor move the elements after it to the far end.
    u8[~8] g = [];
    @_ = g +^ 'a';
    @_ = g +^ 'c';
    g.move(-1);
    @_ = g +^ 'b';
    @_ = g +> 'z';
    @_ = g +< '<';
    println("gap ${g} len ${g.len} cursor ${g.cursor}");
    @_ = g.seek(1);
    u8 d @_ = g -^;
    u8 f @_ = g ^-;
    println("removed '${d}' and '${f}': ${g} cursor ${g.cursor}");
    @_ = g.insertAt(2, 'Q');
    u8 w @_ = g.removeAt(0);
    println("insertAt and removeAt: ${g}, removed '${w}', cursor ${g.cursor}");
    for (i64 i = 0; i < 5; i++) { @_ = g +^ 'x'; }
    u8& last @full = g.insert('y');
    println("${g} full: ${full == status.FULL}, len ${g.len}, ref to '${last}'");
    g.move(-3);
    g.sort();
    println("sorted ${g}, cursor ${g.cursor}");
    g.truncate(3);
    println("truncated ${g} len ${g.len} cursor ${g.cursor}");
    g[1] = 'M';
    g.seekStart();
    @_ = g +^ '_';
    println("${g} g[0] '${g[0]}' g[g.len - 1] '${g[g.len - 1]}'");
    @_ = g.seekFromEnd(0);
    g.clear();
    println("cleared: len ${g.len} cursor ${g.cursor}");

    // Inline in a class: the object holds both buffers directly.
    Recent rc = new Recent();
    for (i64 i = 1; i <= 7; i++) { rc.see(i * i); }
    @_ = rc.word +> 'h';
    @_ = rc.word +> 'i';
    println("recent ${rc.last} word ${rc.word}");
}
"#,
        r#"ring [1, 2, 3, 4] len 4 took 0, full: true, last 4
ring [2, 3, 4, 6], q[0] 2 q[3] 6 took 1
sorted [2, 3, 4, 6], then [0]=2
reversed and swapped [2, 4, 3, 6], sum 15 has 6: true index of 3: 2
20 40 30 60 
drained 4 2, then 0 true, len 0
gap <abcz len 5 cursor 3
removed '60' and '97': bcz cursor 0
insertAt and removeAt: cQz, removed '98', cursor 0
xxxxxcQz full: true, len 8, ref to '122'
sorted Qcxxxxxz, cursor 2
truncated Qcx len 3 cursor 2
_QMx g[0] '95' g[g.len - 1] '120'
cleared: len 0 cursor 0
recent [16, 25, 36, 49] word hi
"#,
    );
}

/// Literals and text fill capped arrays; copies are values; references reach callees.
#[test]
fn capped_literals_copies_and_parameters() {
    prints(
        r#"void rotate(i64[~.~4]& r) {
    i64 x @_ = r -<;
    @_ = r +> x;
}

i64 total(i64[~8]& g) {
    i64 t = 0;
    for (i64 x : g) { t += x; }
    return t;
}

void main() {
    i64[..~4] plain = [7, 8];
    i64[~.~4] r = [1, 2, 3];
    u8[~8] g = "abc";
    println("${plain} ${r} ${g} cursor ${g.cursor}");
    rotate(r);
    rotate(r);
    i64[~.~4] copy = r;
    @_ = copy +> 9;
    println("rotated ${r}, a copy ${copy}");
    i64[~8] h = [5, 6, 7];
    @_ = h.seek(1);
    @_ = h +^ 100;
    for (i64& x : h) { x *= 2; }
    println("${h} total ${total(h)} min ${h.min()} max ${h.max()} getOr ${h.getOr(9, -1)}");
    h.sortDescending();
    println("${h} cursor ${h.cursor}");
    h.fill(3);
    println("${h}");
}
"#,
        r#"[7, 8] [1, 2, 3] abc cursor 0
rotated [3, 1, 2], a copy [3, 1, 2, 9]
[10, 200, 12, 14] total 236 min 10 max 200 getOr -1
[200, 14, 12, 10] cursor 2
[3, 3, 3, 3]
"#,
    );
}

/// Random inserts, removals, seeks and moves on a gap buffer and a ring buffer, checked
/// against plain arrays and a cursor position kept by hand.
#[test]
fn capped_buffers_against_a_model() {
    prints(
        r#"u64 seed = 99;

i64 below(i64 n) {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return (i64) ((seed >> 33) % (u64) n);
}

void put(i64[..~]& m, i64 i, i64 x) {
    @_ = m +> 0;
    for (i64 k = m.len - 1; k > i; k--) { m[k] = m[k - 1]; }
    m[i] = x;
}

i64 cut(i64[..~]& m, i64 i) {
    i64 x = m[i];
    for (i64 k = i; k + 1 < m.len; k++) { m[k] = m[k + 1]; }
    @_ = m ->;
    return x;
}

void main() {
    i64[~16] g = [];
    i64[~.~16] r = [];
    i64[..~] gm = [];
    i64[..~] rm = [];
    i64 cur = 0;
    i64 next = 0;
    i64 bad = 0;
    i64 fulls = 0;
    i64 empties = 0;
    for (i64 step = 0; step < 20000; step++) {
        i64 op = below(11);
        i64 x = next;
        next++;
        u8 st = 0;
        if (op == 0) {
            @st = g +^ x;
            if (st == 0) { put(gm, cur, x); cur++; }
        } else if (op == 1) {
            @st = g +> x;
            if (st == 0) { put(gm, gm.len, x); }
        } else if (op == 2) {
            @st = g +< x;
            if (st == 0) { put(gm, 0, x); cur++; }
        } else if (op == 3) {
            i64 i = below(gm.len + 1);
            @st = g.insertAt(i, x);
            cur = i;
            if (st == 0) { put(gm, i, x); cur++; }
        } else if (op == 4) {
            i64 v @s = g -^;
            st = s;
            if (s == 0) { if (v != cut(gm, cur - 1)) { bad++; } cur--; }
        } else if (op == 5) {
            i64 v @s = g ^-;
            st = s;
            if (s == 0 && v != cut(gm, cur)) { bad++; }
        } else if (op == 6) {
            i64 v @s = g ->;
            st = s;
            if (s == 0) { if (cur == gm.len) { cur--; } if (v != cut(gm, gm.len - 1)) { bad++; } }
        } else if (op == 7) {
            i64 v @s = g -<;
            st = s;
            if (s == 0) { if (cur > 0) { cur--; } if (v != cut(gm, 0)) { bad++; } }
        } else if (op == 8 && gm.len > 0) {
            i64 i = below(gm.len);
            i64 v @s = g.removeAt(i);
            cur = i;
            if (v != cut(gm, i)) { bad++; }
        } else if (op == 9) {
            i64 i = below(gm.len + 1);
            @_ = g.seek(i);
            cur = i;
        } else {
            i64 d = below(9) - 4;
            g.move(d);
            cur = clamp(cur + d, 0, gm.len);
        }
        if (st == status.FULL) { fulls++; }
        if (st == status.EMPTY) { empties++; }
        if (g.len != gm.len || g.cursor != cur) { bad++; }
        for (i64 k = 0; k < gm.len; k++) { if (g[k] != gm[k]) { bad++; } }

        i64 rop = below(5);
        if (rop == 0) {
            @st = r +> x;
            if (st == 0) { put(rm, rm.len, x); }
        } else if (rop == 1) {
            @st = r +< x;
            if (st == 0) { put(rm, 0, x); }
        } else if (rop == 2) {
            i64 v @s = r ->;
            if (s == 0 && v != cut(rm, rm.len - 1)) { bad++; }
        } else if (rop == 3) {
            i64 v @s = r -<;
            if (s == 0 && v != cut(rm, 0)) { bad++; }
        } else if (rm.len > 0) {
            i64 i = below(rm.len);
            r[i] = x;
            rm[i] = x;
        }
        if (r.len != rm.len) { bad++; }
        i64 k = 0;
        for (i64 v : r) { if (v != rm[k]) { bad++; } k++; }
    }
    println("mismatches ${bad}, FULL ${fulls > 0}, EMPTY ${empties > 0}, lengths ${g.len} ${r.len}");
}
"#,
        "mismatches 0, FULL true, EMPTY true, lengths 9 5\n",
    );
}

/// Slices of capped ring and gap buffers (DESIGN §4.10): the first slice of a split buffer
/// joins all of it, so slices held at once agree; the order and the cursor don't change;
/// writable views, text methods and temporaries work.
#[test]
fn slices_of_ring_and_gap_buffers() {
    prints(
        r#"i64 total(i64[:] s) {
    i64 t = 0;
    for (i64 x : s) { t += x; }
    return t;
}

void upcase(u8[:]& s) {
    for (u8& b : s) { b = b.toUpper(); }
}

u8[~.~8] letters() {
    u8[~.~8] r = "wxyz";
    @_ = r -<;
    @_ = r +> 'a';
    return r;
}

void main() {
    // A ring that wraps: 3 and 4 sit at the end of the buffer, 5 and 6 at the start.
    i64[~.~4] q = [1, 2, 3, 4];
    @_ = q -<;
    @_ = q -<;
    @_ = q +> 5;
    @_ = q +> 6;
    i64[:] head = q[0:2];
    i64[:] tail = q[2:];
    println("head ${head} tail ${tail}, total ${total(q)}");
    i64[:] mid = q[1:^1];
    println("across the wrap ${mid}, ring still ${q}, first ${q[0]}");
    @_ = q -<;
    @_ = q +> 7;
    println("${q} as a slice ${q[:]} sum ${total(q[1:])}");

    // A gap buffer: slices that the gap splits move it, never the cursor.
    u8[~16] g = "hello world";
    @_ = g.seek(5);
    @_ = g +^ ',';
    println("${g} cursor ${g.cursor}, before ${g[0:3]} after ${g[7:]}");
    string all = g;
    println("whole '${all}' cursor ${g.cursor}, split '${g[3:9]}' cursor ${g.cursor}");
    @_ = g +^ '!';
    @_ = g -^;
    @_ = g +^ '?';
    println("edits at the cursor still go there: ${g} cursor ${g.cursor}");
    upcase(g[0:5]);
    println("through a writable view ${g}");
    @_ = g.seek(2);
    println("text methods: starts ${g.startsWith("HE")} find ${g.find("wor")} trim '${g.trim()}' equal ${g == "HELLO,? world"}");
    upcase(g);
    println("${g} cursor ${g.cursor}");

    // Slices held while others are taken: the first one joined the buffer.
    u8[~8] h = "abcdef";
    @_ = h.seek(3);
    @_ = h +^ 'X';
    string p1 = h[0:2];
    string p2 = h[5:];
    string p3 = h[2:6];
    println("${p1} ${p2} ${p3} ${h} cursor ${h.cursor}");

    // A temporary lasts to the end of its statement.
    println("from a call: ${letters()} sliced ${letters()[1:]} len ${letters().len}");
    u8[~.~8] l = letters();
    string ls = l;
    println("${ls} ${ls.len}");
}
"#,
        r#"head [3, 4] tail [5, 6], total 18
across the wrap [4, 5], ring still [3, 4, 5, 6], first 3
[4, 5, 6, 7] as a slice [4, 5, 6, 7] sum 18
hello, world cursor 6, before hel after world
whole 'hello, world' cursor 6, split 'lo, wo' cursor 6
edits at the cursor still go there: hello,? world cursor 7
through a writable view HELLO,? world
text methods: starts true find 8 trim 'HELLO,? world' equal true
HELLO,? WORLD cursor 2
ab ef cXde abcXdef cursor 4
from a call: xyza sliced yza len 4
xyza 4
"#,
    );
}

/// A reference follows its element: after a front insert it is the next index along and
/// still reads the same value (REFERENCES §5.4). A capped array that changes only at the
/// start sits at the top of its buffer, so it never wraps and nothing in it moves.
#[test]
fn references_follow_their_element() {
    prints(
        r#"i64 total(i32[:] s) {
    i64 t = 0;
    for (i32 v : s) { t += v; }
    return t;
}

void main() {
    // On a data stack: x is the element, which a front insert leaves in place.
    i32[>..] myarr = [1, 2, 3];
    i32& x = myarr[0];
    myarr +< 0;
    println("x ${x}, myarr[1] ${myarr[1]}, myarr[0] ${myarr[0]}, ${myarr}");

    // Capped, changing only at the start: it sits at the top of its buffer, so front
    // inserts never wrap it and a slice never has to move anything.
    i32[>..4] f = [2, 3];
    i32& y = f[0];
    i32[:] before = f;
    @_ = f +< 1;
    @_ = f +< 0;
    i32& last @full = f.pushFront(-1);
    println("y ${y}, f[2] ${f[2]}, ${f} full ${full == status.FULL}, last ${last}, all ${f[:]} total ${total(f)}");
    println("a slice from before the inserts still shows ${before}");

    i32[~..4] w = [5, 6];
    @_ = w +< 4;
    i32 gone @_ = w -<;
    i32& z2 = w[^1];
    println("z ${z2}, front was ${gone}, ${w}");
}
"#,
        r#"x 1, myarr[1] 1, myarr[0] 0, [0, 1, 2, 3]
y 2, f[2] 2, [0, 1, 2, 3] full true, last 3, all [0, 1, 2, 3] total 6
a slice from before the inserts still shows [2, 3]
z 6, front was 4, [5, 6]
"#,
    );
}

/// `i128` and `u128` (DESIGN §9.1): literals of every size, limits, the full product of
/// two `u64`s, mixed-sign comparisons, casts in every mode, `from`, text and parsing,
/// shifts, wrapping and saturating operators, arrays, fields and `switch`.
#[test]
fn wide_integers() {
    prints(
        r#"class Account {
    i128 cents;
    new(i128 c) { this.cents = c; }
}

u128 mulWide(u64 a, u64 b) {
    return (u128) a * b;
}

void main() {
    // Limits and literals of every size.
    println("${i128.MIN} ${i128.MAX}");
    println("${u128.MAX}");
    i128 neg = -170141183460469231731687303715884105728;
    u128 mask = 0xffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff;
    i128 big = 18446744073709551616;
    u128 small = 42u128;
    println("${neg == i128.MIN} ${mask == u128.MAX} ${big} ${small}");

    // The full product of two u64s.
    u128 p = mulWide(u64.MAX, u64.MAX);
    println("${p} hi ${(u64) (p >> 64)} lo ${(u64%) p}");

    // Arithmetic, widening and mixed-sign comparison.
    i64 x = -5;
    u64 y = 7;
    i128 s = x + (i128) y;
    i128 q = big / 3;
    i128 r = big % 3;
    println("${s} ${q} ${r} ${-big} ${abs(neg + 1)} ${min(big, s)} ${max(big, s)}");
    u128 u = 5;
    println("${neg < u} ${x < u} ${mask > big} ${(i128) 10 == u}");

    // Casts in every mode.
    println("${(u64%) mask} ${(u64|) mask} ${(i8|) neg} ${(u128|) neg} ${(i128) 1.5e30} ${(f64) mask}");
    u64 got @bad = u64.from(big);
    println("checked: ${(i64) (big - 18446744073709551616)} from: ${got} ${bad}");

    // Text.
    println("${big.pad(25)}|${s.zeroPad(6)}|${mask.hex()}|${((u128) 5).bin()}|${((u128) 64).oct()}");
    u8[..~32] h = mask.hex();
    println("${h.len} ${((u128) 255).popCount()} ${mask.popCount()}");
    i128 parsed @e1 = i128.parse("-170141183460469231731687303715884105728");
    u128 parsed2 @e2 = u128.parse("340282366920938463463374607431768211455");
    u128 over @e3 = u128.parse("340282366920938463463374607431768211456");
    i128 hexed @e4 = i128.parse("-ff", 16);
    println("${parsed == i128.MIN} ${e1} ${parsed2 == u128.MAX} ${e2} ${over} ${e3} ${hexed} ${e4}");

    // Shifts, wrapping and saturating operators.
    u128 one = 1;
    println("${one << 127} ${(one << 127) >> 120} ${i128.MAX + 1 == i128.MIN} ${u128.MAX +| 1 == u128.MAX} ${neg >> 126}");

    // Arrays, fields and switch.
    i128[..~] xs = [big, -big, 3, neg + 1];
    xs.sort();
    println("${xs} sum ${xs[1] + xs[2] + xs[3]}");
    Account acct = new Account(big * 100);
    acct.cents += 1;
    println("${acct.cents}");
    switch (s) {
        case 2 => println("two");
        default => println("other");
    }
}
"#,
        r#"-170141183460469231731687303715884105728 170141183460469231731687303715884105727
340282366920938463463374607431768211455
true true 18446744073709551616 42
340282366920938463426481119284349108225 hi 18446744073709551614 lo 1
2 6148914691236517205 1 -18446744073709551616 170141183460469231731687303715884105727 2 18446744073709551616
true true true false
18446744073709551615 18446744073709551615 -128 0 1499999999999999889089448902656 3.402823669209385e38
checked: 0 from: 0 34
     18446744073709551616|000002|ffffffffffffffffffffffffffffffff|101|100
32 8 128
true 0 true 0 0 34 -255 0
170141183460469231731687303715884105728 128 true true -2
[-170141183460469231731687303715884105727, -18446744073709551616, 3, 18446744073709551616] sum 3
1844674407370955161601
two
"#,
    );
}

/// Lambdas (DESIGN §9.3): comparators, keys and predicates inlined into the array
/// methods, a block body with `return`s, a captured local, and function values passed to
/// a function. Maps and sets (DESIGN §4.14): every method, for-each in insertion order and
/// writing through it, a `getOrAdd` reference that survives 100000 inserts, compaction
/// after removals keeping the order, and a map in a class field.
#[test]
fn lambdas_maps_and_sets() {
    prints(
        r#"class Row {
    string key;
    i64 num;
}

class Index {
    hashmap<string, i64> seen = [];

    mut i64 note(string w) {
        i64& c = this.seen.getOrAdd(w, 0);
        c++;
        return c;
    }
}

i64 twice(func(i64 => i64) f, i64 x) {
    return f(f(x));
}

i64 square(i64 x) {
    return x * x;
}

void main() {
    // Comparators, keys and predicates, inlined; one captures a local.
    Row[..~] rows = [];
    rows +> new Row("pear", 3) +> new Row("apple", 7) +> new Row("fig", 3) +> new Row("kiwi", 1) +> new Row("date", 7);
    rows.stableSort((Row a, Row b) => a.num < b.num);
    for (Row& r : rows) { print("${r.key}:${r.num} "); }
    println("");
    rows.sortBy((Row r) => r.key);
    for (Row& r : rows) { print("${r.key} "); }
    println("");
    rows.sortByDescending((Row r) => r.num);
    for (Row& r : rows) { print("${r.num} "); }
    println("sorted ${rows.isSortedBy((Row r) => -r.num)}");
    i64 limit = 3;
    println("any ${rows.any((Row r) => r.num > limit)} all ${rows.all((Row r) => r.num >= 1)} count ${rows.count((Row r) => r.num == limit)}");
    i64 at @missing = rows.findIndex((Row r) => r.key == "fig");
    i64 none @gone = rows.findIndex((Row r) => r.key == "plum");
    println("fig at ${at} ${missing}, plum ${none} ${gone == status.MISSING}");
    i64 total = rows.fold(0, (i64 acc, Row r) => acc + r.num);
    println("total ${total}");

    i64[..~] xs = [5, 3, 9, 1, 7, 3, 3, 8];
    xs.partialSort(3, (i64 a, i64 b) => a > b);
    println("top three ${xs[0]} ${xs[1]} ${xs[2]}");
    xs.sort((i64 a, i64 b) => {
        if (a % 2 != b % 2) {
            return a % 2 == 0;
        }
        return a < b;
    });
    println("evens first ${xs}");
    xs.dedup();
    println("dedup ${xs}");
    xs.retain((i64 x) => x != 9 && x > limit - 2);
    println("retain ${xs}");
    string[..~] words = ["b", "a", "c", "a"];
    words.sort();
    words.dedup();
    println("words ${words.len} ${words[0]}${words[1]}${words[2]}");

    // Function values: a lambda in a variable, a function by name, passed as a parameter.
    func(i64 => i64) inc = (i64 x) => x + 1;
    println("inc ${inc(41)} twice ${twice(inc, 5)} ${twice((i64 x) => x * 3, 2)}");

    // Maps.
    hashmap<string, i64> m = [];
    m.put("one", 1);
    m.put("two", 2);
    m.put("three", 3);
    m.put("two", 22);
    i64 two @_ = m.get("two");
    i64 four @nf = m.get("four");
    println("len ${m.len} two ${two} four ${four} ${nf == status.MISSING} has ${m.has("three")} ${m.has("ten")} or ${m.getOr("ten", -1)}");
    for (var& e : m) { e.value *= 10; }
    for (var e : m) { print("${e.key}=${e.value} "); }
    println("");
    u8 st1 = @m.remove("one");
    u8 st2 = @m.remove("one");
    println("removed ${st1} again ${st2 == status.MISSING} len ${m.len}");

    // A reference from getOrAdd survives inserts; entries never move.
    hashmap<i64, i64> big = [];
    i64& first = big.getOrAdd(-1, 100);
    for (i64 i = 0; i < 100000; i++) { big.put(i, i * 2); }
    first += 5;
    i64 back @_ = big.get(-1);
    i64 mid @_ = big.get(50000);
    println("big ${big.len} first ${back} mid ${mid}");
    // Removing more than half compacts the entries, keeping insertion order.
    for (i64 i = 0; i < 99990; i++) { @_ = big.remove(i); }
    for (var e : big) { print("${e.key} "); }
    println("len ${big.len}");
    big.clear();
    println("cleared ${big.len} ${big.has(99995)}");

    hashset<string> seen = [];
    i64 fresh = 0;
    for (string w : "a b a c b a".splitBy(" ")) { if (seen.add(w)) { fresh++; } }
    for (string w : seen) { print(w); }
    println(" fresh ${fresh} len ${seen.len}");

    Index ix = new Index();
    i64 n1 = ix.note("x");
    i64 n2 = ix.note("x");
    i64 n3 = ix.note("y");
    println("index ${n1} ${n2} ${n3} ${ix.seen.len}");
}
"#,
        r#"kiwi:1 pear:3 fig:3 apple:7 date:7 
apple date fig kiwi pear 
7 7 3 3 1 sorted true
any true all true count 2
fig at 2 0, plum 0 true
total 21
top three 9 8 7
evens first [8, 1, 3, 3, 3, 5, 7, 9]
dedup [8, 1, 3, 5, 7, 9]
retain [8, 3, 5, 7]
words 3 abc
inc 42 twice 7 18
len 3 two 22 four 0 true has true false or -1
one=10 two=220 three=30 
removed 0 again true len 2
big 100001 first 105 mid 100000
-1 99990 99991 99992 99993 99994 99995 99996 99997 99998 99999 len 11
cleared 0 false
abc fresh 3 len 3
index 1 2 1 2
"#,
    );
}

/// Function values in a local, a class field, an array and a nullable field.
#[test]
fn function_values() {
    prints(
        r#"i64 square(i64 x) { return x * x; }
class Op { func(i64 => i64) f; func(i64 => i64)? g = null; }
void main() {
  func(i64 => i64) f = (i64 x) => square(x);
  Op o = new Op((i64 x) => x - 1);
  func(i64 => i64)[..~] fs = [];
  fs +> f;
  fs +> o.f;
  i64 v = 3;
  for (func(i64 => i64) h : fs) { v = h(v); }
  println("${f(4)} ${o.f(10)} ${v} ${o.g == null}");
}
"#,
        r#"16 9 8 true
"#,
    );
}

/// Random puts, removals, `getOrAdd`s and gets against a plain-array model.
#[test]
fn maps_against_a_model() {
    prints(
        r#"u64 seed = 5;

i64 below(i64 n) {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return (i64) ((seed >> 33) % (u64) n);
}

void main() {
    hashmap<i64, i64> m = [];
    // The model: present[k] and value[k] for keys 0..999.
    bool[..>] present = [];
    i64[..>] value = [];
    for (i64 k = 0; k < 1000; k++) { present +> false; value +> 0; }
    i64 bad = 0;
    for (i64 step = 0; step < 200000; step++) {
        i64 k = below(1000);
        i64 op = below(4);
        if (op == 0) {
            m.put(k, step);
            present[k] = true;
            value[k] = step;
        } else if (op == 1) {
            u8 st = @m.remove(k);
            if ((st == 0) != present[k]) { bad++; }
            present[k] = false;
        } else if (op == 2) {
            i64& r = m.getOrAdd(k, -step);
            if (!present[k]) { present[k] = true; value[k] = -step; }
            if (r != value[k]) { bad++; }
            r += 1;
            value[k] += 1;
        } else {
            i64 v @st = m.get(k);
            if ((st == 0) != present[k] || (st == 0 && v != value[k])) { bad++; }
        }
    }
    i64 n = 0;
    for (var e : m) {
        n++;
        if (!present[e.key] || value[e.key] != e.value) { bad++; }
    }
    i64 live = 0;
    for (bool p : present) { if (p) { live++; } }
    println("mismatches ${bad}, entries ${n} of ${live}, len ${m.len}");
}
"#,
        "mismatches 0, entries 656 of 656, len 656\n",
    );
}

/// `examples/wordfreq.zn` on stdin: a hashmap of views into the text, a for-each over it
/// and `partialSort` with a lambda. Checked against a Python version of the same rules.
#[test]
fn wordfreq_example_runs() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/wordfreq.zn");
    let file = SourceFile::new(path, std::fs::read_to_string(path).unwrap());
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    let Some(c) = c else {
        panic!(
            "didn't compile: {:?}",
            diags[0]
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>()
        )
    };
    let exe = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wordfreq");
    zink::driver::compile(&c, &exe, false).unwrap();
    use std::io::Write;
    let mut child = Command::new(&exe)
        .arg("4")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            r#"The cat and the dog. The END, the end; Ünïcode wörds stay whole: wörds!
A cat
"#
            .as_bytes(),
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r#"      4 the
      2 cat
      2 end
      2 wörds
"#
    );
    assert_eq!(out.status.code(), Some(0));
}

/// Generics, monomorphized (DESIGN §10): DESIGN's `sum`, `clamp` and `countDistinct` at
/// several types, a generic function calling another, a cast to `T`, generic classes
/// with a generic method, a recursive `Node<K>`, nested `Box<Box<i64>>` (copied by
/// value), an inlined lambda and a lambda value inside generic functions.
#[test]
fn generic_functions_and_classes() {
    prints(
        r#"<T implements number> T sum(T[:] xs) {
    T total = 0;
    for (T x : xs) { total += x; }
    return total;
}

<T implements ordered> T clamp(T x, T lo, T hi) { return x < lo ? lo : (hi < x ? hi : x); }

<K implements hashable> i64 countDistinct(K[:] xs) {
    hashset<K> seen = [];
    for (K x : xs) { seen.add(x); }
    return seen.len;
}

<T implements number> f64 mean(T[:] xs) {
    return (f64) sum(xs) / (f64) xs.len;
}

<T implements ordered> T largest(T[:] xs) {
    T best = xs[0];
    for (T x : xs) { if (best < x) { best = x; } }
    return best;
}

<T implements int> T scaled(T x, i64 k) {
    return x * (T) k;
}

<T implements number> T applyTwice(T x) {
    func(T => T) f = (T y) => y + y;
    return f(f(x));
}

class Pair<A, B> {
    A first;
    B second;

    <C> Pair<A, C> withSecond(C c) {
        return new Pair<A, C>(first, c);
    }

    void show() {
        print("(${first}, ${second}) ");
    }
}

class Node<K> {
    K key;
    Node<K>&? next;
}

class Box<T> {
    T value;

    T get() { return value; }

    mut void set(T v) { value = v; }
}

<T implements ordered> void sortDesc(T[..~]& xs) {
    xs.sort((T a, T b) => b < a);
}

void main() {
    i64[..>] ints = [3, 1, 4, 1, 5, 9, 2, 6];
    f64[..>] floats = [0.5, 0.25, 2.0];
    u8[..>] bytes = [20, 10];
    string[..>] words = ["b", "a", "b", "c", "a"];
    println("sums ${sum(ints)} ${sum(floats)} ${sum(bytes)}");
    println("clamp ${clamp(15, 0, 10)} ${clamp(-2.5, -1.0, 1.0)} ${clamp("m", "a", "k")}");
    println("distinct ${countDistinct(ints)} ${countDistinct(words)}");
    println("mean ${mean(ints)} largest ${largest(ints)} ${largest(words)}");
    println("scaled ${scaled(7, 3)} ${scaled((u8) 20, 2)}");

    Pair<i64, string> p = new Pair<i64, string>(1, "one");
    Pair<i64, f64> q = p.withSecond(2.5);
    p.show();
    q.show();
    println("first+1 ${q.first + 1}");

    Node<string>[..>] nodes = [];
    Node<string>& c = nodes.push(new Node<string>("c", null));
    Node<string>& b = nodes.push(new Node<string>("b", c));
    Node<string>& a = nodes.push(new Node<string>("a", b));
    Node<string>&? cur = a;
    while (cur != null) { print(cur.key); cur .= cur.next; }
    println("");

    Box<Box<i64>> nested = new Box<Box<i64>>(new Box<i64>(41));
    Box<i64> inner = nested.get();
    inner.set(inner.get() + 1);
    println("nested ${nested.get().get()} copy ${inner.get()}");
    Box<string> bs = new Box<string>("hi");
    bs.set("there");
    println("box ${bs.get()}");

    i64[..~] ys = [3, 8, 1];
    sortDesc(ys);
    string[..~] zs = ["x", "z", "y"];
    sortDesc(zs);
    println("desc ${ys} ${zs[0]}${zs[1]}${zs[2]}");
    println("twice ${applyTwice(3)} ${applyTwice(1.25)}");
}
"#,
        r#"sums 31 2.75 30
clamp 10 -1.0 k
distinct 7 3
mean 3.875 largest 9 c
scaled 21 40
(1, one) (1, 2.5) first+1 2
abc
nested 41 copy 42
box there
desc [8, 3, 1] zyx
twice 12 5.0
"#,
    );
}

/// In an instantiation, a type parameter bounded by an interface is a known class, so
/// its method is called directly; `T.MIN`, `T.MAX` and `T.parse` follow `T`; a generic
/// root keeps its growable field.
#[test]
fn generic_bounds_and_roots() {
    prints(
        r#"interface Shape {
    f64 area();
}

class Square implements Shape {
    f64 side;
    f64 area() { return side * side; }
}

class Circle implements Shape {
    f64 r;
    f64 area() { return 3.0 * r * r; }
}

<S implements Shape> f64 total(S[:] shapes) {
    f64 t = 0.0;
    for (S s : shapes) { t += s.area(); }
    return t;
}

<T implements int> string limits(T x) {
    return x == T.MIN ? "min" : x == T.MAX ? "max" : "neither";
}

<T implements number> T parsed(string s, T fallback) {
    T v @bad = T.parse(s);
    return bad ? fallback : v;
}

root Stack<T> {
    T[..~] items;

    new() {}

    mut void push(T x) { items +> x; }

    mut T pop() {
        T x @_ = items ->;
        return x;
    }

    i64 size() { return items.len; }
}

void main() {
    Square[..>] sq = [];
    sq +> new Square(2.0) +> new Square(3.0);
    Circle[..>] ci = [];
    ci +> new Circle(1.0);
    println("areas ${total(sq)} ${total(ci)}");
    println("limits ${limits((u8) 255)} ${limits(i64.MIN)} ${limits(5)}");
    println("parsed ${parsed("12", 0)} ${parsed("x", -1)} ${parsed("2.5", 0.0)} ${parsed("300", (u8) 7)}");
    Stack<string> st = new Stack<string>();
    st.push("a");
    st.push("b");
    Stack<i128> wide = new Stack<i128>();
    wide.push(i128.MAX);
    string b = st.pop();
    println("stack ${b} ${st.size()} ${wide.pop()} ${wide.size()}");
}
"#,
        r#"areas 13.0 3.0
limits max min neither
parsed 12 -1 2.5 7
stack b 1 170141183460469231731687303715884105727 0
"#,
    );
}

/// Polymorphic recursion that grows its type arguments without end is rejected when
/// instantiating (DESIGN §10), rather than generating forever.
#[test]
fn runaway_instantiation_is_an_error() {
    let file = SourceFile::new(
        "prog.zn",
        r#"class Pair<A, B> { A first; B second; }
<T> i64 grow(T x, i64 n) {
  if (n == 0) { return 0; }
  return 1 + grow(new Pair<T, T>(x, x), n - 1);
}
void main() { println("${grow(1, 3)}"); }
"#,
    );
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    assert!(c.is_none());
    assert!(diags[0].iter().any(|d| {
        d.message
            .contains("instantiates generic code with ever larger type arguments")
    }));
}

/// Whether clang is installed, which reading C headers needs (DESIGN §12.6).
fn has_clang() -> bool {
    Command::new("clang")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Whether clang finds every one of these headers.
fn has_headers(headers: &[&str]) -> bool {
    let src: String = headers
        .iter()
        .map(|h| format!("#include <{}>\n", h))
        .collect();
    let Ok(mut child) = Command::new("clang")
        .args(["-x", "c", "-fsyntax-only", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    use std::io::Write;
    let _ = child.stdin.take().unwrap().write_all(src.as_bytes());
    child.wait().is_ok_and(|s| s.success())
}

/// examples/quarry: a game in a window, through SDL2's and OpenGL's headers. It's built
/// wherever they're installed, and `--help` needs no screen. Then a frame is drawn with
/// SDL's offscreen driver, where that can make an OpenGL context (it needs a GPU or
/// Mesa), and must come out as a PPM image of the size asked for.
#[test]
fn quarry_builds_where_sdl2_is_installed() {
    if !has_clang() || !has_headers(&["SDL2/SDL.h", "GL/gl.h"]) {
        eprintln!("skipped: no clang, or no SDL2 or OpenGL headers");
        return;
    }
    let exe = example("quarry/quarry");
    let help = Command::new(&exe).arg("--help").output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("usage: quarry"), "{}", text);

    let shot = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("quarry-shot.ppm");
    let _ = std::fs::remove_file(&shot);
    let out = Command::new(&exe)
        .args(["--seed", "7", "--size", "160,100", "--shot"])
        .arg(&shot)
        .env("SDL_VIDEODRIVER", "offscreen")
        .output()
        .unwrap();
    let said =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        assert!(said.contains("quarry: SDL can't"), "{}", said);
        eprintln!("not drawn: {}", said.trim());
        return;
    }
    assert!(said.contains("built 256 chunk meshes"), "{}", said);
    let image = std::fs::read(&shot).unwrap();
    let header = b"P6\n160 100\n255\n";
    assert!(image.starts_with(header));
    assert_eq!(image.len(), header.len() + 160 * 100 * 3);
}

/// Calling C (DESIGN §12.6): output from Zinkite and from C's `puts` in order, through one
/// `stdout`; functions from six headers called as they are, `const char *` as text, macro
/// constants, `FILE` handles compared with `null`, `extern.errno()`, an explicit `extern`
/// for what a header can't say, and `extern link m`.
#[test]
fn calling_c() {
    if !has_clang() {
        eprintln!("skipped: no clang to read C headers");
        return;
    }
    prints(
        r#"extern import stdio.h;
extern import math.h;
extern import string.h;
extern import stdlib.h;
extern import ctype.h;
extern import unistd.h;
extern link m;

// write's buffer is a `const void *`, which the header can't say is bytes: declared here.
extern("write") i64 writeBytes(i32 fd, u8[:] data, u64 n);

void main() {
    // Zinkite's output goes through C's stdout, so the two interleave in order.
    println("from Zinkite");
    puts("from C");
    println("from Zinkite again");
    f64 r = sqrt(2.0);
    println("sqrt ${r.fixed(6)} pow ${pow(2.0, 10.0)} strlen ${strlen("zinkite")} atoi ${atoi("-42")}");
    println("toupper ${(u8) toupper('q')} abs ${abs(-3)} EOF ${EOF} SEEK_END ${SEEK_END} pid ${getpid() > 0}");

    string path = "/tmp/zink-c-calling-test.txt";
    FILE f = fopen(path, "w");
    if (f == null) {
        println("can't open ${path}");
        return;
    }
    fputs("line one\n", f);
    fputs("line two\n", f);
    i32 closed = fclose(f);
    FILE g = fopen(path, "r");
    u8[..>] back = [];
    i32 c = fgetc(g);
    while (c != EOF) {
        back +> (u8) c;
        c = fgetc(g);
    }
    @_ = fclose(g);
    print("closed ${closed}, read back:\n${back}");

    FILE missing = fopen("/nonexistent/dir/x", "r");
    u8 why = extern.errno();
    println("missing null ${missing == null} errno ${why} ${status.message(why)}");
    u8[..>] msg = [];
    msg.append("to stderr through write(2)\n");
    i64 n = writeBytes(2, msg, (u64) msg.len);
    println("wrote ${n} bytes, removed ${remove(path)}");
}
"#,
        r#"from Zinkite
from C
from Zinkite again
sqrt 1.414214 pow 1024.0 strlen 7 atoi -42
toupper 81 abs 3 EOF -1 SEEK_END 2 pid true
closed 0, read back:
line one
line two
missing null true errno 2 No such file or directory
wrote 27 bytes, removed 0
"#,
    );
}

// ---------------------------------------------------------------- the standard library

/// zink.io (STDLIB §4), written in Zinkite on the runtime's zr_io and zr_fs functions:
/// File's reads, writes, seeks and statuses, a copy of a closed File failing even once
/// its descriptor is reused, whole-file reads and atomic writes, fs, Dir and path.
#[test]
fn zink_io_files_and_directories() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-io");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let r = run(
        r##"import zink.io.*;

// A path in buf, which only grows, so the views stay valid.
string at(u8[..>]& buf, string dir, string name) {
    i64 start = buf.len;
    buf.append(dir);
    buf +> '/';
    buf.append(name);
    return buf[start:];
}

void main(string[.] args) {
    string dir = args[0];
    u8[..>] names = [];
    string a = at(names, dir, "a.txt");
    string b = at(names, dir, "b.txt");
    string c = at(names, dir, "c.txt");
    string x = at(names, dir, "x");
    string sub = at(names, dir, "x/y/z");
    string link = at(names, dir, "l");
    string missing = at(names, dir, "missing");

    // Writing, then reading back line by line.
    File f @_ = File.create(a);
    f.println("first");
    f.write("second\r\nthird");
    println("size ${f.size()} at ${f.position()} terminal ${f.isTerminal()}");
    f.close();

    File g @_ = File.open(a);
    u8[..~] line = [];
    while (string l : g.nextLine(line)) {
        println("line '${l}' ${l.len}");
    }
    g.seek(6);
    u8[..>] rest = [];
    g.readAll(rest);
    println("after seek: ${rest.len} bytes, at ${g.position()}");
    g.seek(0);
    u8[..>] some = [];
    i64 n = g.read(some, 3);
    println("read ${n}: ${some}, at ${g.position()}");
    i64 more = g.read(some, 100);
    i64 none @end = g.read(some, 100);
    println("then ${more}, then ${none} ${end == status.END}");

    // A copy of a closed File fails, even once a new file has its descriptor.
    File copy = g;
    g.close();
    u8 twice = @g.close();
    File other @_ = File.open(a);
    u8 stale = @copy.readLine(line);
    println("closed twice ${twice == status.BAD_HANDLE}, stale copy ${stale == status.BAD_HANDLE}");
    other.close();

    // Opening fails with a status.
    File m @notFound = File.open(missing);
    File e @exists = File.createNew(a);
    println("open missing ${notFound == status.NOT_FOUND}, createNew existing ${exists == status.EXISTS}");

    File ap @_ = File.append(a);
    ap.print("!");
    ap.close();
    u8[..>] whole = [];
    File.readAll(a, whole);
    println("appended: ends with ${whole[whole.len - 2:]}");

    // Whole files.
    File.writeAll(b, "one\n");
    File.appendAll(b, "two\n");
    File.writeAll(b, "zero\n");
    File.appendAll(b, "one\n");
    u8[..>] both = [];
    File.readAll(b, both);
    print(both);
    u8 noFile = @File.readAll(missing, both);
    println("readAll missing ${noFile == status.NOT_FOUND}");

    // The file system.
    println("exists ${fs.exists(b)} ${fs.exists(sub)}");
    fs.mkdirAll(sub);
    u8 again = @fs.mkdirAll(sub);
    u8 onFile = @fs.mkdirAll(b);
    u8 dup = @fs.mkdir(sub);
    println("mkdirAll again ${again}, over a file ${onFile == status.NOT_DIRECTORY}, mkdir existing ${dup == status.EXISTS}");
    Stat sd @_ = fs.stat(sub);
    Stat sf @_ = fs.stat(b);
    println("dir ${sd.isDir} ${sd.isFile}, file ${sf.size} ${sf.isFile} ${sf.modified.nanos > 1600000000000000000}");
    fs.chmod(b, 384);
    Stat sm @_ = fs.stat(b);
    println("mode ${sm.mode % 512}");
    fs.symlink("b.txt", link);
    u8[..>] target = [];
    fs.readLink(link, target);
    Stat sl @_ = fs.lstat(link);
    Stat st @_ = fs.stat(link);
    println("link -> ${target}, lstat ${sl.isLink}, stat ${st.isLink} ${st.isFile}");
    fs.rename(b, c);
    u8 gone = @fs.remove(b);
    u8 full = @fs.remove(x);
    Stat dangling @broken = fs.stat(link);
    println("renamed ${fs.exists(c)} ${gone == status.NOT_FOUND}, not empty ${full == status.NOT_EMPTY}, dangling ${broken == status.NOT_FOUND}");

    // Listing a directory, in sorted order.
    Dir d @_ = Dir.open(dir);
    u8[..>] dn = [];
    string[..~] found = [];
    while (DirEntry en : d.next(dn)) {
        found +> en.name;
    }
    found.sort();
    for (string fname : found) {
        print("${fname} ");
    }
    println("");
    d.close();
    u8 dclosed = @d.close();
    Dir nd @noDir = Dir.open(missing);
    Dir fd @notDir = Dir.open(a);
    println("dir closed twice ${dclosed == status.BAD_HANDLE}, missing ${noDir == status.NOT_FOUND}, a file ${notDir == status.NOT_DIRECTORY}");

    // Paths.
    println("${path.base("dir/file.tar.gz")} ${path.dir("dir/file.tar.gz")} ${path.ext("dir/file.tar.gz")} ${path.stem("dir/file.tar.gz")}");
    println("${path.base("/")} ${path.dir("/a")} ${path.dir("a")} '${path.ext(".bashrc")}' ${path.base("a/b//")} ${path.dir("a/b//c")} ${path.isAbsolute("/x")} ${path.isAbsolute("x")}");
    path.chdir(x);
    u8[..>] here = [];
    path.cwd(here);
    println("cwd ends in /x ${path.base(here) == "x"}, relative ${fs.exists("y/z")}");
}
"##,
        &[dir.to_str().unwrap()],
    );
    assert_eq!(
        r.stdout,
        "size 19 at 19 terminal false
line 'first' 5
line 'second' 6
line 'third' 5
after seek: 13 bytes, at 19
read 3: fir, at 3
then 16, then 0 true
closed twice true, stale copy true
open missing true, createNew existing true
appended: ends with d!
zero
one
readAll missing true
exists true false
mkdirAll again 0, over a file true, mkdir existing true
dir true false, file 9 true true
mode 384
link -> b.txt, lstat true, stat false true
renamed true true, not empty true, dangling true
a.txt c.txt l x 
dir closed twice true, missing true, a file true
file.tar.gz dir .gz file.tar
/ / . '' b a/b true false
cwd ends in /x true, relative true
",
        "stderr: {}",
        r.stderr
    );
    assert_eq!(r.code, 0);
}

/// zink.cli's Args (STDLIB §6.1): combined and attached letters, `--name=value`, `--`,
/// counts, repeated options, rest values, the generated help, --version, and usage errors
/// on stderr with exit status 2.
#[test]
fn zink_cli_arguments() {
    let exe = build(
        r##"import zink.cli.*;

void main(string[.] args) {
    Args cli = new Args("tool", "Does things to files.");
    cli.version = "1.2";
    cli.flag('v', "verbose", "say more; twice for even more");
    cli.flag(0, "dry-run", "change nothing");
    cli.option('o', "out", "FILE", "write here");
    cli.option(0, "scale", "X", "a factor");
    cli.positional("mode", "what to do");
    cli.rest("files", "the files");
    u8 code @stop = cli.parseOrStop(args);
    if (stop) { return #code; }
    f64 scale @bad = cli.getF64("scale", 1.5);
    print("v=${cli.count("verbose")} dry=${cli.has("dry-run")} out=${cli.get("out", "-")} scale=${scale}/${bad} mode=${cli.get("mode", "?")} files:");
    ArgIterator files = cli.restValues();
    while (string f : files.next()) {
        print(" ${f}");
    }
    print(" | out:");
    ArgIterator outs = cli.getAll("out");
    while (string o : outs.next()) {
        print(" ${o}");
    }
    println("");
}
"##,
    );
    let out = |args: &[&str]| {
        let r = exec(&exe, args);
        (r.stdout, r.stderr, r.code)
    };
    assert_eq!(
        out(&["--help"]).0,
        "usage: tool [-v] [--dry-run] [-o FILE] [--scale X] [mode] [files...]

Does things to files.

  -v, --verbose     say more; twice for even more
      --dry-run     change nothing
  -o, --out FILE    write here
      --scale X     a factor
  -h, --help        show this help and exit
      --version     show the version and exit
  mode              what to do
  files...          the files
"
    );
    assert_eq!(out(&["--version"]), ("tool 1.2\n".into(), "".into(), 0));
    let cases: &[(&[&str], &str)] = &[
        (
            &["-vv", "-o", "out.txt", "run", "a", "b", "c"],
            "v=2 dry=false out=out.txt scale=1.5/0 mode=run files: a b c | out: out.txt\n",
        ),
        (
            &["-o", "x", "--out=y", "-oz", "go"],
            "v=0 dry=false out=z scale=1.5/0 mode=go files: | out: x y z\n",
        ),
        (
            &["--dry-run", "--scale=2.5", "go"],
            "v=0 dry=true out=- scale=2.5/0 mode=go files: | out:\n",
        ),
        (
            &["--scale", "x", "go"],
            "v=0 dry=false out=- scale=0.0/22 mode=go files: | out:\n",
        ),
        (
            &["run", "--", "-x", "--y"],
            "v=0 dry=false out=- scale=1.5/0 mode=run files: -x --y | out:\n",
        ),
        (
            &[],
            "v=0 dry=false out=- scale=1.5/0 mode=? files: | out:\n",
        ),
    ];
    for (args, expected) in cases {
        assert_eq!(
            out(args),
            (expected.to_string(), "".into(), 0),
            "{:?}",
            args
        );
    }
    let usage = "usage: tool [-v] [--dry-run] [-o FILE] [--scale X] [mode] [files...]\n";
    for (args, problem) in [
        (&["-x"][..], "unknown option -x"),
        (&["--bogus"][..], "unknown option --bogus"),
        (&["-o"][..], "this needs a value: -o"),
        (&["--out"][..], "this needs a value: --out"),
        (&["--dry-run=1"][..], "this takes no value: --dry-run"),
    ] {
        assert_eq!(
            out(args),
            ("".into(), format!("tool: {}\n{}", problem, usage), 2),
            "{:?}",
            args
        );
    }
}

/// selectNth against a full sort at random positions, with many repeats and with all
/// equal; parsePrefix; compareNatural.
#[test]
fn select_parse_prefix_and_natural_order() {
    prints(
        r##"u64 seed = 3;

i64 below(i64 n) {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return (i64) ((seed >> 33) % (u64) n);
}

void main() {
    // selectNth against a full sort, at every position, with many repeats.
    i64 bad = 0;
    for (i64 round = 0; round < 40; round++) {
        i64[..~] xs = [];
        i64 n = 1 + below(50);
        for (i64 i = 0; i < n; i++) { xs +> below(round % 2 == 0 ? 5 : 1000); }
        i64[..~] sorted = [];
        for (i64 x : xs) { sorted +> x; }
        sorted.sort();
        i64 k = below(n);
        i64& got = xs.selectNth(k);
        if (got != sorted[k]) { bad++; }
        for (i64 i = 0; i < k; i++) { if (xs[i] > got) { bad++; } }
        for (i64 i = k + 1; i < n; i++) { if (xs[i] < got) { bad++; } }
    }
    i64[..~] same = [];
    for (i64 i = 0; i < 2000; i++) { same +> 7; }
    i64 mid = same.selectNth(1000);
    i64[..~] ys = [5, 1, 4, 2, 3];
    i64 top = ys.selectNth(1, (i64 a, i64 b) => a > b);
    println("selectNth mismatches ${bad}, all-equal ${mid}, second largest ${top}");

    (f64 v, string rest) @e1 = f64.parsePrefix("3.25kg");
    (i64 n2, string r2) @e2 = i64.parsePrefix("-42px");
    (f64 v3, string r3) @e3 = f64.parsePrefix("abc");
    (f64 v4, string r4) @e4 = f64.parsePrefix("1e5x 2.e");
    println("parsePrefix ${v} '${rest}' ${e1} | ${n2} '${r2}' ${e2} | ${v3} '${r3}' ${e3} | ${v4} '${r4}' ${e4}");

    println("natural ${"file2".compareNatural("file10")} ${"v1.9".compareNatural("v1.10")} ${"01".compareNatural("1")} ${"a".compareNatural("a")} ${"b10".compareNatural("b9")}");
}
"##,
        "selectNth mismatches 0, all-equal 7, second largest 4
parsePrefix 3.25 'kg' 0 | -42 'px' 0 | 0.0 'abc' 22 | 100000.0 'x 2.e' 0
natural -1 -1 -1 0 1
",
    );
}

/// A diagnostic in a program that imports the library still points into its own file.
#[test]
fn diagnostics_beside_the_library_point_into_the_program() {
    let text = "import zink.io.*;\n\nvoid main() {\n    i64 x = \"no\";\n}\n";
    let file = SourceFile::new("prog.zn", text);
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    assert!(c.is_none());
    let shown: Vec<String> = diags[0].iter().map(|d| render(&file, d)).collect();
    assert_eq!(shown.len(), 1, "{:?}", shown);
    assert!(shown[0].contains("prog.zn:4:13"), "{}", shown[0]);
}

/// Builds one of the examples, which may be in a directory of its own: `quarry/quarry`.
fn example(name: &str) -> std::path::PathBuf {
    let path = format!("{}/../examples/{}.zn", env!("CARGO_MANIFEST_DIR"), name);
    let file = SourceFile::new(path.clone(), std::fs::read_to_string(&path).unwrap());
    let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
    let Some(c) = c else {
        panic!(
            "{} didn't compile: {:?}",
            name,
            diags[0]
                .iter()
                .map(|d| render(&file, d))
                .collect::<Vec<_>>()
        )
    };
    let exe = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("ex-{}", name.replace('/', "-")));
    zink::driver::compile(&c, &exe, false).unwrap();
    exe
}

/// examples/lisp.zn, fed on stdin. With -i it prints each value and reports each error
/// on stderr, going on to the next form: an unbound name, a car of a number, division
/// by zero and integer overflow, each a status nothing read until the `@^` that
/// evaluates the form. Without -i, the first error ends the program, naming its line.
/// The collector frees what a loop makes while what's still reachable survives.
#[test]
fn lisp_example_runs() {
    let exe = example("lisp");
    let feed = |args: &[&str], src: &str| {
        use std::io::Write;
        let mut child = Command::new(&exe)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(src.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status.code().unwrap_or(-1),
        )
    };
    let (out, err, code) = feed(
        &["-i"],
        r#"(define (fib n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))
(fib 20)
(define (make-counter) (let ((n 0)) (lambda () (set! n (+ n 1)) n)))
(define c (make-counter))
(c) (c)
(define (map f xs) (if (null? xs) '() (cons (f (car xs)) (map f (cdr xs)))))
(map (lambda (x) (* x x)) '(1 2 3))
(define (sum . xs) (apply + xs))
(sum 1 2 3 4)
(cond ((= 1 2) 'no) (else 'yes))
(car 5)
nowhere
(/ 1 0)
(* 4611686018427387903 4)
(write "a \"quoted\" line\n") (newline)
'(1 (2 . 3) "s" #t #f ())
(define (range a b) (if (>= a b) '() (cons a (range (+ a 1) b))))
(define keep (range 0 1000))
(define (churn n) (if (= n 0) 'done (begin (range 0 100) (c) (churn (- n 1)))))
(churn 20000)
(apply + keep)
(c)
"#,
    );
    assert_eq!(
        out,
        "6765\n1\n2\n(1 4 9)\n10\nyes\n\"a \\\"quoted\\\" line\\n\"\n\
         (1 (2 . 3) \"s\" #t #f ())\ndone\n499500\n20003\n"
    );
    assert_eq!(
        err,
        "error: car of something that isn't a pair: 5\nerror: not defined: nowhere\n\
         error: division by zero\nerror: integer overflow\n"
    );
    assert_eq!(code, 1);

    let (out, err, code) = feed(
        &[],
        "(display (+ 1 2))\n(newline)\n\n  (car '())\n(display 4)\n",
    );
    assert_eq!(out, "3\n");
    assert_eq!(err, "stdin:4: car of something that isn't a pair: ()\n");
    assert_eq!(code, 1);
}

/// The examples that need zink.io and zink.cli: csvsort, sortlines, stats and dirwalk.
#[test]
fn library_examples_run() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-examples");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tree/sub")).unwrap();
    let put = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    };
    let csv = put("fruit.csv", "name,qty\npear,3\napple,10\nfig,7\n");
    let lines = put(
        "lines.txt",
        "file10\nfile2\napple\n3 pears\n10 figs\nfile2\nBanana\n",
    );
    let nums = put("nums.txt", "4\n8\n15\n16\n23\n42\n8\n");
    put("tree/a", "abc");
    put("tree/sub/b", "hello");
    let tree = dir.join("tree");
    let tree = tree.to_str().unwrap();

    let check = |exe: &std::path::Path, args: &[&str], expected: &str| {
        let r = exec(exe, args);
        assert_eq!(r.stdout, expected, "{:?}: {}", args, r.stderr);
        assert_eq!(r.code, 0, "{:?}: {}", args, r.stderr);
    };
    let csvsort = example("csvsort");
    check(&csvsort, &[&csv], "apple,10\nfig,7\nname,qty\npear,3\n");
    check(
        &csvsort,
        &["-n", "-k", "2", &csv],
        "name,qty\npear,3\nfig,7\napple,10\n",
    );

    let sortlines = example("sortlines");
    let sorted = |args: &[&str]| {
        let mut a = args.to_vec();
        a.push(&lines);
        exec(&sortlines, &a).stdout.replace('\n', "|")
    };
    assert_eq!(
        sorted(&[]),
        "10 figs|3 pears|Banana|apple|file10|file2|file2|"
    );
    assert_eq!(
        sorted(&["-n"]),
        "file10|file2|apple|file2|Banana|3 pears|10 figs|"
    );
    assert_eq!(
        sorted(&["-V"]),
        "3 pears|10 figs|Banana|apple|file2|file2|file10|"
    );
    assert_eq!(
        sorted(&["-u", "-r"]),
        "file2|file10|apple|Banana|3 pears|10 figs|"
    );
    assert_eq!(sorted(&["--top", "2"]), "10 figs|3 pears|");

    check(
        &example("stats"),
        &[&nums],
        "count   7\nmin     4.0\nmax     42.0\nmean    16.5714\nstddev  12.8823\nmedian  15.0\np90     30.60000000000001\np99     40.85999999999999\n",
    );

    check(
        &example("dirwalk"),
        &[tree],
        &format!("           8  {t}\n           5  {t}/sub\n", t = tree),
    );
}

/// The rest of zink.io's paths and file system: join, normalize, relative and absolute
/// (lexical), resolve, copy keeping the mode, move, removeAll not following a link out of
/// the tree, and temporary files and directories under $TMPDIR.
#[test]
fn zink_io_paths_and_file_system() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-io-2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let exe = build(
        r##"import zink.io.*;

string at(u8[..>]& buf, string dir, string name) {
    i64 start = buf.len;
    buf.append(dir);
    buf +> '/';
    buf.append(name);
    return buf[start:];
}

void norm(string p) {
    print("'${path.normalize(p)}' ");
}

void rel(string a, string b) {
    u8[.] r @bad = path.relative(a, b);
    print("${r}${bad != 0 ? "!" : ""} ");
}

void main(string[.] args) {
    // Lexical paths.
    println("${path.join("a", "b")} ${path.join("a/", "b")} ${path.join("a", "/b")} ${path.join("", "b")} ${path.join("a", "")}");
    norm("a/./b/../c/");
    norm("a/../..");
    norm("/..");
    norm("");
    norm("//x//y/.");
    norm("../../a/../b");
    println("");
    rel("a/b", "a/c/d");
    rel("/x/y", "/x/y");
    rel("/x/y", "/");
    rel("a", "/b");
    rel("../a", "b");
    rel("../a", "../a/b");
    println("");
    u8[.] abs = path.absolute("x/../y");
    println("absolute ends in /y ${path.base(abs) == "y"} ${path.isAbsolute(abs)}");

    string dir = args[0];
    u8[..>] names = [];
    string tree = at(names, dir, "tree");
    string deep = at(names, dir, "tree/a/b/c");
    string f1 = at(names, dir, "tree/a/one");
    string f2 = at(names, dir, "tree/a/b/c/two");
    string ln = at(names, dir, "tree/link");
    string outside = at(names, dir, "outside");
    string kept = at(names, dir, "outside/kept");
    string copied = at(names, dir, "copied");
    string moved = at(names, dir, "moved");
    @_ = fs.mkdirAll(deep);
    @_ = fs.mkdirAll(outside);
    @_ = File.writeAll(f1, "one");
    @_ = File.writeAll(f2, "two!");
    @_ = File.writeAll(kept, "keep");
    @_ = fs.chmod(f1, 416);
    @_ = fs.symlink(outside, ln);

    // copy keeps the mode; move renames.
    u8 c = @fs.copy(f1, copied);
    Stat cs @_ = fs.stat(copied);
    u8[..>] back = [];
    @_ = File.readAll(copied, back);
    u8 cd = @fs.copy(tree, copied);
    println("copy ${c} '${back}' mode ${cs.mode % 512}, a directory ${cd == status.IS_DIRECTORY}");
    u8 m = @fs.move(copied, moved);
    println("move ${m} ${fs.exists(copied)} ${fs.exists(moved)}");

    // resolve follows the link.
    u8[.] real @_ = path.resolve(ln);
    u8[.] realOut @_ = path.resolve(outside);
    u8[.] none @nf = path.resolve(at(names, dir, "nope"));
    println("resolve ${real == realOut} missing ${nf == status.NOT_FOUND} '${none}'");

    // removeAll doesn't follow the link out of the tree.
    u8 ra = @fs.removeAll(tree);
    u8 again = @fs.removeAll(tree);
    println("removeAll ${ra} ${fs.exists(tree)} kept ${fs.exists(kept)}, again ${again}");

    // Temporary files and directories.
    u8[..>] tp = [];
    File t @te = fs.tempFile(tp);
    @_ = t.write("temp");
    @_ = t.close();
    Stat ts @_ = fs.stat(tp);
    u8[..>] td = [];
    u8 tde = @fs.tempDir(td);
    Stat ds @_ = fs.stat(td);
    println("tempFile ${te} ${path.base(tp).startsWith("zink-")} ${ts.size} mode ${ts.mode % 512}, tempDir ${tde} ${ds.isDir} mode ${ds.mode % 512}");
    @_ = fs.remove(tp);
    @_ = fs.remove(td);
}
"##,
    );
    let out = Command::new(&exe)
        .arg(&dir)
        .env("TMPDIR", &dir)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "a/b a/b /b b a
'a/c' '..' '/' '.' '/x/y' '../../b' 
../c/d . ../.. ! ! b 
absolute ends in /y true true
copy 0 'one' mode 416, a directory true
move 0 false true
resolve true missing true ''
removeAll 0 false kept true, again 0
tempFile 0 true 4 mode 384, tempDir 0 true mode 448
",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["moved", "outside"]);
}

/// A function's array result used as a temporary lasts to the end of its statement, even
/// when the same function is called again in it (DESIGN §3.3).
#[test]
fn returned_arrays_as_temporaries() {
    prints(
        r##"u8[.] two(string a, string b) {
    u8[..>] out = [];
    out.append(a);
    out.append(b);
    return out;
}

void main() {
    println("${two("a", "b")} ${two("c", "d")}");
    bool same = two("x", "y") == two("z", "w");
    println("${same}");
    u8[.] k = two("k", "l");
    println(k);
}
"##,
        "ab cd\nfalse\nkl\n",
    );
}

// ---------------------------------------------------------------- interfaces

/// DESIGN §6.3's example: references into two arrays of different classes, in one array
/// of `Shape&`, called through their tables, and `instanceof` binding a `Circle&`.
#[test]
fn interfaces_dispatch() {
    prints(
        r##"interface Shape {
    f64 area();
}

class Circle implements Shape {
    f64 r;
    new(f64 r) { this.r = r; }
    f64 area() { return 3.14159 * r * r; }
}

class Rect implements Shape {
    f64 w;
    f64 h;
    new(f64 w, f64 h) { this.w = w; this.h = h; }
    f64 area() { return w * h; }
}

void main() {
    Circle[..>] circles = [];
    Rect[..>] rects = [];
    Shape&[..>] shapes = [];
    shapes.push(circles.push(new Circle(1.0)));
    shapes.push(rects.push(new Rect(2.0, 3.0)));

    f64 total = 0.0;
    for (Shape& s : shapes) { total += s.area(); }
    println("${total}");
    for (Shape& s : shapes) {
        if (s instanceof Circle c) { println("circle ${c.r}"); }
    }
}
"##,
        "9.14159\ncircle 1.0\n",
    );
}

/// Methods with arguments, `mut` and `void` ones through an interface, a status from
/// only some implementations, nullable references, `instanceof` in `&&` and `else if`,
/// references in a field, a capped array and a slice, one interface for two classes and
/// two interfaces on one class, and a generic class for a generic interface, with `T`
/// inferred through `implements`.
#[test]
fn interfaces_in_depth() {
    prints(
        r##"interface Shape {
    f64 area();
    string name();
    bool bigger(Shape& other);
}

interface Counter {
    mut void add(i64 n);
    i64 total();
    // Fails in some implementations only.
    mut i64 take();
}

class Circle implements Shape, Counter {
    f64 r;
    i64 hits = 0;
    new(f64 r) { this.r = r; }
    f64 area() { return 3.0 * r * r; }
    string name() { return "circle"; }
    bool bigger(Shape& other) { return area() > other.area(); }
    mut void add(i64 n) { hits += n; }
    i64 total() { return hits; }
    mut i64 take() {
        if (hits == 0) { return #status.END 0; }
        hits--;
        return hits;
    }
}

class Square implements Shape {
    f64 s;
    new(f64 s) { this.s = s; }
    f64 area() { return s * s; }
    string name() { return "square"; }
    bool bigger(Shape& other) { return area() > other.area(); }
}

class Tally implements Counter {
    i64 n = 0;
    mut void add(i64 k) { n += k; }
    i64 total() { return n; }
    mut i64 take() { return n; }
}

interface Box<T> {
    T get();
}

class Cell<T> implements Box<T> {
    T v;
    new(T v) { this.v = v; }
    T get() { return v; }
}

class Holder {
    Shape& shape;
    new(Shape& s) { this.shape = s; }
}

Shape& largest(Shape&[:] all) {
    Shape& best = all[0];
    for (Shape& s : all) {
        if (s.bigger(best)) { best .= s; }
    }
    return best;
}

void bump(Counter& c, i64 times) {
    for (i64 i = 0; i < times; i++) { c.add(i); }
}

string describe(Shape&? s) {
    if (s == null) { return "nothing"; }
    if (s instanceof Circle c && c.r > 1.0) { return "a big circle"; }
    else if (s instanceof Circle) { return "a small circle"; }
    return s.name();
}

<T> T unbox(Box<T>& b) { return b.get(); }

void main() {
    Circle c1 = new Circle(1.0);
    Circle c2 = new Circle(2.0);
    Square q = new Square(3.0);
    Shape&[..~4] shapes = [];
    @_ = shapes +> c1;
    @_ = shapes +> q;
    @_ = shapes +> c2;
    Shape& big = largest(shapes);
    println("largest ${big.name()} ${big.area()}");

    Holder h = new Holder(q);
    println("held ${h.shape.name()} ${h.shape.area()}");

    bump(c1, 4);
    Tally t = new Tally();
    bump(t, 3);
    println("counts ${c1.total()} ${t.total()}");
    Counter& k = c1;
    i64 sum = 0;
    while (i64 x : k.take()) { sum += x; }
    println("took ${sum}, left ${k.total()}");
    Counter& tk = t;
    i64 v @st = tk.take();
    println("tally take ${v} ${st}");

    Shape&? none = null;
    println("${describe(none)}, ${describe(c1)}, ${describe(c2)}, ${describe(q)}");

    Cell<i64> ci = new Cell<i64>(42);
    Cell<string> cs = new Cell<string>("hi");
    Box<i64>& bi = ci;
    println("boxes ${bi.get()} ${unbox(cs)} ${unbox(ci)}");
}
"##,
        "largest circle 12.0
held square 9.0
counts 6 3
took 15, left 0
tally take 3 0
nothing, a small circle, a big circle, square
boxes 42 hi 42
",
    );
    prints(
        r##"interface Named { string name(); }
interface Marker {}
interface Box<T> { T& slot(); }

class Cell<T> implements Box<T>, Marker, Named {
    T v;
    new(T v) { this.v = v; }
    T& slot() { return v; }
    string name() { return "cell"; }
}

class Dog implements Named, Marker {
    string n;
    string name() { return n; }
}

<T> string twice(T& x) { return "?"; }

void main() {
    Cell<i64> c = new Cell<i64>(5);
    Box<i64>& b = c;
    b.slot() = 9;
    println("slot ${c.v} ${b.slot()}");
    Dog d = new Dog("rex");
    Named& n1 = d;
    Named& n2 = c;
    Marker& m = d;
    println("${n1.name()} ${n2.name()} ${n2 instanceof Cell<i64>} ${n2 instanceof Cell<string>} ${m instanceof Dog}");
    println(twice(n1));
}
"##,
        "slot 9 9\nrex cell true false true\n?\n",
    );
}

/// A for-each over an iterator class is a repeat loop on a hidden local (DESIGN §9.4):
/// with `continue` and `break`, on a class with `iterator()`, on a generic iterator, and
/// a repeat loop through an interface reference.
#[test]
fn iterator_classes() {
    prints(
        r##"class Range implements Iterable {
    i64 lo;
    i64 hi;
    Steps iterator() { return new Steps(lo, hi); }
}

interface Iterable {
    Steps iterator();
}

class Steps {
    i64 at;
    i64 hi;
    mut i64 next() {
        if (at >= hi) { return #status.END 0; }
        at++;
        return at - 1;
    }
}

class Words {
    string text;
    i64 at = 0;
    mut string next() {
        while (at < text.len && text[at] == ' ') { at++; }
        if (at >= text.len) { return #status.END ""; }
        i64 start = at;
        while (at < text.len && text[at] != ' ') { at++; }
        return text[start:at];
    }
}

interface Source<T> {
    mut T next();
}

class Pairs<T> implements Source<T> {
    T a;
    T b;
    i64 n = 0;
    mut T next() {
        n++;
        if (n == 1) { return a; }
        if (n == 2) { return b; }
        return #status.END a;
    }
}

Words split(string s) { return new Words(s); }

void main() {
    for (i64 i : new Range(2, 5)) { print("${i} "); }
    println("");
    for (string w : split("  the quick  fox ")) {
        if (w == "quick") { continue; }
        print("[${w}]");
    }
    println("");
    i64 found = -1;
    for (i64 i : new Steps(0, 100)) {
        if (i * i > 50) { found = i; break; }
    }
    println("found ${found}");
    Pairs<string> p = new Pairs<string>("x", "y");
    Source<string>& src = p;
    while (string s : src.next()) { print("${s} "); }
    println("");
    for (i64 v : new Pairs<i64>(7, 8)) { print("${v} "); }
    println("");
}
"##,
        "2 3 4 \n[the][fox]\nfound 8\nx y \n7 8 \n",
    );
}

/// `zink.lang`'s `Iterator<T>`, without an import: as a bound, as a reference, and
/// implemented by `zink.cli`'s `ArgIterator`, so a for-each loops over `restValues()`.
#[test]
fn the_iterator_interface() {
    let r = run(
        r##"import zink.cli.*;

class Countdown implements Iterator<i64> {
    i64 n;
    mut i64 next() {
        if (n == 0) { return #status.END 0; }
        n--;
        return n + 1;
    }
}

<I implements Iterator<i64>> i64 sum(I& it) {
    i64 total = 0;
    while (i64 x : it.next()) { total += x; }
    return total;
}

i64 count(Iterator<string>& it) {
    i64 n = 0;
    while (string s : it.next()) { n++; }
    return n;
}

void main(string[.] args) {
    Countdown c = new Countdown(4);
    println("sum ${sum(c)}");
    Args cli = new Args("t", "");
    cli.rest("files", "the files");
    u8 code @stop = cli.parseOrStop(args);
    if (stop) { return #code; }
    for (string f : cli.restValues()) { print("<${f}>"); }
    println("");
    ArgIterator all = cli.restValues();
    println("count ${count(all)}");
}
"##,
        &["a", "bb", "c"],
    );
    assert_eq!(r.stdout, "sum 10\n<a><bb><c>\ncount 3\n", "{}", r.stderr);
}

/// The library's iterators over text and arrays are `zink.lang` classes that implement
/// `Iterator<T>`: kept in variables, stepped by hand, given to generic code and passed as
/// an `Iterator<string>&`.
#[test]
fn library_iterators_are_classes() {
    prints(
        r##"i64 count(Iterator<string>& it) {
    i64 n = 0;
    while (string s : it.next()) { n++; }
    return n;
}

<I implements Iterator<string>> string longest(I& it) {
    string best = "";
    while (string s : it.next()) {
        if (s.len > best.len) { best = s; }
    }
    return best;
}

void main() {
    string text = "one two\nthree four five\n\nsix";
    LineIterator lines = text.lines();
    string first @_ = lines.next();
    println("first '${first}'");
    while (string l : lines.next()) { println("then '${l}'"); }
    WordIterator ws = text.words();
    println("longest ${longest(ws)}");
    SplitIterator parts = "a,b,c".splitBy(",");
    println("parts ${count(parts)}");
    WordIterator all = text.words();
    println("words ${count(all)}");
    CodePointIterator cps = "héllo".codePoints();
    u32 h @_ = cps.next();
    u32 e @_ = cps.next();
    println("cps ${h} ${e}");
}
"##,
        "first 'one two'\nthen 'three four five'\nthen ''\nthen 'six'\nlongest three\nparts 3\nwords 6\ncps 104 233\n",
    );
    prints(
        r##"void main() {
    i64[..>] xs = [1, 2, 3, 4, 5, 6, 7];
    for (i64[:] c : xs.chunks(3)) { print("${c.len}:${c[0]} "); }
    println("");
    i64 best = 0;
    for (i64[:] w : xs.windows(3)) { best = max(best, w[0] + w[1] + w[2]); }
    println("best window ${best}");
    u8[..>] none = [];
    i64 n = 0;
    for (u8[:] c : none.chunks(2)) { n++; }
    for (i64[:] w : xs.windows(8)) { n++; }
    println("empty ${n}");
    string[..>] names = ["ann", "bo", "cy"];
    for (string[:] pair : names.windows(2)) { print("${pair[0]}-${pair[1]} "); }
    println("");
}
"##,
        "3:1 3:4 1:7 \nbest window 18\nempty 0\nann-bo bo-cy \n",
    );
}

/// lines(), words(), splitBy() and codePoints() at their edges: empty text, a lone `\r`,
/// `\r\n`, no newline at the end, separators at either end and empty ones, every ASCII
/// space, and invalid, cut-off and 4-byte UTF-8. The parts are what the runtime's C
/// versions gave before these were written in Zinkite.
#[test]
fn text_iterator_edges() {
    prints(
        r##"// A part in brackets, with bytes outside printable ASCII as <n>.
void part(string s) {
    print(" [");
    for (i64 i = 0; i < s.len; i++) {
        u8 b = s[i];
        if (b >= 32 && b < 127) {
            print(s[i:i + 1]);
        } else {
            print("<${b}>");
        }
    }
    print("]");
}

void show(string t) {
    print("lines:");
    for (string l : t.lines()) { part(l); }
    print(" words:");
    for (string w : t.words()) { part(w); }
    print(" split,:");
    for (string p : t.splitBy(",")) { part(p); }
    print(" split<>:");
    for (string p : t.splitBy("<>")) { part(p); }
    print(" split'':");
    for (string p : t.splitBy("")) { part(p); }
    print(" cps:");
    for (u32 c : t.codePoints()) { print(" ${c}"); }
    println("");
}

void main() {
    u8[..>] b = [];
    show("");
    show("\n");
    show("\r\n");
    show("\r");
    show("a\r");
    show("a\nb");
    show("a\r\nb\r\n\n");
    show(",");
    show("a,,b,");
    show("<>a<><>b<");
    show(" \t\u{0b}\u{0c}x\ry\n z ");
    show("déjà 😀");
    b.clear(); b +> 0xC3; show(b);
    b.clear(); b +> 0xE2; b +> 0x82; show(b);
    b.clear(); b +> 0xF0; b +> 0x9F; b +> 0x98; b +> 0x80; b +> 0x41; show(b);
    b.clear(); b +> 0x80; b +> 0xFF; b +> 0xC3; b +> 0x41; show(b);
}
"##,
        r##"lines: words: split,: [] split<>: [] split'': [] cps:
lines: [] words: split,: [<10>] split<>: [<10>] split'': [<10>] cps: 10
lines: [] words: split,: [<13><10>] split<>: [<13><10>] split'': [<13><10>] cps: 13 10
lines: [] words: split,: [<13>] split<>: [<13>] split'': [<13>] cps: 13
lines: [a] words: [a] split,: [a<13>] split<>: [a<13>] split'': [a<13>] cps: 97 13
lines: [a] [b] words: [a] [b] split,: [a<10>b] split<>: [a<10>b] split'': [a<10>b] cps: 97 10 98
lines: [a] [b] [] words: [a] [b] split,: [a<13><10>b<13><10><10>] split<>: [a<13><10>b<13><10><10>] split'': [a<13><10>b<13><10><10>] cps: 97 13 10 98 13 10 10
lines: [,] words: [,] split,: [] [] split<>: [,] split'': [,] cps: 44
lines: [a,,b,] words: [a,,b,] split,: [a] [] [b] [] split<>: [a,,b,] split'': [a,,b,] cps: 97 44 44 98 44
lines: [<>a<><>b<] words: [<>a<><>b<] split,: [<>a<><>b<] split<>: [] [a] [] [b<] split'': [<>a<><>b<] cps: 60 62 97 60 62 60 62 98 60
lines: [ <9><11><12>x<13>y] [ z ] words: [x] [y] [z] split,: [ <9><11><12>x<13>y<10> z ] split<>: [ <9><11><12>x<13>y<10> z ] split'': [ <9><11><12>x<13>y<10> z ] cps: 32 9 11 12 120 13 121 10 32 122 32
lines: [d<195><169>j<195><160> <240><159><152><128>] words: [d<195><169>j<195><160>] [<240><159><152><128>] split,: [d<195><169>j<195><160> <240><159><152><128>] split<>: [d<195><169>j<195><160> <240><159><152><128>] split'': [d<195><169>j<195><160> <240><159><152><128>] cps: 100 233 106 224 32 128512
lines: [<195>] words: [<195>] split,: [<195>] split<>: [<195>] split'': [<195>] cps: 65533
lines: [<226><130>] words: [<226><130>] split,: [<226><130>] split<>: [<226><130>] split'': [<226><130>] cps: 65533 65533
lines: [<240><159><152><128>A] words: [<240><159><152><128>A] split,: [<240><159><152><128>A] split<>: [<240><159><152><128>A] split'': [<240><159><152><128>A] cps: 128512 65
lines: [<128><255><195>A] words: [<128><255><195>A] split,: [<128><255><195>A] split<>: [<128><255><195>A] split'': [<128><255><195>A] cps: 65533 65533 65533 65
"##,
    );
}

/// A function's array result is built where the caller keeps it (DESIGN §3.3): in a new
/// variable, through two levels of `return`, beside other returns (a call on the result,
/// a slice of it, a literal, another local), with a status, from a loop, in generic code,
/// through an interface, and from `next()`. An assignment `x = rev(x)` reads its own
/// target, so it copies.
#[test]
fn arrays_built_where_they_are_kept() {
    prints(
        r##"u8[.] word(string s) {
    u8[..>] out = [];
    out.append(s);
    out.append("!");
    return out;
}

// Two levels: the destination is passed on.
u8[.] twice(string s) { return word(s); }
u8[.] thrice(string s) {
    u8[..>] out = word(s);
    out.append("?");
    return out;
}

u8[.] rev(string s) {
    u8[..>] out = [];
    for (i64 i = s.len - 1; i >= 0; i--) { out +> s[i]; }
    return out;
}

// The result local beside other returns.
u8[.] pick(string s, i64 how) {
    u8[..>] out = [];
    out.append(s);
    if (how == 1) { return rev(out); }
    if (how == 2) { return out[1:]; }
    if (how == 3) { return "literal"; }
    u8[..>] other = [];
    other.append("other");
    if (how == 4) { return other; }
    return out;
}

u8[.] check(string s) {
    u8[..>] out = [];
    if (s.len == 0) { return #status.INVALID out; }
    out.append(s);
    return out;
}

u8[.] firstLong(string[:] words) {
    for (string w : words) {
        u8[..>] out = [];
        out.append(w);
        if (out.len > 3) { return out; }
    }
    return "none";
}

<T> T[..>] doubled(T[:] xs) {
    T[..>] out = [];
    for (T x : xs) { out +> x; out +> x; }
    return out;
}

interface Render { u8[.] render(); }
class Box implements Render {
    string label;
    u8[.] render() {
        u8[..>] out = [];
        out +> '[';
        out.append(label);
        out +> ']';
        return out;
    }
}

class Pieces {
    i64 n = 0;
    mut u8[.] next() {
        n++;
        if (n > 3) { return #status.END ""; }
        u8[..>] out = [];
        for (i64 i = 0; i < n; i++) { out +> 'x'; }
        return out;
    }
}

void main() {
    u8[.] a = word("hi");
    u8[.] b = twice("yo");
    u8[.] c = thrice("ok");
    println("${a} ${b} ${c} ${word("t1")}${word("t2")}");
    u8[..>] x = [];
    x.append("abc");
    x = rev(x);
    println("assigned ${x}");
    for (i64 how = 0; how <= 4; how++) {
        u8[.] p = pick("hello", how);
        print("${p} ");
    }
    println("");
    u8[.] ok @e1 = check("fine");
    u8[.] bad @e2 = check("");
    println("${ok} ${e1} '${bad}' ${e2}");
    string[..>] ws = ["a", "bb", "cccc", "ddddd"];
    u8[.] fl = firstLong(ws);
    println("first long ${fl}");
    i64[..>] nums = [1, 2, 3];
    i64[..>] dd = doubled(nums);
    println("doubled ${dd.len} ${dd[0]} ${dd[5]}");
    Box b1 = new Box("one");
    Box b2 = new Box("two");
    Render& r1 = b1;
    Render& r2 = b2;
    println("${r1.render()}${r2.render()}");
    u8[.] kept = r1.render();
    println("kept ${kept}");
    Pieces ps = new Pieces();
    while (u8[.] p : ps.next()) { print("${p} "); }
    for (u8[.] p : new Pieces()) { print("<${p}>"); }
    println("");
    u8[..>] grow = word("g");
    grow.append("rows");
    println(grow);
}
"##,
        "hi! yo! ok!? t1!t2!
assigned cba
hello olleh ello literal other 
fine 0 '' 22
first long cccc
doubled 6 1 3
[one][two]
kept [one]
x xx xxx <x><xx><xxx>
g!rows
",
    );
}

/// Reads in one go return the text, built where the caller keeps it (STDLIB §1.3):
/// `File.readAll(path)`, `f.readAll()`, `fs.readLink(path)`, `path.cwd()` and
/// `stdin.readAll()`, also assigned to an array that exists. A failure gives an empty one.
#[test]
fn one_shot_reads_return_text() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-oneshot");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let exe = build(
        r##"import zink.io.*;

string at(u8[..>]& buf, string dir, string name) {
    i64 start = buf.len;
    buf.append(dir);
    buf +> '/';
    buf.append(name);
    return buf[start:];
}

void main(string[.] args) {
    u8[..>] names = [];
    string f = at(names, args[0], "f.txt");
    string l = at(names, args[0], "link");
    string missing = at(names, args[0], "missing");
    @_ = File.writeAll(f, "alpha\nbeta\n");
    @_ = fs.symlink("f.txt", l);
    u8[.] whole @e1 = File.readAll(f);
    u8[.] none @e2 = File.readAll(missing);
    File h @_ = File.open(f);
    @_ = h.seek(6);
    u8[.] rest @e3 = h.readAll();
    @_ = h.close();
    u8[.] target @e4 = fs.readLink(l);
    u8[.] gone @e5 = fs.readLink(missing);
    u8[.] here @e6 = path.cwd();
    println("whole ${whole.len} ${e1}, missing ${none.len} ${e2 == status.NOT_FOUND}, rest ${rest.trim()} ${e3}");
    println("link ${target} ${e4}, gone ${gone.len} ${e5 == status.NOT_FOUND}, cwd ${path.isAbsolute(here)} ${e6}");
    u8[.] input @e7 = stdin.readAll();
    println("stdin ${input.len} ${e7}: ${input.trim()}");
    u8[..>] again = [];
    again.append("old");
    again = stdin.readAll();
    println("again ${again.len}");
}
"##,
    );
    use std::io::Write;
    let mut child = Command::new(&exe)
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"from stdin\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "whole 11 0, missing 0 true, rest beta 0
link f.txt 0, gone 0 true, cwd true 0
stdin 11 0: from stdin
again 0
"
    );
}

// ---------------------------------------------------------------- pools and streams

/// `pool<T>` (DESIGN §3.5, STDLIB §7.5): add, get, free, a stale handle failing with
/// MISSING while a stale reference still reads a value of the type, a freed slot reused,
/// for-each over the live slots by reference and by value, `len`, and `clear`.
#[test]
fn pools() {
    prints(
        r##"class Conn {
    i64 fd;
    string name;
}

void main() {
    pool<Conn> conns = [];
    Handle<Conn> a = conns.add(new Conn(3, "a"));
    Handle<Conn> b = conns.add(new Conn(4, "b"));
    Handle<Conn> c = conns.add(new Conn(5, "c"));
    println("len ${conns.len}");
    Conn& cb @_ = conns.get(b);
    cb.fd = 40;
    u8 f1 = @conns.free(b);
    u8 f2 = @conns.free(b);
    Conn& stale @gone = conns.get(b);
    println("free ${f1} again ${f2 == status.MISSING}, get freed ${gone == status.MISSING}, stale still reads ${stale.fd}");
    Handle<Conn> d = conns.add(new Conn(6, "d"));
    Conn& dd @e = conns.get(d);
    println("reused ${dd.name} ${e}, old handle ${b == d}, same ${d == d}, stale reads ${stale.name}");
    for (Conn& x : conns) { print("${x.fd}:${x.name} "); }
    println("");
    @_ = conns.free(a);
    for (Conn x : conns) { print("${x.name} "); }
    println("len ${conns.len}");
    conns.clear();
    Conn& after @ce = conns.get(c);
    println("cleared ${conns.len} ${ce == status.MISSING}");
    Handle<Conn> e1 = conns.add(new Conn(7, "e"));
    Handle<Conn> e2 = conns.add(new Conn(8, "f"));
    Conn& g1 @_ = conns.get(e1);
    Conn& g2 @_ = conns.get(e2);
    println("after clear ${g1.name}${g2.name} len ${conns.len}");
}
"##,
        "len 3
free 0 again true, get freed true, stale still reads 40
reused d 0, old handle false, same true, stale reads d
3:a 6:d 5:c 
d c len 2
cleared 0 true
after clear ef len 2
",
    );
}

/// stdin, stdout and stderr are `File`s (STDLIB §2.1): writes through them stay in order
/// with print, stdout.flush() works, and a copy of stdout writes there too.
#[test]
fn standard_streams_are_files() {
    let r = run(
        r##"import zink.io.*;

void main() {
    println("1 println");
    @_ = stdout.write("2 stdout.write\n");
    errprintln("3 errprintln");
    @_ = stderr.println("4 stderr.println");
    @_ = stdout.println("5 stdout.println");
    print("6 print");
    u8 f = @stdout.flush();
    println(" flushed ${f}");
    File out = stdout;
    @_ = out.println("7 through a copy");
    println("terminal ${stdin.isTerminal()} ${stdout.isTerminal()}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "1 println\n2 stdout.write\n5 stdout.println\n6 print flushed 0\n7 through a copy\nterminal false false\n"
    );
    assert_eq!(r.stderr, "3 errprintln\n4 stderr.println\n");
}

/// cachesim: an LRU cache as a root holding a pool of nodes linked through references into
/// it, and a hash map of handles, reading a trace from a file or from stdin.
#[test]
fn cachesim_example_runs() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-cachesim");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let trace = dir.join("trace.txt");
    std::fs::write(&trace, "5\n6\n5\n7\n5\n8\n6\nx\n").unwrap();
    let exe = example("cachesim");
    let expected = "capacity  2\naccesses  7\nhits      2 (28.57%)\nmisses    5\n";
    let r = exec(&exe, &["-c", "2", trace.to_str().unwrap()]);
    assert_eq!(r.stdout, expected, "{}", r.stderr);
    assert_eq!(r.stderr, "cachesim: skipped 1 lines that weren't keys\n");
    use std::io::Write;
    let mut child = Command::new(&exe)
        .args(["-c", "2"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"5\n6\n5\n7\n5\n8\n6\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

// ---------------------------------------------------------------- variable-size records

/// DESIGN §3.2's order book: records with inline text and an inline array of records,
/// built in place at the end of their array from nested literals, read through views,
/// looped over, changed through a reference, and rebuilt by assigning the variable.
#[test]
fn records_stored_inline() {
    prints(
        r##"class Item { u8[.*] sku; i32 qty; i32 cents; }
class Order { i32 id; u8[.*] customer; Item[.*] items; }

i64 total(Order o) {
    i64 t = 0;
    for (Item& it : o.items) { t += (i64) it.qty * (i64) it.cents; }
    return t;
}

void show(Order o) {
    println("order ${o.id} for ${o.customer}: ${o.items.len} items, ${total(o)} cents");
    for (Item& it : o.items) { println("  ${it.sku} x${it.qty} @ ${it.cents}"); }
}

void main() {
    Order[..>] book = [];
    book.push(new Order(1001, "alice", [new Item("SKU-441", 2, 1999), new Item("SKU-7", 1, 500)]));
    book +> new Order(1002, "bob", []);
    Order& third = book.push(new Order(1003, "christopher", [new Item("X", 10, 3)]));
    third.id = 2003;
    println("book ${book.len}");
    for (Order& o : book) { show(o); }
    Order single = new Order(7, "dee", [new Item("Y", 1, 1)]);
    show(single);
    single = new Order(8, "edward", []);
    show(single);
}
"##,
        "book 3
order 1001 for alice: 2 items, 4498 cents
  SKU-441 x2 @ 1999
  SKU-7 x1 @ 500
order 1002 for bob: 0 items, 0 cents
order 2003 for christopher: 1 items, 30 cents
  X x10 @ 3
order 7 for dee: 1 items, 1 cents
  Y x1 @ 1
order 8 for edward: 0 items, 0 cents
",
    );
}

/// A record inside a record, a `u8[.]` field (an 8-byte count), a field initializer, a
/// method changing a fixed field and one called through an interface, copies of records
/// into an array and into a field, interpolated text, a generic record, an array of
/// `u8[.]`, a build whose argument grows the array (built aside, REFERENCES §6 V4),
/// `clear`, and a record passed by value or as a temporary.
#[test]
fn records_in_depth() {
    prints(
        r##"interface Named { string name(); }

class Address { u8[.*] city; i32 zip; }
class Person implements Named {
    u8[.*] first;
    Address home;
    i32 age;
    u8[.] notes;
    i32 visits = 1;
    string name() { return first; }
    mut void older() { age++; }
}

class Tagged<T> { u8[.*] tag; T value; }

class Item { u8[.*] sku; i32 qty; }

i32 grow(Item[..>]& items) {
    items +> new Item("pushed during the build", 0);
    return 99;
}

void main() {
    Person p = new Person("ann", new Address("Oslo", 150), 30, "likes tea");
    p.older();
    println("${p.first} ${p.home.city} ${p.home.zip} ${p.age} '${p.notes}' ${p.visits}");
    Named& n = p;
    println("named ${n.name()}");

    Person[..>] people = [];
    people +> p;
    people +> new Person("bo", new Address("Rome", 100), 41, "");
    people +> new Person("cy-${p.age}", p.home, 5, p.notes);
    for (Person& q : people) { print("${q.first}/${q.home.city}/${q.age}/${q.notes.len} "); }
    println("");

    Tagged<i64> t = new Tagged<i64>("count", 42);
    Tagged<string> s = new Tagged<string>("word", "hello");
    println("${t.tag}=${t.value} ${s.tag}=${s.value}");

    u8[.][..>] lines = [];
    lines +> "first line";
    lines +> "second";
    i64 total = 0;
    for (u8[.] l : lines) { total += l.len; print("[${l}]"); }
    println(" ${total}");

    Item[..>] items = [];
    items +> new Item("a", 1);
    items +> new Item("b", grow(items));
    for (Item& it : items) { print("${it.sku}:${it.qty} "); }
    println("${items.len}");
    items.clear();
    items +> new Item("again", 2);
    for (Item& it : items) { println("${it.sku} ${it.qty} ${items.len}"); }

    Person copy = p;
    copy.older();
    println("copy ${copy.age} original ${p.age}");
}
"##,
        "ann Oslo 150 31 'likes tea' 1
named ann
ann/Oslo/31/9 bo/Rome/41/0 cy-31/Oslo/5/9 
count=42 word=hello
[first line][second] 16
a:1 pushed during the build:0 b:99 3
again 2 1
copy 32 original 31
",
    );
    prints(
        r##"class Order { i32 id; u8[.*] customer; }

i64 who(Order o) { return o.customer.len; }

void main() {
    Order o = new Order(1, "alice");
    println("${who(o)}");
    o = new Order(2, "alexander");
    string name = o.customer;
    println("${name} ${o.id}");
    println("${who(new Order(3, "temporary"))}");
}
"##,
        "5\nalexander 2\n9\n",
    );
}

/// Constructors of a record's own: computing its fields, leaving one to its initializer,
/// delegating with `this.new`, and failing, which leaves the zero record. Records returned
/// by functions and through an interface, built where they're kept (DESIGN §3.3): into a
/// variable, an array, another record and a parameter, through two levels of `return`, and
/// from a parameter's field.
#[test]
fn record_constructors_and_returns() {
    prints(
        r##"interface Maker { Item make(i32 n); }

class Item {
    u8[.*] sku;
    i32 qty;
    u8[.*] note = "none";
    u8[.*] origin;

    // Computes its fields; leaves `note` to its initializer.
    new(string line) {
        (string code, string rest) = line.splitFirst(":");
        i32 n @_ = i32.parse(rest.trim());
        qty = n;
        this.sku = code.trim().toUpper();
        origin = "parsed";
    }

    new(string sku, i32 qty) {
        this.new("${sku}:${qty}");
    }

    new(string sku, i32 qty, string note) {
        this.sku = sku;
        this.qty = qty;
        this.note = note;
        if (qty < 0) { return #status.INVALID; }
        this.origin = "checked";
    }
}

class Order { i32 id; Item first; Item[.*] rest; }

Item make(string sku) { return new Item(sku, 3); }

Item built(string sku) {
    Item it = new Item(sku, 4, "built");
    it.qty += 1;
    return it;
}

Item pickFirst(Order o) { return o.first; }

Item twice(string sku) { return make(sku); }

class Factory implements Maker {
    Item make(i32 n) { return new Item("F${n}", n, "factory"); }
}

void show(Item it) { print("[${it.sku} ${it.qty} ${it.note} ${it.origin}]"); }

void main() {
    Item a = new Item(" abc : 7 ");
    show(a);
    Item b = new Item("xyz", 2);
    show(b);
    Item bad @err = new Item("neg", -1, "oops");
    show(bad);
    println(" ${err}");

    Item m = make("m1");
    Item k = built("k1");
    Item t = twice("t1");
    show(m); show(k); show(t);
    println("");

    Item[..>] items = [];
    items +> make("in-array");
    items +> built("in-array-too");
    for (Item& it : items) { show(it); }
    println("");

    Order o = new Order(1, make("first"), [built("r1"), make("r2")]);
    show(o.first);
    for (Item& it : o.rest) { show(it); }
    show(pickFirst(o));
    println("");

    Factory f = new Factory();
    Maker& mk = f;
    Item fi = mk.make(9);
    show(fi);
    show(mk.make(10));
    println(" ${make("len").sku.len}");
}
"##,
        "[ABC 7 none parsed][XYZ 2 none parsed][ 0  ] 22
[M1 3 none parsed][k1 5 built checked][T1 3 none parsed]
[IN-ARRAY 3 none parsed][in-array-too 5 built checked]
[FIRST 3 none parsed][r1 5 built checked][R2 3 none parsed][FIRST 3 none parsed]
[F9 9 factory checked][F10 10 factory checked] 3
",
    );
    // A recursive function passes where to build the record down to the bottom.
    prints(
        r##"class Item { u8[.*] sku; i32 qty; }


Item chain(i32 n) {
    if (n == 0) { return new Item("bottom", 0); }
    return chain(n - 1);
}

void main() {

    Item c = chain(5);
    println(c.sku);
}
"##,
        "bottom\n",
    );
}

// ---------------------------------------------------------------- the rest of the v1 library

/// zink.time (STDLIB §5.3): Duration's units and human text, Timestamp to calendar fields
/// and RFC 3339, parsing with offsets, date-only and time-only forms and a leap second,
/// INVALID for a bad date, weekdays, a negative timestamp, sleeping and the clocks. The
/// calendar code agrees with Python's datetime over 5,000 random instants.
#[test]
fn zink_time() {
    prints(
        r##"import zink.time.*;

void main() {
    println("${Duration.ns(850).human()} ${Duration.us(1500).human()} ${Duration.ms(350).human()} ${Duration.ms(1250).human()} ${Duration.seconds(3).human()} ${Duration.seconds(427).human()} ${Duration.minutes(123).human()} ${Duration.ms(-1500).human()}");
    Timestamp t = Timestamp.fromUnix(1795512600);
    println("${t.iso()} ${t.unixSeconds()}");
    DateTime d = t.utc();
    println("${d.year}-${d.month}-${d.day} ${d.weekday()}");
    DateTime p @e1 = DateTime.parse("2026-11-18T09:30:00.25+01:30");
    Timestamp pt @e2 = p.toTimestamp();
    println("${e1} ${p.iso()} ${pt.iso()} ${e2}");
    DateTime dateOnly @e3 = DateTime.parse("2024-02-29");
    DateTime timeOnly @e4 = DateTime.parse("23:59:60.123");
    DateTime bad @e5 = DateTime.parse("2023-02-29");
    Timestamp none @e6 = timeOnly.toTimestamp();
    println("${dateOnly.iso()} ${e3} ${timeOnly.iso()} ${e4} ${e5} ${e6}");
    Timestamp old = Timestamp.fromUnix(-1);
    println("${old.iso()} ${Timestamp.fromUnix(0).utc().weekday()}");
    Instant a = time.monotonic();
    time.sleep(Duration.ms(20));
    Duration took = a.elapsed();
    println("slept ${took.toMs() >= 20} ${took.toMs() < 500}");
    println("now ${time.now().utc().year >= 2026}");
}
"##,
        "850ns 1.5ms 350ms 1.25s 3s 7m07s 2h03m -1.5s
2026-11-24T09:30:00Z 1795512600
2026-11-24 2
0 2026-11-18T09:30:00.25+01:30 2026-11-18T08:00:00.25Z 0
2024-02-29 0 23:59:60.123 0 22 22
1969-12-31T23:59:59Z 4
slept true true
now true
",
    );
}

/// env (STDLIB §2.3): get, has, set (a view from before keeping the old value), INVALID
/// names, unset and all().
#[test]
fn environment() {
    prints(
        r##"void main() {
    string home @e1 = env.get("HOME");
    string none @e2 = env.get("ZINK_SURELY_UNSET");
    println("${home.len > 0} ${e1} ${e2 == status.MISSING} ${env.has("PATH")}");
    @_ = env.set("ZINK_T", "one");
    string v1 @_ = env.get("ZINK_T");
    @_ = env.set("ZINK_T", "two");
    string v2 @_ = env.get("ZINK_T");
    println("${v1} ${v2} ${@env.set("", "x")} ${@env.set("a=b", "x")}");
    env.unset("ZINK_T");
    i64 n = 0;
    for (EnvVar v : env.all()) { if (v.name == "ZINK_T") { n++; } }
    println("after unset ${n} ${env.has("ZINK_T")}");
}
"##,
        "true 0 true true\none two 22 22\nafter unset 0 false\n",
    );
}

/// zink.os (STDLIB §5.1, §5.2): running a program and capturing its output, an exit code, a
/// signal, NOT_FOUND, a Command with arguments, a working directory, environment changes,
/// input and stderr captured, a timeout, a spawned child killed, which, pid, name,
/// term.size off a terminal, and exec.
#[test]
fn zink_os() {
    let r = run(
        r##"import zink.os.*;
import zink.time.*;

void main(string[.] args) {
    u8[..>] out = [];
    Exit e @err = process.run("echo", ["hello", "two words"], out);
    print("run ${err} ${e.code} ${e.ok()} out=${out}");
    u8[..>] none = [];
    Exit f @_ = process.run("sh", ["-c", "exit 3"], none);
    Exit g @_ = process.run("sh", ["-c", "kill -TERM $$"], none);
    Exit h @nf = process.run("zink-surely-missing", [], none);
    println("exit ${f.code} ${f.ok()}, signal ${g.signal}, missing ${nf == status.NOT_FOUND}");

    Command c = new Command("sh");
    c.arg("-c");
    c.arg("pwd; echo \"$GREETING\"; echo [$UNSET_ME]; tr a-z A-Z; echo err >&2; exit 5");
    c.cwd = "/tmp";
    c.setEnv("GREETING", "hi there");
    c.setEnv("UNSET_ME", "x");
    c.unsetEnv("UNSET_ME");
    c.input = "fed through stdin\n";
    u8[..>] o2 = [];
    u8[..>] e2 = [];
    Exit r2 @_ = c.outputBoth(o2, e2);
    print("command ${r2.code}\n${o2}stderr ${e2}");

    Command slow = new Command("sleep");
    slow.arg("5");
    slow.timeout = Duration.ms(100);
    Instant t0 = time.monotonic();
    Exit s @timeout = slow.run();
    println("timeout ${timeout == status.TIMEOUT} after ${t0.elapsed().toMs() < 2000} signal ${s.signal}");

    Command bg = new Command("sleep");
    bg.arg("30");
    Child ch @_ = bg.spawn();
    @_ = ch.kill();
    Exit w @_ = ch.wait();
    println("spawned and killed: signal ${w.signal}");

    u8[.] sh @_ = process.which("sh");
    u8[.] nope @wn = process.which("zink-surely-missing");
    println("which ${sh.endsWith("/sh")} ${wn == status.NOT_FOUND}, pid ${process.pid() > 0}, name ${process.name().len > 0}");
    (i64 cols, i64 rows) @nt = term.size();
    println("term ${nt == status.NOT_TERMINAL}");
    if (args.len > 0) {
        u8 xe = @process.exec("echo", ["exec replaced the process"]);
        println("exec failed ${xe}");
    }
}
"##,
        &["exec"],
    );
    assert_eq!(
        r.stdout,
        "run 0 0 true out=hello two words
exit 3 false, signal 15, missing true
command 5
/tmp
hi there
[]
FED THROUGH STDIN
stderr err
timeout true after true signal 9
spawned and killed: signal 15
which true true, pid true, name true
term true
exec replaced the process
",
        "{}",
        r.stderr
    );
}

/// zink.random (STDLIB §8.2): xoshiro256** seeded by SplitMix64, nextF64, Lemire's
/// unbiased range for small, unsigned and 128-bit spans, an even spread, and the kernel's
/// random bytes. The numbers are what a Python model of the same algorithms gives.
#[test]
fn zink_random() {
    prints(
        r##"import zink.random.*;

void main() {
    Rng r = random.seeded(42);
    for (i64 i = 0; i < 5; i++) { print("${r.nextU64()} "); }
    println("");
    Rng f = random.seeded(7);
    println("${f.nextF64()} ${f.nextF64()}");
    Rng g = random.seeded(99);
    for (i64 i = 0; i < 6; i++) { print("${g.range(-3, 4)} "); }
    for (i64 i = 0; i < 3; i++) { print("${g.range((u8) 10, (u8) 250)} "); }
    print("${g.range((i128) -100000000000000000000000, (i128) 100000000000000000000000)} ");
    println("");
    i64[..>] counts = [0, 0, 0, 0, 0, 0];
    Rng h = random.seeded(1);
    for (i64 i = 0; i < 600000; i++) { counts[h.range(0, 6)] += 1; }
    bool even = true;
    for (i64 c : counts) { if (c < 99000 || c > 101000) { even = false; } }
    println("even ${even}");
    u8[..>] bytes = [];
    random.secureBytes(bytes, 16);
    Rng os = random.fromOs();
    println("secure ${bytes.len} ${random.secureU64() != random.secureU64()} ${os.chance(1.0)} ${os.chance(0.0)}");
}
"##,
        "1546998764402558742 6990951692964543102 12544586762248559009 17057574109182124193 18295552978065317476 
0.7005764821796896 0.2787512294737843
-1 0 -1 2 2 -2 76 24 213 31889431257593731978611 
even true
secure 16 true true false
",
    );
}

/// zink.hash, zink.encoding, ansi, math.roundToI64 and the bit methods (STDLIB §6.2, §8):
/// the values are Python's hashlib, zlib and base64 ones.
#[test]
fn hashing_encoding_colors_and_bits() {
    prints(
        r##"import zink.hash.*;
import zink.encoding.*;
import zink.cli.*;

void main() {
    string t = "The quick brown fox jumps over the lazy dog";
    println("${hash.fnv1a(t)} ${hash.crc32(t)} ${hash.sha2_256(t).hex()}");
    Sha2_256 h = new Sha2_256();
    h.update("The quick brown ");
    h.update("fox jumps over the lazy dog");
    Crc32 c = new Crc32();
    c.update("The quick brown ");
    c.update("fox jumps over the lazy dog");
    println("${h.finish().hex()} ${c.finish()}");
    u8[..>] raw = [];
    raw +> 0xfb;
    raw +> 0xff;
    raw +> 0xfe;
    println("${t.hex()} ${base64.encode(t)} ${base64.encodeUrl(raw)} ${base64.encode(raw)}");
    u8[..>] back = [];
    @_ = base64.decodeUrl("-__-", back);
    u8[..>] hb = [];
    @_ = hex.decode("DEADbeef", hb);
    println("${back == raw} ${hb.hex()} ${@hex.decode("abc", hb)} ${@base64.decode("QR==", hb)}");
    Colors piped = ansi.colors(stdout);
    Colors on = ansi.always();
    println("[${piped.red}plain${piped.reset}] [${on.green}${on.bold}x${on.reset}]");
    i64 r1 @e1 = math.roundToI64(2.5);
    i64 r2 @e2 = math.roundToI64(0.0 / 0.0);
    u64 bits = 0x8000000000000001;
    println("${r1} ${e1} ${r2} ${e2} ${bits.rotateLeft(1)} ${bits.leadingZeros()} ${((u16) 0x1234).reverseBytes()} ${(64).isPowerOf2()} ${(-64).isPowerOf2()}");
}
"##,
        "17580284887202820368 1095738169 d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592
d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592 1095738169
54686520717569636b2062726f776e20666f78206a756d7073206f76657220746865206c617a7920646f67 VGhlIHF1aWNrIGJyb3duIGZveCBqdW1wcyBvdmVyIHRoZSBsYXp5IGRvZw== -__- +//+
true deadbeef 22 22
[plain] [\u{1b}[32m\u{1b}[1mx\u{1b}[0m]
3 0 0 34 3 0 13330 true false
",
    );
}

/// zink.csv (STDLIB §9.1): quoted separators, doubled quotes, a blank line, spaces kept
/// and quoted on the way out, a quoted line break, \r\n, and where a bad file fails. 2,000
/// random rows round-trip through Python's csv module and back.
#[test]
fn zink_csv() {
    let exe = build(
        r##"import zink.csv.*;
import zink.data.*;

void main() {
    u8[.] text @_ = stdin.readAll();
    CsvReader r = new CsvReader(text);
    u8[..>] strings = [];
    string[..~] fields = [];
    u8[..>] out = [];
    CsvWriter w = new CsvWriter(out);
    while (true) {
        u8 st = @r.next(fields, strings);
        if (st == status.END) { break; }
        if (st != 0) {
            ParseError e = r.error();
            println("error ${e.code} line ${e.line} column ${e.column}: ${e.message}");
            return;
        }
        w.writeRow(fields);
    }
    print(out);
}
"##,
    );
    let feed = |input: &str| {
        use std::io::Write;
        let mut child = Command::new(&exe)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned()
    };
    assert_eq!(
        feed("name,note\n\"a, b\",\"say \"\"hi\"\"\"\n\nplain, spaced \n\"multi\nline\",x\r\nlast"),
        "name,note\n\"a, b\",\"say \"\"hi\"\"\"\n\nplain,\" spaced \"\n\"multi\nline\",x\nlast\n"
    );
    assert_eq!(
        feed("a,\"b\nc"),
        "error 22 line 1 column 3: this quote is never closed\n"
    );
    assert_eq!(
        feed("a,\"b\"c,d\n"),
        "error 22 line 1 column 6: text after a closing quote\n"
    );
}

/// fs.walk (STDLIB §4.3): depth-first from the root, skip(), links not followed, and
/// followed with a loop back to an open directory reported as LOOP.
#[test]
fn walking_a_tree() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-walk");
    let _ = std::fs::remove_dir_all(&dir);
    let t = dir.join("tree");
    std::fs::create_dir_all(t.join("a/b")).unwrap();
    std::fs::create_dir_all(t.join(".git/objects")).unwrap();
    std::fs::create_dir_all(t.join("c")).unwrap();
    std::fs::write(t.join("a/one.zn"), "1").unwrap();
    std::fs::write(t.join("a/b/two.zn"), "22").unwrap();
    std::fs::write(t.join(".git/objects/obj"), "x").unwrap();
    std::fs::write(t.join("c/three.txt"), "3").unwrap();
    std::os::unix::fs::symlink("../a", t.join("c/link")).unwrap();
    std::os::unix::fs::symlink("..", t.join("a/b/up")).unwrap();
    let exe = build(
        r##"import zink.io.*;

void main(string[.] args) {
    u8[..~] buf = [];
    Walker w = fs.walk(args[0], buf);
    w.followLinks = args.len > 1;
    u8[..>] lines = [];
    while (WalkEntry e : w.next()) {
        if (e.isDir && e.name == ".git") { w.skip(); continue; }
        lines.append("${e.depth} ${e.name} ${e.isDir} ${e.isLink} ${e.err}\n");
    }
    print(lines);
}
"##,
    );
    let sorted = |args: &[&str]| {
        let mut v: Vec<String> = exec(&exe, args).stdout.lines().map(String::from).collect();
        v.sort();
        v
    };
    let root = t.to_str().unwrap();
    assert_eq!(
        sorted(&[root]),
        [
            "0 tree true false 0",
            "1 a true false 0",
            "1 c true false 0",
            "2 b true false 0",
            "2 link false true 0",
            "2 one.zn false false 0",
            "2 three.txt false false 0",
            "3 two.zn false false 0",
            "3 up false true 0",
        ]
    );
    assert_eq!(
        sorted(&[root, "follow"]),
        [
            "0 tree true false 0",
            "1 a true false 0",
            "1 c true false 0",
            "2 b true false 0",
            "2 link true true 0",
            "2 one.zn false false 0",
            "2 three.txt false false 0",
            "3 b true false 0",
            "3 one.zn false false 0",
            "3 two.zn false false 0",
            "3 up true true 40",
            "4 two.zn false false 0",
            "4 up true true 40",
        ]
    );
}

/// A File's writes are buffered: position() counts what's buffered, close() writes it,
/// and a program that stops as a bug with the file open still writes it out.
#[test]
fn file_writes_are_buffered() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zink-wbuf");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let exe = build(
        r##"import zink.io.*;

void main(string[.] args) {
    File f @_ = File.create(args[0]);
    for (i64 i = 0; i < 100000; i++) { @_ = f.println("line ${i}"); }
    i64 at @_ = f.position();
    @_ = f.write("tail");
    if (args.len > 1) {
        // A status nothing reads stops the program, with the file still open.
        i64[..~] none = [];
        i64 x = none.pop();
    }
    @_ = f.close();
    println("position ${at}");
}
"##,
    );
    let a = dir.join("a.txt");
    let r = exec(&exe, &[a.to_str().unwrap()]);
    assert_eq!(r.stdout, "position 1088890\n");
    let text = std::fs::read_to_string(&a).unwrap();
    assert_eq!(text.matches('\n').count(), 100000);
    assert!(text.ends_with("line 99999\ntail"));
    let b = dir.join("b.txt");
    let r = exec(&exe, &[b.to_str().unwrap(), "stop"]);
    assert_eq!(r.code, 1);
    assert!(
        std::fs::read_to_string(&b)
            .unwrap()
            .ends_with("line 99999\ntail")
    );
}

/// SHA-2 and SHA-3 (STDLIB §8.3): all twelve on nothing, "abc" and 1,000 bytes, SHAKE
/// past one block of output, and in 37-byte pieces the same as all at once. The values
/// are Python's hashlib; random data of every padding and block boundary agrees too.
#[test]
fn sha2_and_sha3() {
    prints(
        r##"import zink.hash.*;

void all(string t) {
    println("${hash.sha2_224(t).hex()} ${hash.sha2_256(t).hex()}");
    println("${hash.sha2_384(t).hex()} ${hash.sha2_512(t).hex()}");
    println("${hash.sha2_512_224(t).hex()} ${hash.sha2_512_256(t).hex()}");
    println("${hash.sha3_224(t).hex()} ${hash.sha3_256(t).hex()}");
    println("${hash.sha3_384(t).hex()} ${hash.sha3_512(t).hex()}");
    u8[.] a = hash.shake_128(t, 200);
    u8[.] b = hash.shake_256(t, 5);
    println("${a.hex()} ${b.hex()}");
}

void main() {
    u8[..>] m = [];
    for (i64 i = 0; i < 1000; i++) {
        m +> (u8) (i * 7 % 251);
    }
    all("");
    all("abc");
    all(m);
    // In pieces, the same as all at once; finish starts the object over.
    Sha2_512 h = new Sha2_512();
    Sha3_384 k = new Sha3_384();
    Shake_128 x = new Shake_128();
    for (i64 i = 0; i < 1000; i += 37) {
        i64 j = i + 37 < 1000 ? i + 37 : 1000;
        h.update(m[i:j]);
        k.update(m[i:j]);
        x.update(m[i:j]);
    }
    u8[.] xs = x.finish(200);
    u8[.] xo = hash.shake_128(m, 200);
    println("${h.finish() == hash.sha2_512(m)} ${k.finish() == hash.sha3_384(m)} ${xs == xo}");
    println("${h.finish() == hash.sha2_512("")} ${x.finish(0).len}");
}
"##,
        "d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e
6ed0dd02806fa89e25de060c19d3ac86cabb87d6a0ddd05c333b84f4 c672b8d1ef56ed28ab87c3622c5114069bdd3ad7b8f9737498d0c01ecef0967a
6b4e03423667dbb73b6e15454f0eb1abd4597f9a1b078e3f5b5a6bc7 a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a
0c63a75b845e4f7d01107d852e4c2485c51a50aaaa94fc61995e71bbee983a2ac3713831264adb47fb6bd1e058d5f004 a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a615b2123af1f5f94c11e3e9402c3ac558f500199d95b6d3e301758586281dcd26
7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef263cb1eea988004b93103cfb0aeefd2a686e01fa4a58e8a3639ca8a1e3f9ae57e235b8cc873c23dc62b8d260169afa2f75ab916a58d974918835d25e6a435085b2badfd6dfaac359a5efbb7bcc4b59d538df9a04302e10c8bc1cbf1a0b3a5120ea17cda7cfad765f5623474d368ccca8af0007cd9f5e4c849f167a580b14aabdefaee7eef47cb0fca9767be1fda69419dfb927e9df07348b196691abaeb580b32def58538b8d23f877 46b9dd2b0b
23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7 ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f
4634270f707b6a54daae7530460842e20e37ed265ceee9a43e8924aa 53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23
e642824c3f8cf24ad09234ee7d3c766fc9a3a5168d0c94ad73b46fdf 3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532
ec01498288516fc926459f58e2c6ad8df9b473cb0fc08c2596da7cf0e49be4b298d88cea927ac7f539f1edf228376d25 b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0
5881092dd818bf5cf8a3ddb793fbcba74097d5c526a6d35f97b83351940f2cc844c50af32acd3f2cdd066568706f509bc1bdde58295dae3f891a9a0fca5783789a41f8611214ce612394df286a62d1a2252aa94db9c538956c717dc2bed4f232a0294c857c730aa16067ac1062f1201fb0d377cfb9cde4c63599b27f3462bba4a0ed296c801f9ff7f57302bb3076ee145f97a32ae68e76ab66c48d51675bd49acc29082f5647584e6aa01b3f5af057805f973ff8ecb8b226ac32ada6f01c1fcd4818cb006aa5b4cd 4833666013
b3bb83df5b19419d6efee61258cdd7bee0b86acaba1f71c6d07f9c08 59425e4412e296fc74736673ce067027f384203f59c0d2c3e6be7b13347b3ffc
f1417a0e1c0e48cb613e3d98e2ecc4326a79f5fcb5d1bfb0f4b2461ebe45971161f3e0e6e4cfbdec32e6273a0bd56cf6 7e658e1b50b8375e8ffe4c26591de6ea5c387436a5169172ea07649fc85e7bc989471fad8307cb20b5bf2785bbfad2ef47945e5558c3be23aa8a08d7bae3e7d0
bdb28b8d0b9716e3f0a0029e315414830c1a09e0ca62ee9bc5677cc4 e0de432912cc5bf2848384167bc36eefe1b66fd192acb08fb820b886420fc8b3
5ba166a036c528a0d952f1c596c68f48807908c375835e69fb484d69 5fb531fe026618353eb601c3b227d68d6f935b8fb59177a76ad484ada72b7e32
4a399833cf8524e10a3097c193b22edc5fa474435ba525169af5322d608986a2e3ced0ec121211971a74294a573ba777 459d9fbc2ed3407fa9a30834aa10d1554dfb51e98fe77434c58f52ae0bba671f9606a5f4829ee599433d3fff0257bc9aeaeaeee7cd2eed0a1024cd3b04e2e517
5c309506792c1ac87cd838b0f16ee986e27fa28e6d936d8fd9004c33084bb616b90c12e42cd9e8f584c8be3b16a1b58212c6cdca5f063f19a076ce391062568747dbb1b0c1dbf41659b8ef1ced99fa99cc7883ee4aaaa509b5e0a078c9466fa27a11d55793dcd1d8a90eb4dd0ba8afcff315314f58efa129e8b36ee4e080b317f083f07ab8913ed2f4a2fb9426b3004c0a907a9f8c778546616ad8e757c293a6667ec87dcb4788f72a3cbcadb1aeccae711b80c130927e361cf040e2b3aaa7d9186bf7e718eb9d87 94156ae189
true true true
true 0
",
    );
}

/// An argument value a function can't take fails with INVALID and gives the zero value
/// (STDLIB §1.3 rule 8): an empty range, a negative SHAKE length (the object is left as it
/// was), a negative count of random bytes, clamp's bounds the wrong way round, a find
/// start outside the text, and a chunk or window size below 1, whose iterator gives nothing.
#[test]
fn improper_arguments_fail_with_invalid() {
    prints(
        r##"import zink.hash.*;
import zink.random.*;

void main() {
    Rng r = random.seeded(1);
    i64 a @e1 = r.range(5, 1);
    u8 b @e2 = r.range((u8) 3, (u8) 3);
    i64 c @e3 = r.range(1, 7);
    u8[.] s @e4 = hash.shake_128("abc", -1);
    Shake_256 h = new Shake_256();
    h.update("abc");
    u8[.] t1 @e5 = h.finish(-5);
    u8[.] t2 @e6 = h.finish(4);
    u8[..>] k = [];
    u8 e7 = @random.secureBytes(k, -3);
    i64 cl @e8 = clamp(5, 10, 1);
    f64 cf @e9 = clamp(2.5, 0.0, 1.0);
    i64 f1 @e10 = "hello".find("l", 9);
    i64 f2 @e11 = "hello".find("l", -1);
    i64 f3 @e12 = "hello".find("l", 3);
    i64 f4 @e13 = "hello".find("", 5);
    println("${a} ${e1} ${b} ${e2} ${c > 0} ${e3} ${s.len} ${e4} ${t1.len} ${e5} ${t2.hex()} ${e6} ${k.len} ${e7}");
    println("${cl} ${e8} ${cf} ${e9} ${f1} ${e10} ${f2} ${e11} ${f3} ${e12} ${f4} ${e13}");
    i64[..>] xs = [1, 2, 3];
    i64 n = 0;
    ChunkIterator<i64> ci @e14 = xs.chunks(0);
    while (i64[:] part : ci.next()) { n++; }
    WindowIterator<i64> wi @e15 = xs.windows(-1);
    while (i64[:] w : wi.next()) { n++; }
    println("${n} ${e14} ${e15}");
}
"##,
        "0 22 0 22 true 0 0 22 0 22 48336660 0 0 22\n0 22 1.0 0 0 22 0 22 3 0 5 0\n0 22 22\n",
    );
}

/// `repeat` is `zink.lang`'s `TextMethods.repeat`, so it can fail: INVALID and no text for
/// a negative count. It still works in interpolation and as an argument.
#[test]
fn repeat_fails_for_a_negative_count() {
    prints(
        r##"void main() {
    u8[.] a = "ab".repeat(3);
    u8[.] b @err = "ab".repeat(-2);
    u8 e2 = @"x".repeat(0);
    println("[${a}] [${b}] ${err} ${e2} [${"-".repeat(5)}] ${"=".repeat(4).len}");
    string s = "xy";
    u8[..>] grow = [];
    grow.append(s.repeat(2));
    println("${grow}");
}
"##,
        "[ababab] [] 22 0 [-----] 4\nxyxy\n",
    );
}

/// A call that fails stops the program when nothing reads its status (DESIGN §7.6), at
/// the call's line, naming it and its status, and for a function of the program's own,
/// where it returned the status: in a declaration, inside `${...}`, as a statement, in the
/// library, and for an option `Args` never declared. `@err`, `@_` and `@` read it.
#[test]
fn an_unread_failure_stops_the_program() {
    let exe = build(
        r##"import zink.hash.*;
import zink.cli.*;

i64 half(i64 n) {
    if (n % 2 != 0) {
        return #status.INVALID 0;
    }
    return n / 2;
}

void main(string[.] args) {
    i64 a = half(4);
    i64 b @err = half(3);
    i64 c @_ = half(5);
    u8 s = @half(1);
    println("${a} ${b} ${err} ${c} ${s} ${@half(2)}");
    if (args[0] == "own") { i64 d = half(7); }
    if (args[0] == "interp") { println("${half(9)}"); }
    if (args[0] == "lib") { u8[.] h = hash.shake_256("abc", -1); }
    if (args[0] == "stmt") { half(11); }
    if (args[0] == "typo") {
        Args cli = new Args("t", "");
        cli.flag('n', "number", "show numbers");
        @_ = cli.parse(args[1:]);
        println("given ${cli.has("number")}");
        println("given ${cli.has("nmber")}");
    }
    println("end");
}
"##,
    );
    let first = "2 0 22 0 22 0\n";
    let r = exec(&exe, &["ok"]);
    assert_eq!((r.stdout.as_str(), r.code), ("2 0 22 0 22 0\nend\n", 0));
    let own = "    `half` returned it at prog.zn:6\n";
    for (arg, line, what, more) in [
        ("own", 17, "half", own),
        ("interp", 18, "half", own),
        ("lib", 19, "shake_256", ""),
        ("stmt", 20, "half", own),
        ("typo", 26, "has", ""),
    ] {
        let r = exec(&exe, &[arg]);
        assert_eq!(r.code, 1, "{}", arg);
        assert!(r.stdout.starts_with(first), "{}: {}", arg, r.stdout);
        assert!(!r.stdout.contains("end"), "{}", arg);
        assert_eq!(
            r.stderr,
            format!(
                "prog.zn:{}: `{}` failed with INVALID, and nothing read its status\n{}",
                line, what, more
            ),
            "{}",
            arg
        );
    }
}

/// `@` catches every failure in the expression it reads (DESIGN §7.6): an index, a slice,
/// overflow, division by zero, a cast that doesn't fit, a negation, and a call inside
/// that nothing else reads, which skips the rest. The value is then zero, and a reference
/// refers to a zero value of its own; a reference that doesn't fail refers to the element.
/// The same index without `@` stops the program.
#[test]
fn at_catches_every_failure_in_its_expression() {
    let r = run(
        r##"i64 half(i64 n) {
    if (n % 2 != 0) {
        return #status.INVALID 0;
    }
    return n / 2;
}

i64 twice(i64 n) { return n * 2; }

void main(string[.] args) {
    i64[..>] a = [10, 20];
    i64 big = i64.MAX;
    i64 zero = args.len - args.len;
    i64 x @e1 = a[5];
    i64 y @e2 = a[0] + 1;
    u8 s3 = @(a[0] / zero);
    i64 o @e4 = big +# 1;
    i64 n = 300;
    u8 b @e5 = (u8) n;
    i64 t @e6 = twice(half(3));
    i64 u @e7 = twice(a[9]);
    i64 w @e8 = half(a[0]) + a[1];
    i64& r @e9 = a[1];
    r = 99;
    i64& q @e10 = a[7];
    q = 5;
    string text = "hello";
    string sl @e11 = text[2:9];
    i64 neg @e12 = 0 -# (i64.MIN + zero);
    println("${x} ${e1} ${y} ${e2} ${s3} ${o} ${e4} ${b} ${e5} ${t} ${e6} ${u} ${e7} ${w} ${e8}");
    println("${a[1]} ${e9} ${q} ${e10} [${sl}] ${e11} ${neg} ${e12} ${@a[1]} ${@a[3]}");
    i64 v = a[2];
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "0 34 11 0 33 0 34 0 34 0 22 0 34 25 0\n99 0 5 34 [] 34 0 34 0 34\n"
    );
    assert_eq!(
        r.stderr,
        "prog.zn:32: index 2 is out of range for length 2\n"
    );
    assert_eq!(r.code, 1);
}

/// examples/jsonfmt.zn (STDLIB §9.3, §9.7): re-indented event by event, compact, and
/// through a tree with every object's keys sorted; numbers keep their text, escapes are
/// decoded and written back as JSON needs. Malformed input fails with its line and
/// column. Random documents and their one-character mutations agree with Python's json.
#[test]
fn jsonfmt_reindents_sorts_and_reports_errors() {
    use std::io::Write;
    let exe = example("jsonfmt");
    let feed = |args: &[&str], input: &str| {
        let mut child = Command::new(&exe)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // jsonfmt stops reading at the first error, which can close the pipe first.
        if let Err(e) = child.stdin.take().unwrap().write_all(input.as_bytes()) {
            assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{}", e);
        }
        let o = child.wait_with_output().unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    };
    let doc = "{\"name\": \"zink\", \"tags\": [\"a\", \"b\\u00e9\\ud83d\\ude00\"], \"n\": 12345678901234567890, \"x\": 1.50, \"nested\": {\"z\": 1, \"a\": [true, false, null, {}], \"e\": []}, \"esc\": \"line\\nbreak \\\"q\\\" \\\\\"}";
    assert_eq!(
        feed(&[], doc),
        (0, "{\n  \"name\": \"zink\",\n  \"tags\": [\n    \"a\",\n    \"bé😀\"\n  ],\n  \"n\": 12345678901234567890,\n  \"x\": 1.50,\n  \"nested\": {\n    \"z\": 1,\n    \"a\": [\n      true,\n      false,\n      null,\n      {}\n    ],\n    \"e\": []\n  },\n  \"esc\": \"line\\nbreak \\\"q\\\" \\\\\"\n}\n".to_string(), "".to_string()),
        "plain"
    );
    assert_eq!(
        feed(&["-c"], doc),
        (0, "{\"name\":\"zink\",\"tags\":[\"a\",\"bé😀\"],\"n\":12345678901234567890,\"x\":1.50,\"nested\":{\"z\":1,\"a\":[true,false,null,{}],\"e\":[]},\"esc\":\"line\\nbreak \\\"q\\\" \\\\\"}\n".to_string(), "".to_string()),
        "compact"
    );
    assert_eq!(
        feed(&["-s", "--indent", "1"], doc),
        (0, "{\n \"esc\": \"line\\nbreak \\\"q\\\" \\\\\",\n \"n\": 12345678901234567890,\n \"name\": \"zink\",\n \"nested\": {\n  \"a\": [\n   true,\n   false,\n   null,\n   {}\n  ],\n  \"e\": [],\n  \"z\": 1\n },\n \"tags\": [\n  \"a\",\n  \"bé😀\"\n ],\n \"x\": 1.50\n}\n".to_string(), "".to_string()),
        "sorted"
    );
    assert_eq!(
        feed(&["-c"], "[1, {\"a\": 2,}]"),
        (
            1,
            "".to_string(),
            "jsonfmt: stdin:1:13: expected a key in double quotes\n".to_string()
        ),
        "trailing"
    );
    assert_eq!(
        feed(&["-c"], "{\"deep\": \"unterminated"),
        (
            1,
            "".to_string(),
            "jsonfmt: stdin:1:10: this string is never closed\n".to_string()
        ),
        "unterminated"
    );
    assert_eq!(
        feed(&["--indent", "99"], "[]"),
        (2, "".to_string(), "jsonfmt: --indent takes a number from 0 to 16\nusage: jsonfmt [--indent N] [-c] [-s] [file]\n".to_string()),
        "usage"
    );
}

/// zink.data's Value over a JSON tree (STDLIB §9.2): navigation that never fails, readers
/// that fail with MISSING, TYPE and RANGE, fallbacks, a number's text past i64, repeated
/// keys, JSON Pointer with its escapes, iterators, the Parser interface; the reader's
/// skipValue and asI64; JSON Lines with a bad line; and JsonWriter's finish() reporting
/// misuse, NaN and a bad number while the output stays well formed, with asciiOnly.
#[test]
fn json_trees_readers_and_writers() {
    prints(
        r##"import zink.data.*;
import zink.json.*;

void main() {
    string text = "{\"server\": {\"host\": \"example.org\", \"port\": 8080, \"ratio\": 0.75},\n \"users\": [{\"name\": \"ann\"}, {\"name\": \"bo\\u00e9\"}, {}],\n \"big\": 99999999999999999999, \"neg\": -3, \"flag\": true, \"none\": null,\n \"a/b\": 1, \"m~n\": 2, \"dup\": 1, \"dup\": 2}";
    u8[..>] strings = [];
    Node[..>] tree = [];
    JsonParser p = new JsonParser(text);
    Parser& any = p;
    Value cfg @bad = any.parse(tree, strings);
    println("parsed ${bad} ${tree.len} nodes, ${cfg.len()} entries, line of users ${cfg.get("users").line()}");
    string host @_ = cfg.get("server").get("host").asStringOr("localhost");
    i64 port @e1 = cfg.get("server").get("port").asI64();
    f64 ratio @e2 = cfg.get("server").get("ratio").asF64();
    i64 asInt @e3 = cfg.get("server").get("ratio").asI64();
    i64 missing @e4 = cfg.get("server").get("nope").asI64();
    i64 big @e5 = cfg.get("big").asI64();
    u64 neg @e6 = cfg.get("neg").asU64();
    i64 fb @e7 = cfg.get("absent").asI64Or(7);
    i64 fbType @e8 = cfg.get("flag").asI64Or(7);
    println("${host} ${port}/${e1} ${ratio}/${e2} ${asInt}/${e3} ${missing}/${e4} ${big}/${e5} ${neg}/${e6} ${fb}/${e7} ${fbType}/${e8}");
    string bigText @_ = cfg.get("big").text();
    bool flag @_ = cfg.get("flag").asBool();
    println("${bigText} ${flag} ${cfg.get("none").isNull()} ${cfg.get("none").exists()} ${cfg.get("zzz").exists()} ${cfg.get("dup").asI64Or(0)}");
    for (Value user : cfg.get("users").items()) {
        string name @_ = user.get("name").asStringOr("?");
        print("[${name}] ");
    }
    println("");
    string second @_ = cfg.pointer("/users/1/name").asString();
    i64 slash @_ = cfg.pointer("/a~1b").asI64();
    i64 tilde @_ = cfg.pointer("/m~0n").asI64();
    println("${second} ${slash} ${tilde} ${cfg.pointer("/users/9/name").exists()} ${cfg.pointer("/users/01").exists()} ${cfg.pointer("").len()}");
    i64 keys = 0;
    for (Entry e : cfg.entries()) { keys++; }
    println("entries ${keys}, users ${cfg.get("users").len()}, at(1) ${cfg.get("users").at(1).get("name").asStringOr("?")}, at on an object ${cfg.at(0).exists()}");

    // The reader: skip a value, read numbers.
    JsonReader r = new JsonReader("{\"skip\": {\"deep\": [1, [2, {\"x\": 3}]]}, \"id\": 42, \"f\": 2.5}");
    while (JsonEvent e : r.next()) {
        if (e.kind == JsonToken.KEY && e.text == "skip") { r.skipValue(); }
        if (e.kind == JsonToken.NUMBER) {
            i64 n @why = e.asI64();
            print("number ${e.text} as i64 ${n}/${why} ");
        }
    }
    println("| error code ${r.error().code}");

    // JSON Lines.
    string lines = "{\"n\": 1}\n{\"n\": 2}\n{\"n\": oops}\n";
    i64 line = 0;
    for (string l : lines.lines()) {
        line++;
        u8[..>] lstrings = [];
        Node[..>] ltree = [];
        JsonParser lp = new JsonParser(l);
        Value v @lbad = lp.parse(ltree, lstrings);
        if (lbad) {
            println("line ${line}: ${lp.error().message} at column ${lp.error().column}");
        } else {
            print("n=${v.get("n").asI64Or(0)} ");
        }
    }

    // The writer: misuse and values JSON can't hold are reported by finish.
    u8[..>] out = [];
    JsonWriter w = new JsonWriter(out);
    w.beginObject();
    w.key("ok");
    w.write(1.5);
    w.write(true);
    w.key("nan");
    w.write(0.0 / 0.0);
    w.end();
    u8 st = @w.finish();
    println("${out} -> ${st}");
    out.clear();
    JsonWriter w2 = new JsonWriter(out);
    w2.beginArray();
    w2.writeNumber("12e");
    w2.writeNumber("-0.5E+2");
    w2.end();
    w2.end();
    u8 st2 = @w2.finish();
    println("${out} -> ${st2}");
    out.clear();
    JsonWriter w3 = new JsonWriter(out);
    w3.asciiOnly = true;
    w3.beginArray();
    w3.write("bé😀\u{1}");
    w3.write((u64) 18446744073709551615);
    w3.write(-5);
    w3.beginObject();
    w3.key("open");
    u8 st3 = @w3.finish();
    println("${out} -> ${st3}");
    out.clear();
    u8 st4 = @json.write(out, cfg.get("server"), 0);
    println("${out} -> ${st4}");
}
"##,
        "parsed 0 34 nodes, 10 entries, line of users 2\nexample.org 8080/0 0.75/0 0/197 0/195 0/34 0/34 7/0 7/197\n99999999999999999999 true true true false 2\n[ann] [boé] [?] \nboé 1 2 false false 10\nentries 10, users 3, at(1) boé, at on an object false\nnumber 42 as i64 42/0 number 2.5 as i64 0/197 | error code 0\nn=1 n=2 line 3: expected a value at column 7\n{\"ok\":1.5,\"\":true,\"nan\":null} -> 22\n[null,-0.5E+2] -> 22\n[\"b\\u00e9\\ud83d\\ude00\\u0001\",18446744073709551615,-5,{\"open\":null}] -> 22\n{\"host\":\"example.org\",\"port\":8080,\"ratio\":0.75} -> 0\n",
    );
}

/// isValidUtf8 is strict UTF-8: overlong forms, surrogates, past U+10FFFF and cut-off
/// sequences are invalid; it agrees with Python's decoder on 3,000 random byte strings.
#[test]
fn valid_utf8_is_strict() {
    prints(
        r##"void main() {
    u8[..>] b = [];
    string ok = "aé😀中";
    print("${ok.isValidUtf8()} ${"".isValidUtf8()} ");
    for (i64 k = 0; k < 6; k++) {
        b.clear();
        if (k == 0) { b +> 0xc0; b +> 0xaf; }
        if (k == 1) { b +> 0xe0; b +> 0x80; b +> 0xaf; }
        if (k == 2) { b +> 0xed; b +> 0xa0; b +> 0x80; }
        if (k == 3) { b +> 0xf4; b +> 0x90; b +> 0x80; b +> 0x80; }
        if (k == 4) { b +> 0xf0; b +> 0x9f; b +> 0x98; }
        if (k == 5) { b +> 0xf0; b +> 0x9f; b +> 0x98; b +> 0x80; }
        print("${b.isValidUtf8()} ");
    }
    println("");
}
"##,
        "true true false false false false false true \n",
    );
}

/// `@^` and `@*` also catch a failure nothing read inside the call, abandoning it (DESIGN
/// §7.6): `@` then reads ABANDONED and `@^` the failure itself; the trail says where it was
/// returned and where nothing read it. Without them, the program stops where nothing read
/// it. `@` with `@*` catches the same; `@^` in an expression gives the failure.
#[test]
fn deep_reads_catch_what_nothing_read_inside() {
    let r = run(
        r##"i64 parsePort(string s) {
    i64 n @err = i64.parse(s);
    if (err) {
        return #status.INVALID 0;
    }
    if (n < 1 || n > 65535) {
        return #status.RANGE 0;
    }
    return n;
}

i64 portOf(string addr) {
    i64 colon @none = addr.find(":");
    if (none) {
        return #status.MISSING 0;
    }
    return parsePort(addr[colon + 1:addr.len]);
}

void show(Failure[..~32] t) {
    for (var f : t) {
        println("    ${f.function} ${status.name(f.code)} ${f.file}:${f.line}${f.unread ? " unread" : ""}");
    }
}

void main(string[.] args) {
    string[.] addrs = ["example.com:8080", "example.com", "example.com:http"];
    for (string a : addrs) {
        i64 p @one @^all @*t = portOf(a);
        println("${a}: ${p} ${status.name(one)} ${status.name(all)} ${t.len}");
        show(t);
        i64 q @one2 @*t2 = portOf(a);
        println("  ${q} ${status.name(one2)} ${t2.len}");
    }
    u8 s = @^portOf("x:y");
    u8 s1 = @portOf("x");
    i64 v = 0;
    u8 e = 0;
    v @^e = portOf("x:z");
    @^e = portOf("x:z");
    @^_ = portOf("x:z");
    println("${s} ${s1} ${e}");
    i64 last = portOf(args[0]);
    println("end");
}
"##,
        &["x:80000"],
    );
    assert_eq!(
        r.stdout,
        "example.com:8080: 8080 OK OK 0\n  8080 OK 0\n\
         example.com: 0 MISSING MISSING 1\n    portOf MISSING prog.zn:15\n  0 MISSING 1\n\
         example.com:http: 0 ABANDONED INVALID 2\n    parsePort INVALID prog.zn:4\n    portOf INVALID prog.zn:17 unread\n  0 ABANDONED 2\n\
         22 195 22\n"
    );
    assert_eq!(
        r.stderr,
        "prog.zn:17: `parsePort` failed with RANGE, and nothing read its status\n    `parsePort` returned it at prog.zn:7\n"
    );
    assert_eq!(r.code, 1);
}

/// `@|c` gives the code of each failure on the way, as the trail has them: the one passed
/// on and the one that replaced it, nothing when nothing failed, and an index out of range
/// deep inside, into an array that already exists (DESIGN §7.3).
#[test]
fn codes_destination_gives_each_failures_code() {
    let r = run(
        r##"i64 parsePort(string s) {
    i64 n @err = i64.parse(s);
    if (err) {
        return #status.INVALID 0;
    }
    return n;
}

i64 portOf(string addr) {
    i64 colon @none = addr.find(":");
    if (none) {
        return #status.MISSING 0;
    }
    i64 p @e = parsePort(addr[colon + 1:addr.len]);
    if (e) {
        return #status.NOT_FOUND 0;
    }
    return p;
}

i64 deep(i64[..>]& xs) {
    return xs[5];
}

void names(u8[..~32] c) {
    for (u8 k : c) {
        print(" ${status.name(k)}");
    }
    println("");
}

void main() {
    i64 p @^last @|c = portOf("a:b");
    print("${p} ${status.name(last)} ${c.len}:");
    names(c);
    i64 q @|c2 @*t2 = portOf("a:b");
    print("${c2.len} ${t2.len}");
    for (i64 i = 0; i < c2.len; i++) {
        print(" ${c2[i] == t2[i].code}");
    }
    println("");
    i64 r @|c3 = portOf("a:80");
    println("${r} ${c3.len}");
    i64[..>] xs = [1];
    u8[..~32] c4 = [7, 7, 7];
    i64 v = 0;
    u8 a = 0;
    v @a @|c4 = deep(xs);
    print("${status.name(a)} ${c4.len}:");
    names(c4);
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "0 NOT_FOUND 2: INVALID NOT_FOUND\n2 2 true true\n80 0\nABANDONED 1: RANGE\n"
    );
    assert_eq!(r.code, 0);
}

/// What a call abandoned by `@^` leaves (DESIGN §6.4, §7.6): every `defer` in the functions
/// it abandons runs, innermost first, seeing the variables as they were when it stopped.
/// The innermost `@^` catches; a check deep inside, such as an index or a division by zero,
/// abandons the calls as an unread failure does; a repeat loop with `@^why` ends at one.
#[test]
fn abandoned_calls_run_their_defers() {
    prints(
        r##"i64[..>] log = [];

i64 inner(i64 i) {
    defer log +> 1;
    i64 count = 10;
    defer log +> count;
    count = 20;
    i64[..>] a = [1, 2, 3];
    {
        defer log +> 3;
        return a[i];
    }
}

i64 middle(i64 i) {
    defer log +> 4;
    i64 r = inner(i);
    return r * 2;
}

i64 outer(i64 i) {
    i64 v @^why = middle(i);
    if (why) {
        log +> 100 + (i64) why;
    }
    return v;
}

i64 divide(i64 a, i64 b) { return a / b; }

i64[..>] items = [5, 6, 7];

i64 step(i64 k) {
    if (k >= 5) {
        return #status.END 0;
    }
    return items[k];
}

void main() {
    i64 ok = outer(1);
    println("${ok} ${log}");
    log.clear();
    i64 bad = outer(7);
    println("${bad} ${log}");
    log.clear();
    i64 n @^all = outer(9);
    println("${n} ${all} ${log}");
    i64 d @^e @*t = divide(1, 0);
    println("${d} ${status.name(e)} ${t.len} ${t[0].function} ${t[0].line} ${t[0].unread}");
    i64 k = 0;
    i64 hits = 0;
    while (i64 q : step(k)) @^why {
        hits++;
        k++;
    }
    println("${hits} ${status.name(why)}");
}
"##,
        "4 [3, 20, 1, 4]\n0 [3, 20, 1, 4, 134]\n0 0 [3, 20, 1, 4, 134]\n0 DOMAIN 1 divide 29 true\n3 RANGE\n",
    );
}

/// The trail (DESIGN §7.6): a failure passed on adds to the trail of the one read, and so
/// does a code of the function's own returned where it tests that status; any other failure
/// starts a new one. A failure from the library, or one `pop` gives, starts at the line that
/// reads it. A long trail keeps its first 24 entries and its last 8.
#[test]
fn the_trail_says_where_a_failure_went() {
    let exe = build(
        r##"i64[..~] items = [];

i64 load(string s) {
    i64 n @err = i64.parse(s);
    if (err) {
        return #status.INVALID 0;
    }
    return n;
}

i64 config(string s) {
    i64 n @err = load(s);
    if (err) {
        return #224 0;
    }
    return n;
}

i64 handled(string s) {
    i64 n @err = load(s);
    if (n < 1) {
        return #status.RANGE 0;
    }
    return n;
}

i64 popped() {
    i64 v @err = items.pop();
    return #err v;
}

i64 down(i64 n) {
    if (n == 0) {
        return #status.MISSING 0;
    }
    i64 v @err = down(n - 1);
    return #err v;
}

void show(string what, Failure[..~32] t) {
    print(what);
    for (var f : t) {
        print(" ${f.function}:${f.line}:${f.code}");
    }
    println("");
}

void main(string[.] args) {
    i64 a @^e1 @*t1 = config("x");
    show("config", t1);
    i64 b @^e2 @*t2 = handled("x");
    show("handled", t2);
    i64 c @^e3 @*t3 = popped();
    show("popped", t3);
    i64 d @^e4 @*t4 = items.pop();
    show("pop", t4);
    i64 e @^e5 @*t5 = down(40);
    println("down ${t5.len} ${t5[0].line} ${t5[23].line} ${t5[24].line} ${t5[31].line} ${t5[31].code}");
    if (args[0] == "config") { i64 x = config("y"); }
    if (args[0] == "down") { i64 x = down(40); }
}
"##,
    );
    let r = exec(&exe, &["config"]);
    assert_eq!(
        r.stdout,
        "config load:6:22 config:14:224\nhandled handled:22:34\npopped popped:29:192\npop main:55:192\ndown 32 34 37 37 37 195\n"
    );
    assert_eq!(
        r.stderr,
        "prog.zn:59: `config` failed with 224, and nothing read its status\n    `load` returned INVALID at prog.zn:6\n    `config` returned it at prog.zn:14\n"
    );
    let r = exec(&exe, &["down"]);
    let lines: Vec<&str> = r.stderr.lines().collect();
    assert_eq!(lines[0], "prog.zn:60: `down` failed with MISSING, and nothing read its status");
    assert_eq!(lines[1], "    `down` returned it at prog.zn:34");
    assert_eq!(lines[2], "    `down` passed it on at prog.zn:37");
    assert_eq!(lines[25], "    ... 10 more");
    assert_eq!(lines[26], "    `down` passed it on at prog.zn:37");
    assert_eq!(lines.len(), 33);
}

/// A variable-size record built in place keeps the status of what built it: a call's,
/// with its value, and a constructor's. Reading it claims the trail, so a failure passed
/// on says so (DESIGN §3.3, §7.6).
#[test]
fn records_built_in_place_keep_their_status() {
    let exe = build(
        r##"class Item {
    u8[.*] sku;
    i32 qty;

    new(string sku, i32 qty) {
        this.sku = sku;
        this.qty = qty;
        if (qty < 0) { return #status.INVALID; }
    }
}

Item parse(string line) {
    (string code, string rest) = line.splitFirst(":");
    i32 n @err = i32.parse(rest.trim());
    if (err) { return #err new Item(code, 0); }
    return new Item(code, n);
}

Item fromCtor() {
    Item it @e = new Item("z", -1);
    if (e) { return #e it; }
    return it;
}

void main(string[.] args) {
    Item a @e1 = parse("SKU-9:lots");
    Item b @e2 = parse("SKU-7:3");
    Item c @e3 = fromCtor();
    println("${e1} ${a.sku} ${e2} ${b.sku} ${b.qty} ${e3}");
    if (args[0] == "stop") { Item d = fromCtor(); }
}
"##,
    );
    let r = exec(&exe, &["go"]);
    assert_eq!(r.stdout, "22 SKU-9 0 SKU-7 3 22\n", "stderr: {}", r.stderr);
    let r = exec(&exe, &["stop"]);
    assert_eq!(
        r.stderr,
        "prog.zn:30: `fromCtor` failed with INVALID, and nothing read its status\n    `Item.new` returned it at prog.zn:8\n    `fromCtor` passed it on at prog.zn:21\n"
    );
}

/// Self-relative links (REFERENCES §7.2): a field holds the signed byte offset to what it
/// refers to, in 1, 2 or 4 bytes, so a node is smaller; a value with links is built in its
/// slot; following a link is an add; copying the whole array keeps every link inside the
/// copy; and an offset that doesn't fit its width stops the program (L4).
#[test]
fn self_relative_links() {
    let text = r##"class Cell {
    i64 v;
    Cell&<i16>? next = null;
}

class Tiny { u8 v; Tiny&<i8>? prev; }

class Pair {
    i32 a;
    Pair&<i32>? partner;

    new(Pair&? to, i32 a) {
        this.a = a;
        partner = to;
    }
}

class Word {
    u8[.*] text;
    Word&<i32>? up;
}

i64 total(Cell& c) {
    i64 s = 0;
    Cell&? at = c;
    while (at != null) {
        Cell& here = at;
        s += here.v;
        at .= here.next;
    }
    return s;
}

void main(string[.] args) {
    Cell[..>] cells = [];
    Cell& first = cells.push(new Cell(1));
    Cell& prev = first;
    for (i64 i = 2; i <= 5; i++) {
        Cell& c = cells.push(new Cell(i));
        prev.next .= c;
        prev .= c;
    }
    Cell[..>] copy = cells;
    copy[0].v = 100;
    copy[1].v = 200;
    println("${total(first)} ${total(copy[0])}");

    Tiny[..>] ts = [];
    Tiny& t0 = ts.push(new Tiny(7, null));
    Tiny& t1 = ts.push(new Tiny(8, t0));
    Tiny&? back = t1.prev;
    println("${back == null ? 0 : back.v} ${t0.prev == null}");

    Pair[..>] ps = [];
    Pair& p0 = ps.push(new Pair(null, 1));
    Pair& p1 = ps.push(new Pair(p0, 2));
    ps +> new Pair(p1, 3);
    Pair&? pp = ps[2].partner;
    println("${pp == null ? 0 : pp.a}");

    Word[..>] ws = [];
    Word& root = ws.push(new Word("root", null));
    Word& leaf = ws.push(new Word("leaf", root));
    Word&? u = leaf.up;
    println("${leaf.text} ${u == null ? "-" : u.text}");

    if (args.len > 0 && args[0] == "far") {
        for (i64 i = 0; i < 200; i++) { ts +> new Tiny(1, null); }
        Tiny& last = ts.push(new Tiny(2, null));
        last.prev .= t0;
    }
}
"##;
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(r.stdout, "15 312\n7 true\n2\nleaf root\n", "stderr: {}", r.stderr);
    let r = exec(&exe, &["far"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("prog.zn:70: this link's target is too far away for its 1-byte offset"), "{}", r.stderr);
    // Each link is its offset: Tiny is 2 bytes, Pair 8.
    let file = SourceFile::new("prog.zn", text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles");
    assert!(c.contains("struct zc1_Tiny { int8_t f_prev; uint8_t f_v; };"), "Tiny");
    assert!(c.contains("struct zc2_Pair { int32_t f_a; int32_t f_partner; };"), "Pair");
}

/// `pushAll` (STDLIB §7.1): every element of a slice at the end, one copy on a data
/// stack, all or nothing with FULL on a capped array, one by one on a deque.
#[test]
fn push_all() {
    prints(
        r##"void main() {
    i64[..>] a = [];
    a +> 1 +> 2 +> 3;
    a.pushAll(a);
    i64[..~4] c = [];
    @_ = c.pushAll(a[0:3]);
    u8 st = @c.pushAll(a[0:3]);
    i64[~.~] d = [];
    d +< 9;
    d.pushAll(a[1:3]);
    println("${a} ${c} ${st} ${d}");
}
"##,
        "[1, 2, 3, 1, 2, 3] [1, 2, 3] 193 [9, 2, 3]\n",
    );
}

/// A for-each over an array of variable-size arrays: by reference, writes reach the
/// records; as `string`s, the elements are slices, usable as hashmap keys.
#[test]
fn for_each_over_arrays_of_variable_size_arrays() {
    prints(
        r##"void main() {
    u8[.*][..>] words = [];
    words +> "abc" +> "de" +> "abc";
    for (u8[.*]& w : words) { w[0] = 'X'; }
    hashmap<string, i32> counts = [];
    for (string w : words) { counts.getOrAdd(w, 0)++; }
    for (var& e : counts) { println("${e.key} ${e.value}"); }
    i64 total = 0;
    for (u8[.*]& w : words) { total += w.len; }
    println("${total}");
}
"##,
        "Xbc 2\nXe 1\n8\n",
    );
}

/// A function returning an array of variable-size records builds it where the caller
/// keeps it, and copies it by its bytes when that is a temporary.
#[test]
fn returning_arrays_of_variable_size_records() {
    prints(
        r##"class Item { u8[.*] sku; i32 qty; }
class Resp { i64 id; Item[.*] items; }

Item[..>] makeItems(i64 n) {
    Item[..>] t = [];
    for (i64 i = 0; i < n; i++) { t +> new Item(i % 2 == 0 ? "ab" : "cdef", (i32) i); }
    return t;
}

Item[..>] passOn(i64 n) { return makeItems(n); }

void main() {
    Item[..>] direct = makeItems(4);
    Item[..>] passed = passOn(3);
    Resp r = new Resp(1, makeItems(3));
    i64 a = 0;
    for (Item& it : direct) { a += it.qty * 10 + it.sku.len; }
    i64 b = 0;
    for (Item& it : passed) { b += it.qty * 10 + it.sku.len; }
    i64 c = 0;
    for (Item& it : r.items) { c += it.qty + it.sku.len; }
    println("${direct.len} ${a} ${passed.len} ${b} ${c} ${makeItems(5).len}");
}
"##,
        "4 72 3 38 11 5\n",
    );
}

/// `=` on a slice or a writable view copies into what it views, overlapping or not, and
/// stops the program when the lengths differ (DESIGN §4.10); `.=` rebinds the view.
#[test]
fn copying_into_views() {
    let exe = build(
        r##"void fill(u8[:]& w, string from) { w = from; }

void main(string[.] args) {
    i32[..>] a = [];
    for (i32 i = 0; i < 6; i++) { a +> i; }
    a[1:] = a[0:5];
    i32[..>] b = [];
    for (i32 i = 0; i < 4; i++) { b +> i * 10; }
    a[0:2] = b[2:4];
    u8[..>] buf = [];
    buf.append("..........");
    u8[:]& w = buf[2:6];
    w = "abcd";
    fill(buf[6:8], "XY");
    w .= buf[0:2];
    w = "<>";
    println("${a} ${buf}");
    if (args.len > 0) { a[0:2] = a[0:3]; }
}
"##,
    );
    let r = exec(&exe, &[]);
    assert_eq!(r.stdout, "[20, 30, 1, 2, 3, 4] <>abcdXY..\n", "stderr: {}", r.stderr);
    let r = exec(&exe, &["bad"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("prog.zn:18: the lengths differ, so the copy doesn't fit the view"), "{}", r.stderr);
}

/// A constructor that fails leaves its class's zero value (DESIGN §6.2): the fields it set
/// are reset, and a growable field is emptied but keeps its storage.
#[test]
fn a_failing_constructor_resets_its_fields() {
    prints(
        r##"class Box {
    i64 a;
    i32[.3] cells;
    i64[..>] items;

    new(i64 t) {
        a = 5;
        cells = [7, 8, 9];
        items +> 1 +> 2;
        if (t < 0) { return #status.INVALID; }
    }
}

class Wrap {
    string name;
    hashmap<i64, i64> m;

    new(bool fail) {
        name = "set";
        m.getOrAdd(1, 10);
        if (fail) { return #status.RANGE; }
    }
}

void main() {
    Box b @e = new Box(-1);
    b.items +> 3;
    Box ok @e2 = new Box(1);
    Wrap w @e3 = new Wrap(true);
    w.m.getOrAdd(2, 20);
    println("${b.a} ${b.cells} ${b.items} ${e} | ${ok.a} ${ok.items} ${e2} | [${w.name}] ${w.m.len} ${e3}");
}
"##,
        "0 [0, 0, 0] [3] 22 | 5 [1, 2] 0 | [] 1 34\n",
    );
}

/// Pool links (REFERENCES §7.3): the offset of the target from the start of a static
/// grow-only array, plus one, so 0 is null. A value holding them can be copied anywhere
/// and still reaches its targets, and an offset that doesn't fit stops the program (L4).
#[test]
fn pool_links() {
    let text = r##"class TNode {
    i32 v;
    TNode&<u32 in pool>? l;
    TNode&<u32 in pool>? r;
}

class Small { u8 v; Small&<u8 in smalls>? prev; }

TNode[..>] pool = [];
Small[..>] smalls = [];

TNode& build(i64 depth, i32 v) {
    if (depth == 0) { return pool.push(new TNode(v, null, null)); }
    TNode& l = build(depth - 1, v * 2);
    TNode& r = build(depth - 1, v * 2 + 1);
    return pool.push(new TNode(v, l, r));
}

i64 sum(TNode& n) {
    i64 t = n.v;
    TNode&? l = n.l;
    if (l != null) { t += sum(l); }
    TNode&? r = n.r;
    if (r != null) { t += sum(r); }
    return t;
}

void main(string[.] args) {
    TNode& root = build(3, 1);
    TNode copy = root;
    TNode&? cl = copy.l;
    TNode[..>] moved = [];
    moved +> root;
    println("${pool.len} ${sum(root)} ${cl == null ? 0 : cl.v} ${sum(moved[0])}");
    Small& s0 = smalls.push(new Small(1, null));
    for (i64 i = 0; i < 300; i++) { smalls +> new Small(2, s0); }
    if (args.len > 0) {
        Small& far = smalls.push(new Small(3, null));
        smalls +> new Small(4, far);
    }
}
"##;
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(r.stdout, "15 120 2 120\n", "stderr: {}", r.stderr);
    let r = exec(&exe, &["far"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("this pool link's target is too far into its array for its 1-byte offset"), "{}", r.stderr);
    let file = SourceFile::new("prog.zn", text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles");
    assert!(c.contains("struct zc0_TNode { uint32_t f_l; uint32_t f_r; int32_t f_v; };"), "TNode");
    assert!(c.contains("struct zc1_Small { uint8_t f_prev; uint8_t f_v; };"), "Small");
}

/// A fixed array, `T[.k]`, always has exactly `k` elements (DESIGN §4.2): `[]` gives `k`
/// zero values, and so does the zero value of a failed call, which is all zero bytes, since
/// the length isn't stored. Taken from a slice, it must be given exactly `k`.
#[test]
fn fixed_arrays_always_have_their_length() {
    prints(
        r##"class P { i32 x; i32 y; }
class Holder { i32[.4] cells; i64 tag; }
class Rec { u8[.*] name; i16[.3] marks; }

i32[..>] small = [];

i64 sum(i32[.4] a) {
    i64 s = 0;
    for (i32 v : a) { s += v; }
    return s;
}

i64 sumSlice(i32[:] a) {
    i64 s = 0;
    for (i64 i = 0; i < a.len; i++) { s += a[i]; }
    return s;
}

i32[.4] make(i32 base) {
    i32[.4] r = [];
    for (i64 i = 0; i < r.len; i++) { r[i] = base + (i32) i; }
    return r;
}

i32[.4] deep() {
    i32[.4] r = [1, 2, 3, 4];
    r[0] = small[5];
    return r;
}

void bump(i32[.4]& a) {
    for (i32& v : a) { v += 100; }
}

void main() {
    i32[.4] b = [];
    i32[.4] c = [1, 2, 3, 4];
    P[.3] ps = [];
    string[.2] names = [];
    Holder h = new Holder([], 7);
    u8[.3] tag = "abc";
    println("${b.len} ${c.len} ${ps.len} ${names.len} ${h.cells.len} ${b} ${names[1].len} ${tag}");
    b[3] = 9;
    ps[2].x = 5;
    c = [5, 6, 7, 8];
    h.cells[0] = 3;
    println("${b} ${c} ${ps[2].x} ${sum(c)} ${sum(b)} ${sumSlice(c)} ${sumSlice(c[1:3])} ${h.cells}");
    i32[.4] m = make(10);
    bump(m);
    i32[.4] z @^e = deep();
    i32[.4] whole = c[0:4];
    println("${m} ${m == make(10)} ${z.len} ${z} ${e} ${whole}");
    i32[.4] s = [4, 1, 3, 2];
    s.sort();
    println("${s} ${s[^1]} ${s.contains(3)}");
    Rec[..>] recs = [];
    recs +> new Rec("ann", [1, 2, 3]);
    recs +> new Rec("bo", []);
    for (Rec& r : recs) { println("${r.name} ${r.marks} ${r.marks.len}"); }
    i32[.2][.3] grid = [];
    grid[2][1] = 7;
    hashmap<i64, i32[.2]> map = [];
    i32[.2]& slot = map.getOrAdd(5, []);
    slot[1] = 3;
    i32[.2] got @eg = map.get(5);
    i32[.2] none @en = map.get(6);
    println("${grid.len} ${grid[0].len} ${grid[2]} ${got} ${none} ${none.len} ${en}");
}
"##,
        "4 4 3 2 4 [0, 0, 0, 0] 0 abc
[0, 0, 0, 9] [5, 6, 7, 8] 5 26 9 26 13 [3, 0, 0, 0]
[110, 111, 112, 113] false 4 [0, 0, 0, 0] 34 [5, 6, 7, 8]
[1, 2, 3, 4] 4 true
ann [1, 2, 3] 3
bo [0, 0, 0] 3
3 2 [0, 7] [0, 3] [0, 0] 2 195
",
    );
    let r = run(
        "void main() { i32[..>] c = [1, 2, 3]; i32[.4] part = c[0:2]; println(\"${part}\"); }\n",
        &[],
    );
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("the value isn't the 4 elements the array holds"), "{}", r.stderr);
}

/// The runtime's short compares and copies, its search, its string hash and its varint
/// lengths, each a faster form of a simple loop: they agree with the simple loop at every
/// length to 40 and some beyond, at every place a difference can be, for needles of each
/// length found from each start, for map keys of each length that differ in one byte, for
/// lengths that take one varint byte and two, and for every byte base64 must reject.
#[test]
fn short_compares_copies_and_searches_agree_with_simple_loops() {
    prints(
        r##"import zink.encoding.*;

// The simple loops the runtime's faster forms must agree with.
bool same(string a, string b) {
    if (a.len != b.len) { return false; }
    for (i64 i = 0; i < a.len; i++) { if (a[i] != b[i]) { return false; } }
    return true;
}

i64 slowFind(string s, string x, i64 from) {
    for (i64 i = from; i + x.len <= s.len; i++) {
        if (same(s[i:i + x.len], x)) { return i; }
    }
    return -1;
}

void main() {
    // Equality at every length to 40, equal and differing at each place.
    u8[..>] base = [];
    for (i64 i = 0; i < 300; i++) { base +> (u8) ('a' + i * 7 % 26); }
    i64 bad = 0;
    i64 checks = 0;
    for (i64 n = 0; n <= 300; n = n < 40 ? n + 1 : n + 37) {
        u8[..>] a = [];
        a.append(base[0:n]);
        u8[..>] b = [];
        b.append(base[0:n]);
        checks++;
        if (!(a == b) || a != b) { bad++; }
        for (i64 k = 0; k < n; k++) {
            b[k] = (u8) (b[k] + 1);
            checks++;
            if (a == b || same(a, b)) { bad++; }
            b[k] = (u8) (b[k] - 1);
        }
        // A copy of each length appended after a prefix lands whole.
        u8[..>] c = [];
        c.append("xyz");
        c.append(a);
        c.append("!");
        checks++;
        if (c.len != n + 4 || !same(c[3:3 + n], a) || c[n + 3] != '!') { bad++; }
        checks++;
        if (!a.startsWith(base[0:n / 2]) || !a.endsWith(a[n / 3:n]) || (n > 0 && a.startsWith(c))) { bad++; }
    }
    println("equal and copy: ${checks} checks, ${bad} wrong");

    // find, count and split against the simple loop, for needles of each length.
    string hay = "abcabcabd aaab ab, a,b,,c abcabcabcabd zzz abcabd";
    bad = 0;
    checks = 0;
    for (i64 at = 0; at < hay.len; at++) {
        for (i64 m = 1; m <= 6 && at + m <= hay.len; m++) {
            string x = hay[at:at + m];
            for (i64 from = 0; from <= hay.len; from += 5) {
                i64 got @missing = hay.find(x, from);
                if (missing) { got = -1; }
                checks++;
                if (got != slowFind(hay, x, from)) { bad++; }
            }
        }
    }
    i64 n @missing = hay.find("abd!");
    println("find: ${checks} checks, ${bad} wrong, ${missing} ${hay.count("ab")} ${hay.count("abc")} ${hay.count("a")} ${hay.count("zzzz")}");
    i64 parts = 0;
    for (string p : "a,b,,c,".splitBy(",")) { print("[${p}]"); parts++; }
    for (string p : "x--y----z".splitBy("--")) { print("<${p}>"); }
    println(" ${parts}");

    // A map with keys of every length to 20, each differing from the others in one byte.
    u8[.*][..>] keys = [];
    for (i64 len = 0; len <= 20; len++) {
        for (i64 k = 0; k <= len; k++) {
            u8[..>] key = [];
            key.append(base[0:len]);
            if (k < len) { key[k] = 'Z'; }
            keys +> key;
        }
    }
    hashmap<string, i64> m = [];
    i64 added = 0;
    for (string key : keys) {
        m.getOrAdd(key, 0)++;
        added++;
    }
    for (string key : keys) { m.getOrAdd(key, 0)++; }
    i64 twos = 0;
    for (var& e : m) { if (e.value == 2) { twos++; } }
    println("map: ${added} keys, ${m.len} held, ${twos} seen twice");

    // Records whose lengths take one varint byte and two.
    u8[.*][..>] words = [];
    for (i64 len = 0; len < 400; len += 9) { words +> base[0:len % 300]; }
    i64 total = 0;
    for (string w : words) { total += w.len * 1000 + (w.len > 0 ? w[w.len - 1] : 0); }
    println("records: ${words.len} ${total}");

    // Every byte outside the alphabet makes decoding fail, in either alphabet.
    i64 rejected = 0;
    i64 urlRejected = 0;
    for (i64 b = 0; b < 256; b++) {
        u8[..>] text = [];
        text.append("QUJDRA");
        text +> (u8) b;
        text.append("B");
        u8[..>] out = [];
        if (@base64.decode(text, out) != 0) { rejected++; }
        if (@base64.decodeUrl(text, out) != 0) { urlRejected++; }
    }
    println("base64: ${rejected} ${urlRejected}");
}
"##,
        "equal and copy: 2280 checks, 0 wrong\n\
         find: 2790 checks, 0 wrong, 195 11 6 14 0\n\
         [a][b][][c][]<x><y><><z> 5\n\
         map: 231 keys, 231 held, 231 seen twice\n\
         records: 45 5614802\n\
         base64: 192 192\n",
    );
}

/// base64 (STDLIB §8.4) at every length a group loop can end on, through whichever of the
/// runtime's loops this CPU runs, against Python's base64: and invalid text, which leaves
/// `out` as it was.
#[test]
fn base64_round_trips_and_rejects() {
    prints(
        r##"import zink.encoding.*;

u64 fnv(string s) {
    u64 h = 14695981039346656037;
    for (u8 b : s) { h = (h ^ b) * 1099511628211; }
    return h;
}

void main() {
    u8[..>] data = [];
    for (i64 i = 0; i < 1000; i++) { data +> (u8) ((i * 37 + i / 7) % 256); }
    u8[.] e = base64.encode(data);
    u8[.] u = base64.encodeUrl(data);
    println("${e.len} ${fnv(e)} ${u.len} ${fnv(u)}");
    i64 bad = 0;
    for (i64 n = 0; n <= 300; n++) {
        string part = data[0:n];
        u8[..>] back = [];
        @_ = base64.decode(base64.encode(part), back);
        u8[..>] back2 = [];
        @_ = base64.decodeUrl(base64.encodeUrl(part), back2);
        if (back != part || back2 != part) { bad++; }
    }
    u8[..>] out = [];
    out.append("keep");
    println("${bad} ${@base64.decode("QUJDRA==QUJD", out)} ${@base64.decode("QR==", out)} ${@base64.decodeUrl("QQ=", out)} ${out.len} ${@base64.decodeUrl("QUJDRA", out)} ${out.len}");
}
"##,
        "1336 1823936081133242498 1334 6181256220034438240\n0 22 22 22 4 0 8\n",
    );
}

/// An enum value takes the narrowest unsigned integer that holds its constants (DESIGN
/// §11): a byte for up to 256, two bytes beyond. It works as a field of a fixed-size and of
/// a variable-size class, as a map key, sorted, compared and switched on.
#[test]
fn enums_take_the_narrowest_width() {
    let mut big = String::from("enum Big { ");
    for i in 0..300 {
        big.push_str(&format!("B{}, ", i));
    }
    big.push_str("}\n");
    let text = format!(
        r##"enum Kind {{ TICK, TRADE, NOTE }}
{big}
class Ev {{ i64 at; Kind kind; i32 n; }}
class Tagged {{ u8[.*] text; Kind kind; Big big; i16 x; }}

string name(Kind k) {{
    return switch (k) {{ case TICK => "tick"; case TRADE => "trade"; case NOTE => "note"; }};
}}

void main() {{
    Ev[..>] evs = [];
    for (i64 i = 0; i < 9; i++) {{
        Kind k = i % 3 == 0 ? Kind.NOTE : i % 3 == 1 ? Kind.TRADE : Kind.TICK;
        evs +> new Ev(i, k, (i32) i);
    }}
    i64 trades = 0;
    hashmap<Kind, i64> counts = [];
    for (Ev& e : evs) {{
        if (e.kind == Kind.TRADE) {{ trades += e.n; }}
        i64& c = counts.getOrAdd(e.kind, 0);
        c += e.at;
    }}
    Kind[..>] ks = [];
    for (Ev& e : evs) {{ ks +> e.kind; }}
    ks.sort();
    Tagged[..>] tags = [];
    tags +> new Tagged("first", Kind.NOTE, Big.B299, 7);
    tags +> new Tagged("second", Kind.TICK, Big.B43, -7);
    for (Tagged& t : tags) {{
        println("${{t.text}} ${{name(t.kind)}} ${{t.big == Big.B299}} ${{t.big == Big.B43}} ${{t.x}}");
    }}
    i64 tick @e1 = counts.get(Kind.TICK);
    i64 note @e2 = counts.get(Kind.NOTE);
    println("${{trades}} ${{tick}} ${{note}} ${{name(ks[0])}} ${{name(ks[8])}} ${{Kind.TICK < Kind.NOTE}} ${{Big.B43 < Big.B299}}");
}}
"##
    );
    prints(
        &text,
        "first note true false 7\nsecond tick false true -7\n12 15 9 tick note true true\n",
    );
    let file = SourceFile::new("prog.zn", &text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles");
    assert!(c.contains("uint8_t f_kind;"), "Kind should be one byte");
    assert!(c.contains("uint16_t f_big;"), "Big should be two bytes");
    // Largest first, so the one-byte field doesn't pad the 16-byte struct out to 24.
    assert!(c.contains("int64_t f_at; int32_t f_n; uint8_t f_kind;"));
}

/// `status.name` (STDLIB §1.4): the names of DESIGN §7.7, the C name of an operating-system
/// code without one, and "" for a program's own codes.
#[test]
fn status_names() {
    prints(
        r##"void main() {
    println("${status.name(0)} ${status.name(2)} ${status.name(3)} ${status.name(200)} [${status.name(230)}] ${status.message(200)}");
}
"##,
        "OK NOT_FOUND ESRCH ABANDONED [] Abandoned: a failure inside wasn't read\n",
    );
}

/// `return ## e;` passes on `e`'s value and the status `@` reads from it (DESIGN §7.2): a
/// call's, an index's, a `void` call's in a function or constructor that returns nothing,
/// and an array's built where the caller says. The trail says it was passed on.
#[test]
fn return_pass_on() {
    let exe = build(
        r##"import zink.hash.*;

i64 parsePort(string s) {
    i64 n @err = i64.parse(s);
    if (err) {
        return #status.INVALID 0;
    }
    return n;
}

i64 portOf(string addr) {
    i64 colon @none = addr.find(":");
    if (none) {
        return #status.MISSING 0;
    }
    return ## parsePort(addr[colon + 1:addr.len]);
}

i64[..~] stack = [];

void push(i64 x) {
    if (x < 0) {
        return #status.INVALID;
    }
    stack +> x;
}

void pushThen(i64 x) {
    push(1);
    return ## push(x);
}

u8[.] digest(string s, i64 n) {
    return ## hash.shake_128(s, n);
}

i64 at(i64 i) {
    return ## stack[i];
}

class Box {
    i64 v;
    new(i64 x) {
        v = x;
        return ## push(x);
    }
}

void main(string[.] args) {
    i64 p @err @*t = portOf("example.com:http");
    println("${p} ${status.name(err)} ${t.len} ${t[1].function} ${t[1].line} ${t[1].unread}");
    i64 q @e2 = portOf("example.com:8080");
    @e2 = pushThen(-1);
    println("${q} ${status.name(e2)} ${stack.len}");
    u8[.] d @e3 = digest("abc", 4);
    u8[.] d2 @e4 = digest("abc", -1);
    println("${d.len} ${e3} ${d2.len} ${status.name(e4)}");
    i64 a @e5 = at(0);
    i64 b @e6 = at(9);
    Box k @e7 = new Box(-5);
    println("${a} ${e5} ${b} ${status.name(e6)} ${status.name(e7)}");
    if (args[0] == "stop") { i64 x = portOf("y:z"); }
}
"##,
    );
    let r = exec(&exe, &["go"]);
    assert_eq!(
        r.stdout,
        "0 INVALID 2 portOf 16 false\n8080 INVALID 1\n4 0 0 INVALID\n1 0 0 RANGE INVALID\n"
    );
    let r = exec(&exe, &["stop"]);
    assert_eq!(
        r.stderr,
        "prog.zn:62: `portOf` failed with INVALID, and nothing read its status\n    `parsePort` returned it at prog.zn:6\n    `portOf` passed it on at prog.zn:16\n"
    );
}

/// Every function value can fail (DESIGN §9.3): a call through one gives the lambda's
/// status, which `@` reads, and which stops the program when nothing does. A lambda passed
/// to a built-in fails that call, which stops partway: `sort`, `fold`, `findIndex`, `any`.
/// `return ##` works in a lambda, and the trail names it.
#[test]
fn lambdas_can_fail() {
    let exe = build(
        r##"i64 applyTwice(func(i64 => i64) f, i64 x) {
    i64 once @err = f(x);
    if (err) {
        return #err 0;
    }
    return ## f(once);
}

bool even(i64 x) {
    if (x < 0) {
        return #status.RANGE false;
    }
    return x % 2 == 0;
}

void main(string[.] args) {
    func(i64 => i64) half = (i64 x) => {
        if (x % 2 != 0) {
            return #status.INVALID 0;
        }
        return x / 2;
    };
    func(string => i64) parse = (string s) => { return ## i64.parse(s); };
    i64 a @e1 = half(8);
    i64 b @e2 = half(3);
    i64 c @e3 = applyTwice(half, 12);
    i64 d @e4 @*t = applyTwice(half, 6);
    i64 p @e5 = parse("42");
    i64 q @e6 = parse("x");
    println("${a} ${e1} ${b} ${e2} ${c} ${e3} ${d} ${e4} ${p} ${e5} ${q} ${e6} ${t[0].function}:${t[0].line} ${t[1].function}:${t[1].line}");
    i64[..>] xs = [5, 3, 7, 1];
    u8 s1 = 0;
    @s1 = xs.sort((i64 x, i64 y) => {
        if (x == 7) {
            return #status.INVALID false;
        }
        return x < y;
    });
    i64 sum @s2 = xs.fold(0, (i64 acc, i64 x) => {
        if (x > 6) {
            return #status.RANGE acc;
        }
        return acc + x;
    });
    i64 at @s3 = xs.findIndex((i64 x) => { return ## even(x - 4); });
    bool any @s4 = xs.any((i64 x) => { return ## even(x - 2); });
    i64 at2 @s5 = xs.findIndex((i64 x) => { return ## even(x + 1); });
    println("${status.name(s1)} ${xs} ${sum} ${status.name(s2)} ${at} ${status.name(s3)} ${any} ${status.name(s4)} ${at2} ${s5}");
    if (args[0] == "value") { i64 z = half(5); }
    if (args[0] == "sort") { xs.sort((i64 x, i64 y) => { if (x == 7) { return #status.INVALID false; } return x < y; }); }
}
"##,
    );
    let r = exec(&exe, &["go"]);
    assert_eq!(
        r.stdout,
        "4 0 0 22 3 0 0 22 42 0 0 22 lambda:19 applyTwice:6\nINVALID [3, 5, 1, 7] 0 RANGE 0 RANGE false RANGE 0 0\n"
    );
    let r = exec(&exe, &["value"]);
    assert_eq!(
        r.stderr,
        "prog.zn:49: `half` failed with INVALID, and nothing read its status\n    `lambda` returned it at prog.zn:19\n"
    );
    let r = exec(&exe, &["sort"]);
    assert_eq!(
        r.stderr,
        "prog.zn:50: `sort` failed with INVALID, and nothing read its status\n    `lambda` returned it at prog.zn:50\n"
    );
}

/// `append` on a capped `u8` array (STDLIB §3.6): all of the text or none of it, FULL
/// without room, interpolated or not, on a ring buffer too.
#[test]
fn append_to_capped_arrays() {
    prints(
        r#"void main() {
    u8[..~16] a = [];
    a.append("hello");
    i64 n = 42;
    a.append(" n=${n}!");
    u8 full = @a.append(" this is too long");
    println("[${a}] ${a.len} ${status.name(full)}");
    u8[~.~8] ring = [];
    ring.append("abc");
    ring +< 'z';
    ring.append("de");
    println("[${ring}]");
    string s = "xyz";
    u8[..~4] b = [];
    b.append(s);
    u8 f2 = @b.append(s);
    println("[${b}] ${status.name(f2)}");
}
"#,
        "[hello n=42!] 11 FULL\n[zabcde]\n[xyz] FULL\n",
    );
}

// ---------------------------------------------------------------- threads

/// zink.thread (STDLIB §10.3): workers spawned from lambdas, with copies of what they
/// capture, a loop's counter at each spawn included; queues between them, closed to end
/// the workers' loops; workers that spawn workers; join giving the status a worker's
/// lambda ended with; `@^` inside a worker; and a worker's growable locals on data
/// stacks of its own.
#[test]
fn workers_and_queues() {
    prints(
        r#"import zink.thread.*;

class Job { i64 n; }
class Done { i64 n; i64 square; }

i64 total(i64 n) {
    i64[..>] xs = [];
    for (i64 i = 0; i < n; i++) { xs +> i; }
    i64 s = 0;
    for (i64 x : xs) { s += x; }
    return s;
}

i64 seventh(i64[..>]& xs) { return xs[7]; }

void failing(i64 code) {
    if (code > 0) { return #status.NOT_FOUND; }
}

void main() {
    queue<Job> jobs = [];
    queue<Done> done = [];
    Worker[..>] ws = [];
    for (i64 w = 0; w < 4; w++) {
        ws +> thread.spawn(() => {
            while (Job j : jobs.get()) { done.put(new Done(j.n, j.n * j.n + total(w) * 0)); }
        });
    }
    for (i64 i = 1; i <= 100; i++) { jobs.put(new Job(i)); }
    jobs.close();
    i64 sum = 0;
    for (i64 i = 0; i < 100; i++) { sum += done.get().square; }
    for (Worker& w : ws) { w.join(); }
    println("squares ${sum}");

    queue<i64> sums = [];
    Worker boss = thread.spawn(() => {
        Worker[..>] kids = [];
        for (i64 j = 1; j <= 4; j++) { kids +> thread.spawn(() => sums.put(total(j * 10))); }
        for (Worker& k : kids) { k.join(); }
        sums.close();
    });
    i64 all = 0;
    while (i64 s : sums.get()) { all += s; }
    boss.join();
    println("nested ${all}");

    Worker f = thread.spawn(() => { return ## failing(1); });
    Worker g = thread.spawn(() => { return ## failing(0); });
    u8 st = @f.join();
    u8 st2 = @g.join();
    Worker c = thread.spawn(() => {
        i64[..>] xs = [1, 2, 3];
        u8 caught = @^seventh(xs);
        println("caught ${status.name(caught)}");
    });
    c.join();
    println("joined ${status.name(st)} ${status.name(st2)}, cores ${thread.cores() > 0}");
}
"#,
        "squares 338350\nnested 1450\ncaught RANGE\njoined NOT_FOUND OK, cores true\n",
    );
}

/// A queue's statuses: EMPTY from poll, TIMEOUT from a get that waits, FULL at its limit,
/// END for a put once it's closed and for a get once it's empty too, and INVALID from a
/// queue that is a zero value, as a failed get of a class holding one gives.
#[test]
fn queue_statuses() {
    prints(
        r#"import zink.thread.*;
import zink.time.*;

class Pipe { queue<i64> q; }

void main() {
    queue<i64> q = [];
    i64 v @e1 = q.poll();
    i64 w @e2 = q.get(Duration.ms(20));
    q.limit(1);
    q.put(5);
    u8 e3 = @q.put(6);
    println("waiting ${q.len}");
    q.close();
    u8 e4 = @q.put(7);
    i64 a @e5 = q.get();
    i64 b @e6 = q.get();
    println("${status.name(e1)} ${status.name(e2)} ${status.name(e3)} ${status.name(e4)} ${a} ${status.name(e5)} ${status.name(e6)} ${v + w + b}");
    queue<Pipe> pipes = [];
    Pipe none @_ = pipes.poll();
    u8 e7 = @none.q.put(1);
    println("${status.name(e7)}");
}
"#,
        "waiting 1\nEMPTY TIMEOUT FULL END 5 OK END 0\nINVALID\n",
    );
}

/// A worker gets a copy of the program's statics when it's spawned: numbers, and arrays
/// with their elements, views of string literals included. What it changes stays its
/// own, and what the spawning thread changes afterwards doesn't reach it.
#[test]
fn workers_get_copies_of_statics() {
    prints(
        r#"import zink.thread.*;

class Kind { string name; i64 weight; }

i64 counter = 10;
Kind[..>] KINDS = [];
i64[..>] PRIMES = [];

void main() {
    KINDS +> new Kind("stone", 3) +> new Kind("dirt", 1);
    PRIMES +> 2 +> 3 +> 5;
    counter = 42;
    queue<i64> back = [];
    Worker w = thread.spawn(() => {
        counter += 1;
        PRIMES +> 7;
        back.put(counter);
        back.put(PRIMES.len);
        println("${KINDS[0].name} ${KINDS[1].weight} ${PRIMES}");
    });
    i64 theirs = back.get();
    i64 len = back.get();
    w.join();
    println("${counter} ${theirs} ${PRIMES.len} ${len}");
}
"#,
        "stone 1 [2, 3, 5, 7]\n42 43 3 4\n",
    );
}

/// A failure nothing reads in a worker stops the program, as in main; and lines from many
/// workers come out whole.
#[test]
fn worker_failures_and_output() {
    let exe = build(
        r#"import zink.thread.*;

i64 parse(string s) { return i64.parse(s); }

void main(string[.] args) {
    if (args[0] == "fail") {
        Worker w = thread.spawn(() => {
            i64 n = parse("nope");
            println("not reached ${n}");
        });
        w.join();
        println("not reached either");
        return;
    }
    Worker[..>] ws = [];
    for (i64 t = 0; t < 8; t++) {
        ws +> thread.spawn(() => {
            for (i64 k = 0; k < 500; k++) { println("worker ${t} line ${k} ------------------------------ end"); }
        });
    }
    for (Worker& w : ws) { w.join(); }
}
"#,
    );
    let r = exec(&exe, &["fail"]);
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout, "");
    assert!(
        r.stderr
            .contains("prog.zn:3: `parse` failed with INVALID, and nothing read its status"),
        "{}",
        r.stderr
    );
    let r = exec(&exe, &["lines"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 4000);
    for l in &lines {
        let parts: Vec<&str> = l.split(' ').collect();
        assert!(
            parts.len() == 6 && parts[0] == "worker" && parts[2] == "line" && parts[5] == "end",
            "{:?}",
            l
        );
    }
}

// ---------------------------------------------------------------- bugs the documentation found

/// A `T[..>]&` parameter takes any array that can be appended to, and a plain `T[..>]`
/// any array, each layout getting a copy of the function (DESIGN §4.3): capped, fixed,
/// cursor and double-ended arrays, through generic functions, methods, recursion and
/// calls that pass the parameter on, with a push past a capped array's room failing with
/// FULL. A capped array once crashed such a function, and a cursor array lost its pushes.
#[test]
fn every_layout_reaches_a_capability_parameter() {
    let text = r#"<T> void addAll(T[..>]& out, T x, i64 n) { for (i64 i = 0; i < n; i++) { out +> x; } }
class Acc {
    i64 seen = 0;
    mut void take(i64[..>]& out) { out +> seen; seen++; }
}
void countdown(i64[..>]& out, i64 n) {
    if (n == 0) { return; }
    out +> n;
    countdown(out, n - 1);
}
i64 sumOf(i64[:] xs) { i64 s = 0; for (i64 x : xs) { s += x; } return s; }
i64 viaSlice(i64[..>]& out) { return sumOf(out); }
void sorted(i64[..>]& out) { out.sort((i64 a, i64 b) => a > b); }
i64 total(i64[..>] xs) { i64 s = 0; for (i64 x : xs) { s += x; } return s; }
void fill(u8[..>]& buf) { buf.append("abcdefgh"); }
void main(string[.] args) {
    i64[..~8] a = [];
    addAll(a, 3, 2);
    Acc acc = new Acc();
    acc.take(a);
    acc.take(a);
    countdown(a, 3);
    sorted(a);
    println("${a} ${viaSlice(a)}");
    i64[~.~] dq = [];
    addAll(dq, 5, 3);
    i64[~] cur = [1];
    addAll(cur, 2, 1);
    i64[.3] f = [4, 5, 6];
    u8[..~16] text = [];
    fill(text);
    println("${dq} ${cur} ${total(f)} ${total(a)} ${text}");
    if (args.len > 0) {
        i64[..~2] small = [];
        addAll(small, 1, 3);
    }
}
"#;
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(
        r.stdout, "[3, 3, 3, 2, 1, 1, 0] 13\n[5, 5, 5] [1, 2] 15 13 abcdefgh\n",
        "{}",
        r.stderr
    );
    let r = exec(&exe, &["full"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("`+>` failed with FULL"), "{}", r.stderr);
}

/// What a copy for a layout can't follow its parameter through is refused, not
/// miscompiled: a reference bound to it, a lambda that captures it and isn't inlined, and
/// the library's C, which fills only an array on a data stack.
#[test]
fn what_a_layout_copy_cant_follow_is_refused() {
    let bad = |text: &str, needle: &str| {
        let file = SourceFile::new("prog.zn", text);
        let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
        assert!(c.is_none());
        let shown: String = diags[0].iter().map(|d| render(&file, d)).collect();
        assert!(shown.contains(needle), "{}", shown);
    };
    bad(
        "void bad(i64[..>]& out) { i64[..>]& b = out; b +> 1; }\nvoid main() { i64[..~4] a = []; bad(a); }\n",
        "this use of `out`, which the call on line 2 gives a `i64[..~4]`",
    );
    bad(
        "void apply(func(i64 => void) f) { f(1); }\nvoid bad(i64[..>]& out) { apply((i64 x) => println(\"${out.len} ${x}\")); }\nvoid main() { i64[..~4] a = []; bad(a); }\n",
        "this use of `out`",
    );
    bad(
        "import zink.io.*;\nvoid main() { u8[..~64] small = []; i64 n @e = stdin.read(small, 10); }\n",
        "this call can't take a `u8[..~64]` yet: the library's C fills only a `u8[..>]`",
    );
}

/// Copying a value with a growable field isn't supported yet: the copy would share the
/// field's storage with the original, so `logs +> a` once made an element that appending to
/// `a` changed, and a view kept in it could outlive what it pointed into. Each copy is now
/// refused; a method's plain parameter, a read-only copy for the call, may still share it.
#[test]
fn values_with_growable_fields_arent_copied() {
    for (text, needle) in [
        (
            "class Log { i64 n; u8[..>] text; }\nvoid main() { Log a = new Log(0); Log[..>] logs = []; logs +> a; }\n",
            "2:63: error: the C backend doesn't support copying a value with a growable field",
        ),
        (
            "class Log { i64 n; u8[..>] text; }\nLog pass(Log l) { return l; }\nvoid main() { Log a = new Log(0); Log b = pass(a); }\n",
            "2:26: error: the C backend doesn't support copying a value with a growable field",
        ),
    ] {
        let file = SourceFile::new("prog.zn", text);
        let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
        assert!(c.is_none());
        let shown: String = diags[0].iter().map(|d| render(&file, d)).collect();
        assert!(shown.contains(needle), "{}", shown);
    }
    prints(
        "class Log { i64 n; u8[..>] text; }\nvoid show(Log l) { println(\"${l.n} ${l.text}\"); }\nvoid main() { Log a = new Log(3); a.text.append(\"x\"); show(a); }\n",
        "3 x\n",
    );
}

/// A constructor that fails, with nothing reading its status, stops the program, as a
/// function's failure does; it once went on with the zero value.
#[test]
fn an_unread_failing_constructor_stops_the_program() {
    let text = "class C { i64 n; new(bool f) { if (f) { return #status.INVALID; } n = 1; } }\nC passOn(bool f) { return ## new C(f); }\nvoid main(string[.] args) {\n    C[..>] cs = [];\n    cs +> new C(false);\n    C ok @e = passOn(true);\n    println(\"${cs.len} ${status.name(e)}\");\n    if (args.len > 0) { C c = new C(true); println(\"after ${c.n}\"); }\n    if (args.len > 1) { cs +> new C(true); }\n}\n";
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(r.stdout, "1 INVALID\n", "{}", r.stderr);
    for args in [&["x"][..], &["x", "y"][..]] {
        let r = exec(&exe, args);
        assert_eq!(r.code, 1);
        assert!(
            r.stderr
                .contains("`new C` failed with INVALID, and nothing read its status"),
            "{}",
            r.stderr
        );
        assert!(!r.stdout.contains("after"));
    }
}

/// `==` on arrays compares the elements with `==`: equal text in two places is equal,
/// `-0.0` equals `0.0`, and a NaN equals nothing. It once compared their bytes.
#[test]
fn arrays_compare_element_by_element() {
    prints(
        &body(
            "u8[..>] b1 = [];\nb1.append(\"ab\");\nu8[..>] b2 = [];\nb2.append(\"ab\");\nstring[.] xs = [b1[:]];\nstring[.] ys = [b2[:]];\nf64[.] a = [0.0, 1.5];\nf64[.] b = [-0.0, 1.5];\nf64[.] c = [f64.NAN];\ni64[.] d = [1, 2];\ni64[..>] e = [];\ne +> 1;\ne +> 2;\nprintln(\"${xs == ys} ${xs != ys} ${a == b} ${c == c} ${d == e}\");",
        ),
        "true false true false true\n",
    );
}

/// The natural order puts a NaN last (DESIGN §10.1): in `min` and `max`, both the
/// functions and the array methods, and in sorts both ways. They once depended on where
/// the NaN was. `min` and `max` take strings too.
#[test]
fn nan_is_last_in_the_natural_order() {
    prints(
        &body(
            "f64 nan = f64.NAN;\nf64[.] a = [nan, 1.0, 3.0];\nf64[.] b = [1.0, nan, 3.0];\nf64[.] c = [1.0, 3.0, nan];\nf64 x1 @e1 = a.min();\nf64 x2 @e2 = b.min();\nf64 x3 @e3 = c.min();\nf64 y1 @e4 = a.max();\nf64 y2 @e5 = b.max();\nf64 y3 @e6 = c.max();\nprintln(\"${x1} ${x2} ${x3} ${y1} ${y2} ${y3}\");\nprintln(\"${min(nan, 1.0)} ${min(1.0, nan)} ${max(nan, 1.0)} ${max(1.0, nan)}\");\nprintln(\"${min(\"pear\", \"apple\")} ${max(\"pear\", \"apple\")}\");\nstring[.] s = [\"pear\", \"apple\", \"zoo\"];\nstring lo @e7 = s.min();\nstring hi @e8 = s.max();\nf64[..>] d = [2.0, nan, -1.0, nan, 0.5];\nd.sort();\nprintln(\"${lo} ${hi} ${d}\");\nd.sortDescending();\nprintln(\"${d}\");",
        ),
        "1.0 1.0 1.0 NaN NaN NaN\n1.0 1.0 NaN NaN\napple pear\napple zoo [-1.0, 0.5, 2.0, NaN, NaN]\n[2.0, 0.5, -1.0, NaN, NaN]\n",
    );
}

/// Programs whose C didn't compile: a fixed or capped array copied from one of another
/// layout, a `switch` on a `u8` array, and a block lambda returning a tuple.
#[test]
fn copies_between_layouts_and_switches_on_arrays() {
    let text = "void main(string[.] args) {\n    i64[..>] a = [];\n    a +> 1; a +> 2; a +> 3;\n    i64[.3] f = a;\n    i64[..~4] g = a;\n    i64[.3] h = g;\n    u8[..~8] b = [];\n    b.append(\"hi\");\n    switch (b) { case \"hi\" => println(\"yes\"); default => println(\"no\"); }\n    string r = switch (b) { case \"hi\" => \"y\"; default => \"n\"; };\n    func(i64 => (i64, i64)) t = (i64 x) => { return (x, x + 1); };\n    (i64 p, i64 q) = t(3);\n    println(\"${f} ${g} ${h} ${r} ${p} ${q}\");\n    if (args.len > 0) { i64[..~2] small = a; }\n}\n";
    let exe = build(text);
    let r = exec(&exe, &[]);
    assert_eq!(
        r.stdout, "yes\n[1, 2, 3] [1, 2, 3] [1, 2, 3] y 3 4\n",
        "{}",
        r.stderr
    );
    let r = exec(&exe, &["x"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("the value doesn't fit in an array that holds 2"),
        "{}",
        r.stderr
    );
}

/// What's refused when the program is built, where the C once failed: no `main`, a
/// class's `main`, two `main`s, and variable-size records in tuples, maps and pools.
#[test]
fn programs_the_c_backend_refuses_clearly() {
    for (text, needle) in [
        (
            "void helper() { }\n",
            "this program has no `main` to start from",
        ),
        (
            "class App { public static void main() { } }\n",
            "this program has no `main`: `App.main` is a method of a class, not where a program starts",
        ),
        (
            "void main() { }\nvoid main(string[.] args) { }\n",
            "2:6: error: a program starts from one `main`, and this is another",
        ),
        (
            "class Item { u8[.] name; i64 n; }\n(Item, i64) two() { return (new Item(\"x\", 1), 2); }\nvoid main() { (Item it, i64 k) = two(); }\n",
            "doesn't support a variable-size record in a tuple",
        ),
        (
            "class Item { u8[.] name; i64 n; }\nvoid main() { pool<Item> p = []; }\n",
            "doesn't support variable-size records in a set or a pool",
        ),
        (
            "class Item { u8[.] name; i64 n; }\nvoid main() { hashmap<i64, Item> m = []; }\n",
            "doesn't support variable-size records in a hash map",
        ),
        (
            "class V { i64 n; }\nvoid main() { V[.] a = [new V(1)]; V[.] b = [new V(1)]; println(\"${a == b}\"); }\n",
            "doesn't support comparing arrays of V",
        ),
    ] {
        let file = SourceFile::new("prog.zn", text);
        let (diags, c) = zink::compile_c(std::slice::from_ref(&file));
        assert!(c.is_none(), "{}", text);
        let shown: String = diags[0].iter().map(|d| render(&file, d)).collect();
        assert!(shown.contains(needle), "{}", shown);
    }
}

/// `extern.errno()` and the library's failures report `EPERM` as `PERMISSION`, since 1
/// is `FAILED` (DESIGN §7.7).
#[test]
fn eperm_is_permission() {
    if unsafe { libc_geteuid() } == 0 {
        return;
    }
    prints(
        "extern import signal.h;\nvoid main() {\n    i32 r = kill(1, 0);\n    u8 e = extern.errno();\n    println(\"${r} ${status.name(e)}\");\n}\n",
        "-1 PERMISSION\n",
    );
}

unsafe extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}

/// `hex.decode` is all or nothing, as `base64.decode` is: on a bad digit `out` is as it
/// was.
#[test]
fn hex_decode_is_all_or_nothing() {
    prints(
        "import zink.encoding.*;\nvoid main() {\n    u8[..>] out = [];\n    out.append(\"kept:\");\n    u8 e = @hex.decode(\"41zz\", out);\n    hex.decode(\"4142\", out);\n    println(\"${status.name(e)} ${out}\");\n}\n",
        "INVALID kept:AB\n",
    );
}

/// A program's own `-h` flag is its own, and help is then `--help` alone.
#[test]
fn a_programs_own_h_flag_wins() {
    let text = "import zink.cli.*;\nvoid main(string[.] args) {\n    Args cli = new Args(\"du\", \"disk use\");\n    cli.flag('h', \"human\", \"sizes like 1K\");\n    u8 code @st = cli.parseOrStop(args);\n    if (st) { return #code; }\n    println(\"human ${cli.has(\"human\")}\");\n}\n";
    let exe = build(text);
    let r = exec(&exe, &["-h"]);
    assert_eq!(r.stdout, "human true\n", "{}", r.stderr);
    let r = exec(&exe, &["--help"]);
    assert!(
        r.stdout
            .contains("      --help     show this help and exit"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("-h, --help"), "{}", r.stdout);
}

/// Constants: worked out when the program is compiled, usable as caps and case labels,
/// and the same in every thread, which doesn't copy them (DESIGN §6.1).
#[test]
fn constants_give_caps_labels_and_values() {
    prints(
        "class Blocks {\n    public static final u8 GRASS = 1;\n    public static final u8 STONE = GRASS + 1;\n    public static final i64 NAME = 4;\n    public static final string HELLO = \"hi\";\n    static final u32 ALL = ~0;\n    static final bool BIG = NAME > 2;\n}\nstatic final i64 THREE = 3;\nvoid main() {\n    u8[..~Blocks.NAME] name = [];\n    name +> 'a' +> 'b';\n    i64[.THREE] three = [];\n    name +> 'c' +> 'd';\n    u8 e = @name.push('e');\n    println(\"${name} ${three.len} ${status.name(e)} ${Blocks.ALL} ${Blocks.BIG}\");\n    for (u8 b = 0; b < 4; b++) {\n        switch (b) {\n            case Blocks.GRASS => println(\"grass\");\n            case Blocks.STONE, THREE => println(\"stone\");\n            default => println(\"air\");\n        }\n    }\n    switch (\"hi\") {\n        case Blocks.HELLO => println(\"hello\");\n        default => println(\"?\");\n    }\n}\n",
        "abcd 3 FULL 4294967295 true\nair\ngrass\nstone\nstone\nhello\n",
    );
    prints(
        "import zink.thread.*;\nstatic final i64 N = 1000;\nstatic i64 count = 0;\ni64 work() {\n    i64 s = 0;\n    for (i64 i = 0; i < N; i++) { s += i; }\n    count += 1;\n    return s + count;\n}\nvoid main() {\n    queue<i64> q = [];\n    var w = thread.spawn(() => { q.put(work()); });\n    w.join();\n    println(\"${q.get()} ${count} ${N}\");\n}\n",
        "499501 0 1000\n",
    );
}

/// A `final` field changes only when its whole value is replaced (DESIGN §6.1).
#[test]
fn final_fields_hold_while_values_move() {
    prints(
        "class Item {\n    final i64 id;\n    final i64[..~4] log;\n    f64 w;\n    new(i64 id, f64 w) { this.id = id; this.w = w; log = []; log +> id +> id * 2; }\n    mut void heavier(f64 by) { w += by; }\n}\nvoid main() {\n    Item[..>] items = [];\n    items +> new Item(3, 0.5) +> new Item(1, 2.0) +> new Item(2, 1.0);\n    items.sortBy((Item it) => it.id);\n    items[0].heavier(1.0);\n    items[2] = new Item(9, 0.0);\n    for (Item it : items) { println(\"${it.id} ${it.w} ${it.log[1]}\"); }\n}\n",
        "1 3.0 2\n2 1.0 4\n9 0.0 18\n",
    );
}

// ---------------------------------------------------------------- the audit of 2026-11-25 (TODO.md 22-27)

/// Item 22: an empty capped array with a cap above 65535, whose counter is 32 bits, reverses
/// to nothing rather than swapping with 4294967295.
#[test]
fn reversing_an_empty_wide_capped_array() {
    prints(
        &body(
            "u8[..~70000] c = [];\nc.reverse();\nu8[~.~70000] r = [];\nr.reverse();\ni64[..~3] s = [1, 2, 3];\ns.reverse();\nprintln(\"${c.len} ${r.len} ${s}\");",
        ),
        "0 0 [3, 2, 1]\n",
    );
}

/// Item 23: a chunked array cleared after its chunks grew starts again with small ones.
#[test]
fn a_cleared_chunked_array_keeps_its_order() {
    let want: Vec<String> = (1001..1040).map(|i| i.to_string()).collect();
    prints(
        &body(
            "i64[~$] c = [];\nfor (i64 i = 0; i < 2000; i++) { c +> i; }\nfor (i64 i = 0; i < 20; i++) { @_ = c -<; }\nc.clear();\nfor (i64 i = 0; i < 40; i++) { c +> 1000 + i; }\n@_ = c -<;\nprintln(\"${c}\");",
        ),
        &format!("[{}]\n", want.join(", ")),
    );
}

/// Item 24: the longest `fixed` there is, 309 digits and 100 decimals, all of it.
#[test]
fn the_longest_fixed() {
    let r = run(
        &body("f64 x = 1.7976931348623157e308;\nprintln(\"${x.fixed(100)} ${(-x).fixed(100)}\");"),
        &[],
    );
    let (pos, neg) = r.stdout.trim_end().split_once(' ').expect("two parts");
    assert_eq!(pos.len(), 410, "{}", r.stdout);
    assert!(
        pos.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
        "{:?}",
        pos
    );
    assert!(
        pos.starts_with("17976931348623157") && pos.ends_with(&"0".repeat(100)),
        "{}",
        pos
    );
    assert_eq!(neg, format!("-{}", pos));
}

/// Item 25: status names and messages last: the next call doesn't change an earlier one.
#[test]
fn status_texts_last() {
    prints(
        &body(
            "string a = status.name(201);\nstring b = status.name(202);\nstring e1 = status.message(150);\nstring e2 = status.message(151);\nstring e3 = status.message(230);\nstring e4 = status.message(231);\nprintln(\"${a} ${b} ${e1 != e2} ${e3} ${e4}\");",
        ),
        "201 202 true Error 230 Error 231\n",
    );
}

/// Item 26: one thread changing the environment while another starts processes with
/// their own.
#[test]
fn the_environment_with_threads() {
    prints(
        "import zink.os.*;\nimport zink.thread.*;\nvoid main() {\n    Worker setter = thread.spawn(() => { for (i64 i = 0; i < 500; i++) { env.set(\"ZK_RACE_${i}\", \"v\"); } });\n    Worker runner = thread.spawn(() => { for (i64 i = 0; i < 20; i++) { Command c = new Command(\"true\"); c.setEnv(\"ONE\", \"1\"); c.run(); } });\n    setter.join();\n    runner.join();\n    println(\"done\");\n}\n",
        "done\n",
    );
}

/// Item 27: a queue that never empties stays near the middle of its reservation, so its
/// memory stays small however long it runs.
#[test]
fn queues_dont_drift() {
    let text = "import zink.io.*;\nvoid main() {\n    i64[~.~] q = [];\n    i64[~] c = [];\n    q +> 0;\n    c +> 0;\n    for (i64 i = 0; i < 40000000; i++) {\n        q +> i;\n        @_ = q -<;\n        c +> i;\n        @_ = c -<;\n    }\n    u8[..>] status = [];\n    File.readAll(\"/proc/self/status\", status);\n    for (string line : status.lines()) {\n        if (line.startsWith(\"VmHWM:\")) { println(line); }\n    }\n    println(\"${q.len} ${q[0]} ${c.len} ${c[0]}\");\n}\n";
    let r = run(text, &[]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let kb: u64 = r
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .expect("VmHWM");
    // Without recentering, 40M steps touch 320 MB of deque and 160 MB of index.
    assert!(kb < 64 * 1024, "peak memory {} kB", kb);
    assert!(
        r.stdout.ends_with("1 39999999 1 39999999\n"),
        "{}",
        r.stdout
    );
}

// ---------------------------------------------------------------- security (TODO.md)

/// A scratch directory of its own for one test.
fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("made the directory");
    d
}

/// Text with a NUL byte is INVALID wherever the library gives it to the system, rather
/// than cut short there: `real.txt\0.png` doesn't reach `real.txt` (STDLIB §1.3).
#[test]
fn text_with_a_nul_is_invalid_where_it_reaches_c() {
    let d = scratch("nul-text");
    std::fs::write(d.join("real.txt"), "old\n").unwrap();
    let r = run(
        r##"import zink.io.*;
import zink.os.*;

void main(string[.] args) {
    string dir = args[0];
    u8[.] t @read = File.readAll("${dir}/real.txt\u{0}.png");
    u8 wrote = @File.writeAll("${dir}/real.txt\u{0}.png", "new\n");
    u8 added = @File.appendAll("${dir}/real.txt\u{0}x", "more\n");
    File f @opened = File.open("${dir}/real.txt\u{0}x");
    Stat s @stat = fs.stat("${dir}/real.txt\u{0}x");
    u8 made = @fs.mkdir("${dir}/new\u{0}x");
    u8 gone = @fs.removeAll("${dir}/real.txt\u{0}x");
    u8 copied = @fs.copy("${dir}/real.txt\u{0}x", "${dir}/copy");
    Dir dd @opendir = Dir.open("${dir}\u{0}x");
    u8 set = @env.set("ZK\u{0}X", "1");
    u8 set2 = @env.set("ZK", "a\u{0}b");
    string v @got = env.get("PATH\u{0}x");
    u8[.] p @which = process.which("sh\u{0}x");
    println("${status.name(read)} ${status.name(wrote)} ${status.name(added)} ${status.name(opened)} ${status.name(stat)} ${status.name(made)} ${status.name(gone)} ${status.name(copied)} ${status.name(opendir)}");
    println("${status.name(set)} ${status.name(set2)} ${status.name(got)} ${status.name(which)} ${fs.exists("${dir}/real.txt\u{0}x")}");
}
"##,
        &[d.to_str().unwrap()],
    );
    assert_eq!(
        (r.stdout.as_str(), r.stderr.as_str()),
        (
            "INVALID INVALID INVALID INVALID INVALID INVALID INVALID INVALID INVALID\nINVALID INVALID MISSING INVALID false\n",
            ""
        )
    );
    assert_eq!(
        std::fs::read_to_string(d.join("real.txt")).unwrap(),
        "old\n"
    );
    assert!(!d.join("copy").exists() && !d.join("new").exists());
}

/// An argument reaches the program exactly as given, whatever byte it starts with, and one
/// that can't, or an environment change with a bad name, makes the command INVALID
/// (STDLIB §5.1).
#[test]
fn command_arguments_reach_the_program_as_given() {
    let r = run(
        r##"import zink.os.*;

void main() {
    Command c = new Command("sh");
    c.args(["-c", "printf '%s|%s|%s\\n' \"\$1\" \"\${INJECTED-unset}\" \"\$#\"", "sh"]);
    c.arg("\u{1}INJECTED=x");
    c.arg("\u{2}PATH");
    u8[..>] out = [];
    Exit e @err = c.output(out);
    print("${status.name(err)} ${out[0]} ${out[1:]}");
    string[.] bads = ["x\u{0}y", ""];
    for (string bad : bads) {
        Command n = new Command("true");
        n.arg(bad);
        Exit e2 @run = n.run();
        Child ch @spawned = n.spawn();
        println("[${status.name(run)} ${status.name(spawned)}]");
    }
    Command u = new Command("true");
    u.unsetEnv("A=B");
    Command s = new Command("true");
    s.setEnv("", "x");
    Command v = new Command("true");
    v.setEnv("A", "x\u{0}y");
    Exit eu @ue = u.run();
    Exit es @se = s.run();
    Exit ev @ve = v.run();
    println("${status.name(ue)} ${status.name(se)} ${status.name(ve)}");
    Command ok = new Command("sh");
    ok.args(["-c", "echo \"\${ZK_A}|\${ZK_B-unset}\""]);
    ok.setEnv("ZK_A", "a=b");
    ok.setEnv("ZK_B", "b");
    ok.unsetEnv("ZK_B");
    ok.run();
}
"##,
        &[],
    );
    // `$1` is byte 1 then "INJECTED=x", whole; INJECTED stays unset.
    assert_eq!(
        r.stdout,
        "OK 1 INJECTED=x|unset|2\n[INVALID INVALID]\n[OK OK]\nINVALID INVALID INVALID\na=b|unset\n"
    );
    assert_eq!(r.stderr, "");
}

/// A `File` or `Child` that was never opened, or one already closed or waited for, reaches
/// nothing: not stdin, not the whole process group, not a process that got a reaped
/// child's number (DESIGN §6.4).
#[test]
fn zero_and_stale_handles_reach_nothing() {
    let r = run(
        r##"import zink.io.*;
import zink.os.*;

void main() {
    File[..>] files = [];
    File f @range = files[5];
    u8 closed = @f.close();
    u8[..>] line = [];
    u8 read = @stdin.readLine(line);
    println("file: ${status.name(range)} ${status.name(closed)} ${status.name(read)}");

    Command bad = new Command("/nonexistent/program");
    Child failed @spawned = bad.spawn();
    u8 k = @failed.kill();
    u8 w = @failed.wait();
    println("failed spawn: ${status.name(spawned)} ${status.name(k)} ${status.name(w)}");

    Command t = new Command("true");
    Child c = t.spawn();
    Child copy = c;
    Exit x = c.wait();
    u8 k2 = @copy.kill();
    u8 w2 = @copy.wait();
    println("waited: ${x.code} ${status.name(k2)} ${status.name(w2)}");

    Command sl = new Command("sleep");
    sl.arg("10");
    Child busy = sl.spawn();
    busy.kill();
    println("still kills: ${busy.wait().signal}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "file: RANGE BAD_HANDLE END\nfailed spawn: NOT_FOUND BAD_HANDLE BAD_HANDLE\nwaited: 0 BAD_HANDLE BAD_HANDLE\nstill kills: 15\n"
    );
    assert_eq!((r.stderr.as_str(), r.code), ("", 0));
}

/// Descriptors 0, 1 and 2 are never another file's: a program started without one, or
/// that closes a standard stream, keeps what its own files are given, and output to a
/// closed stdout is still reported (STDLIB §2.1).
#[test]
fn standard_descriptors_are_never_another_files() {
    let d = scratch("std-fds");
    let exe = build(
        r##"import zink.io.*;

void main(string[.] args) {
    println("before");
    if (args.len > 1) {
        stdout.close();
    }
    File f = File.create(args[0]);
    f.write("kept\n");
    f.close();
    println("after");
}
"##,
    );
    let sh = |redirect: &str, extra: &str| {
        let out = Command::new("sh")
            .arg("-c")
            .arg(format!("exec \"$0\" \"$1\" {} {}", extra, redirect))
            .arg(&exe)
            .arg(d.join("out.txt"))
            .output()
            .expect("ran");
        let file = std::fs::read_to_string(d.join("out.txt")).unwrap_or_default();
        let _ = std::fs::remove_file(d.join("out.txt"));
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
            out.status.code().unwrap_or(-1),
            file,
        )
    };
    let started_without = |fd: &str| sh(&format!("{}<&-", fd), "");
    let fine = |out: &str| (out.to_string(), String::new(), 0, "kept\n".to_string());
    let reported = |out: &str| {
        let err = "zink: writing the output failed\n".to_string();
        (out.to_string(), err, 1, "kept\n".to_string())
    };
    assert_eq!(started_without("0"), fine("before\nafter\n"));
    assert_eq!(started_without("1"), reported(""));
    assert_eq!(started_without("2"), fine("before\nafter\n"));
    assert_eq!(sh("", "close"), reported("before\n"));
}

/// fs.removeAll never follows a link, even one put in a directory's place while it runs:
/// a second thread swaps a subdirectory for a link to a directory outside the tree once
/// removal has started, and what's outside stays (STDLIB §4.4).
#[test]
fn remove_all_never_follows_a_link() {
    let d = scratch("remove-all");
    let exe = build(
        "import zink.io.*;\n\nvoid main(string[.] args) {\n    u8 e = @fs.removeAll(args[0]);\n    println(\"${status.name(e)}\");\n}\n",
    );
    // Links, in the tree and as the root, and a deep tree.
    let out = d.join("outside");
    std::fs::create_dir_all(out.join("keep")).unwrap();
    std::fs::write(out.join("keep/precious"), "x").unwrap();
    let tree = d.join("tree");
    std::fs::create_dir_all(tree.join("a/b/c")).unwrap();
    std::fs::write(tree.join("a/b/c/f"), "y").unwrap();
    std::os::unix::fs::symlink(&out, tree.join("a/linkdir")).unwrap();
    std::os::unix::fs::symlink(out.join("keep/precious"), tree.join("linkfile")).unwrap();
    std::os::unix::fs::symlink(&out, d.join("rootlink")).unwrap();
    let mut deep = d.join("deep");
    for _ in 0..300 {
        deep.push("x");
    }
    std::fs::create_dir_all(&deep).unwrap();
    for p in ["tree", "rootlink", "deep", "missing"] {
        let r = exec(&exe, &[d.join(p).to_str().unwrap()]);
        assert_eq!(r.stdout, "OK\n", "{}", p);
        assert!(!d.join(p).exists(), "{}", p);
    }
    assert_eq!(
        std::fs::read_to_string(out.join("keep/precious")).unwrap(),
        "x"
    );
    // The race: half of such runs lost files outside with removeAll by path.
    for round in 0..12 {
        let t = d.join("race");
        let _ = std::fs::remove_dir_all(&t);
        let outside = t.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        for k in 0..20 {
            std::fs::write(outside.join(format!("f{}", k)), "x").unwrap();
        }
        let tree = t.join("tree");
        std::fs::create_dir_all(tree.join("sub")).unwrap();
        for k in 0..20 {
            std::fs::write(tree.join(format!("sub/f{}", k)), "z").unwrap();
        }
        for k in 0..400 {
            std::fs::create_dir_all(tree.join(format!("d{:03}", k))).unwrap();
            std::fs::write(tree.join(format!("d{:03}/g", k)), "").unwrap();
        }
        let tt = tree.clone();
        let swapper = std::thread::spawn(move || {
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(5) {
                if (0..400).any(|k| !tt.join(format!("d{:03}/g", k)).exists()) {
                    if std::fs::rename(tt.join("sub"), tt.join("sub.old")).is_ok() {
                        let _ = std::os::unix::fs::symlink("../outside", tt.join("sub"));
                    }
                    return;
                }
            }
        });
        exec(&exe, &[tree.to_str().unwrap()]);
        swapper.join().unwrap();
        let left = std::fs::read_dir(&outside).unwrap().count();
        assert_eq!(left, 20, "round {round}: files outside were removed");
    }
}

// ---------------------------------------------------------------- wrong results (TODO.md)

/// Runs a built program with `input` on its stdin.
fn exec_input(exe: &std::path::Path, args: &[&str], input: &str) -> Run {
    use std::io::Write;
    let mut child = Command::new(exe)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("ran");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    Run {
        stdout: String::from_utf8_lossy(&out.stdout).into(),
        stderr: String::from_utf8_lossy(&out.stderr).into(),
        code: out.status.code().unwrap_or(-1),
    }
}

/// CRC-32's table is a constant: workers first using it together get the right value,
/// where a table filled on first use raced.
#[test]
fn crc32_is_right_from_threads_first_using_it_together() {
    let r = run(
        r##"import zink.hash.*;
import zink.thread.*;

void main() {
    Worker[..~8] ws = [];
    for (i64 i = 0; i < 8; i++) {
        ws +> thread.spawn(() => {
            u32 c = hash.crc32("The quick brown fox jumps over the lazy dog");
            if (c != 0x414FA339) {
                println("wrong: ${c.hex()}");
            }
        });
    }
    for (Worker& w : ws) {
        w.join();
    }
    println("${hash.crc32("123456789").hex()}");
}
"##,
        &[],
    );
    assert_eq!((r.stdout.as_str(), r.code), ("cbf43926\n", 0));
}

/// A worker that stops the program doesn't lose what the main thread's open files hold:
/// the flush at exit reaches every thread's (DESIGN §6.4).
#[test]
fn a_worker_stopping_the_program_keeps_mains_file_writes() {
    let d = scratch("worker-stop");
    let out = d.join("out.txt");
    let r = run(
        r##"import zink.io.*;
import zink.thread.*;

i64 bad(i64 i) {
    i64[..>] xs = [];
    return xs[i];
}

void main(string[.] args) {
    File f = File.create(args[0]);
    f.write("main's line\n");
    Worker w = thread.spawn(() => {
        i64 v = bad(3);
    });
    w.join();
    println("not reached");
}
"##,
        &[out.to_str().unwrap()],
    );
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "main's line\n");
}

/// fs.copy of a file onto itself, through a link or not, is INVALID and changes nothing.
#[test]
fn copying_a_file_onto_itself_changes_nothing() {
    let d = scratch("copy-self");
    std::fs::write(d.join("a.txt"), "precious\n").unwrap();
    std::fs::write(d.join("b.txt"), "old b, longer than a\n").unwrap();
    std::os::unix::fs::symlink("a.txt", d.join("l.txt")).unwrap();
    std::fs::hard_link(d.join("a.txt"), d.join("h.txt")).unwrap();
    let r = run(
        r##"import zink.io.*;

void main(string[.] args) {
    string d = args[0];
    u8 same = @fs.copy("${d}/a.txt", "${d}/a.txt");
    u8 link = @fs.copy("${d}/a.txt", "${d}/l.txt");
    u8 hard = @fs.copy("${d}/h.txt", "${d}/a.txt");
    u8 other = @fs.copy("${d}/a.txt", "${d}/b.txt");
    println("${status.name(same)} ${status.name(link)} ${status.name(hard)} ${status.name(other)}");
}
"##,
        &[d.to_str().unwrap()],
    );
    assert_eq!(r.stdout, "INVALID INVALID INVALID OK\n");
    for f in ["a.txt", "b.txt"] {
        let text = std::fs::read_to_string(d.join(f)).unwrap();
        assert_eq!(text, "precious\n", "{f}");
    }
}

/// In File.update, a write after a read goes where reading got to, not past what the
/// read buffered ahead (STDLIB §4.1).
#[test]
fn a_write_after_a_read_goes_where_reading_got_to() {
    let d = scratch("update-write");
    let f = d.join("u.txt");
    std::fs::write(&f, "line one\nline two\nline three\n").unwrap();
    let r = run(
        r##"import zink.io.*;

void main(string[.] args) {
    File f = File.update(args[0]);
    u8[..>] line = [];
    f.readLine(line);
    println("read: ${line} at ${f.position()}");
    f.write("LINE");
    println("after write at ${f.position()}");
    line.clear();
    f.readLine(line);
    println("then read: ${line}");
    f.close();
}
"##,
        &[f.to_str().unwrap()],
    );
    let want = "read: line one at 9\nafter write at 13\nthen read:  two\n";
    assert_eq!(r.stdout, want);
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        "line one\nLINE two\nline three\n"
    );
}

/// f64.parse takes its grammar, and only it, at any length; f32.parse rounds once.
#[test]
fn float_parse_takes_its_grammar_at_any_length() {
    let r = run(
        r##"void main() {
    u8[..>] big = [];
    big.append("1");
    for (i64 i = 0; i < 400; i++) {
        big +> '0';
    }
    string[.] cases = ["1.5", "-2e3", "+.5", "5.", "inf", "-INF", "NaN", "0x1p3", "infinity", "nan(123)", " 1", "1 ", "", "-", "1e", ".", "1_0", "1e400"];
    for (string c : cases) {
        f64 v @e = f64.parse(c);
        print("[${c}]=${v}:${status.name(e)} ");
    }
    println("");
    f64 b @eb = f64.parse(big);
    println("401 digits: ${b} ${status.name(eb)}");
    f32 x @ex = f32.parse("1.00000005960464477539062501");
    f32 y @ey = f32.parse("3.4e39");
    println("f32: ${x == (f32) 1.0000001} ${y} ${status.name(ey)}");
    (f64 n, string rest) @bad = f64.parsePrefix("2.5px");
    println("prefix: ${n} ${rest} ${status.name(bad)}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "[1.5]=1.5:OK [-2e3]=-2000.0:OK [+.5]=0.5:OK [5.]=5.0:OK [inf]=Infinity:OK [-INF]=-Infinity:OK [NaN]=NaN:OK [0x1p3]=0.0:INVALID [infinity]=0.0:INVALID [nan(123)]=0.0:INVALID [ 1]=0.0:INVALID [1 ]=0.0:INVALID []=0.0:INVALID [-]=0.0:INVALID [1e]=0.0:INVALID [.]=0.0:INVALID [1_0]=0.0:INVALID [1e400]=Infinity:OK \n401 digits: Infinity OK\nf32: true Infinity OK\nprefix: 2.5 px OK\n"
    );
}

/// Value.asU64 of a negative number too large for an i64 is RANGE, not -0's 0.
#[test]
fn as_u64_of_a_large_negative_number_is_range() {
    let r = run(
        r##"import zink.data.*;
import zink.json.*;

void main() {
    string text = "[-99999999999999999999, -0, -5, 18446744073709551615, 18446744073709551616, 7]";
    u8[..>] strings = [];
    Node[..>] tree = [];
    JsonParser p = new JsonParser(text);
    Value v @bad = p.parse(tree, strings);
    for (i64 i = 0; i < v.len(); i++) {
        u64 n @e = v.at(i).asU64();
        print("${n}:${status.name(e)} ");
    }
    println("");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "0:RANGE 0:OK 0:RANGE 18446744073709551615:OK 0:RANGE 7:OK \n"
    );
}

/// A Command timeout too long to add to the clock is no limit, rather than one already
/// past; a short one still kills.
#[test]
fn a_command_timeout_too_long_to_add_is_no_limit() {
    let r = run(
        r##"import zink.os.*;
import zink.time.*;

void main() {
    for (i64 t : [i64.MAX, i64.MAX / 2, 3000000000000000]) {
        Command c = new Command("sh");
        c.args(["-c", "sleep 0.2; echo done"]);
        c.timeout = new Duration(t);
        u8[..>] out = [];
        Exit e @err = c.output(out);
        print("${status.name(err)} ${e.signal} ${out}");
    }
    Command s = new Command("sleep");
    s.arg("5");
    s.timeout = new Duration(100000000);
    Exit e2 @err2 = s.run();
    println("short: ${status.name(err2)} ${e2.signal}");
    Command l = new Command("sleep");
    l.arg("0.3");
    l.timeout = new Duration(i64.MAX);
    Exit e3 @err3 = l.run();
    println("inherited: ${status.name(err3)} ${e3.signal}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "OK 0 done\nOK 0 done\nOK 0 done\nshort: TIMEOUT 9\ninherited: OK 0\n"
    );
}

/// stdin is one stream for every thread: a worker reads the lines main's read left, which
/// main's buffer had read ahead.
#[test]
fn stdin_is_one_stream_for_every_thread() {
    let exe = build(
        r##"import zink.io.*;
import zink.thread.*;

void main() {
    u8[..>] first = [];
    stdin.readLine(first);
    println("main: ${first}");
    Worker w = thread.spawn(() => {
        u8[..>] line = [];
        i64 n = 0;
        while (true) {
            line.clear();
            u8 e = @stdin.readLine(line);
            if (e) {
                break;
            }
            n++;
        }
        println("worker read ${n} lines");
    });
    w.join();
}
"##,
    );
    let r = exec_input(&exe, &[], "one\ntwo\nthree\nfour\n");
    assert_eq!(r.stdout, "main: one\nworker read 3 lines\n");
}

/// JsonWriter writes a byte that isn't valid UTF-8 as U+FFFD, so its output stays JSON,
/// and finish() reports INVALID; CsvWriter quotes a field starting with a byte-order mark,
/// which a reader would skip at the start of its input.
#[test]
fn writers_keep_their_output_readable() {
    let r = run(
        r##"import zink.json.*;

void show(bool ascii) {
    u8[..>] bad = [];
    bad.append("a\"b\\c\n é 😀 x");
    bad +> 0xFF;
    bad.append("y");
    bad +> 0xC3;
    u8[..>] out = [];
    JsonWriter w = new JsonWriter(out);
    w.asciiOnly = ascii;
    w.beginArray();
    w.write("plain é");
    w.write(bad);
    w.end();
    u8 err = @w.finish();
    println("${out} ${status.name(err)} valid=${out.isValidUtf8()}");
}

void main() {
    show(false);
    show(true);
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "[\"plain é\",\"a\\\"b\\\\c\\n é 😀 x\u{FFFD}y\u{FFFD}\"] INVALID valid=true\n[\"plain \\u00e9\",\"a\\\"b\\\\c\\n \\u00e9 \\ud83d\\ude00 x\\ufffdy\\ufffd\"] INVALID valid=true\n"
    );
    let r = run(
        r##"import zink.csv.*;

void main() {
    u8[..>] out = [];
    CsvWriter w = new CsvWriter(out);
    w.writeRow(["\u{feff}id", "name"]);
    w.writeRow(["1", "x"]);
    CsvReader r = new CsvReader(out);
    u8[..>] strings = [];
    string[..~16] fields = [];
    r.next(fields, strings);
    for (string f : fields) {
        print("[${f.len} ${f.startsWith("\u{feff}")}]");
    }
    println("");
}
"##,
        &[],
    );
    assert_eq!(r.stdout, "[5 true][4 false]\n");
}

/// A walk reads each directory whole and closes it, so walks left part-way hold nothing
/// open: 2000 of them with 64 descriptors allowed (STDLIB §4.3).
#[test]
fn walks_left_part_way_hold_no_directory_open() {
    let d = scratch("walk-left");
    let wt = d.join("wt");
    std::fs::create_dir_all(wt.join("a/b")).unwrap();
    std::fs::create_dir_all(wt.join("c")).unwrap();
    std::fs::write(wt.join("a/f1"), "hello\n").unwrap();
    std::fs::write(wt.join("a/b/f2"), "x\n").unwrap();
    std::os::unix::fs::symlink("../c", wt.join("a/lc")).unwrap();
    std::fs::write(wt.join("top"), "").unwrap();
    let exe = build(
        r##"import zink.io.*;

void main(string[.] args) {
    u8[..~] buf = [];
    Walker w = fs.walk(args[0], buf);
    i64 n = 0;
    while (WalkEntry e : w.next()) {
        n++;
        println("${e.depth} ${e.isDir} ${e.isLink} ${e.size} ${e.path}");
    }
    println("entries: ${n}");
    // Leaving walks part-way, many times: no descriptors may be left open.
    for (i64 i = 0; i < 2000; i++) {
        u8[..~] b2 = [];
        Walker w2 = fs.walk(args[0], b2);
        i64 k = 0;
        while (WalkEntry e : w2.next()) {
            k++;
            if (k == 4) {
                break;
            }
        }
    }
    File f @err = File.open("${args[0]}/a/f1");
    println("open after 2000 abandoned walks: ${status.name(err)}");
}
"##,
    );
    let out = Command::new("sh")
        .arg("-c")
        .arg("ulimit -n 64; exec \"$0\" \"$1\"")
        .arg(&exe)
        .arg(&wt)
        .output()
        .expect("ran");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let w = wt.to_str().unwrap();
    // Directories' sizes depend on the file system, and the order within a directory is
    // its own; the depths, kinds and paths aren't.
    let mut got: Vec<String> = stdout
        .lines()
        .map(|l| {
            let mut f: Vec<String> = l.replace(w, "wt").split(' ').map(String::from).collect();
            if f.len() == 5 && f[1] == "true" {
                f[3] = "D".into();
            }
            f.join(" ")
        })
        .collect();
    let tail = got.split_off(got.len() - 2);
    assert_eq!(tail, ["entries: 8", "open after 2000 abandoned walks: OK"]);
    got.sort();
    let mut want = vec![
        "0 true false D wt",
        "1 false false 0 wt/top",
        "1 true false D wt/a",
        "2 true false D wt/a/b",
        "3 false false 2 wt/a/b/f2",
        "2 false false 6 wt/a/f1",
        "2 false true 4 wt/a/lc",
        "1 true false D wt/c",
    ];
    want.sort();
    assert_eq!(got, want);
}

/// A worker that ends with a Dir open closes it as a Dir, so its DIR is freed: 3000 such
/// workers stay small, where each left about 4 KB.
#[test]
fn a_worker_ending_with_a_dir_open_frees_it() {
    let r = run(
        r##"import zink.io.*;
import zink.thread.*;

void main() {
    for (i64 i = 0; i < 3000; i++) {
        Worker w = thread.spawn(() => {
            Dir d = Dir.open("/");
        });
        w.join();
    }
    u8[.] status = File.readAll("/proc/self/status");
    for (string line : status.lines()) {
        if (line.startsWith("VmHWM")) {
            println(line);
        }
    }
}
"##,
        &[],
    );
    let kb: i64 = r
        .stdout
        .trim()
        .trim_start_matches("VmHWM:")
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .unwrap();
    assert!(kb < 8000, "peak {} kB", kb);
}

/// DateTime fields RFC 3339 can't write, as one built by hand may hold, make iso() and
/// toTimestamp() INVALID, and a date past 2262 makes toTimestamp() RANGE, rather than
/// stopping the program inside the library (STDLIB §5.3).
#[test]
fn date_time_extremes_fail_with_a_status() {
    let r = run(
        r##"import zink.time.*;

void main() {
    DateTime far @e0 = DateTime.parse("9999-12-31T23:59:59Z");
    Timestamp t @e1 = far.toTimestamp();
    println("9999: ${status.name(e0)} ${status.name(e1)} ${t.nanos}");
    DateTime ok = DateTime.parse("2026-11-30T12:00:00.5+01:00");
    Timestamp t2 @e2 = ok.toTimestamp();
    println("2026: ${ok.iso()} ${status.name(e2)} ${t2.nanos}");
    DateTime wild = new DateTime(-2147483647, 255, 255, 255, 255, 255, 4294967295, -32768, 7);
    u8[..~40] s @e3 = wild.iso();
    Timestamp t3 @e4 = wild.toTimestamp();
    println("wild: [${s}] ${status.name(e3)} ${status.name(e4)}");
    DateTime leap = DateTime.parse("2016-12-31T23:59:60Z");
    println("leap: ${leap.iso()}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "9999: OK RANGE 0\n2026: 2026-11-30T12:00:00.5+01:00 OK 1796036400500000000\nwild: [] INVALID INVALID\nleap: 2016-12-31T23:59:60Z\n"
    );
}

/// `this.next = null` on a link field in a constructor stores the null offset, for a
/// self-relative link and a pool link alike, rather than C that doesn't compile.
#[test]
fn a_constructor_sets_a_link_field_to_null() {
    for link in ["C&<i32>?", "C&<u32 in cs>?"] {
        let r = run(
            &format!(
                "class C {{\n    i64 v;\n    {link} next;\n    new(i64 v) {{\n        this.v = v;\n        this.next = null;\n    }}\n}}\nC[..>] cs = [];\nvoid main() {{\n    C& a = cs.push(new C(5));\n    C& b = cs.push(new C(6));\n    a.next .= b;\n    C&? n = a.next;\n    C&? m = b.next;\n    if (n != null && m == null) {{\n        println(\"${{n.v}}\");\n    }}\n}}\n"
            ),
            &[],
        );
        assert_eq!(r.stdout, "6\n", "{}: {}", link, r.stderr);
    }
}

// ---------------------------------------------------------------- generated code (TODO.md)

/// Compiles a program to C, then with `cc` and `flags`: None when `cc` can't, as one
/// without UBSan's library.
fn build_with(text: &str, name: &str, flags: &[&str]) -> Option<std::path::PathBuf> {
    let file = SourceFile::new("prog.zn", text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles to C");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let src = dir.join(format!("{name}.c"));
    let exe = dir.join(name);
    std::fs::write(&src, c).unwrap();
    let ok = Command::new("cc")
        .args(["-std=gnu11", "-w", "-fwrapv", "-fno-strict-aliasing", "-O1"])
        .args(flags)
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .args(["-lm", "-lpthread"])
        .status()
        .is_ok_and(|s| s.success());
    ok.then_some(exe)
}

/// An index wider than i64, or a u64 past its range, is checked at its own width: out of
/// range, wrapped by its true modulo, clamped to the end it's past (TODO.md).
#[test]
fn wide_indexes_are_checked_at_their_own_width() {
    let r = run(
        r##"void main() {
    i64[..>] a = [10, 20, 30];
    u128 big = (u128) 1 << 64;
    i128 neg = -((i128) 1 << 64);
    u64 high = (u64) 1 << 63;
    i64 v1 @e1 = a[big];
    i64 v2 @e2 = a[neg];
    i64 v3 @e3 = a[high];
    println("checked: ${status.name(e1)} ${status.name(e2)} ${status.name(e3)} ${v1} ${v2} ${v3}");
    println("wrap: ${a[%big]} ${a[%(big + 1)]} ${a[%neg]} ${a[%high]}");
    println("clamp: ${a[|big]} ${a[|neg]} ${a[|high]}");
    i64 v4 @e4 = a[^big];
    println("from end: ${status.name(e4)} ${v4}");
    i64[:] s @e5 = a[0:big];
    println("slice: ${status.name(e5)} ${s.len}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "checked: RANGE RANGE RANGE 0 0 0\nwrap: 20 30 30 30\nclamp: 30 10 30\nfrom end: RANGE 0\nslice: RANGE 0\n"
    );
    let r = run(
        r##"void main() {
    i64[..>] a = [10, 20, 30];
    i64 k = i64.MIN;
    i64 v @e = a[^k];
    i64 w @e2 = a[^1];
    u32 small = 2;
    i8 neg = -1;
    println("${status.name(e)} ${w} ${a[small]} ${a[%neg]} ${a[^small]}");
    i64[:] s @e3 = a[1:^((u128) 1 << 64)];
    i64[:] t = a[1:^1];
    println("${status.name(e3)} ${t}");
}
"##,
        &[],
    );
    assert_eq!(r.stdout, "RANGE 30 30 30 20\nRANGE [20]\n");
}

/// Fields of a `packed` class and the arrays inside a variable-size record sit at any
/// address, so updates, element reads, sorts, slices and references to their numbers go
/// through types aligned to 1: UBSan finds no misaligned access (DESIGN §11).
#[test]
fn packed_fields_and_record_arrays_have_no_misaligned_access() {
    for (name, text, want) in [
        (
            "ub_packed",
            r##"packed P {
    u8 tag;
    i64 n;
    i32 m;
}

class Rec {
    u8[.*] name;
    i64[.] nums;
}

void main() {
    P[..>] ps = [];
    ps +> new P(1, 10, 20);
    ps +> new P(2, 30, 40);
    for (P& p : ps) {
        p.n += 5;
        p.m *= 3;
        p.n++;
    }
    println("${ps[0].n} ${ps[0].m} ${ps[1].n}");
    Rec[..>] rs = [];
    rs +> new Rec("a", [1, 2, 3]);
    rs +> new Rec("bcd", [4, 5]);
    i64 sum = 0;
    for (Rec& r : rs) {
        for (i64 i = 0; i < r.nums.len; i++) {
            sum += r.nums[i];
            r.nums[i] += 1;
        }
    }
    i64 last = 0;
    for (Rec& r : rs) {
        last = r.nums[r.nums.len - 1];
    }
    println("${sum} ${last}");
}
"##,
            "16 60 36\n15 6\n",
        ),
        (
            "ub_record",
            r##"packed Inner {
    u8 a;
    i32 b;
}

packed Outer {
    u8 t;
    Inner in;
    f64 x;
}

class Rec {
    u8[.*] name;
    i64[.] nums;
    f64[.] fs;
}

void main() {
    Outer[..>] os = [];
    os +> new Outer(1, new Inner(2, 3), 1.5);
    os +> new Outer(4, new Inner(5, 6), 2.5);
    for (Outer& o : os) {
        o.in.b += 10;
        o.x *= 2.0;
        o.in.b--;
    }
    println("${os[0].in.b} ${os[1].x}");
    Rec[..>] rs = [];
    rs +> new Rec("a", [3, 1, 2], [0.5]);
    rs +> new Rec("bcd", [9, 8], [1.5, 2.5]);
    i64 total = 0;
    f64 ft = 0.0;
    for (Rec& r : rs) {
        for (i64 x : r.nums) {
            total += x;
        }
        i64[:] s = r.nums[0:1];
        total += s[0];
        for (f64 f : r.fs) {
            ft += f;
        }
        r.nums.sort();
        bool has = r.nums.contains(8);
        if (has) {
            total += 100;
        }
    }
    i64 first = 0;
    for (Rec& r : rs) {
        first = first * 10 + r.nums[0];
    }
    println("${total} ${ft} ${first}");
}
"##,
            "12 5.0\n135 4.5 18\n",
        ),
        (
            "ub_slices",
            r##"class Rec {
    u8[.*] name;
    i64[.] nums;
}

void bump(i64[:]& s) {
    for (i64 i = 0; i < s.len; i++) {
        s[i] += 10;
    }
}

i64 total(i64[:] s) {
    i64 t = 0;
    for (i64 x : s) {
        t += x;
    }
    return t;
}

void main() {
    Rec[..>] rs = [];
    rs +> new Rec("abc", [1, 2, 3]);
    rs +> new Rec("de", [4, 5]);
    i64 t = 0;
    for (Rec& r : rs) {
        bump(r.nums);
        t += total(r.nums);
        bool same = r.nums[0:1] == r.nums[0:1];
        if (same) {
            t += 1000;
        }
        for (i64& x : r.nums) {
            x += 1;
        }
        for (i64& x : r.nums) {
            t += x;
        }
    }
    println("${t}");
}
"##,
            "2135\n",
        ),
    ] {
        let Some(exe) = build_with(
            text,
            name,
            &["-fsanitize=undefined", "-fno-sanitize-recover=all"],
        ) else {
            eprintln!("{name}: cc can't build with UBSan here; skipped");
            continue;
        };
        let r = exec(&exe, &[]);
        assert_eq!(
            (r.stdout.as_str(), r.stderr.as_str(), r.code),
            (want, "", 0),
            "{name}"
        );
    }
}

/// Methods and loops on an array field of a variable-size record, found from the
/// record's bytes rather than a place, compile; and `[]` assigned to a map, set or pool
/// that exists empties it, as it didn't through a reference (TODO.md).
#[test]
fn record_arrays_and_emptied_maps_compile_and_work() {
    for (text, want) in [
        (
            r##"class Item {
    u8[.*] sku;
    i32 qty;
}

void main() {
    Item[..>] items = [];
    items +> new Item("abc", 1);
    for (Item& it : items) {
        println("${it.sku.len}");
    }
}
"##,
            "3\n",
        ),
        (
            r##"class X {
    u8[.*] name;
    i64[.] nums;
}

void main() {
    X[..>] xs = [];
    xs +> new X("a", [1, 2, 3]);
    for (X& x : xs) {
        x.nums.fill(7);
        println("${x.nums}");
    }
}
"##,
            "[7, 7, 7]\n",
        ),
        (
            r##"class R {
    u8[.*] name;
}

void show(R& r) {
    for (u8 c : r.name) {
        print("${c} ");
    }
    println("");
}

void main() {
    R[..>] rs = [];
    rs +> new R("hi");
    for (R& r : rs) {
        show(r);
    }
}
"##,
            "104 105 \n",
        ),
        (
            r##"void reset(hashmap<i64, i64>& m) {
    m = [];
}

void main() {
    hashmap<i64, i64> m = [];
    m.put(1, 2);
    reset(m);
    println("${m.len}");
}
"##,
            "0\n",
        ),
        (
            r##"void main() {
    hashmap<i64, i64> m = [];
    m.put(1, 2);
    m = [];
    hashset<i64> s = [];
    s.add(3);
    s = [];
    println("${m.len} ${s.len}");
}
"##,
            "0 0\n",
        ),
        (
            r##"class Cache {
    hashmap<i64, i64> m = [];
    new() {
        m.put(1, 1);
    }
    mut void reset() {
        m = [];
    }
}

hashmap<i64, i64> global = [];

void main() {
    global.put(5, 5);
    Cache c = new Cache();
    c.reset();
    c.m.put(2, 2);
    global = [];
    pool<i64> p = [];
    Handle<i64> h = p.add(7);
    p = [];
    println("${c.m.len} ${global.len} ${p.len}");
}
"##,
            "1 0 0\n",
        ),
    ] {
        let r = run(text, &[]);
        assert_eq!(r.stdout, want, "{}", r.stderr);
    }
}

/// A hashmap whose entries would reach its index, and a cursor array whose index half or
/// data would outgrow its reservation, stop the program with a message rather than
/// write over what's there; a cursor array whose half has only drifted is recentred.
/// Built with 1 MiB data stacks to reach the limits.
#[test]
fn containers_stop_before_outgrowing_their_reservation() {
    let small = "-DZR_STACK_BYTES=((size_t)1 << 20)";
    for (name, text, out, err) in [
        (
            "small_map",
            r##"void main() {
    hashmap<i64, i64> m = [];
    for (i64 i = 0; i < 1000000; i++) {
        m.put(i, i * 2);
        if (i % 4096 == 0) {
            i64 v = m.getOr(i / 2, -1);
            if (v != (i / 2) * 2) {
                println("corrupt at ${i}");
            }
        }
    }
    println("not reached ${m.len}");
}
"##,
            "",
            "zink runtime:0: a hashmap or hashset outgrew its reservation\n",
        ),
        (
            "small_cur",
            r##"void main() {
    u8[~] c = [];
    for (i64 i = 0; i < 1000000; i++) {
        c +> (u8) (i & 255);
    }
    println("not reached ${c.len}");
}
"##,
            "",
            "zink runtime:0: a cursor array outgrew its reservation\n",
        ),
        (
            "small_mix",
            r##"void main() {
    i64[~] c = [];
    i64[..>] model = [];
    // Pushing at the front walks the first half of the index down to its start, so it
    // must be recentred; then inserts at the cursor, and seeks across.
    for (i64 i = 0; i < 100000; i++) {
        c +< i;
    }
    for (i64 i = 0; i < 100000; i++) {
        model +> 99999 - i;
    }
    i64 bad = 0;
    for (i64 i = 0; i < c.len; i++) {
        if (c[i] != model[i]) {
            bad++;
        }
    }
    c.seek(c.len / 2);
    for (i64 i = 0; i < 1000; i++) {
        c +^ -1;
    }
    c.seek(0);
    c.seek(c.len);
    println("len ${c.len}, mismatches ${bad}, first ${c[0]}, middle ${c[50000]}, last ${c[c.len - 1]}");
}
"##,
            "len 101000, mismatches 0, first 99999, middle -1, last 0\n",
            "",
        ),
        (
            "small_seek",
            r##"void main() {
    i64[~] c = [];
    for (i64 i = 0; i < 100000; i++) {
        c +^ i;
    }
    c.seek(0);
    i64 bad = 0;
    for (i64 i = 0; i < c.len; i++) {
        if (c[i] != i) {
            bad++;
        }
    }
    c.seek(c.len);
    for (i64 i = 0; i < c.len; i++) {
        if (c[i] != i) {
            bad++;
        }
    }
    println("len ${c.len}, mismatches ${bad}");
}
"##,
            "len 100000, mismatches 0\n",
            "",
        ),
    ] {
        let exe = build_with(text, name, &[small]).expect("builds");
        let r = exec(&exe, &[]);
        assert_eq!((r.stdout.as_str(), r.stderr.as_str()), (out, err), "{name}");
        assert_eq!(r.code, if err.is_empty() { 0 } else { 1 }, "{name}");
    }
}

/// math.gcd, lcm, ipow and isqrt are exact for every integer type, and fail with RANGE
/// when the result doesn't fit and INVALID for a negative exponent or square root
/// (STDLIB §8.1); the values are Python's.
#[test]
fn integer_math_is_exact_and_fails_when_the_result_doesnt_fit() {
    let r = run(
        r##"void main() {
    i8 a @e1 = math.ipow((i8) -2, 7);
    i8 b @e2 = math.ipow((i8) 2, 7);
    u8 c @e3 = math.ipow((u8) 3, 5);
    u8 d @e4 = math.ipow((u8) 2, 8);
    println("${a} ${status.name(e1)} ${b} ${status.name(e2)} ${c} ${status.name(e3)} ${d} ${status.name(e4)}");
    i64 g1 @e5 = math.gcd(i64.MIN, 0);
    i64 g2 = math.gcd(i64.MIN, 6);
    i64 g3 = math.gcd(0, 0);
    i64 l1 @e6 = math.lcm(i64.MAX, 2);
    i64 l2 = math.lcm(-4, 6);
    println("${g1} ${status.name(e5)} ${g2} ${g3} ${l1} ${status.name(e6)} ${l2}");
    i64 p1 = math.ipow(-1, 1000001);
    i64 p2 = math.ipow(0, 0);
    i64 p3 @e7 = math.ipow(7, -1);
    i64 p4 @e8 = math.ipow(-2, 64);
    println("${p1} ${p2} ${p3} ${status.name(e7)} ${p4} ${status.name(e8)}");
    u128 u = math.ipow((u128) 2, 127);
    u128 v @e9 = math.ipow((u128) 2, 128);
    i128 w = math.ipow((i128) -2, 127);
    u128 r = math.isqrt(u128.MAX);
    i128 s = math.isqrt(i128.MAX);
    println("${u} ${v} ${status.name(e9)} ${w} ${r} ${s}");
    u64 q = math.isqrt(u64.MAX);
    i64 q2 = math.isqrt(4611686014132420609);
    i64 q3 = math.isqrt(4611686014132420608);
    println("${q} ${q2} ${q3}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "-128 OK 0 RANGE 243 OK 0 RANGE\n\
         0 RANGE 2 0 0 RANGE 12\n\
         -1 1 0 INVALID 0 RANGE\n\
         170141183460469231731687303715884105728 0 RANGE -170141183460469231731687303715884105728 18446744073709551615 13043817825332782212\n\
         4294967295 2147483647 2147483646\n"
    );
}

/// math.primeFactors: ascending, repeated, for every integer type, in an array with as
/// many slots as the type has bits. Numbers that fool a base-2 or a fixed-base
/// Miller-Rabin test, below and above 2^64, a large prime's square, 2^127 - 1 and 2^127
/// are factored right; below 1 is INVALID (STDLIB §8.1).
#[test]
fn prime_factors_of_every_integer_type() {
    let r = run(
        r##"void show(u128[..~128] f) {
    for (i64 k = 0; k < f.len; k++) {
        print("${f[k]} ");
    }
    println("");
}

void main() {
    println("${math.primeFactors(360)} ${math.primeFactors(1)} ${math.primeFactors(561)}");
    println("${math.primeFactors(3825123056546413051)}");
    println("${math.primeFactors(4294967291u64 * 4294967279u64)}");
    u128 m61 = math.ipow((u128) 2, 61) - 1;
    show(math.primeFactors(m61 * m61));
    show(math.primeFactors(math.ipow((u128) 2, 127) - 1));
    u128 spsp = (u128) 318665857834031151u64 * 1000000 + 167461;
    show(math.primeFactors(spsp));
    println("${math.primeFactors(math.ipow((u128) 2, 127)).len}");
    u8[..~8] small = math.primeFactors((u8) 255);
    println("${small[0]} ${small[1]} ${small[2]}");
    i64[..~64] neg @bad = math.primeFactors(-12);
    u32[..~32] zero @bad2 = math.primeFactors((u32) 0);
    println("${neg.len} ${status.name(bad)} ${zero.len} ${status.name(bad2)}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "[2, 2, 2, 3, 3, 5] [] [3, 11, 17]\n\
         [149491, 747451, 34233211]\n\
         [4294967279, 4294967291]\n\
         2305843009213693951 2305843009213693951 \n\
         170141183460469231731687303715884105727 \n\
         399165290221 798330580441 \n\
         127\n\
         3 5 17\n\
         0 INVALID 0 INVALID\n"
    );
}

/// math.primeFactors's array has a slot for each bit of the argument's type, and in a
/// generic body room for the widest type the bound allows: 128 under `int`, 32 under
/// `bits32 & int` (STDLIB §8.1).
#[test]
fn prime_factors_are_sized_by_the_types_width() {
    let text = "<T implements int> i64 count(T n) {\n    var fs = math.primeFactors(n);\n    return fs.len;\n}\n<T implements bits32 & int> i64 count32(T n) {\n    var fs = math.primeFactors(n);\n    return fs.len;\n}\nvoid main() {\n    var a = math.primeFactors(360);\n    var b = math.primeFactors((u8) 128);\n    var c = math.primeFactors((u32) 7);\n    var d = math.primeFactors((u128) 9);\n    println(\"${a.len} ${b.len} ${c.len} ${d.len} ${count((u16) 6)} ${count32((i32) 12)}\");\n}\n";
    let file = SourceFile::new("prog.zn", text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles to C");
    for want in [
        "zcap_int64_t_64 ",
        "zcap_uint8_t_8 ",
        "zcap_uint32_t_32 ",
        "zcap_zr_u128_128 ",
        "zcap_uint16_t_128 ",
        "zcap_int32_t_32 ",
    ] {
        assert!(c.contains(want), "no {want}");
    }
    assert_eq!(run(text, &[]).stdout, "6 7 1 2 2 3\n");
}

/// Width bounds (DESIGN §10.1): a `T` under `bits32 & int` widens to `i64` and mixes with
/// one without wrapping, a `bits32` one widens to `f64`, literals fit every type, and an
/// overload with a narrower bound wins, except from a generic body, which chose once
/// against its own bound (DESIGN §6.5).
#[test]
fn width_bounds_widen_mix_and_choose_overloads() {
    let r = run(
        r##"<T implements bits32 & int> i64 widen(T x) {
    return x;
}

<T implements bits32> f64 toF64(T x) {
    return x;
}

<T implements bits32 & int> i64 addBig(T x, i64 n) {
    return x + n;
}

<T implements bits32 & int> bool below(T x, i64 n) {
    return x < n;
}

<T implements bits32 & int> T plusLit(T x) {
    return x + 100000;
}

<T implements bits64 & int> T addByte(T x, u8 b) {
    T t = b;
    return x + t;
}

<T implements int> string kind(T x) {
    return "int";
}

<T implements bits64 & int> string kind(T x) {
    return "bits64 & int";
}

<T implements bits64 & sint> string kind(T x) {
    return "bits64 & sint";
}

<T implements int> string viaInt(T x) {
    return kind(x);
}

<T implements bits64> T twice(T x) {
    return x + x;
}

<T implements bits8 & int> T rem(T x) {
    return x % 7;
}

void main() {
    println("${widen((i32) -5)} ${widen(u32.MAX)} ${widen(i32.MIN)}");
    println("${toF64((f32) 1.5)} ${toF64((i32) -7)} ${toF64(u32.MAX)}");
    println("${addBig(u32.MAX, 1)} ${addBig((i32) -1, -1)}");
    println("${below(u32.MAX, -1)} ${below((i32) -2, -1)} ${below((u32) 3, 4)}");
    println("${plusLit((u32) 1)} ${plusLit((i32) -1)}");
    println("${addByte(-300, 255)} ${addByte(u64.MAX - 7, (u8) 7)}");
    println("${kind(5)} ${kind(5u64)} ${kind((i32) 5)} ${kind((u8) 5)}");
    println("${viaInt(5)} ${viaInt(5u64)}");
    println("${twice(1)} ${twice(2u64)} ${twice(2.5)}");
    println("${rem((u8) 200)} ${rem((i8) -100)}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "-5 4294967295 -2147483648\n\
         1.5 -7.0 4294967295.0\n\
         4294967296 -2\n\
         false true true\n\
         100001 99999\n\
         -45 18446744073709551615\n\
         bits64 & sint bits64 & int int int\n\
         int int\n\
         2 4 5.0\n\
         4 -2\n"
    );
}

/// The text methods written in Zinkite (`TextMethods.zn`) and `findAny` (STDLIB §3):
/// replacing without overlaps, padding by code points, joining, comparing without case,
/// and their statuses.
#[test]
fn text_methods_replace_pad_join_and_find_any() {
    let r = run(
        r##"void main() {
    string s = "the cat sat on the mat";
    println(s.replaceAll("at", "og"));
    println("aaa".replaceAll("aa", "b"));
    println(s.replaceFirst("the", "a"));
    println(s.replaceFirst("dog", "x"));
    println("[${"7".pad(3)}] [${"héllo".pad(7)}] [${"ab".padEnd(4)}] [${"long".pad(2)}]");
    println("${"héllo".codePointCount()} ${"".codePointCount()}");
    println("${"Hello".equalsIgnoreCase("hELLO")} ${"Hello".equalsIgnoreCase("Help!")} ${"é".equalsIgnoreCase("É")}");
    string[..>] parts = "a b c".split(" ");
    println(parts.join(", "));
    string[..>] none = [];
    println("[${none.join(",")}] [${parts[0:1].join("-")}]");
    println("${s.findAny("xyzm")} ${s.findAny("c")}");
    i64 at @miss = s.findAny("Q!");
    u8[.] bad @inv = s.replaceAll("", "x");
    println("${status.name(miss)} ${status.name(inv)} ${bad.len}");
    u8[..>] buf = [];
    buf.append("x-y-z");
    println(buf.replaceAll("-", "+"));
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "the cog sog on the mog\n\
         ba\n\
         a cat sat on the mat\n\
         the cat sat on the mat\n\
         [  7] [  héllo] [ab  ] [long]\n\
         5 0\n\
         true false false\n\
         a, b, c\n\
         [] [a]\n\
         19 4\n\
         MISSING INVALID 0\n\
         x+y+z\n"
    );
}

/// The binary searches and their `By` forms, `minIndexBy` and `maxIndexBy`, and `indexOf`,
/// `contains`, `min` and `max` on strings and enums, across growable, capped and deque
/// arrays and slices, with duplicates, NaN and empty arrays (STDLIB §7.1).
#[test]
fn binary_searches_and_index_methods_on_every_array_kind() {
    let r = run(
        r##"enum Color { RED, GREEN, BLUE }

class Dog {
    u32 id;
    i64 age;
}

void main() {
    i64[..>] xs = [1, 3, 3, 3, 7, 9];
    println("${xs.lowerBound(3)} ${xs.upperBound(3)} ${xs.lowerBound(0)} ${xs.upperBound(9)} ${xs.lowerBound(4)} ${xs.upperBound(100)}");
    println("${xs.binarySearch(3)} ${xs.binarySearch(9)} ${xs.binarySearch(1)}");
    i64 at @miss = xs.binarySearch(4);
    i64[..>] none = [];
    i64 at2 @miss2 = none.binarySearch(4);
    println("${status.name(miss)} ${status.name(miss2)} ${none.lowerBound(5)}");
    i64[..~8] capped = [2, 4, 6];
    i64[~.~] deq = [];
    deq.pushFront(5);
    deq.pushFront(3);
    deq.push(8);
    println("${capped.lowerBound(5)} ${deq.binarySearch(8)} ${deq.lowerBound(4)} ${xs[2:].lowerBound(7)}");
    f64[..>] fs = [0.5, 1.5, 2.5];
    fs.push(0.0 / 0.0);
    println("${fs.lowerBound(2.0)} ${fs.binarySearch(1.5)} ${fs.lowerBound(0.0 / 0.0)}");
    u32[..>] us = [1, 2, 4000000000];
    println("${us.lowerBound(4000000000)} ${us.upperBound(0)}");
    string[..>] words = ["apple", "fig", "kiwi", "pear"];
    println("${words.binarySearch("kiwi")} ${words.lowerBound("grape")} ${words.indexOf("pear")} ${words.contains("plum")} ${words.min()} ${words.max()}");
    i64 wi @wmiss = words.indexOf("plum");
    println("${status.name(wmiss)}");
    Color[..>] cs = [Color.GREEN, Color.BLUE, Color.RED];
    println("${cs.indexOf(Color.BLUE)} ${cs.contains(Color.RED)} ${cs.min() == Color.RED} ${cs.max() == Color.BLUE}");
    Dog[..>] dogs = [];
    dogs +> new Dog(40, 2);
    dogs +> new Dog(10, 5);
    dogs +> new Dog(30, 5);
    dogs +> new Dog(20, 9);
    println("${dogs.lowerBoundBy(5, (Dog d) => d.age)} ${dogs.upperBoundBy(5, (Dog d) => d.age)} ${dogs.binarySearchBy(9, (Dog d) => d.age)}");
    println("${dogs.minIndexBy((Dog d) => d.id)} ${dogs.maxIndexBy((Dog d) => d.age)} ${dogs.maxIndexBy((Dog d) => d.id)}");
    i64 e @empty = none.minIndexBy((i64 x) => x);
    println("${status.name(empty)}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "1 4 0 6 4 6\n\
         1 5 0\n\
         MISSING MISSING 0\n\
         2 2 1 2\n\
         2 1 3\n\
         2 0\n\
         2 2 3 false apple pear\n\
         MISSING\n\
         1 true true true\n\
         1 3 3\n\
         1 3 0\n\
         EMPTY\n"
    );
}

/// `xs.shuffle(r)` (STDLIB §7.1): the same seed gives the same order, on an array, a capped
/// array and part of one through a slice, and each order of three comes up about as often.
#[test]
fn shuffle_is_seeded_and_even() {
    let r = run(
        r##"import zink.random.*;

void main() {
    Rng r = random.seeded(7);
    i64[..>] xs = [1, 2, 3, 4, 5, 6, 7, 8];
    xs.shuffle(r);
    println("${xs}");
    string[..~16] ws = ["a", "b", "c", "d", "e", "f"];
    ws.shuffle(r);
    println("${ws}");
    xs[0:4].shuffle(r);
    println("${xs}");
    // Every order of 3 appears about equally often.
    hashmap<i64, i64> seen = [];
    for (i64 t = 0; t < 60000; t++) {
        i64[..~3] a = [1, 2, 3];
        a.shuffle(r);
        i64 key = a[0] * 100 + a[1] * 10 + a[2];
        seen.put(key, seen.getOr(key, 0) + 1);
    }
    i64 lo = 60000;
    i64 hi = 0;
    for (var e : seen) {
        lo = min(lo, e.value);
        hi = max(hi, e.value);
    }
    println("${seen.len} ${lo > 9600} ${hi < 10400}");
    i64[..>] one = [5];
    i64[..>] empty = [];
    one.shuffle(r);
    empty.shuffle(r);
    println("${one} ${empty}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "[7, 1, 3, 4, 5, 8, 2, 6]\n\
         [d, e, b, f, c, a]\n\
         [1, 7, 3, 4, 5, 8, 2, 6]\n\
         6 true true\n\
         [5] []\n"
    );
}

/// zink.config (CONFIG.md §7.3, §7.4): trees encoded against compiled templates, with groups,
/// a re-entered object, enums, arrays of arrays, objects, entries, default entries and
/// elements, and every scalar type at its edges. The bytes were checked against an encoder
/// written separately from the spec; reading them back gives the trees, defaults filled
/// in. Errors name each setting by its path.
#[test]
fn config_encode_and_read_match_the_format() {
    let r = run(
        r##"import zink.config.*;
import zink.data.*;
import zink.json.*;

void roundTrip(string name, string template, string input) {
    u8[..>] strings = [];
    Node[..>] tree = [];
    JsonParser p = new JsonParser(input);
    Value v @bad = p.parse(tree, strings);
    u8[..>] data = [];
    u8[..>] errors = [];
    u8 st = @config.encode(template, v, data, errors);
    if (st != 0) {
        print(errors);
        println("${name}: encode ${status.name(st)}");
        return;
    }
    println("${name} ${data.hex()}");
    u8[..>] strings2 = [];
    Node[..>] tree2 = [];
    Value back @rb = config.read(template, data, tree2, strings2);
    if (rb != 0) {
        println("${name}: read ${status.name(rb)}");
        return;
    }
    u8[..>] out = [];
    @_ = json.write(out, back, 0);
    println(out);
}

void main() {
    roundTrip("example", "ocqIyMFZ4P5LCrwFImem_max_mb;oprofiles>osmall,med,large>Irender_distance;Igraphics_level=0<osmall>tname=\"Profile Small\"<<Bsome_cfg_outside_of_profiles", "{\"mem_max_mb\": 2048, \"profiles\": {\"small\": {\"render_distance\": 16}, \"med\": {\"render_distance\": 32}, \"large\": {\"render_distance\": 64}}, \"some_cfg_outside_of_profiles\": 5}");
    roundTrip("forms", "wu7ntJ8mBewQT2ifI|renderDists=1,2,4,8,12,16;t\$prefix=\"Profile \";t#hosts=\"alpha\",\"beta\";S##ranges;o#servers>thost;Sport=80<o%profiles>e0render_distance=8;zvsync=1", "{\"ranges\": [[80, 90], [443]], \"servers\": [{\"host\": \"a\"}, {\"host\": \"b\", \"port\": 8443}], \"profiles\": {\"max\": {\"render_distance\": 16}, \"low\": {\"vsync\": false}}}");
    roundTrip("defaults", "hyZcSF+83JIgwj03o%profiles>Brender_distance;Bgraphics_level=0;\"default\">render_distance=8<<o#servers>thost;Sport=80;>host=\"a\"<>host=\"b\";port=8443<<t%env=\"PATH\"=\"/usr/bin\"", "{}");
    roundTrip("merged", "hyZcSF+83JIgwj03o%profiles>Brender_distance;Bgraphics_level=0;\"default\">render_distance=8<<o#servers>thost;Sport=80;>host=\"a\"<>host=\"b\";port=8443<<t%env=\"PATH\"=\"/usr/bin\"", "{\"profiles\": {\"default\": {\"graphics_level\": 3}, \"x\": {\"render_distance\": 1}}, \"servers\": [{\"host\": \"c\"}], \"env\": {\"HOME\": \"/root\"}}");
    roundTrip("types", "DUeWu0lh43B90CGcba;Bb;sc;Sd;ie;If;lg;Lh;xi;Xj;fk;dl;zm;tn;to;I#p", "{\"a\": -128, \"b\": 255, \"c\": -32768, \"d\": 65535, \"e\": -2147483648, \"f\": 4294967295, \"g\": -9223372036854775808, \"h\": 18446744073709551615, \"i\": -170141183460469231731687303715884105728, \"j\": 340282366920938463463374607431768211455, \"k\": 1.5, \"l\": -0.1, \"m\": true, \"n\": \"héllo \\\"q\\\" \\\\ \$\", \"o\": \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\", \"p\": [0, 1000003, 2000006, 3000009, 4000012, 5000015, 6000018, 7000021, 8000024, 9000027, 10000030, 11000033, 12000036, 13000039, 14000042, 15000045, 16000048, 17000051, 18000054, 19000057]}");
    roundTrip("errors", "WXDiXEf1u0JTJuKhI|renderDists=1,2,4,8,12,16;t|quality=\"low\",\"high\";Bsmall;Lneeded;e0dist;e1q;o#servers>thost<t\$pub=\"x\"", "{\"small\": 300, \"dist\": 10, \"q\": \"mid\", \"servers\": [{\"host\": 5}, {\"port\": 1}], \"pub\": \"y\", \"extra\": 1}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "example 5a434401a1ca88c8c159e0fe4b0abc050008000010000000000000003494dc9b591a5b19c8545b181b1b0800000000000000100000000000004001\n\
         {\"mem_max_mb\":2048,\"profiles\":{\"small\":{\"render_distance\":16,\"graphics_level\":0,\"name\":\"Profile Small\"},\"med\":{\"render_distance\":32,\"graphics_level\":0},\"large\":{\"render_distance\":64,\"graphics_level\":0}},\"some_cfg_outside_of_profiles\":5}\n\
         forms 5a434401c2eee7b49f2605ec104f689f0815c6068716068995d185210814801600b11b801061500084d83e08c2b485e135c3f67637\n\
         {\"hosts\":[\"alpha\",\"beta\"],\"ranges\":[[80,90],[443]],\"servers\":[{\"host\":\"a\",\"port\":80},{\"host\":\"b\",\"port\":8443}],\"profiles\":{\"max\":{\"render_distance\":16,\"vsync\":true},\"low\":{\"render_distance\":8,\"vsync\":false}}}\n\
         defaults 5a43440187265c485fbcdc9220c23d37044756661656c7468700801061500084d83e080141055121812f7573722f62696e\n\
         {\"profiles\":{\"default\":{\"render_distance\":8,\"graphics_level\":0}},\"servers\":[{\"host\":\"a\",\"port\":80},{\"host\":\"b\",\"port\":8443}],\"env\":{\"PATH\":\"/usr/bin\"}}\n\
         merged 5a43440187265c485fbcdc9220c23d37084756661656c746873040e0050010c41814000241055121812f7573722f62696e10d2535311f522f7f64607\n\
         {\"profiles\":{\"default\":{\"render_distance\":8,\"graphics_level\":3},\"x\":{\"render_distance\":1,\"graphics_level\":0}},\"servers\":[{\"host\":\"c\",\"port\":80}],\"env\":{\"PATH\":\"/usr/bin\",\"HOME\":\"/root\"}}\n\
         types 5a4344010d4796bb4961e3707dd0219c80ff0080ffff00000080ffffffff0000000000000080ffffffffffffffff00000000000000000000000000000080ffffffffffffffffffffffffffffffff0000c03f9a9999999999b9bf71b4e15436b63710913811102e10125902f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0a20000000018127a003024f40048366e016048e801785a6202906cdc02a87e5603c090d003d8a24a04f0b4c40408c73e0520d9b80538eb320650fdac06680f27078021a10798331b08b0459508c8570f0900\n\
         {\"a\":-128,\"b\":255,\"c\":-32768,\"d\":65535,\"e\":-2147483648,\"f\":4294967295,\"g\":-9223372036854775808,\"h\":18446744073709551615,\"i\":-170141183460469231731687303715884105728,\"j\":340282366920938463463374607431768211455,\"k\":1.5,\"l\":-0.1,\"m\":true,\"n\":\"héllo \\\"q\\\" \\\\ $\",\"o\":\"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\",\"p\":[0,1000003,2000006,3000009,4000012,5000015,6000018,7000021,8000024,9000027,10000030,11000033,12000036,13000039,14000042,15000045,16000048,17000051,18000054,19000057]}\n\
         1:86: `pub` can only be read, not set\n\
         1:100: `extra` isn't a setting of the template\n\
         1:11: `small` is a u8, and 300 doesn't fit in it\n\
         `needed` isn't set\n\
         1:24: `dist` is a renderDists, which is 1, 2, 4, 8, 12 or 16, and this is 10\n\
         1:33: `q` is a quality, which is \"low\" or \"high\", and this is \"mid\"\n\
         1:61: `servers[0].host` is a string, and this is an integer\n\
         1:74: `servers[1].port` isn't a setting of the template\n\
         `servers[1].host` isn't set\n\
         errors: encode INVALID\n"
    );
}

/// config.read: OUT_OF_DATE for another template or format version, INVALID for data cut
/// short or with more after it, and a damaged template caught by encode. Corrupted and cut
/// data never crashes the reader.
#[test]
fn config_read_rejects_other_templates_and_bad_data() {
    let r = run(
        r##"import zink.config.*;
import zink.data.*;
import zink.json.*;
import zink.random.*;

void main() {
    string t = "nFJG4ILytCrcUhtLI|renderDists=1,2,4,8,12,16;t#hosts=\"alpha\",\"beta\";o%profiles>e0render_distance=8;zvsync=1;tname=\"p\"<dratio=0.5";
    string other = "vwI41vvIWxMsiUI8I|renderDists=1,2,4,8,12,16;t#hosts=\"alpha\",\"beta\";o%profiles>e0render_distance=8;zvsync=0;tname=\"p\"<dratio=0.5";
    string damaged = "AFJG4ILytCrcUhtLI|renderDists=1,2,4,8,12,16;t#hosts=\"alpha\",\"beta\";o%profiles>e0render_distance=8;zvsync=1;tname=\"p\"<dratio=0.5";
    u8[..>] strings = [];
    Node[..>] tree = [];
    JsonParser p = new JsonParser("{\"profiles\": {\"a\": {\"render_distance\": 2}, \"b\": {\"name\": \"x\"}}}");
    Value v @_ = p.parse(tree, strings);
    u8[..>] data = [];
    u8[..>] errors = [];
    config.encode(t, v, data, errors);
    // Another template, another version of the format, a damaged template, and data cut short
    // or with something after it.
    u8[..>] s2 = [];
    Node[..>] t2 = [];
    Value r1 @e1 = config.read(other, data, t2, s2);
    u8[..>] newer = [];
    newer.append(data);
    newer[3] = 2;
    Value r2 @e2 = config.read(t, newer, t2, s2);
    u8[..>] errs = [];
    u8[..>] d2 = [];
    u8 e3 = @config.encode(damaged, v, d2, errs);
    Value r4 @e4 = config.read(t, data[0:data.len - 1], t2, s2);
    u8[..>] longer = [];
    longer.append(data);
    longer +> 0;
    Value r5 @e5 = config.read(t, longer, t2, s2);
    Value r6 @e6 = config.read("BV0JIGIjrvGAMKunBx;I|renderDists=1,2,4,8,12,16;t#hosts=\"alpha\",\"beta\";o%profiles>e0render_distance=8;zvsync=1;tname=\"p\"<dratio=0.5", data, t2, s2);
    println("${status.name(e1)} ${status.name(e2)} ${status.name(e3)} ${status.name(e4)} ${status.name(e5)} ${status.name(e6)}");
    print(errs);
    // Every corruption of one byte, and every cut, reads as some value or fails; none crashes.
    Rng r = random.seeded(1);
    i64 ok = 0;
    i64 bad = 0;
    for (i64 n = 0; n < 20000; n++) {
        u8[..>] m = [];
        m.append(data);
        i64 at = r.range(16, data.len);
        m[at] = (u8) r.range(0, 256);
        if (r.chance(0.3)) {
            i64 j = r.range(16, data.len);
            m[j] = (u8) r.range(0, 256);
        }
        u8[..>] s3 = [];
        Node[..>] t3 = [];
        Value x @e = config.read(t, m, t3, s3);
        if (e == 0) {
            ok++;
        } else {
            bad++;
        }
    }
    for (i64 cut = 0; cut < data.len; cut++) {
        u8[..>] s3 = [];
        Node[..>] t3 = [];
        Value x @e = config.read(t, data[0:cut], t3, s3);
        if (e == 0) {
            println("a cut at ${cut} read");
        }
    }
    println("${data.len} bytes; corrupted reads: ${ok} gave a value, ${bad} failed");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "OUT_OF_DATE OUT_OF_DATE INVALID INVALID INVALID OUT_OF_DATE\n\
         the compiled template is damaged: its first 16 characters aren't the hash of the rest\n\
         44 bytes; corrupted reads: 8488 gave a value, 11512 failed\n"
    );
}

/// zink.config, stage 2: templates and configs compiled from their source (CONFIG.md §3 to
/// §6). Enums, public and local values in any order, names found in the object around
/// them first, arithmetic, interpolation, arrays of arrays, default elements and entries,
/// and objects grouped where they share their first fields in the compiled template.
/// Errors are reported at their place, with the line and a caret, every one of a step's.
#[test]
fn config_templates_and_configs_compile_from_source() {
    let r = run(
        r##"import zink.config.*;
import zink.data.*;
import zink.io.*;
import zink.json.*;

// Writes a file into dir.
void put(string dir, string name, string text) {
    u8[..>] p = [];
    p.append(dir);
    p +> '/';
    p.append(name);
    @_ = File.writeAll(p, text);
}

// Compiles a template, and a config against it; prints the compiled template, the config
// read back as JSON, or the errors, with dir taken out of their paths.
void run(string dir, string template, string cfg) {
    u8[..>] tp = [];
    tp.append("${dir}/${template}");
    u8[..>] cp = [];
    cp.append("${dir}/${cfg}");
    u8[..>] errors = [];
    u8[.] tpl @bad = config.compileTemplate(tp, errors);
    if (bad != 0) {
        print(errors.replaceAll("${dir}/", ""));
        return;
    }
    println(tpl[16:tpl.len]);
    u8[..>] data = [];
    u8 st = @config.compile(cp, tpl, data, errors);
    if (st != 0) {
        print(errors.replaceAll("${dir}/", ""));
        return;
    }
    u8[..>] strings = [];
    Node[..>] tree = [];
    Value v @rb = config.read(tpl, data, tree, strings);
    u8[..>] out = [];
    @_ = json.write(out, v, 0);
    println("${data.len} bytes: ${out}");
}

void main() {
    u8[..>] dir = [];
    fs.tempDir(dir);
    put(dir, "full.zt", "// Every form a template has, without functions.\nenum u32 renderDists {1, 2, 4, 8, 12, 16}\nenum string quality {\"low\", \"medium\", \"high\"}\n\npublic string prefix = \"\${brand} \";\nlocal string brand = \"Quarry\";\npublic u32 base = 0x10 * 2;\nlocal bool wide = base > 16 && true;\n\nu32 max_mem_mb = base * 64;\nstring title = wide ? \"\${prefix}Wide\" : \"\${prefix}Narrow\";\nf64 ratio = 1.5 / 2;\nstring[] hosts = [\"alpha\", \"beta\"];\nu16[][] ranges = [[80, 90], [443]];\nquality textures = \"medium\";\n\nobj window = {\n    u32 width = 1280;\n    u32 height = width_default;\n    local u32 width_default = 720;\n}\n\nobj[] servers = {\n    string host;\n    u16 port = 80;\n}\nservers = [{ host = \"a.example\"; }, { host = \"b.example\"; port = 8443; }];\n\nobj profiles.* = {\n    renderDists render_distance = 8;\n    bool vsync = true;\n}\nprofiles.\"default\" = { render_distance = 4; };\n\nstring env.*;\nenv.\"PATH\" = \"/usr/bin\";\n");
    put(dir, "full.zc", "template \"full.zt\";\n\nmax_mem_mb = base * 100 + 48;      // a public value, read\ntitle = \"\${prefix}custom\";\nhosts = [\"gamma\"];\ntextures = \"high\";\nwindow.height = 1080;\nservers = [{ host = \"c.example\"; port = 9000 - 1; }];\nprofiles.\"default\".vsync = false;\nprofiles.\"low-end\" = {\n    render_distance = 2;\n}\nenv.\"HOME\" = \"/root\";\n");
    put(dir, "game.zt", "local string profile_prefix = \"Profile \";\n\nu32 max_mem_mb;\nobj profiles.[small, medium, max] = {\n    u8 render_distance;\n    u8 graphics_level = 0;\n}\nstring profiles.small.name = \"\${profile_prefix}Small\";\nstring profiles.medium.name = \"\${profile_prefix}Medium\";\nstring profiles.max.name = \"\${profile_prefix}Max\";\n");
    put(dir, "err.zc", "template \"game.zt\";\n\nprofiles.small = {\n    render_distance = 16;\n}\nprofiles.medium.render_distance = 300;\nprofiles.max = {\n    render_distance = 64;\n    name = \"Largest Render Dist\";\n}\n");
    put(dir, "bad.zt", "enum u8 e {1, 2, 2}\nu33 x;\nu8 y;\nu8 y;\nstring env.*;\nenv.PATH = \"x\";\n");
    put(dir, "eval.zt", "u8 a = 1;\nu8 b = a + 1;\nlocal u8 c = d;\nlocal u8 d = c;\nu8 big = 200 + 100;\n");
    put(dir, "bad.zc", "max_mem_mb = 1;\nlvl = 2;\nprofiles.max = { render_distance = 2; }\nprofiles.small.name = \"x\";\nprofiles.small.name = \"y\";\n");
    run(dir, "full.zt", "full.zc");
    run(dir, "game.zt", "err.zc");
    run(dir, "bad.zt", "full.zc");
    run(dir, "eval.zt", "full.zc");
    run(dir, "game.zt", "bad.zc");
    @_ = fs.removeAll(dir);
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "I|renderDists=1,2,4,8,12,16;t|quality=\"low\",\"medium\",\"high\";t$prefix=\"Quarry \";I$base=32;Imax_mem_mb=2048;ttitle=\"Quarry Wide\";dratio=0.75;t#hosts=\"alpha\",\"beta\";S##ranges=[80,90],[443];e1textures=\"medium\";owindow>Iwidth=1280;Iheight=720<o#servers>thost;Sport=80;>host=\"a.example\"<>host=\"b.example\";port=8443<<o%profiles>e0render_distance=8;zvsync=1;\"default\">render_distance=4<<t%env=\"PATH\"=\"/usr/bin\"\n\
         120 bytes: {\"max_mem_mb\":3248,\"title\":\"Quarry custom\",\"ratio\":0.75,\"hosts\":[\"gamma\"],\"ranges\":[[80,90],[443]],\"textures\":\"high\",\"window\":{\"width\":1280,\"height\":1080},\"servers\":[{\"host\":\"c.example\",\"port\":8999}],\"profiles\":{\"default\":{\"render_distance\":4,\"vsync\":false},\"low-end\":{\"render_distance\":2,\"vsync\":true}},\"env\":{\"PATH\":\"/usr/bin\",\"HOME\":\"/root\"}}\n\
         Imax_mem_mb;oprofiles>osmall,medium,max>Brender_distance;Bgraphics_level=0<osmall>tname=\"Profile Small\"<omedium>tname=\"Profile Medium\"<omax>tname=\"Profile Max\"\n\
         err.zc: error: `max_mem_mb` isn't set\n\
         err.zc:6:35: error: `profiles.medium.render_distance` is a u8, and 300 doesn't fit in it\n\
         \x20   profiles.medium.render_distance = 300;\n\
         \x20                                     ^\n\
         bad.zt:1:18: error: `e` has this value twice\n\
         \x20   enum u8 e {1, 2, 2}\n\
         \x20                    ^\n\
         bad.zt:2:1: error: `u33` isn't a type: the types are Zinkite's number types, `bool`, `string` and the template's enums\n\
         \x20   u33 x;\n\
         \x20   ^\n\
         bad.zt:4:4: error: `y` is declared twice\n\
         \x20   u8 y;\n\
         \x20      ^\n\
         eval.zt:2:8: error: a template reads only public and local values, and a config may change this setting (CONFIG.md §4.4)\n\
         \x20   u8 b = a + 1;\n\
         \x20          ^\n\
         eval.zt:3:10: error: `c`'s value needs itself\n\
         \x20   local u8 c = d;\n\
         \x20            ^\n\
         eval.zt:5:14: error: `big` is a u8, and 300 doesn't fit in it\n\
         \x20   u8 big = 200 + 100;\n\
         \x20                ^\n\
         Imax_mem_mb;oprofiles>osmall,medium,max>Brender_distance;Bgraphics_level=0<osmall>tname=\"Profile Small\"<omedium>tname=\"Profile Medium\"<omax>tname=\"Profile Max\"\n\
         bad.zc:2:1: error: `lvl` isn't a setting of the template\n\
         \x20   lvl = 2;\n\
         \x20   ^\n\
         bad.zc:5:23: error: `name` is set twice\n\
         \x20   profiles.small.name = \"y\";\n\
         \x20                         ^\n"
    );
}

/// Mutated templates and configs each compile or fail with errors; none crashes, and every
/// template and config that compiles reads back.
#[test]
fn config_compiling_mutated_sources_never_crashes() {
    let r = run(
        r##"import zink.config.*;
import zink.data.*;
import zink.json.*;
import zink.io.*;
import zink.random.*;

// Mutated templates and configs: each compiles or fails, and none crashes.
void mutate(string src, Rng& r, u8[..>]& out) {
    out.append(src);
    i64 edits = r.range(1, 6);
    string alphabet = "{}[]();,.=\"$*<>+-!?:0129abxyz_ \n\\";
    for (i64 e = 0; e < edits; e++) {
        if (out.len == 0) {
            break;
        }
        i64 at = r.range(0, out.len);
        out[at] = alphabet[r.range(0, alphabet.len)];
    }
}

void main() {
    u8[..>] dir = [];
    fs.tempDir(dir);
    u8[..>] tp = [];
    tp.append("${dir}/fz.zt");
    u8[..>] cp = [];
    cp.append("${dir}/fz.zc");
    string tsrc = "// Every form a template has, without functions.\nenum u32 renderDists {1, 2, 4, 8, 12, 16}\nenum string quality {\"low\", \"medium\", \"high\"}\n\npublic string prefix = \"\${brand} \";\nlocal string brand = \"Quarry\";\npublic u32 base = 0x10 * 2;\nlocal bool wide = base > 16 && true;\n\nu32 max_mem_mb = base * 64;\nstring title = wide ? \"\${prefix}Wide\" : \"\${prefix}Narrow\";\nf64 ratio = 1.5 / 2;\nstring[] hosts = [\"alpha\", \"beta\"];\nu16[][] ranges = [[80, 90], [443]];\nquality textures = \"medium\";\n\nobj window = {\n    u32 width = 1280;\n    u32 height = width_default;\n    local u32 width_default = 720;\n}\n\nobj[] servers = {\n    string host;\n    u16 port = 80;\n}\nservers = [{ host = \"a.example\"; }, { host = \"b.example\"; port = 8443; }];\n\nobj profiles.* = {\n    renderDists render_distance = 8;\n    bool vsync = true;\n}\nprofiles.\"default\" = { render_distance = 4; };\n\nstring env.*;\nenv.\"PATH\" = \"/usr/bin\";\n";
    string csrc = "template \"full.zt\";\n\nmax_mem_mb = base * 100 + 48;      // a public value, read\ntitle = \"\${prefix}custom\";\nhosts = [\"gamma\"];\ntextures = \"high\";\nwindow.height = 1080;\nservers = [{ host = \"c.example\"; port = 9000 - 1; }];\nprofiles.\"default\".vsync = false;\nprofiles.\"low-end\" = {\n    render_distance = 2;\n}\nenv.\"HOME\" = \"/root\";\n";
    @_ = File.writeAll(tp, tsrc);
    u8[..>] errs = [];
    u8[.] good = config.compileTemplate(tp, errs);
    Rng r = random.seeded(1);
    i64 tok = 0;
    i64 cok = 0;
    i64 n = 0;
    while (n < 2000) {
        u8[..>] m = [];
        mutate(tsrc, r, m);
        @_ = File.writeAll(tp, m);
        u8[..>] e1 = [];
        u8[.] t @bad = config.compileTemplate(tp, e1);
        if (bad == 0) {
            tok++;
            // Whatever compiles loads: encoding nothing reports only settings not set.
            u8[..>] js = [];
            Node[..>] jt = [];
            JsonParser jp = new JsonParser("{}");
            Value empty @_ = jp.parse(jt, js);
            u8[..>] ed = [];
            u8[..>] ee = [];
            @_ = config.encode(t, empty, ed, ee);
            if (ee.contains("malformed") || ee.contains("damaged")) {
                println("a compiled template that doesn't load: ${t}");
                print(ee);
            }
        }
        u8[..>] m2 = [];
        mutate(csrc, r, m2);
        @_ = File.writeAll(cp, m2);
        u8[..>] e2 = [];
        u8[..>] d = [];
        u8 st = @config.compile(cp, good, d, e2);
        if (st == 0) {
            cok++;
            u8[..>] rs = [];
            Node[..>] rt = [];
            Value back @rb = config.read(good, d, rt, rs);
            if (rb != 0) {
                println("compiled data that doesn't read: ${status.name(rb)}");
            }
        }
        n++;
    }
    @_ = fs.removeAll(dir);
    println("${n} templates and ${n} configs: none crashed, and each one that compiled read back");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "2000 templates and 2000 configs: none crashed, and each one that compiled read back\n"
    );
}

/// zink.config, stage 3: functions (CONFIG.md §4.5, §7.3). §2's example with its functions;
/// loops, `switch`, `+=`, indexing and `.len`; a public function and the local one it calls
/// carried by the compiled template, with the local values they read written in, and run by
/// a config to the same results the template gets; errors in them put at the config's call;
/// and a template's calls that loop, and its `while`, refused.
#[test]
fn config_functions_run_in_templates_and_configs() {
    let r = run(
        r##"import zink.config.*;
import zink.data.*;
import zink.io.*;
import zink.json.*;

// Writes a file into dir.
void put(string dir, string name, string text) {
    u8[..>] p = [];
    p.append(dir);
    p +> '/';
    p.append(name);
    @_ = File.writeAll(p, text);
}

// Compiles a template, and a config against it; prints the compiled template, the config
// read back as JSON, or the errors, with dir taken out of their paths.
void run(string dir, string template, string cfg) {
    u8[..>] tp = [];
    tp.append("${dir}/${template}");
    u8[..>] cp = [];
    cp.append("${dir}/${cfg}");
    u8[..>] errors = [];
    u8[.] tpl @bad = config.compileTemplate(tp, errors);
    if (bad != 0) {
        print(errors.replaceAll("${dir}/", ""));
        return;
    }
    println(tpl[16:tpl.len]);
    u8[..>] data = [];
    u8 st = @config.compile(cp, tpl, data, errors);
    if (st != 0) {
        print(errors.replaceAll("${dir}/", ""));
        return;
    }
    u8[..>] strings = [];
    Node[..>] tree = [];
    Value v @rb = config.read(tpl, data, tree, strings);
    u8[..>] out = [];
    @_ = json.write(out, v, 0);
    println("${data.len} bytes: ${out}");
}

void main() {
    u8[..>] dir = [];
    fs.tempDir(dir);
    put(dir, "fn.zt", "// §2's template, with its functions.\nlocal string profile_prefix = \"Profile \";\n\nlocal string addStrings(string a, string b) {\n    return \"\${a}\${b}\";\n}\n\npublic string addStringsButPublic(string a, string b) {\n    return \"\${a}\${b}\";\n}\n\nu32 max_mem_mb;\nobj profiles.[small, medium, max] = {\n    u8 render_distance;\n    u8 graphics_level = 0;\n}\nstring profiles.small.name = addStrings(profile_prefix, \"Small\");\nstring profiles.medium.name = \"\${profile_prefix}Medium\";\nstring profiles.max.name = \"\${profile_prefix}Max\";\n");
    put(dir, "fn.zc", "template \"fn.zt\";\n\nmax_mem_mb = 2048;\nprofiles.small = {\n    render_distance = 16;\n}\nprofiles.medium.render_distance = 32;\nprofiles.max = {\n    render_distance = 64;\n    name = addStringsButPublic(\"Largest \", \"Render Dist\");\n}\n");
    put(dir, "fn2.zt", "enum string quality {\"low\", \"medium\", \"high\"}\nlocal u32[] steps = [1, 2, 4, 8, 16];\nlocal string unit = \"MiB\";\npublic u32 scale = 3;\n\n// The smallest step at least n, or the largest.\nlocal u32 roundUp(u32 n) {\n    for (u32 s : steps) {\n        if (s >= n) {\n            return s;\n        }\n    }\n    return steps[steps.len - 1];\n}\n\npublic string describe(u32 mb, quality q) {\n    u32 total = 0;\n    for (u32 s : steps) {\n        total += s;\n    }\n    string word = \"\";\n    switch (q) {\n        case \"low\" => {\n            word = \"small\";\n        }\n        case \"medium\", \"high\" => {\n            word = mb > 1000 ? \"large\" : \"medium\";\n        }\n    }\n    u32 r = roundUp(mb / scale);\n    return \"\${word} \${mb}\${unit}, step \${r}, total \${total}, \${unit.len} letters\";\n}\n\nlocal u32 mem = 2048;\nlocal quality q = \"high\";\nstring label = describe(mem, q);\nstring other;\n");
    put(dir, "fn3.zc", "other = describe(9 * 100, \"low\");\nlabel = describe(4, \"medium\");\n");
    put(dir, "same.zc", "other = describe(9 * 100, \"low\");\nlabel = describe(2048, \"high\");\n");
    put(dir, "pub.zt", "public u8 pick(u8[] xs, u8 i) { return helper(xs, i); }\nlocal u8 helper(u8[] xs, u8 i) { return xs[i]; }\nu8 a;\nu8 b;\n");
    put(dir, "pub.zc", "a = pick([1, 2, 3], 1);\nb = pick([1, 2], 7);\n");
    put(dir, "pub2.zc", "a = 1;\nb = secret(1);\n");
    put(dir, "loops.zt", "local u8 f(u8 x) { return g(x); }\nlocal u8 g(u8 x) { return f(x); }\n");
    put(dir, "while.zt", "local u8 w(u8 x) { while (true) { } return x; }\n");
    put(dir, "empty.zc", "");
    run(dir, "fn.zt", "fn.zc");
    run(dir, "fn2.zt", "fn3.zc");
    run(dir, "fn2.zt", "same.zc");
    run(dir, "pub.zt", "pub.zc");
    run(dir, "pub.zt", "pub2.zc");
    run(dir, "loops.zt", "empty.zc");
    run(dir, "while.zt", "empty.zc");
    @_ = fs.removeAll(dir);
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "m$addStringsButPublic=\"string(string a,string b){return\\\"\\${a}\\${b}\\\";}\";Imax_mem_mb;oprofiles>osmall,medium,max>Brender_distance;Bgraphics_level=0<osmall>tname=\"Profile Small\"<omedium>tname=\"Profile Medium\"<omax>tname=\"Profile Max\"\n\
         75 bytes: {\"max_mem_mb\":2048,\"profiles\":{\"small\":{\"render_distance\":16,\"graphics_level\":0,\"name\":\"Profile Small\"},\"medium\":{\"render_distance\":32,\"graphics_level\":0,\"name\":\"Profile Medium\"},\"max\":{\"render_distance\":64,\"graphics_level\":0,\"name\":\"Largest Render Dist\"}}}\n\
         t|quality=\"low\",\"medium\",\"high\";mroundUp=\"u32(u32 n){for(u32 s:[1,2,4,8,16]){if(s>=n){return s;}}return[1,2,4,8,16][5-1];}\";m$describe=\"string(u32 mb,quality q){u32 total=0;for(u32 s:[1,2,4,8,16]){total+=s;}string word=\\\"\\\";switch(q){case\\\"low\\\"=>{word=\\\"small\\\";}case\\\"medium\\\",\\\"high\\\"=>{word=mb>1000?\\\"large\\\":\\\"medium\\\";}}u32 r=roundUp(mb/scale);return\\\"\\${word} \\${mb}\\${\\\"MiB\\\"}, step \\${r}, total \\${total}, \\${3} letters\\\";}\";I$scale=3;tlabel=\"large 2048MiB, step 16, total 31, 3 letters\";tother\n\
         101 bytes: {\"label\":\"medium 4MiB, step 1, total 31, 3 letters\",\"other\":\"small 900MiB, step 16, total 31, 3 letters\"}\n\
         t|quality=\"low\",\"medium\",\"high\";mroundUp=\"u32(u32 n){for(u32 s:[1,2,4,8,16]){if(s>=n){return s;}}return[1,2,4,8,16][5-1];}\";m$describe=\"string(u32 mb,quality q){u32 total=0;for(u32 s:[1,2,4,8,16]){total+=s;}string word=\\\"\\\";switch(q){case\\\"low\\\"=>{word=\\\"small\\\";}case\\\"medium\\\",\\\"high\\\"=>{word=mb>1000?\\\"large\\\":\\\"medium\\\";}}u32 r=roundUp(mb/scale);return\\\"\\${word} \\${mb}\\${\\\"MiB\\\"}, step \\${r}, total \\${total}, \\${3} letters\\\";}\";I$scale=3;tlabel=\"large 2048MiB, step 16, total 31, 3 letters\";tother\n\
         104 bytes: {\"label\":\"large 2048MiB, step 16, total 31, 3 letters\",\"other\":\"small 900MiB, step 16, total 31, 3 letters\"}\n\
         m$pick=\"u8(u8[]xs,u8 i){return helper(xs,i);}\";mhelper=\"u8(u8[]xs,u8 i){return xs[i];}\";Ba;Bb\n\
         pub.zc:2:5: error: in `pick`: the index 7 is out of range for a length of 2\n\
         \x20   b = pick([1, 2], 7);\n\
         \x20       ^\n\
         m$pick=\"u8(u8[]xs,u8 i){return helper(xs,i);}\";mhelper=\"u8(u8[]xs,u8 i){return xs[i];}\";Ba;Bb\n\
         pub2.zc:2:5: error: the template has no public function called `secret`\n\
         \x20   b = secret(1);\n\
         \x20       ^\n\
         loops.zt:1:1: error: `f` calls itself, or calls a function that does, so a call might never end (CONFIG.md §4.5)\n\
         \x20   local u8 f(u8 x) { return g(x); }\n\
         \x20   ^\n\
         loops.zt:2:1: error: `g` calls itself, or calls a function that does, so a call might never end (CONFIG.md §4.5)\n\
         \x20   local u8 g(u8 x) { return f(x); }\n\
         \x20   ^\n\
         while.zt:1:20: error: a config function has no `while` or `do`, which might never end; go over an array's elements with `for (T x : xs)` (CONFIG.md §4.5)\n\
         \x20   local u8 w(u8 x) { while (true) { } return x; }\n\
         \x20                      ^\n"
    );
}

/// `zink config` (CONFIG.md §7.2), run as a user runs it: `template` prints the compiled
/// template, `check` compiles configs and writes nothing, `compile` finds the template through
/// the config's `template` line and writes the data beside the config, `show` prints the data
/// as a config, which compiles to the same bytes, and errors go to stderr with exit status 1.
#[test]
fn zink_config_command() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("zink-config-test-{}", std::process::id()));
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let template = "local string prefix = \"Profile \";\n\
                    public string join(string a, string b) {\n    return \"${a}${b}\";\n}\n\
                    u32 max_mem_mb;\n\
                    obj profiles.[small, max] = {\n    u8 render_distance;\n    u8 graphics_level = 0;\n}\n\
                    string profiles.small.name = \"${prefix}Small\";\n";
    let cfg = "template \"game.zt\";\n\nmax_mem_mb = 2048;\nprofiles.small.render_distance = 16;\n\
               profiles.max = {\n    render_distance = 64;\n}\n";
    std::fs::write(dir.join("game.zt"), template).unwrap();
    std::fs::write(dir.join("game.zc"), cfg).unwrap();
    std::fs::write(
        dir.join("bad.zc"),
        "max_mem_mb = 1;\nprofiles.max.render_distance = 300;\n",
    )
    .unwrap();
    let zink = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_zink"))
            .arg("config")
            .args(args)
            .current_dir(&dir)
            .env("XDG_CACHE_HOME", &cache)
            .output()
            .unwrap()
    };
    let t = zink(&["template", "game.zt"]);
    let printed = String::from_utf8_lossy(&t.stdout).to_string();
    assert!(t.status.success(), "{}", String::from_utf8_lossy(&t.stderr));
    assert_eq!(
        &printed[16..],
        "m$join=\"string(string a,string b){return\\\"\\${a}\\${b}\\\";}\";Imax_mem_mb;oprofiles>osmall,max>Brender_distance;Bgraphics_level=0<osmall>tname=\"Profile Small\"\n"
    );
    let ok = zink(&["check", "game.zc"]);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ok.stderr),
        "checked game.zc with no errors\n"
    );
    assert!(!dir.join("game.zcd").exists());
    let two = zink(&["check", "game.zc", "bad.zc", "--template", "game.zt"]);
    assert_eq!(two.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&two.stderr).ends_with("1 of 2 configs has errors\n"));
    let c = zink(&["compile", "game.zc"]);
    assert!(c.status.success(), "{}", String::from_utf8_lossy(&c.stderr));
    let data = std::fs::read(dir.join("game.zcd")).unwrap();
    assert_eq!(&data[0..4], b"ZCD\x01");
    let s = zink(&["show", "game.zcd", "--template", "game.zt"]);
    let shown = String::from_utf8_lossy(&s.stdout).to_string();
    assert_eq!(
        shown,
        "max_mem_mb = 2048;\nprofiles = {\n    small = {\n        render_distance = 16;\n        graphics_level = 0;\n        name = \"Profile Small\";\n    }\n    max = {\n        render_distance = 64;\n        graphics_level = 0;\n    }\n}\n"
    );
    std::fs::write(dir.join("shown.zc"), &shown).unwrap();
    let again = zink(&[
        "compile",
        "shown.zc",
        "--template",
        "game.zt",
        "-o",
        "again.zcd",
    ]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(std::fs::read(dir.join("again.zcd")).unwrap(), data);
    let bad = zink(&["compile", "bad.zc", "--template", "game.zt"]);
    assert_eq!(bad.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&bad.stderr),
        "bad.zc: error: `profiles.small.render_distance` isn't set\nbad.zc:2:32: error: `profiles.max.render_distance` is a u8, and 300 doesn't fit in it\n    profiles.max.render_distance = 300;\n                                   ^\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// math.fibonacci, factorial, choose, isPrime, nextPrime, modPow, floorDiv, ceilDiv and
/// floorMod (STDLIB §8.1), exact at the edges of i64, u64 and u128, with their statuses. Every
/// value is Python's; 2,008 more cases over all ten integer types were checked the same way.
#[test]
fn integer_math_of_combinatorics_primes_and_rounding_division() {
    let r = run(
        r##"void main() {
    println("${math.fibonacci(10)} ${math.fibonacci(92)} ${math.fibonacci((u64) 93)} ${math.fibonacci((u128) 186)}");
    println("${math.factorial(5)} ${math.factorial(20)} ${math.factorial((u128) 34)}");
    println("${math.choose(5, 2)} ${math.choose(10, 11)} ${math.choose(60, 30)} ${math.choose((u128) 130, 65)}");
    u128 m127 = math.ipow((u128) 2, 127) - 1;
    println("${math.isPrime(97)} ${math.isPrime(561)} ${math.isPrime(-7)} ${math.isPrime(18446744073709551557u64)} ${math.isPrime(m127)}");
    println("${math.nextPrime(0)} ${math.nextPrime(100)} ${math.nextPrime(-5)} ${math.nextPrime(m127)}");
    println("${math.modPow(2, 10, 1000)} ${math.modPow(-2, 3, 5)} ${math.modPow(3, 0, 1)} ${math.modPow(u128.MAX, u128.MAX, u128.MAX - 1)}");
    println("${math.floorDiv(-7, 2)} ${math.ceilDiv(-7, 2)} ${math.floorMod(-7, 3)} ${math.floorMod(7, -3)}, where ${-7 / 2} ${-7 % 3}");
    i64 a @e1 = math.fibonacci(93);
    i64 b @e2 = math.factorial(21);
    u8 c @e3 = math.nextPrime((u8) 251);
    i64 d @e4 = math.floorDiv(i64.MIN, -1);
    i64 f @e5 = math.floorMod(5, 0);
    i64 g @e6 = math.choose(-1, 2);
    i64 h @e7 = math.modPow(2, 3, 0);
    println("${status.name(e1)} ${status.name(e2)} ${status.name(e3)} ${status.name(e4)} ${status.name(e5)} ${status.name(e6)} ${status.name(e7)}");
}
"##,
        &[],
    );
    assert_eq!(
        r.stdout,
        "55 7540113804746346429 12200160415121876738 332825110087067562321196029789634457848\n\
         120 2432902008176640000 295232799039604140847618609643520000000\n\
         10 0 118264581564861424 95067625827960698145584333020095113100\n\
         true false false true true\n\
         2 101 2 170141183460469231731687303715884105757\n\
         24 2 0 1\n\
         -4 -3 2 -2, where -3 -1\n\
         RANGE RANGE RANGE RANGE DOMAIN INVALID INVALID\n"
    );
}

const VEC3: &str = "\
class Vec3 {
    f32 x;
    f32 y;
    f32 z;

    overload(operators.ADD) Vec3 add(Vec3 o) { return new Vec3(x + o.x, y + o.y, z + o.z); }
    overload(operators.SUBTRACT) Vec3 sub(Vec3 o) { return new Vec3(x - o.x, y - o.y, z - o.z); }
    overload(operators.NEGATE) Vec3 negate() { return new Vec3(-x, -y, -z); }
    overload(operators.MULTIPLY) Vec3 scale(f32 k) { return new Vec3(x * k, y * k, z * k); }
    overload(operators.MULTIPLY) static Vec3 scaled(f32 k, Vec3 v) { return v.scale(k); }
    overload(operators.EQUALS) bool same(Vec3 o) { return x == o.x && y == o.y && z == o.z; }
    overload(operators.DIVIDE) Vec3 div(f32 k) {
        if (k == 0) {
            return #status.INVALID this;
        }
        return new Vec3(x / k, y / k, z / k);
    }
    void show() { println(\"(${x}, ${y}, ${z})\"); }
}
";

#[test]
fn operators_a_class_declares_are_its_methods() {
    let main = r#"
void main() {
    Vec3 pos = new Vec3(1, 2, 3);
    Vec3 vel = new Vec3(0.5, 0, -1);
    f32 dt = 2;
    Vec3 p = pos + vel * dt;
    p.show();
    Vec3 q = 2.0 * -p;
    q.show();
    (pos - vel).show();
    println("${pos == new Vec3(1, 2, 3)} ${pos != new Vec3(1, 2, 3)} ${pos == vel} ${pos != vel}");
    Vec3 acc = new Vec3(0, 0, 0);
    for (i64 i = 0; i < 3; i++) {
        acc += pos;
    }
    acc -= vel;
    acc *= 2;
    acc.show();
    pos.add(vel).show();
    u8 st = @(pos / 0);
    println("${st == status.INVALID}");
    Vec3 h @err = pos / 2;
    println("${err}");
    h.show();
}
"#;
    prints(
        &format!("{}{}", VEC3, main),
        "(2.0, 2.0, 1.0)\n(-4.0, -4.0, -2.0)\n(0.5, 2.0, 4.0)\ntrue false false true\n\
         (5.0, 12.0, 20.0)\n(1.5, 2.0, 2.0)\ntrue\n0\n(0.5, 1.0, 1.5)\n",
    );
}

#[test]
fn operators_take_literals_statuses_generics_and_indexed_targets() {
    prints(
        r#"
class Money {
    i64 cents;
    overload(operators.ADD) Money plus(Money o) { return new Money(cents + o.cents); }
    overload(operators.ADD) Money plusCents(i64 c) { return new Money(cents + c); }
    overload(operators.MULTIPLY) Money times(i64 k) { return new Money(cents * k); }
    overload(operators.REMAINDER) i64 rem(i64 k) { return cents % k; }
    overload(operators.DIVIDE) Money split(i64 k) {
        if (k <= 0) {
            return #status.INVALID new Money(0);
        }
        return new Money(cents / k);
    }
}

class Tagged<T> {
    T tag;
    i64 n;
    overload(operators.ADD) Tagged<T> add(Tagged<T> o) { return new Tagged<T>(tag, n + o.n); }
    overload(operators.NEGATE) Tagged<T> neg() { return new Tagged<T>(tag, -n); }
}

i64 overload(i64 x) { return x * 10; }

Money total(Money a, Money b) {
    return a + b * 2;
}

Money halve(Money m) {
    return ## (m / 2);
}

void main() {
    Money m = new Money(150);
    println("${(m + 1).cents} ${(m + m).cents} ${(m * 3).cents} ${m % 7}");
    println("${total(m, new Money(5)).cents} ${halve(m).cents}");
    Tagged<string> t = new Tagged<string>("a", 4);
    Tagged<string> u = -(t + t);
    println("${u.tag} ${u.n}");
    i64 operators = 2;
    println("${overload(4)} ${overload(operators)}");
    Money bad @err = m / 0;
    println("${err == status.INVALID} ${bad.cents}");
    Money[..>] wallet = [];
    wallet +> m;
    wallet[0] += m;
    wallet[0] *= 2;
    println("${wallet[0].cents}");
}
"#,
        "151 300 450 3\n160 75\na -8\n40 20\ntrue 0\n600\n",
    );
}

#[test]
fn an_operator_failing_with_nothing_reading_it_stops_the_program() {
    let r = run(
        &format!(
            "{}{}",
            VEC3,
            "void main() {\n    Vec3 v = new Vec3(1, 1, 1);\n    Vec3 w = v / 0;\n    w.show();\n}\n"
        ),
        &[],
    );
    assert_eq!(r.stdout, "");
    assert_ne!(r.code, 0);
    assert!(
        r.stderr
            .contains("`div` failed with INVALID, and nothing read its status"),
        "{}",
        r.stderr
    );
}

/// A method called on a value that isn't a place, a call's result or an operator's, reads
/// storage that lasts the statement: it was a compound literal in a statement expression,
/// whose storage ended before the call read it.
#[test]
fn a_method_called_on_a_temporary_reads_live_storage() {
    let main = r#"
Vec3 make() { return new Vec3(1, 2, 3); }

void main() {
    Vec3 a = new Vec3(1, 2, 3);
    Vec3 b = new Vec3(0.5, 0.5, 0.5);
    a.sub(b).show();
    make().show();
    (a - b).show();
    (-(a + b)).show();
    for (i64 i = 0; i < 2; i++) {
        (a * 2 - b).show();
    }
}
"#;
    let Some(exe) = build_with(
        &format!("{}{}", VEC3, main),
        "temporary_receivers",
        &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"],
    ) else {
        eprintln!("cc can't build with ASan here; skipped");
        return;
    };
    let r = exec(&exe, &[]);
    assert_eq!(
        (r.stdout.as_str(), r.stderr.as_str(), r.code),
        (
            "(0.5, 1.5, 2.5)\n(1.0, 2.0, 3.0)\n(0.5, 1.5, 2.5)\n(-1.5, -2.5, -3.5)\n(1.5, 3.5, 5.5)\n(1.5, 3.5, 5.5)\n",
            "",
            0
        )
    );
}

/// `Ragged<T>` (STDLIB §7.6): an array of arrays, its contents in one buffer and a slot
/// per element. `set` in place and by appending, `remove`, tags, both sorts, a for-each
/// over views, and a view of an element passed to `set`.
#[test]
fn ragged_holds_arrays_of_any_length() {
    prints(
        r#"
void main() {
    Ragged<u8> names = new Ragged<u8>();
    names.push("carol");
    names.push("al");
    names.push("bob");
    println("${names.len()} ${names.get(0)} ${names.get(1)} ${names.get(2)} ${names.lenOf(0)}");
    names.set(1, "alexander");
    names.set(0, "cy");
    for (string n : names) {
        println(n);
    }
    names.sortBy((string s) => s);
    println("${names.get(0)} ${names.get(1)} ${names.get(2)}");
    names.sort((string a, string b) => a.len < b.len);
    names.remove(0);
    names.setTag(0, 7);
    println("${names.len()} ${names.get(0)} ${names.tag(0)} ${names.get(1)} ${names.tag(1)}");
    names.set(0, names.get(1)[2:5]);
    names.set(1, names.get(1)[4:]);
    println("${names.get(0)} ${names.get(1)} ${names.tag(0)}");
    names.clear();
    names.push("again");
    println("${names.len()} ${names.get(0)}");
    Ragged<i64> nums = new Ragged<i64>();
    nums.push([1, 2, 3]);
    nums.push([]);
    nums.push([4]);
    i64 total = 0;
    for (i64[:] xs : nums) {
        total += xs.len * 10 + xs.sum();
    }
    println("${total} ${nums.get(1).len}");
}
"#,
        "3 carol al bob 5\ncy\nalexander\nbob\nalexander bob cy\n2 bob 7 alexander 0\n\
         exa ander 7\n1 again\n50 0\n",
    );
}

/// Random edits of a `Ragged` against a model of fixed arrays, under ASan and UBSan:
/// compaction, slots reused after removals, and `set` from views of other elements and of
/// the element itself.
#[test]
fn ragged_matches_a_model_through_random_edits() {
    let text = r#"
class Model {
    i64[.8] v;
    i64 n;
}

u64 seed = 7;

u64 rnd(u64 n) {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return (seed >> 33) % n;
}

bool lexLess(i64[:] a, i64[:] b) {
    for (i64 k = 0; k < a.len && k < b.len; k++) {
        if (a[k] != b[k]) {
            return a[k] < b[k];
        }
    }
    return a.len < b.len;
}

void main() {
    Ragged<i64> r = new Ragged<i64>();
    Model[..~] model = [];
    i64[..>] buf = [];
    i64 total = 0;
    for (i64 step = 0; step < 8000; step++) {
        u64 op = rnd(10);
        // Every other thousand steps, pushes become sets and removals, so the space no
        // element uses grows and is compacted with many elements live.
        if ((step / 1000) % 2 == 1 && op <= 3) {
            op = op % 2 == 0 ? 4 : 6;
        }
        i64 n = r.len();
        if (op <= 3 || n == 0) {
            buf.clear();
            u64 len = rnd(7);
            Model m = new Model([], 0);
            for (u64 k = 0; k < len; k++) {
                buf +> (i64) rnd(100);
                m.v[m.n] = buf[m.n];
                m.n++;
            }
            r.push(buf);
            model +> m;
        } else if (op == 4) {
            buf.clear();
            u64 len = rnd(9);
            i64 i = (i64) rnd((u64) n);
            model[i].n = 0;
            for (u64 k = 0; k < len; k++) {
                buf +> (i64) rnd(100);
                model[i].v[model[i].n] = buf[model[i].n];
                model[i].n++;
            }
            r.set(i, buf);
        } else if (op == 5) {
            i64 i = (i64) rnd((u64) n);
            i64 j = (i64) rnd((u64) n);
            i64 from = (i64) rnd((u64) r.lenOf(j) / 2 + 1);
            r.set(i, r.get(j)[from:]);
            Model m = model[j];
            model[i].n = 0;
            for (i64 k = from; k < m.n; k++) {
                model[i].v[model[i].n] = m.v[k];
                model[i].n++;
            }
        } else if (op == 6) {
            i64 i = (i64) rnd((u64) n);
            r.remove(i);
            for (i64 k = i; k + 1 < model.len; k++) {
                model[k] = model[k + 1];
            }
            model.truncate(model.len - 1);
        } else if (op == 7) {
            i64 i = (i64) rnd((u64) n);
            r.setTag(i, (u8) (i % 256));
            if (r.tag(i) != (u8) (i % 256)) {
                println("tag lost at step ${step}");
                return #1;
            }
        } else if (op == 8) {
            r.sort((i64[:] a, i64[:] b) => lexLess(a, b));
            model.sort((Model a, Model b) => lexLess(a.v[0:a.n], b.v[0:b.n]));
        } else {
            i64 k = 0;
            for (i64[:] e : r) {
                total += e.len;
                k++;
            }
            if (k != r.len()) {
                println("the for-each gave ${k} of ${r.len()} at step ${step}");
                return #1;
            }
        }
        if (r.len() != model.len) {
            println("${r.len()} elements, the model ${model.len}, at step ${step}");
            return #1;
        }
        for (i64 i = 0; i < r.len(); i++) {
            if (r.get(i) != model[i].v[0:model[i].n]) {
                println("element ${i} is ${r.get(i)}, the model's ${model[i].v[0:model[i].n]}, at step ${step}");
                return #1;
            }
        }
    }
    println("ok ${r.len()} ${total > 0}");
}
"#;
    let Some(exe) = build_with(
        text,
        "ragged_model",
        &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"],
    ) else {
        eprintln!("cc can't build with ASan here; skipped");
        return;
    };
    let r = exec(&exe, &[]);
    assert_eq!((r.stderr.as_str(), r.code), ("", 0), "{}", r.stdout);
    assert!(
        r.stdout.starts_with("ok ") && r.stdout.ends_with(" true\n"),
        "{}",
        r.stdout
    );
}

/// `BigInt` (STDLIB §10.4): its operators, with `i64` on either side, conversions, text,
/// statuses, and the division cases where Knuth's algorithm D adds the divisor back, found
/// by search; the results are Python's.
#[test]
fn big_integers_compute_exactly() {
    prints(
        r#"
import zink.bigint.*;

void divide(string u, string v) {
    BigInt q = BigInt.parse(u) / BigInt.parse(v);
    BigInt r = BigInt.parse(u) % BigInt.parse(v);
    println("${q.hex()} ${r.hex()}");
}

void main() {
    BigInt a = BigInt.parse("12345678901234567890123");
    BigInt f = BigInt.factorial(30);
    println("${a.text()} ${a.hex()} ${f.text()}");
    println("${(f / a).text()} ${(f % a).text()} ${(-f / a).text()} ${(f - a * 2).text()}");
    println("${BigInt.fibonacci(100).text()} ${BigInt.choose(100, 50).text()}");
    println("${(BigInt.of(2).pow(200) + 1).text()} ${BigInt.of(10).pow(40).isqrt().text()}");
    println("${a < f} ${f > a} ${a <= a} ${a == a} ${a != f} ${(-7 / BigInt.of(2)).text()} ${(BigInt.of(-7) % 3).text()}");
    BigInt x = BigInt.of(0);
    BigInt y = BigInt.of(1);
    println("${(x * x + y * y).text()} ${(y * 3 - y * 2).text()} ${BigInt.of(-9).shiftRight(3).text()}");
    println("${BigInt.of(i64.MIN).text()} ${BigInt.of(u128.MAX).text()} ${BigInt.of(i128.MIN).toI128()}");
    BigInt z = BigInt.of(0);
    BigInt q1 @s1 = BigInt.of(5) / z;
    BigInt q2 @s2 = 5 % z;
    BigInt p @s3 = BigInt.parse("12a");
    i64 big @s4 = (BigInt.of(i64.MAX) + 1).toI64();
    println("${status.name(s1)} ${status.name(s2)} ${status.name(s3)} ${status.name(s4)} ${q1 == 0} ${p.text()}");
    println("${BigInt.parse("-0x1F").text()} ${BigInt.parse("+5").text()} ${z.hex()} ${(-z).sign()}");
    println("${BigInt.parse("9007199254740993").toF64()} ${BigInt.of(2).pow(1024).toF64()}");
    BigInt acc = BigInt.of(1);
    for (i64 i = 0; i < 100; i++) {
        acc *= 3;
        acc -= 1;
    }
    acc %= BigInt.of(10).pow(30);
    println("${acc.text()} ${0 == acc}");
    divide("0x80000000000000007fffffffffffffffffffffffffffffff00000000000000010000000000000001", "0xffffffffffffffff0000000000000001ffffffffffffffff");
    divide("0xfffffffffffffffe000000000000000200000000000000027ffffffffffffffffffffffffffffffffffffffffffffffe", "0xffffffffffffffff0000000000000001fffffffffffffffe8000000000000001");
    divide("0x7fffffffffffffff000000000000000000000000000000018000000000000001ffffffffffffffff", "0x7fffffffffffffff000000000000000000000001000000000000000000000000");
    divide("0xffffffffffffffff0000000100000000000000000000000280000000000000010000000000000002", "0xffffffff0000000000000000ffffffffffffffff8000000000000001");
    divide("0x7fffffffffffffff000000000000000080000000000000010000000000000000fffffffffffffffeffffffffffffffff", "0x80000000000000000000000000000000ffffffffffffffff");
    divide("0xfffffffffffffffe00000000000000017fffffffffffffffffffffffffffffff8000000000000000000000010000000000000000ffffffff", "0x1ffffffffffffffffffffffffffffffff7fffffffffffffff");
}
"#,
        "12345678901234567890123 29d42b64e76714244cb 265252859812191058636308480000000\n\
         21485481838 1935954455292783913926 -21485481838 265252859787499700833839344219754\n\
         354224848179261915075 100891344545564193334812497256\n\
         1606938044258990275541962092341162602522202993782792835301377 100000000000000000000\n\
         true true true true true -3 -1\n\
         1 1 -2\n\
         -9223372036854775808 340282366920938463463374607431768211455 -170141183460469231731687303715884105728\n\
         DOMAIN DOMAIN INVALID RANGE true 0\n\
         -31 5 0 0\n\
         9007199254740992.0 Infinity\n\
         518230564882810636351053761001 false\n\
         8000000000000000ffffffffffffffff fffffffffffffffc80000000000000040000000000000000\n\
         fffffffffffffffeffffffffffffffff 4ffffffffffffffff7fffffffffffffff7fffffffffffffff\n\
         ffffffffffffffff 7ffffffffffffffeffffffff000000018000000100000001ffffffffffffffff\n\
         100000000ffffffffffffffff fffffffe0000000080000003fffffffeffffffff8000000000000003\n\
         fffffffffffffffdffffffffffffffff0000000000000007 7ffffffffffffffffffffffffffffff70000000000000006\n\
         7fffffffffffffff0000000000000000dfffffffffffffffffffffffffffffff f000000000000000e0000000ffffffff80000000fffffffe\n",
    );
}

/// `BigInt`'s arithmetic on 2000 pairs of up to six limbs, many of them a limb's edge
/// values, under ASan and UBSan: `q * b + r == a` with `|r| < |b|`, shifts against powers of
/// two, `isqrt`, `gcd` and text round trips, and a checksum of the results, Python's.
#[test]
fn big_integer_arithmetic_holds_its_identities() {
    let text = r#"

u64 seed = 88172645463325252;

u64 next() {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return seed;
}

// A number of 0 to 6 limbs, each random or one of the values at a limb's edges, often
// negative.
BigInt operand() {
    u64[.8] edges = [0, 1, u64.MAX, u64.MAX - 1, 1 << 63, (1 << 63) - 1, (1 << 32) - 1, 1 << 32];
    BigInt n = BigInt.of(0);
    i64 limbs = (i64) (next() % 7);
    for (i64 i = 0; i < limbs; i++) {
        u64 r = next();
        u64 limb = r % 3 == 0 ? edges[(i64) (r >> 8) % 8] : next();
        n = n.shiftLeft(64) + BigInt.of(limb);
    }
    return next() % 2 == 0 ? -n : n;
}

void fail(string what, BigInt a, BigInt b) {
    println("${what} fails for ${a.text()} and ${b.text()}");
}

void main() {
    BigInt check = BigInt.of(0);
    BigInt m = BigInt.of(2).pow(127) - 1;
    for (i64 i = 0; i < 2000; i++) {
        BigInt a = operand();
        BigInt b = operand();
        if (a + b - b != a || a - b != -(b - a) || a * b != b * a) {
            fail("+ - *", a, b);
        }
        if (!b.isZero()) {
            BigInt q = a / b;
            BigInt r = a % b;
            if (q * b + r != a || r.abs() >= b.abs() || (!r.isZero() && r.sign() != a.sign())) {
                fail("/ %", a, b);
            }
            if (a * b / b != a) {
                fail("a * b / b", a, b);
            }
            check = (check * 31 + q + r) % m;
        }
        i64 k = (i64) (next() % 200);
        if (a.shiftLeft(k).shiftRight(k) != a || a.shiftLeft(k) != a * BigInt.of(2).pow(k)) {
            fail("shifts", a, b);
        }
        if (BigInt.parse(a.text()) != a) {
            fail("text", a, b);
        }
        BigInt s = a.abs().isqrt();
        if (s * s > a.abs() || (s + 1) * (s + 1) <= a.abs()) {
            fail("isqrt", a, b);
        }
        BigInt g = a.gcd(b);
        if (!g.isZero() && (a % g != 0 || b % g != 0)) {
            fail("gcd", a, b);
        }
        check = (check * 31 + a * b) % m;
    }
    println(check.text());
}
"#;
    let Some(exe) = build_with(
        &format!("import zink.bigint.*;\n{}", text),
        "bigint_identities",
        &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"],
    ) else {
        eprintln!("cc can't build with ASan here; skipped");
        return;
    };
    let r = exec(&exe, &[]);
    assert_eq!(
        (r.stdout.as_str(), r.stderr.as_str(), r.code),
        ("-151144281724121420706551879152624742017\n", "", 0)
    );
}

/// Random pushes, sets, removes, sorts and clears of a `BigIntArray`, under ASan and UBSan,
/// against a Python list given the same edits: it compacts 241 times.
#[test]
fn big_integer_array_matches_python_through_random_edits() {
    let text = r#"

u64 seed = 2463534242;

u64 next() {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return seed;
}

BigInt operand() {
    BigInt n = BigInt.of(0);
    i64 limbs = (i64) (next() % 5);
    for (i64 i = 0; i < limbs; i++) {
        n = n.shiftLeft(64) + BigInt.of(next());
    }
    return next() % 2 == 0 ? -n : n;
}

void main() {
    BigIntArray xs = new BigIntArray();
    BigInt m = BigInt.of(2).pow(89) - 1;
    for (i64 step = 0; step < 6000; step++) {
        u64 r = next() % 100;
        // Pushes win early on, edits later, so the array grows, then churns.
        u64 pushes = step % 2000 < 1000 ? 50 : 20;
        if (xs.len() == 0 || r < pushes) {
            xs.push(operand());
        } else if (r < 75) {
            // In a local first: C evaluates arguments in no set order.
            i64 at = (i64) (next() % (u64) xs.len());
            xs.set(at, operand());
        } else if (r < 98) {
            xs.remove((i64) (next() % (u64) xs.len()));
        } else if (r < 99) {
            xs.sort();
        } else if (next() % 4 == 0) {
            xs.clear();
        }
        if (step % 500 == 499) {
            BigInt check = BigInt.of(0);
            for (i64 i = 0; i < xs.len(); i++) {
                check = (check + xs.get(i) * (i + 1)) % m;
            }
            println("${xs.len()} ${check.text()} ${xs.sum().text()}");
        }
    }
}
"#;
    let Some(exe) = build_with(
        &format!("import zink.bigint.*;\n{}", text),
        "bigint_array",
        &["-fsanitize=address,undefined", "-fno-sanitize-recover=all"],
    ) else {
        eprintln!("cc can't build with ASan here; skipped");
        return;
    };
    let r = exec(&exe, &[]);
    let want = [
        "145 -129545712060723935150962011 -637387581881161464560668882105412495960227226921100248030647902598279955609608",
        "261 38889082277463479942124955 189195298978319378682475956705132085662719969915379678350284090003952985799340",
        "3 -149370807625848352317004361 -26148282423830479524183491069700216481567114292670604574239780064313421487660",
        "2 353398104551423061444937719 258786390211232521445287407618051543976",
        "100 -270930162907532599790927434 382348479313234001051579201374816796212105181895675672498277443501886045676231",
        "235 374643143692238131944276207 -605350885752000266570312417716260426371001427173040345707801088458191602243809",
        "4 -553654306887718164807975546 -3338119966133551861899292256429661525375753707299758393635",
        "2 61373495646922835215249086 70142090907032541912997439052871237457618938819560895582970407893928456279587",
        "5 -296886633428914867431618191 22592015700335322990684897590474180899660190207701174123894067594442594661093",
        "67 27171987973118040722739863 -21805380658878714584902866491726728168901334245920303207932995068139370235898",
        "50 -126924906122036865164829494 219645748972743983463374514062806011032174900696303129995358093123541431147352",
        "47 -280307576624154784173839556 26924729697138504264755351795476974917376905597245163807449313991650655878057",
    ];
    assert_eq!((r.stderr.as_str(), r.code), ("", 0));
    assert_eq!(r.stdout.lines().collect::<Vec<_>>(), want);
}

/// `<`, `<=`, `>` and `>=` on values of an ordered class call its `compareTo` (DESIGN
/// §10.1), once each, with each operand evaluated once.
#[test]
fn comparing_ordered_class_values_calls_compare_to() {
    prints(
        r#"
class Version implements ordered {
    i64 major;
    i64 minor;

    i32 compareTo(Version o) {
        print("c");
        if (major != o.major) {
            return major < o.major ? -1 : 1;
        }
        return minor < o.minor ? -1 : minor > o.minor ? 1 : 0;
    }
}

Version v(i64 a, i64 b) {
    print("v");
    return new Version(a, b);
}

void main() {
    Version a = new Version(1, 2);
    Version b = new Version(1, 10);
    println(" ${a < b} ${a <= b} ${a > b} ${a >= b} ${b >= b}");
    println(" ${v(1, 0) < v(2, 0)}");
}
"#,
        "ccccc true true false false true\nvvc true\n",
    );
}

/// Builds a program with the C compiler `cc` at the optimization `opt`, or None when `cc`
/// isn't installed.
fn build_cc(text: &str, cc: &str, opt: &str) -> Option<std::path::PathBuf> {
    let file = SourceFile::new("prog.zn", text);
    let (_, c) = zink::compile_c(std::slice::from_ref(&file));
    let c = c.expect("compiles to C");
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let name = format!("order-{cc}{opt}-{:x}", {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    });
    let src = dir.join(format!("{name}.c"));
    let exe = dir.join(&name);
    std::fs::write(&src, c).unwrap();
    let status = Command::new(cc)
        .args([
            "-std=gnu11",
            "-w",
            "-fwrapv",
            "-fno-strict-aliasing",
            "-ffp-contract=off",
            opt,
        ])
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .args(["-lm", "-lpthread"])
        .status()
        .ok()?;
    assert!(status.success(), "{cc} {opt} didn't build it");
    Some(exe)
}

/// A program run as built by each C compiler there is, clang and gcc, at `-O0` and `-O2`:
/// each build's name and run.
fn under_every_cc(text: &str) -> Vec<(String, Run)> {
    let mut runs = Vec::new();
    for cc in ["clang", "gcc"] {
        for opt in ["-O0", "-O2"] {
            if let Some(exe) = build_cc(text, cc, opt) {
                runs.push((format!("{cc} {opt}"), exec(&exe, &[])));
            }
        }
    }
    if runs.is_empty() {
        let exe = build_cc(text, "cc", "-O2").expect("a C compiler");
        runs.push(("cc -O2".into(), exec(&exe, &[])));
    }
    runs
}

/// Operands run left to right, whatever C compiler builds the program (DESIGN §9.6,
/// §18 tests 144 and 145).
#[test]
fn operands_run_left_to_right_under_every_c_compiler() {
    let text = r##"i64 log = 0;

// Notes that operand v ran: the log's digits are the operands in the order they ran.
i64 t(i64 v) {
    log = log * 10 + v;
    return v;
}

i64 n = 0;

i64 next() {
    n++;
    return n;
}

i64 pair(i64 a, i64 b) {
    return a * 10 + b;
}

i64 three(i64 a, i64 b, i64 c) {
    return a * 100 + b * 10 + c;
}

class Box {
    i64 v;

    i64 plus(i64 k) {
        return v * 10 + k;
    }

    static Box make(i64 v) {
        t(v);
        return new Box(v);
    }
}

Box box = new Box(0);

i64 bump() {
    box.v = 9;
    return 1;
}

class Pt {
    i64 a;
    i64 b;
}

class V2 implements ordered {
    i64 x;

    overload(operators.ADD) V2 plus(V2 o) {
        return new V2(x + o.x);
    }

    i32 compareTo(V2 o) {
        return x < o.x ? -1 : (x > o.x ? 1 : 0);
    }
}

V2 vt(i64 v) {
    t(v);
    return new V2(v);
}

string w(i64 v) {
    t(v);
    return "w";
}

i64[..>] arr(i64 v) {
    t(v);
    return [5, 6, 7];
}

void show(string what) {
    print("${what} ${log}, ");
    log = 0;
}

void main() {
    n = 0;
    i64 a = pair(next(), next());
    n = 0;
    i64 b = next() * 10 + next();
    i64[..>] xs = [0, 0, 0, 0];
    n = 0;
    xs[next()] = next();
    n = 10;
    n += next();
    box.v = 1;
    i64 d = box.plus(bump());
    println("${a} ${b} ${xs} ${n} ${d}");
    three(t(1), t(2), t(3));
    show("args");
    i64 sh = t(1) << t(2);
    show("shift");
    bool lt = t(1) < t(2);
    show("compare");
    bool eq = w(1) == w(2);
    show("text");
    xs[t(1)] += t(2);
    show("compound");
    (i64 p, i64 q) = (t(1), t(2));
    show("tuple");
    Pt pt = new Pt(t(1), t(2));
    show("new");
    i64 r = Box.make(t(1)).plus(t(2));
    show("receiver");
    func(i64, i64 => i64) f = (i64 x, i64 y) => x + y;
    i64 fv = f(t(1), t(2));
    show("value");
    i64 ix = arr(t(1))[t(2)];
    show("index");
    V2 v = vt(1) + vt(2);
    show("operator");
    bool vl = vt(1) < vt(2);
    show("ordered");
    xs.swap(t(1), t(2));
    show("builtin");
    hashmap<string, i64> m = [];
    m.put(w(1), t(2));
    show("map");
    xs[t(1)] = xs[t(2)] + t(3);
    show("assign");
    i64 g = xs.getOr(t(1), t(2));
    show("getOr");
    println("");
    println("${sh} ${lt} ${eq} ${p}${q} ${pt.a}${pt.b} ${r} ${fv} ${ix} ${v.x} ${vl} ${xs} ${g}");
}
"##;
    let expected = "12 12 [0, 2, 0, 0] 21 91\n\
        args 123, shift 12, compare 12, text 12, compound 12, tuple 12, new 12, receiver 112, \
        value 12, index 112, operator 12, ordered 12, builtin 12, map 12, assign 123, getOr 12, \n\
        4 true true 12 12 12 3 7 3 true [0, 7, 4, 0] 7\n";
    for (cc, r) in under_every_cc(text) {
        assert_eq!(r.stdout, expected, "built by {cc}; stderr: {}", r.stderr);
        assert_eq!(r.code, 0, "built by {cc}; stderr: {}", r.stderr);
    }
}

/// An operand after a removal sees the array without the removed element, under every C
/// compiler, so a reference rule R accepts can't outlive its element (DESIGN §9.6, §18
/// test 146). An element written is checked when it's written, after the value has run.
#[test]
fn an_operand_after_a_removal_sees_it_under_every_c_compiler() {
    let stops = [
        (
            "show(xs.pop(), xs[3]);",
            "index 3 is out of range for length 3",
        ),
        (
            "sum(xs.pop(), xs[0:4]);",
            "slice 0:4 is out of range for length 3",
        ),
        (
            "i64 v = xs[xs.pop()];",
            "index 3 is out of range for length 3",
        ),
        (
            "i64[:] s = xs[1:xs.pop() + 1];",
            "slice 1:4 is out of range for length 3",
        ),
        (
            "i64 v = xs.pop() + xs[3];",
            "index 3 is out of range for length 3",
        ),
        ("xs[3] = xs.pop();", "index 3 is out of range for length 3"),
        ("xs[3] += xs.pop();", "index 3 is out of range for length 3"),
        (
            "ps[3].x = ps.pop().x;",
            "index 3 is out of range for length 3",
        ),
        (
            "ps[3].x += ps.pop().x;",
            "index 3 is out of range for length 3",
        ),
        // Of two operands that stop, the first one to run does.
        (
            "i64 v = xs[5] + ys[7];",
            "index 5 is out of range for length 4",
        ),
        ("xs[9] = ys[8];", "index 8 is out of range for length 2"),
        ("i64 v = 1 / zero + xs[9];", "division by zero"),
    ];
    for (stmt, message) in stops {
        let text = format!(
            r##"class Pt {{
    i64 x;
}}

i64 zero = 0;

void show(i64 removed, i64& kept) {{
    println("removed ${{removed}}, kept ${{kept}}");
}}

void sum(i64 removed, i64[:] rest) {{
    println("removed ${{removed}}, rest ${{rest}}");
}}

void main() {{
    i64[..~] xs = [10, 20, 30, 3];
    i64[..>] ys = [4, 5];
    Pt[..~] ps = [new Pt(1), new Pt(2), new Pt(3), new Pt(4)];
    {stmt}
    println("no stop");
}}
"##
        );
        for (cc, r) in under_every_cc(&text) {
            assert!(
                r.code != 0 && r.stderr.contains(message),
                "`{stmt}` built by {cc}: stdout {:?}, stderr {:?}",
                r.stdout,
                r.stderr
            );
        }
    }
    // A value read before the removal is the element as it was.
    let text = body(
        "    i64[..~] xs = [10, 20, 30, 3];\n    i64 v = xs[3] + xs.pop();\n    println(\"${v} ${xs}\");",
    );
    for (cc, r) in under_every_cc(&text) {
        assert_eq!(
            r.stdout, "6 [10, 20, 30]\n",
            "built by {cc}; stderr: {}",
            r.stderr
        );
    }
}

/// `&&`, `||` and `?:` still evaluate only what they choose, on every pass of a loop
/// whose condition has operands in order (DESIGN §9.6, §18 test 147).
#[test]
fn short_circuits_evaluate_only_what_they_choose() {
    let text = r##"i64 calls = 0;

bool f() {
    calls++;
    return true;
}

i64 g(i64 v) {
    calls += v;
    return v;
}

bool show(i64 removed, i64& kept) {
    println("removed ${removed}, kept ${kept}");
    return true;
}

void main() {
    bool a = false && f();
    bool b = true || f();
    i64 c = a ? g(10) : g(100);
    println("${a} ${b} ${c} ${calls}");
    i64[..~] xs = [1, 2, 3, 4, 5, 6, 7, 8];
    while (xs.len > 5 && show(xs.pop(), xs[3])) {
        calls++;
    }
    println("${xs} ${calls}");
}
"##;
    let expected = "false true 100 100\nremoved 8, kept 4\nremoved 7, kept 4\nremoved 6, kept 4\n[1, 2, 3, 4, 5] 103\n";
    for (cc, r) in under_every_cc(text) {
        assert_eq!(r.stdout, expected, "built by {cc}; stderr: {}", r.stderr);
    }
}
