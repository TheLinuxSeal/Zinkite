# Zinkite Standard Library (draft)

> Companion to `DESIGN.md`. Lists what the standard library contains, with a signature and the status codes for each function. It keeps to the language's rules: no hidden memory (DESIGN §3), views rooted at their inputs (`REFERENCES.md`), and a `u8` status per call (DESIGN §7). Everything here is **Proposed** unless marked otherwise.
> **Updated:** 2026-11-19. First version: what CLI tools need, plus JSON, JSON5, TOML and YAML.

---

## 1. Overview

### 1.1 Packages

| Package | Contents | Tier | § |
|---|---|---|---|
| `zink.lang` | imported automatically: output and streams, `status`, `env`, number parsing and helpers, text methods, array methods, `hashmap`, `hashset`, `pool`, `Handle`, `Iterator`, `Ragged` | v1 | 2, 3, 7 |
| `zink.io` | `File`, `Dir`, `fs`, `path` | v1 | 4 |
| `zink.os` | `process`, `Command`, `term` | v1 | 5.1–5.2 |
| `zink.time` | `time`, `Duration`, `Instant`, `Timestamp`, `DateTime` | v1 | 5.3 |
| `zink.cli` | `Args`, `ansi` | v1 | 6 |
| `zink.math` | `math` | v1 | 8.1 |
| `zink.random` | `random`, `Rng` | v1 | 8.2 |
| `zink.hash` | `hash`, `Crc32`, `Sha2_256` and the other SHA-2 and SHA-3 classes | v1 | 8.3 |
| `zink.encoding` | `hex`, `base64` | v1 | 8.4 |
| `zink.csv` | `CsvReader`, `CsvWriter` | v1 | 9.1 |
| `zink.data` | the shared parsed tree: `Node`, `Value`, `Entry`, `Kind`, `ParseError`, `Parser`, `DataWriter`; `TreeBuilder` later | v1 | 9.2, 9.7 |
| `zink.json` | `JsonParser`, `JsonReader`, `JsonEvent`, `JsonToken`, `JsonWriter`, `json`; JSON5 later | v1 | 9.3, 9.4 |
| `zink.toml` | `TomlParser`, `toml` | later | 9.5 |
| `zink.config` | `config`: compiling configs of the config language and reading their compiled data (`CONFIG.md` §7.2); built, with the `zink config` command | later | — |
| `zink.yaml` | `YamlParser`, `yaml` | later | 9.6 |
| `zink.glob`, `zink.regex` | `glob`, `Regex` | later | 9.9 |
| `zink.thread` | `thread`, `Worker`, and the built-in `queue<T>` | v1 | 10.3 |
| `zink.net`, `zink.compress`, `zink.test` | networking, gzip, tests | later | 10 |
| `zink.bigint` | big integers: `BigInt`, `BigIntArray` | v1 | 10.4 |
| `vendor.glfw`, `vendor.sdl3`, `vendor.gl`, `vendor.vulkan` | windows, input and the GPU, through GLFW, SDL3, OpenGL and Vulkan; separate packages, not the standard library | later | 10.6 |

- **v1** is what the first release ships: enough for the four example programs and for typical CLI tools.
- **Later** comes after v1. It is designed here so that v1 doesn't paint it into a corner.
- **`zink.*` is reserved** for the standard library (DESIGN §8.4).
- **A large library doesn't make programs larger.** Dead-code elimination drops whatever a program doesn't call, including the Unicode tables and the YAML parser.

### 1.2 Naming
- **Classes whose values a program holds are capitalized**: `File`, `Rng`, `JsonParser`.
- **Built-in types are lowercase**, as `string` and `hashmap` already are: `hashset`, `pool`. So are the built-in generic bounds: `number`, `ordered`, `hashable` and the rest (DESIGN §10.1).
- **Classes with only static members are lowercase**, as `status` already is: `math.sqrt(x)`, `path.join(a, b)`, `fs.remove(p)`.
  - They read as namespaces.
  - They never collide with a program's own capitalized classes. A local variable with the same name, such as `string path`, hides the class inside its scope (DESIGN §8.5).
- **Format-specific names carry the format**: `JsonParser`, `TomlParser`. Otherwise two wildcard imports would bring in two `Parser`s (DESIGN §8.5).
- **Overloads share a name when they do the same thing for different inputs** (DESIGN §6.5): `i64.parse(s)` and `i64.parse(s, 16)`, `s.find(x)` and `s.find(x, from)`, and a writer's one `write`, for `string`, `i64`, `f64` and the rest.
- **Different behaviour gets a different name**, even where the types would tell the calls apart: `sort(less)` and `sortBy(key)`, `parse` and `parsePrefix`.
- **Hash functions are named as their standards number them**, with underscores between the numbers: `sha2_256`, `sha2_512_224`, `sha3_256`, `shake_128`, and the classes `Sha2_256` and `Shake_128`. Run together, as in `sha512224`, the numbers can't be read.

### 1.3 Conventions
These follow from the memory model and the status code. Every section below keeps to them.

1. **Text that is read in one go is returned as a `u8[.]`, built in place** where the caller keeps it (DESIGN §3.3), as computed text is (2): `u8[.] text @err = File.readAll(path);`. On failure it is empty.
   - **A reader called again and again takes a buffer the caller passes** instead: a `u8[..>]&` the text is appended to (`stdin.nextLine(line)`, `d.next(names)`). The caller decides how long the text lives, and can reuse the buffer by clearing it.
   - **Each one-shot read has that form too**, for appending to text already there or reusing a buffer: `File.readAll(path, text)`.
   - Such a parameter accepts any `u8` array that can grow at its end, a `u8[..~]` included (DESIGN §6.1).
2. **Text that is computed is returned as a `u8[.]`, built in place** where the caller keeps it (DESIGN §3.3).
   - `u8[.] up = name.toUpper();` writes the text once, into `up`.
   - Passed straight to a `string` parameter, the result is a statement temporary (DESIGN §4.11).
3. **Small fixed-size results are returned by value**, in capped arrays, and never touch a data stack. `n.hex()` of a `u64` is a `u8[..~16]`, and `hash.sha2_256(b)` is a `u8[.32]`.
4. **Views point into the input.** These are all views into their argument, rooted there (REFERENCES §4), so nothing is copied:
   - `s.trim()`, `s.split(",")` and `path.base(p)`;
   - every parsed string that has no escapes.
5. **Anything that walks over data is a lazy iterator** (DESIGN §9.4): `lines()`, `splitBy()`, `codePoints()`, `fs.walk()`, `JsonReader`. An eager form exists where an array is often wanted (`split`).
   - Readers that hand out one item per call are looped over with a repeat loop: `while (DirEntry e : d.next(names))`, `while (string line : stdin.nextLine(buf))`.
6. **Every failure is a status code** (DESIGN §7.7).
   - Operating-system errors pass through as their `errno` number.
   - Each signature lists the codes worth handling. A call that wraps a system call can also fail with any other `errno` the kernel returns.
   - The value on failure is the zero value (DESIGN §7.5). The `...Or(fallback)` functions are the one documented exception, as `getOr` already is (DESIGN §4.10).
7. **A function that can't fail sets no status**, so calling it never needs a check. Writers set none per call and report once, at `finish()` (§9.7).
8. **Nothing in the library stops the program.** Every failure is a status, and a caller that doesn't read it stops there, at its own line (DESIGN §7.6).
   - **An argument value a function can't take fails with `INVALID`**, and the value is the zero value: `rng.range(5, 1)`, `clamp(x, 10, 1)`, `"ab".repeat(-1)`, `xs.chunks(0)`, `s.find(x, 99)` on shorter text, `hash.shake_128(b, -1)`.
   - **Text with a NUL byte fails with `INVALID` wherever the library gives it to the system**, since C would take the NUL for its end: a path, an environment variable's name or value, a program or its arguments. `File.readAll("real.txt\0.png")` doesn't read `real.txt`. `env.get` of such a name is `MISSING`, and `fs.exists` false.
   - **So does misuse of an object's state or of the program's own setup**: `w.key("a")` outside an object, asking `Args` for an option never declared, or a pool handle from another pool. Declaring a 65th option fails with `FULL`.
   - **A call with arguments that can't fail needs nothing written**: `rng.range(1, 7)` never fails, so it never stops anything, and it needs no `@`.
   - Expected failures, such as a missing file or bad input, have their own codes.
9. **Lambdas are compile-time values** (DESIGN §9.3), so `filter`, `sortBy` and `retain` compile to the loop you would write by hand.
10. **Parsers report where input went wrong.** A status can't carry a line number, so each parser and reader keeps a `ParseError` with the line, the column and a message, to read after a failure (§9.2).
11. **Library objects that write into a caller's buffer hold a reference to it**: `JsonWriter`, `CsvWriter`, `TreeBuilder`, `Walker`. The reference is to the array itself, not into its elements, so it may be a field (REFERENCES §7.1).
12. **Signatures are written as declarations**, with the receiver as a variable: `i64 s.find(string needle)` means a method on a `string` `s`. A comment lists the statuses it can fail with.

### 1.4 Status codes the library adds
DESIGN §7.7 lists them too.

| Name | Number | Source | Description | Used by |
|---|---|---|---|---|
| `CROSS_DEVICE` | 18 | `EXDEV` | Invalid cross-device link | `fs.rename` across file systems (`fs.move` copies instead) |
| `NOT_TERMINAL` | 25 | `ENOTTY` | Inappropriate ioctl for device | `term.size()` when stdout isn't a terminal |
| `DOMAIN` | 33 | `EDOM` | Numerical argument out of domain | a division by zero, read with `@` (DESIGN §7.6) |
| `NAME_TOO_LONG` | 36 | `ENAMETOOLONG` | File name too long | a path past the system's limit; `fs.walk` deeper than 256 levels |
| `NOT_EMPTY` | 39 | `ENOTEMPTY` | Directory not empty | `fs.remove` on a directory that has entries |
| `LOOP` | 40 | `ELOOP` | Too many levels of symbolic links | `fs.walk` with `followLinks` coming back to a directory it is in |
| `UNSUPPORTED` | 95 | `EOPNOTSUPP` | Operation not supported | input that uses a feature a parser leaves out, such as YAML keys that are collections |
| `TYPE` | 197 | Zinkite | Wrong kind of value: `asI64()` on a string | tree accessors (§9.2), `finish()` on writers (§9.7) |
| `NO_MEMORY` | 12 | `ENOMEM` | Cannot allocate memory | the graphics bindings, when host or GPU memory runs out (§10.6) |
| `GPU` | 198 | Zinkite | A graphics API call failed; the binding gives the exact code | `vendor.gl`, `vendor.vulkan` (§10.6) |
| `OUT_OF_DATE` | 199 | Zinkite | Made for something that has since changed, so it must be made again | `vendor.vulkan` (§10.6); `config.read`, for data compiled for another template (`CONFIG.md` §7.2) |
| `ABANDONED` | 200 | Zinkite | Abandoned: a failure inside wasn't read | `@a` beside `@^`, `@\|` or `@*`, for a call a failure nothing read inside it stopped (DESIGN §7.3) |

- **Malformed input fails with `INVALID`**: bad JSON, an unterminated CSV quote, a bad glob pattern. `i64.parse("abc")` already does the same. The parser's `ParseError` says where.
- **Exceeding a nesting limit fails with `FULL`**, the same code as a push on a full capped array.

---

## 2. Core: `zink.lang` (v1)

Imported into every file.

### 2.1 Output and streams
Decided in DESIGN §4.13; listed here so the library is in one place.

```
void print(string text)          // to stdout
void println(string text)        // adds a newline
void errprint(string text)       // to stderr
void errprintln(string text)
```

- **They set no status** (DESIGN §4.13), so a bare `println` draws no warning. A failed write is reported on stderr at exit and makes the exit status 1. For code that must check each write, `stdout.write(...)` and `stdout.flush()` fail with `IO`, `NO_SPACE` or `BROKEN_PIPE`.
- **Writing to stdout after its reader has gone ends the program quietly**, so `BROKEN_PIPE` is only reported for stderr (DESIGN §7.6).
- **`stdin`, `stdout` and `stderr` are `File` handles** for descriptors 0, 1 and 2, with the methods of §4.1 (Decided), so `File input = stdin;` works.
- **Descriptors 0, 1 and 2 are never another file's.** A program started without one gets `/dev/null` there, opened so that using it fails as a closed descriptor would, and closing a standard stream does the same. So a file the program opens never takes stdin's handle or print's output, and a `File` that was never opened, whose handle is 0, isn't stdin: using it fails with `BAD_HANDLE`.
- **Buffering**:
  - stdout is line-buffered on a terminal and block-buffered otherwise. It is C's `stdout`, so C code a program calls writes into the same buffer, in order (DESIGN §12.6);
  - stderr is unbuffered;
  - `stdout.flush()` writes whatever is pending;
  - everything is flushed at exit (DESIGN §6.4).

### 2.2 Status

```
string status.message(u8 code)   // "No such file or directory"; "Error 230" for a program's own codes
string status.name(u8 code)      // "NOT_FOUND"; the C name ("ESRCH") for errno codes without a readable one; "" for 224–255
```

- **Named codes** are constants on `status`: `status.OK`, `status.FAILED`, `status.NOT_FOUND`, … (DESIGN §7.7, and §1.4 here). A name that isn't one is a compile error.
- **There is no `exit` and no `fail`** (DESIGN §7.6). A state the program believes impossible fails like anything else, `return #status.FAILED x;`, and a caller that doesn't read that stops the program at its line. Only returning from `main` ends a program (DESIGN §8.6).
- **A trail entry**, from `x @^err @*trail = f();` (DESIGN §7.3, §7.6), is a `Failure`:
  ```
  class Failure {
      string function;    // the function the line is in: `parsePort`, or `Class.method`
      string file;
      i64 line;
      u8 code;            // the status there
      bool unread;        // nothing read it there, which abandoned the call
  }
  ```

### 2.3 Environment: `env`

```
string env.get(string name)               // MISSING
bool env.has(string name)
void env.set(string name, string value)   // INVALID: name empty or containing '=', or a NUL in either
void env.unset(string name)
EnvIterator env.all()                     // for (EnvVar v : env.all()) { ... v.name ... v.value ... }
```

- **Views from `get` are rooted at `static`.** The runtime never frees environment text, even after `set` replaces a variable, so an earlier view stays valid and keeps the old value.
- **`set` and `unset` change what child processes inherit** (§5.1).

### 2.4 Numbers
On every number type `T`:

```
T T.parse(string s)                   // INVALID; RANGE for integer types
T T.parse(string s, i64 base)         // integer types; base 2–36, no prefix; INVALID, RANGE
(T, string) T.parsePrefix(string s)   // the number at the start of s, and the rest of s; INVALID, RANGE

T.MIN, T.MAX                          // integer types
f64.INFINITY, f64.NAN, f64.EPSILON    // and the same on f32
bool x.isNaN(), bool x.isFinite()     // float types

<S implements number> T T.from(S x)   // what (T) x does, but RANGE instead of stopping

<T implements ordered> T min(T a, T b)
<T implements ordered> T max(T a, T b)
<T implements ordered> T clamp(T x, T lo, T hi)    // INVALID when lo > hi
<T implements number> T abs(T x)                   // abs(i64.MIN) overflows, so it stops the program
<T implements int> T x.divOr(T d, T fallback)     // x / d, or fallback when d is 0
```

- **Floats never fail with `RANGE`.** A value beyond the type's range parses as ±infinity, and one too small as 0, as IEEE 754 rounding and the float casts do (DESIGN §9.1).
- **`parse` accepts** a sign, then digits, with no spaces and no `_`.
  - Unsigned types take no `-`.
  - `f64.parse` also takes a fraction, an exponent, and `inf` and `nan` in any case, but not C's hex floats, `infinity` or `nan(...)`. Text of any length is read, and `f32.parse` rounds once, to `f32`.
- **`parsePrefix` is for tokenizers**: `(i64 n, string rest) @bad = i64.parsePrefix("42px");` gives 42 and `"px"`.
- **Floats round-trip.** `f64.parse` rounds correctly, and `${x}` prints the shortest text that parses back to the same value, so `0.1` prints as `0.1`.
- **Formatting methods** are in DESIGN §4.13: `hex()`, `bin()`, `pad(w)`, `zeroPad(w)`, `fixed(d)`, `utf8()`. The library adds two:
  - `oct()`, in base 8;
  - `sci(d)`, scientific notation with `d` digits after the point (`1.50e3`). Like `pad(w)` and `fixed(d)`, it builds its text in place, since `d` is known only at run time (DESIGN §4.13).
- **`T.from(x)` converts with a check that reports.** `u16 port @bad = u16.from(n);` gives 0 with `RANGE` when `n` doesn't fit, where `(u16) n` would stop the program (DESIGN §9.1). From a float it truncates toward zero, as the cast does, and NaN fails with `RANGE`.
- **`min`, `max` and `clamp` take any `ordered` type**, strings included, with both arguments of the same type. On floats, NaN counts as the largest value (DESIGN §10.1).
- **Bit operations** are in §8.1.

### 2.5 Iterators
```
interface Iterator<T> { mut T next(); }      // DESIGN §9.4 (Decided)
```

Every library iterator implements it. The library's iterator classes (`LineIterator`, `SplitIterator`, …) are named in the signatures but are rarely written out, since they are usually looped over directly: `for (string l : text.lines())`.

To steer an iterator from inside the loop, or to read its state afterwards, declare it and call `next()` in a repeat loop (DESIGN §9.4): `while (WalkEntry e : w.next())`.

---

## 3. Text (v1, in `zink.lang`)

- **Text methods take their receiver as a `string`**, a view (DESIGN §4.11).
- **They are functions called with method syntax** (DESIGN §6.1).
- **On a buffer, call them directly**: `line.trim()` works on a `u8` array, which converts to a view of its bytes (DESIGN §4.10).

### 3.1 Searching
```
i64 s.find(string needle)                  // MISSING
i64 s.find(string needle, i64 start)       // MISSING; INVALID for a start outside 0..s.len
i64 s.rfind(string needle)                 // MISSING
i64 s.findAny(string bytes)                // the first byte that is one of bytes; MISSING
bool s.contains(string needle)
bool s.startsWith(string prefix)
bool s.endsWith(string suffix)
i64 s.count(string needle)                 // non-overlapping occurrences
```

- **Needles and separators are strings**: `s.find(",")`. A character literal is an integer (DESIGN §9.1), so `s.find(',')` is a type error, and the message suggests `","`.
- **Searching is linear time**: a `memchr`-style scan for one byte, and the two-way algorithm for longer needles.

### 3.2 Splitting and joining
```
string[..>] s.split(string sep)              // eager: an array of views
SplitIterator s.splitBy(string sep)          // lazy: for (string part : s.splitBy(",")) { ... }
LineIterator s.lines()                       // lines end in \n or \r\n
WordIterator s.words()                       // separated by runs of ASCII whitespace
(string, string) s.splitFirst(string sep)    // before and after the first sep
(string, string) s.splitLast(string sep)     // before and after the last sep
u8[.] parts.join(string sep)                 // on any array or slice of strings
```

- **Every part is a view into `s`.**
- **`split` and `splitBy` keep empty parts**: `"a,,b".split(",")` is `["a", "", "b"]`, and `"".split(",")` is `[""]`.
- **`lines()` yields no empty last line** after a final newline. **`words()` never yields an empty word.**
- **`splitFirst` and `splitLast` never fail.** With no separator they give `(s, "")`:
  - `"home".splitFirst(" ")` is `("home", "")`;
  - `"file.tar.gz".splitLast(".")` is `("file.tar", "gz")`, and `"README".splitLast(".")` is `("README", "")`.
  - `linebuf.zn`'s own `splitFirst` becomes `line.splitFirst(" ")`. Use `contains` first when the difference between `"home"` and `"home "` matters.

### 3.3 Trimming and comparing
```
string s.trim()                        // ASCII whitespace at both ends
string s.trimStart()
string s.trimEnd()
string s.trimPrefix(string prefix)     // s unchanged when it doesn't start with prefix
string s.trimSuffix(string suffix)
i32 s.compareTo(string other)          // byte order: below 0, 0 or above 0
i32 s.compareNatural(string other)     // runs of digits compare as numbers: "file2" < "file10"
bool s.equalsIgnoreCase(string other)  // ASCII letters only
```

- `==` compares contents (DESIGN §4.11).
- **`<`, `<=`, `>` and `>=` compare strings in the same byte order**, since `string` is `ordered` (DESIGN §10.1): `if (a.name < b.name)`.
- **`compareNatural`** compares runs of ASCII digits by their value and everything else byte by byte, as `ls -v` does: `"file2"` comes before `"file10"`, and `"v1.9"` before `"v1.10"`. Equal numbers written differently, such as `01` and `1`, fall back to byte order.

### 3.4 Transforming
```
u8[.] s.toUpper()                           // ASCII letters; every other byte unchanged
u8[.] s.toLower()
u8[.] s.replaceAll(string from, string to)  // INVALID when from == ""; left to right, no overlaps
u8[.] s.replaceFirst(string from, string to) // INVALID when from == ""; s itself when from isn't in it
u8[.] s.repeat(i64 n)                       // INVALID for a negative n
u8[.] s.pad(i64 w)                          // right-aligned in w code points, as pad(w) on numbers
u8[.] s.padEnd(i64 w)                       // left-aligned
```

- **Each returns new text, built in place** (§1.3, rule 2): `u8[.] key = word.toLower();`.
- **Case mapping beyond ASCII comes later**, with the Unicode tables (§3.5).

### 3.5 UTF-8 and bytes
```
CodePointIterator s.codePoints()   // decodes; an invalid sequence gives U+FFFD and the loop goes on
bool s.isValidUtf8()
i64 s.codePointCount()
```

On `u8`, ASCII only:
```
bool b.isDigit()    bool b.isHexDigit()    bool b.isAlpha()    bool b.isAlnum()
bool b.isSpace()    bool b.isUpper()       bool b.isLower()    bool b.isPrint()
u8 b.toUpper()      u8 b.toLower()         // other bytes unchanged
```

- `wordfreq.zn`'s `lower()` becomes `b.toLower()`.
- **Unicode properties come later**: `isAlphabetic`, `isWhitespace` and case mapping on `u32`, plus the display width of text in terminal columns. They need tables, and which Unicode version to ship is open (§11).

### 3.6 Building text
On every `u8` array that can grow at the end:

```
void b.append(string s)                          // FULL on a capped array without room
void b.appendUtf8(u32[:] text, i64 from, i64 to) // encodes text[from:to] as UTF-8
b +> 'x'                                         // one byte (DESIGN §4.8)
```

- **`append` of interpolated text writes the parts directly**, with no temporary (DESIGN §4.11).
- **`appendUtf8` takes a slice**, so a cursor array can't be passed to it until slices of cursor arrays are decided (DESIGN §17). Until then `linebuf.zn`'s `show` encodes one code point at a time.

---

## 4. Files and the filesystem: `zink.io` (v1)

### 4.1 `File`
A `File` is a handle (DESIGN §6.4).

| Call | Opens the file | Fails with |
|---|---|---|
| `File.open(string path)` | for reading | `NOT_FOUND`, `PERMISSION` |
| `File.create(string path)` | for writing, created or truncated; mode 0666 less the umask | `NOT_FOUND` (a missing directory), `PERMISSION`, `IS_DIRECTORY` |
| `File.append(string path)` | for writing at the end, created if missing | as `create` |
| `File.createNew(string path)` | for writing; it must not exist yet (`O_EXCL`), so it works as a lock file | `EXISTS`, and as `create` |
| `File.update(string path)` | for reading and writing, without truncating | `NOT_FOUND`, `PERMISSION` |

Reading:
```
u8[.] f.readAll()                     // the rest of the file
void f.readAll(u8[..>]& buf)          // the same, appended to buf
i64 f.read(u8[..>]& buf, i64 max)     // up to max bytes, appended; returns how many; END at the end of the file
void f.readLine(u8[..>]& buf)         // one line, appended, without its \n or \r\n; END when nothing was left
string f.nextLine(u8[..~]& buf)       // clears buf, reads one line into it, and returns a view of it; END as readLine
```

Writing:
```
void f.write(string bytes)            // IO, NO_SPACE, BROKEN_PIPE, BAD_HANDLE
void f.print(string text)
void f.println(string text)
void f.flush()
void f.sync()                         // flush, then fsync
void f.close()                        // flushes first; BAD_HANDLE when already closed
```

Position and type:
```
void f.seek(i64 pos)                  // from the start; ESPIPE on a pipe
i64 f.position()
i64 f.size()
bool f.isTerminal()
```

Whole files in one call:
```
u8[.] File.readAll(string path)                 // open, read to the end, close
void File.readAll(string path, u8[..>]& buf)    // the same, appended to buf
void File.writeAll(string path, string bytes)   // replaces the file atomically
void File.appendAll(string path, string bytes)
```

- **`readLine` keeps a last line that has no newline**, and fails with `END` only when nothing at all was left.
- **`nextLine` is for repeat loops**: `while (string line : stdin.nextLine(buf)) { ... }` reads every line into one reused buffer. Clearing it is allowed, because the previous pass's `line` is gone when the next call runs (REFERENCES §9).
- **Writes are buffered**, 64 KB at a time, and written when the buffer fills, by `flush`, `sync` and `close`, before a read, a seek or asking the size or position, and at exit, however the program ends. A failed write can show only at one of those.
- **Reads are buffered too**, so after a read on a `File.update` file, a write goes where reading got to: what was read ahead is dropped and the offset moves back. `stdout`'s writes go into C's `stdout` buffer, in order with `print`, and `stderr`'s straight out.
- **`writeAll` writes a temporary file next to the target, then renames it over the target.**
  - Another process sees the old contents or the new ones, never half a file.
  - The old file's permissions are kept. The temporary file starts with them, less the umask, so the new contents are never readable by anyone the old ones weren't.
  - A symbolic link is followed, so its target is the file that gets replaced.

### 4.2 Directories: `Dir`
```
Dir Dir.open(string path)             // NOT_FOUND, PERMISSION, NOT_DIRECTORY
DirEntry d.next(u8[..>]& names)       // END after the last entry; the name is appended to names
void d.close()                        // BAD_HANDLE when already closed

class DirEntry { string name; bool isDir; bool isLink; i64 size; }
```

- **Loop over the entries** with `while (DirEntry e : d.next(names)) { ... }` (DESIGN §9.4).
- **`.` and `..` are skipped.** `dirwalk.zn` still checks for them, which is now harmless.
- **`isDir` and `isLink` come free** from the directory read on most file systems. `size` costs one `fstatat` per entry.
- **Order is the file system's**, as `ls -U` shows it. Sort the names if order matters.

### 4.3 Walking a tree: `fs.walk`
```
Walker fs.walk(string root, u8[..~]& path)
WalkEntry w.next()        // END after the last entry
void w.skip()             // don't descend into the directory just returned

class WalkEntry { string path; string name; i64 depth; bool isDir; bool isLink; i64 size; u8 err; }
```

```
u8[..~] buf = [];
Walker w = fs.walk("src", buf);
while (WalkEntry e : w.next()) {
    if (e.isDir && e.name == ".git") { w.skip(); continue; }
    if (e.err) {
        errprintln("can't read ${e.path}: ${status.message(e.err)}");
        continue;
    }
    if (e.path.endsWith(".zn")) { println(e.path); }
}
```

- **The walk is depth-first**, and each directory comes before its contents. The root itself comes first, at depth 0.
- **At most 256 levels**: a directory deeper than that is returned with `err` set to `NAME_TOO_LONG`, and not gone into.
- **A directory is read whole when the walk goes into it, and closed at once**, as Python's `os.walk` and Go's `WalkDir` do, so a walk left part-way, by `break` or a `return`, holds no directory open.
- **`path` holds the walk's state, and `e.path` views the current path at its end.**
  - Before it, the buffer holds the root and the names still to visit at each open level, so it grows with the directories along the current path.
  - `e.path` is a view into the buffer and stays valid until the next step.
  - Keeping it longer is a compile error under rule R, and the message suggests copying it (`kept.append(e.path)`).
- **A directory that can't be read is still returned**, with `err` set, and the walk goes on without descending into it.
- **Symbolic links aren't followed** unless `w.followLinks` is set. When they are, a loop is detected by device and inode, and returned with `err` set to `status.LOOP`.
- **Fields**: `bool followLinks = false; i64 maxDepth = i64.MAX;`. Beyond them the walker keeps only numbers per level, in capped arrays, so `fs.walk` can return it.
- **`w.skip()` acts on the walker the loop calls**, since the repeat loop names it (DESIGN §9.4). `for (WalkEntry e : w)` is an error that suggests this form.

### 4.4 File system operations: `fs`
```
bool fs.exists(string path)
Stat fs.stat(string path)                // NOT_FOUND, PERMISSION; follows symbolic links
Stat fs.lstat(string path)               // doesn't follow them
void fs.remove(string path)              // a file, a link or an empty directory; NOT_FOUND, NOT_EMPTY, PERMISSION
void fs.removeAll(string path)           // recursively, never following links, even one put in a directory's place meanwhile; a missing path is success
void fs.rename(string from, string to)   // atomic; CROSS_DEVICE across file systems
void fs.move(string from, string to)     // rename, or copy and remove across file systems
void fs.copy(string from, string to)     // contents and mode; copy_file_range where it can; INVALID onto the same file
void fs.mkdir(string path)               // EXISTS, NOT_FOUND (a missing parent)
void fs.mkdirAll(string path)            // creates missing parents; an existing directory is success
void fs.symlink(string target, string link)
u8[.] fs.readLink(string path)
void fs.readLink(string path, u8[..>]& buf)      // appended to buf
void fs.chmod(string path, u32 mode)
File fs.tempFile(u8[..>]& path)          // a new file in $TMPDIR, or /tmp; its path is appended to path
void fs.tempDir(u8[..>]& path)           // a new directory there, mode 0700

class Stat { i64 size; Timestamp modified; u32 mode; u32 uid; u32 gid; bool isDir; bool isFile; bool isLink; }
```

- **Temporary names are random** (from `getrandom`) and created with `O_EXCL`.
- **`removeAll` opens each directory from its parent's descriptor, without following a link**, and removes each entry relative to the directory it was read from, so a directory swapped for a link to elsewhere while it runs is never followed (the race behind Rust's CVE-2022-21658).
- **Removing temporary files is the caller's job**: `defer @_ = fs.remove(tmp);`.

### 4.5 Paths: `path`
```
u8[.] path.join(string a, string b)        // "a/b"; an absolute b replaces a
string path.base(string p)                 // "dir/file.txt" → "file.txt"; "a/" → "a"; "/" → "/"
string path.dir(string p)                  // "dir/file.txt" → "dir"; "file.txt" → "."
string path.ext(string p)                  // "file.tar.gz" → ".gz"; ".bashrc" → ""
string path.stem(string p)                 // "file.tar.gz" → "file.tar"
bool path.isAbsolute(string p)
u8[.] path.normalize(string p)             // removes ".", "..", repeated and trailing slashes
u8[.] path.absolute(string p)              // joined to the working directory, then normalized
u8[.] path.relative(string from, string to)
u8[.] path.resolve(string p)               // follows symbolic links (realpath); NOT_FOUND
u8[.] path.cwd()
void path.cwd(u8[..>]& buf)                // appended to buf
void path.chdir(string p)                  // NOT_FOUND, NOT_DIRECTORY, PERMISSION
```

- **Paths are bytes**, as on Linux, and don't need to be valid UTF-8.
- **Everything except `resolve`, `cwd` and `chdir` is lexical** and never touches the file system. So `normalize("a/../..")` is `".."` and `normalize("/..")` is `"/"`.
- **`base`, `dir`, `ext` and `stem` return views** into `p` (or a literal, for `"."`).

---

## 5. Processes, the terminal and time

### 5.1 Running programs: `process` (v1, `zink.os`)
```
Exit process.run(string program, string[:] args, u8[..>]& out)   // NOT_FOUND, PERMISSION

class Exit { u8 code; u8 signal; }
bool e.ok()                       // code 0 and no signal
```

```
u8[..>] out = [];
Exit e @err = process.run("git", ["rev-parse", "HEAD"], out);
if (err) {
    errprintln("can't run git: ${status.message(err)}");
    return err;
}
if (!e.ok()) { return e.code; }
string commit = out.trim();
```

- **A program without a `/` is searched for in `PATH`.** Arguments reach it as they are, with no shell in between, so nothing needs quoting.
- **The child's stdout is appended to `out`.** Its stdin and stderr are this program's.
- **A program that runs and fails isn't a failed call.** The status is 0, and `e.code` (or `e.signal`, when it was killed) says how it ended. The status is nonzero only when the program couldn't be started.

`Command` gives more control:
```
Command c = new Command("tar");
c.arg("-czf");
c.arg(archive);
c.args(files);
c.cwd = "build";
c.setEnv("LC_ALL", "C");
c.unsetEnv("TERM");
c.input = manifest;              // fed to its stdin when it isn't ""; otherwise stdin is inherited
c.timeout = Duration.seconds(30);    // after that it is killed, and the call fails with TIMEOUT
```

- **Storage**: the arguments and the environment changes share `Command`'s one growable field, as text, so an argument needn't outlive the command. `cwd` and `input` are views, so what they view must outlive it (rule S).
- **Arguments reach the program exactly as given**, whatever bytes they start with. One that can't, because it holds a NUL byte, or an environment change whose name is empty or holds `=` or a NUL, makes `run`, `output` and `spawn` fail with `INVALID`, as a NUL in the program or `cwd` does.
- **`spawn` runs it with this program's stdin, stdout and stderr**; `input` and `timeout` are for `run` and `output`.

```
Exit c.run()                                    // stdout and stderr inherited
Exit c.output(u8[..>]& out)                     // stdout appended to out
Exit c.outputBoth(u8[..>]& out, u8[..>]& errs)  // stdout and stderr captured separately
Child c.spawn()                                 // runs alongside this program
Exit ch.wait()                                  // BAD_HANDLE once a copy has waited for it
void ch.kill()                                  // SIGTERM; ch.killNow() sends SIGKILL
```

- **A `Child` is a handle** (DESIGN §6.4). Once one copy has waited for it, `wait`, `kill` and `killNow` on any copy fail with `BAD_HANDLE`, as they do for the `Child` a failed `spawn` gives, so none can signal or reap whatever process later gets its number.

Other functions:
```
void process.exec(string program, string[:] args)   // replaces this process; returns only on failure
i32 process.pid()
string process.name()                               // argv[0]; main's args don't include it
u8[.] process.which(string program)                 // the full path PATH finds; NOT_FOUND
```

- **Later**: pipelines (`a | b`), pipes to and from a spawned child, and signal handlers, such as cleanup on Ctrl-C.

### 5.2 The terminal: `term` (v1, `zink.os`)
```
bool f.isTerminal()                // on every File, stdout included (§4.1)
(i64, i64) term.size()             // (columns, rows) of stdout's terminal; NOT_TERMINAL
```

- `(i64 cols, _) @notTty = term.size();` gets the width alone.
- **Colors** are in `ansi` (§6.2).
- **Later**: raw mode, reading keys, and reading a password without echo.

### 5.3 Time: `zink.time` (v1)
```
Timestamp time.now()                 // wall clock: nanoseconds since 1970-01-01 UTC
Instant time.monotonic()             // for measuring; never goes backwards
void time.sleep(Duration d)
```

`Duration`:
```
class Duration { i64 nanos; }
Duration Duration.ns(i64 n)          // also .us, .ms, .seconds, .minutes, .hours
i64 d.toMs()
f64 d.toSeconds()
Duration d.plus(Duration other)
Duration d.minus(Duration other)
u8[..~24] d.human()                  // "350ms", "1.25s", "2h03m"
```

`Instant`, for measuring:
```
Duration i.elapsed()                 // since i
Duration a.since(Instant b)
```

`Timestamp`, a point in wall-clock time:
```
Timestamp Timestamp.fromUnix(i64 seconds)
i64 t.unixSeconds()
DateTime t.utc()
u8[..~32] t.iso()                    // "2026-11-18T09:30:00Z", with fractional seconds when nonzero
```

`DateTime`, calendar fields:
```
class DateTime { i32 year; u8 month; u8 day; u8 hour; u8 minute; u8 second; u32 nanos; i16 offsetMinutes; u8 parts; }
DateTime DateTime.parse(string s)    // RFC 3339, plus its date-only and time-only forms; INVALID
u8[..~40] dt.iso()                   // INVALID for fields RFC 3339 can't write, as one built by hand may have
Timestamp dt.toTimestamp()           // INVALID without a date or an offset; RANGE outside 1677 to 2262
u8 dt.weekday()                      // 1 = Monday … 7 = Sunday, as in ISO 8601
```

- **`parts` says which pieces the text had**: a date, a time, an offset (`DateTime.DATE`, `TIME` and `OFFSET`, constants). TOML's local dates and times (§9.5) need it.
- **`Duration` and `Timestamp` hold their nanoseconds in a public `i64 nanos`**, so a `Timestamp` covers 1677 to 2262.
- **Later**:
  - time zones beyond UTC and fixed offsets (reading `/etc/localtime` and the tz database);
  - formatting with patterns.

---

## 6. Command-line tools: `zink.cli` (v1)

### 6.1 Arguments: `Args`
```
Args cli = new Args("csvsort", "Sort CSV rows by one column.");
cli.flag('n', "numeric", "compare the column as numbers");
cli.flag('r', "reverse", "sort in descending order");
cli.option('k', "column", "N", "sort by column N, counting from 1");
cli.positional("file", "input file; stdin when left out");
u8 code @stop = cli.parseOrStop(args);
if (stop) { return #code; }

bool numeric = cli.has("numeric");
i64 column @bad = cli.getI64("column", 1);
if (bad || column < 1) { return #(cli.usageError("--column takes a number from 1")); }
string file = cli.get("file", "");
```

The generated `--help`:
```
usage: csvsort [-n] [-r] [-k N] [file]

Sort CSV rows by one column.

  -n, --numeric     compare the column as numbers
  -r, --reverse     sort in descending order
  -k, --column N    sort by column N, counting from 1
  -h, --help        show this help and exit
  file              input file; stdin when left out
```

Declaring, each failing with `FULL` past 64 options:
```
void cli.flag(u8 letter, string name, string help)                // letter 0 for none
void cli.option(u8 letter, string name, string meta, string help)
void cli.positional(string name, string help)                     // optional, in order
void cli.rest(string name, string help)                           // any number more: [files...]
cli.version = "1.2.0";                                            // adds --version
```

Parsing:
```
void cli.parse(string[:] args)         // INVALID; cli.error() says what was wrong
u8 cli.parseOrStop(string[:] args)     // for main: see below
u8 cli.usageError(string message)      // prints "csvsort: message" and the usage line; gives 2
```

Reading:
```
bool cli.has(string name)
i64 cli.count(string name)                     // -vvv gives 3
string cli.get(string name, string fallback)
i64 cli.getI64(string name, i64 fallback)      // INVALID, RANGE
f64 cli.getF64(string name, f64 fallback)      // INVALID
ArgIterator cli.getAll(string name)            // every occurrence: -I a -I b
ArgIterator cli.restValues()
```

- **`--help` is always there, and `-h` unless a flag or option takes the letter**, as `du -h` does; the help then lists `--help` alone.
- **Accepted forms**:
  - flags alone or combined (`-n`, `-nr`);
  - values after a space, attached, or after `=` (`-k 3`, `-k3`, `--column 3`, `--column=3`);
  - `--`, which ends the options.
- **`parseOrStop` is for `main`**, which is the only place a program can end (DESIGN §7.6). After `--help` or `--version` it prints what was asked for and fails with `END`; after a usage error it prints the error and the usage line and fails with `INVALID`. Either way, its value is the exit status for `main` to return, as `return #code;`: 0, or 2. It is a value rather than the status because 2 is the usual exit status for a usage error, where as a status 2 would be `NOT_FOUND`.
- **Usage errors**: an unknown option, a missing value, or an extra argument. Exit status 2 for them follows getopt-based tools and Python's argparse. `return #(cli.usageError("..."));` gives the same for a value the program itself rejects.
- **The fallback is used only when the option is absent.** A value that doesn't parse gives the zero value with `INVALID`.
- **Values are views into `args`**, so nothing is copied, and `cli` can't outlive `args`.
- **Storage**: declared options sit in a capped table inside `Args`, so a 65th option fails with `FULL`. The values found go in its one growable field.
- **Options are looked up by their long name.** Asking for one that was never declared fails with `INVALID`, which stops the program at that line the first time it runs, so a typo shows at once.
- **Subcommands** (`tool add …`) are later. Until then, switch on the first positional and give the rest (`restValues()`) to a second `Args`.

### 6.2 Colors: `ansi`
```
Colors ansi.colors(File f)     // escape codes when f is a terminal, NO_COLOR isn't set to something (no-color.org) and TERM isn't "dumb"
Colors ansi.always()           // for --color=always
Colors ansi.never()            // for --color=never

class Colors { string bold; string dim; string underline; string red; string green; string yellow;
               string blue; string magenta; string cyan; string gray; string reset; }
```

```
Colors c = ansi.colors(stderr);
errprintln("${c.red}${c.bold}error:${c.reset} can't open ${path}");
```

- **When colors are off, every field is `""`**, so the same code prints plain text into a pipe.
- **The strings are static**, so a `Colors` is a handful of views.

---

## 7. Collections and algorithms

### 7.1 Methods on arrays (v1)
These work on every array kind, specialized per layout (DESIGN §10). "Needs" says what the array's type must allow. The compiler rejects the method otherwise, as it does for `push` (DESIGN §4.7).

**Bounds** (DESIGN §10.1): methods that order elements in their natural order (the sorts without a comparator, `binarySearch`, `lowerBound`, `upperBound`, `min()` and `max()`) need `T implements ordered`, the key of a `By` method must be `ordered`, and `sum()` needs `number`. `radixSort` takes only numbers and strings, as keys or as elements. The rest work on any fixed-size element type, and `indexOf`, `contains` and `dedup` compare with `==`. On floats, the ordering methods put NaN last.

Methods that change the array need fixed-size elements, and an array or a writable view (`T[:]&`, DESIGN §4.10) rather than a read-only slice: `rows[1:].sort()` sorts all but the first row.

**Sorting.** Every sort works in place, on an array or a writable view, with fixed-size elements. Most come in three forms (DESIGN §6.5):
- **`()`** uses `T`'s natural order, and needs `T implements ordered`;
- **`(less)`** takes a comparator, a `func(T, T => bool)` that says whether its first argument goes before its second. A comparator, key or predicate that fails fails the call with its status, and the call stops there (DESIGN §9.3);
- **`By(key)`** takes a key function, a `func(T => K)` with `K implements ordered`, and compares the keys in their natural order.

| Methods | Algorithm | Time (worst case) | Scratch space | Stable |
|---|---|---|---|---|
| `sort()`, `sort(less)`, `sortBy(key)` | pattern-defeating quicksort, falling back to heapsort | O(n log n) | none | no |
| `sortDescending()`, `sortByDescending(key)` | the same, largest first | O(n log n) | none | no |
| `stableSort()`, `stableSort(less)`, `stableSortBy(key)` | merge sort that reuses the runs already in the input | O(n log n) | n/2 elements | yes |
| `radixSort()`, `radixSortBy(key)` | radix sort: least significant byte first (LSD) for number keys, most significant first (MSD) for strings | numbers: O(n × key size in bytes); strings: O(the bytes needed to tell the keys apart) | n elements; for strings, also a work list of buckets | yes |
| `partialSort(k)`, `partialSort(k, less)`, `partialSortBy(k, key)` | selection, then a sort of the first `k` | O(n + k log k) | none | no |
| `T& selectNth(k)`, `selectNth(k, less)`, `selectNthBy(k, key)` | introselect: quickselect, falling back to median of medians | O(n) | none | no |
| `i64[..>] sortedIndexes()`, `sortedIndexes(less)`, `sortedIndexesBy(key)` | stable merge sort of indexes; the array itself is unchanged | O(n log n) | the result, plus n/2 indexes | yes |
| `bool isSorted()`, `isSorted(less)`, `isSortedBy(key)` | one pass | O(n) | none | |

Scratch space is taken on a scratch data stack and released when the call returns.

- **Which to use**:
  - **`sort`**, unless there is a reason for another. Input that is already sorted, or sorted in reverse, takes one pass.
  - **`stableSort`** when equal elements must keep their order. Sorting by a second key and then, stably, by the first gives an order by both:
    ```
    people.sortBy((Person p) => p.name);
    people.stableSortBy((Person p) => p.age);      // by age, and by name within each age
    ```
    It is also the fastest on input made of a few sorted runs, such as two sorted arrays appended to each other.
  - **`radixSort`** for large arrays of numbers or strings, or of records with such a key. It compares no elements, so it overtakes `sort` once there are a few thousand. For strings it gains most when they share long prefixes, such as paths or URLs.
  - **`partialSort(k)`** for the top `k`. Afterwards the first `k` elements are the `k` smallest, in order, and the rest are in no particular order. A `k` beyond the length sorts everything.
    ```
    counts.partialSort(10, (Count a, Count b) => a.n > b.n);    // the ten most common, first
    ```
  - **`selectNth(k)`** for a median or a percentile without a full sort. It puts at `k` the element a sort would put there, with nothing larger before it and nothing smaller after it, and returns a reference to it. A `k` outside the array is a bug.
    ```
    f64 median = times.selectNth(times.len / 2);
    f64 p99 = times.selectNth(times.len * 99 / 100);
    ```
  - **`sortedIndexes`** when the elements shouldn't move: a read-only slice; records so large that moving them costs more than sorting indexes; or several orders of one array at once. It is the one sort that works on read-only slices.
    ```
    i64[..>] byKey = rows.sortedIndexesBy((Row r) => r.key);
    for (i64 i : byKey) { println(rows[i].line); }
    ```
- **Radix keys are numbers or strings, and the key's type picks the mode**, through overloading (DESIGN §6.5):
  ```
  lines.radixSort();                              // string[..>]: MSD
  ids.radixSort();                                // u64[..>]: LSD
  rows.radixSortBy((Row r) => r.key);             // a string key: MSD
  rows.radixSortBy((Row r) => r.timestamp);       // an i64 key: LSD
  ```
  - **Numbers** (`K implements number`) go least significant byte first: one pass over every element per byte of the key. A pass is skipped when every key has the same byte there, so small values in a wide type cost little. Floats sort by value with NaN last, as in the other sorts (DESIGN §10.1).
  - **Strings** go most significant byte first. The first byte splits them into buckets, and only a bucket with more than one string is split again, by the next byte, so each string is read only as far as it takes to tell it apart. A string that ends sorts before the longer strings it is a prefix of, which gives `sort()`'s byte order. Small buckets are finished by insertion sort, and the buckets still to split are kept in a work list rather than by recursion.
  - **Both are stable.** Keys of other types use `sort`.
  - **One name covers both**, since they give the same result and differ only in speed. An in-place MSD sort, which needs no scratch space but isn't stable, is left out: `sort` is already the in-place choice.
- **Text**: `sort()` orders strings byte by byte. For file names and version numbers, `compareNatural` (§3.3) puts `file2` before `file10`:
  ```
  files.sort((string a, string b) => a.compareNatural(b) < 0);
  ```
- **A comparator should be a strict order**: `<`, not `<=`. One that isn't, even one that answers at random, gives some order, but never reads outside the array and always finishes.
- **`By` forms call `key` about n log n times**, so a key should be cheap: a field, or arithmetic on fields.

**In place.**

| Method | Notes |
|---|---|
| `void reverse()` | |
| `void shuffle(Rng& r)` | Fisher–Yates (§8.2) |
| `void swap(i64 i, i64 j)` | |
| `void fill(T x)` | |

- **A reference keeps pointing at its slot.** After a sort, a `T&` to `a[0]` sees whatever is now first. Nothing moves or is freed, so this is a question of logic, not of safety, and it isn't a removal under rule R.
- **On a cursor array, the sorts, `reverse` and `shuffle` permute the index, not the data.** Elements stay where they are, and a reference follows its element, unlike on a plain array (DESIGN §4.3).

**Searching.**

| Method | Fails with | Notes |
|---|---|---|
| `i64 indexOf(T x)` | `MISSING` | compares with `==` |
| `bool contains(T x)` | | |
| `i64 findIndex(func(T => bool) pred)` | `MISSING` | |
| `bool any(pred)`, `bool all(pred)`, `i64 count(pred)` | | |
| `i64 binarySearch(T x)` | `MISSING` | the array must be sorted ascending; the index of an equal element |
| `i64 lowerBound(T x)`, `i64 upperBound(T x)` | | the first index `>= x`, or `> x`; never fail |

`binarySearch`, `lowerBound` and `upperBound` each have a `By` form that takes a key function, such as `lowerBoundBy(k, key)`, with the key function last, as in `partialSortBy(k, key)`.

**New values.** Results are built in place (DESIGN §3.3).

| Method | Fails with | Notes |
|---|---|---|
| `T[..>] filter(func(T => bool) keep)` | | `var adults = dogs.filter((Dog d) => d.age >= 18);` |
| `U[..>] map(func(T => U) f)` | | |
| `A fold(A init, func(A, T => A) f)` | | |
| `T sum()` | | numbers; overflow stops the program |
| `T min()`, `T max()` | `EMPTY` | |
| `i64 minIndexBy(key)`, `i64 maxIndexBy(key)` | `EMPTY` | an index, so the caller can take a reference |

**Editing.**

| Method | Needs | Notes |
|---|---|---|
| `void pushAll(T[:] xs)` | insert at the end | `FULL` on a capped array without room |
| `void retain(func(T => bool) keep)` | remove at the end | keeps order; a removal under rule R |
| `void dedup()` | remove at the end | removes adjacent equal elements, so sort first to remove every duplicate |
| `void truncate(i64 n)` | remove at the end | keeps the first `n` |

**Iterators.**

| Method | Notes |
|---|---|
| `ChunkIterator chunks(i64 n)` | slices of `n` elements, the last one shorter |
| `WindowIterator windows(i64 n)` | every run of `n` consecutive elements |

Both yield slices, so on cursor arrays they wait for cursor-array slices (DESIGN §17). A size below 1 fails with `INVALID`, and the iterator gives nothing.

### 7.2 Heaps (v1)
On arrays that can grow and shrink at the end (`T[..~]`):

```
void a.heapPush(T x, func(T, T => bool) less)   // FULL on a capped array without room
T a.heapPop(func(T, T => bool) less)            // EMPTY
void a.heapify(func(T, T => bool) less)
```

```
class Step { i64 dist; i64 node; }

Step[..~] queue = [];
queue.heapPush(new Step(0, start), (Step a, Step b) => a.dist < b.dist);
while (Step s : queue.heapPop((Step a, Step b) => a.dist < b.dist)) {    // until the queue is empty
    ...
}
```

- **Pops come out smallest first** by `less`, and the smallest is always `a[0]`.
- **Pass the same `less` every time.** A different one gives a wrong order, never unsafe memory.

### 7.3 `hashmap` (Decided)
Specified in DESIGN §4.14. The library adds one method:

```
V m.getOr(K key, V fallback)
```

### 7.4 `hashset` (v1)
```
hashset<string> seen = [];
if (seen.add(word)) { unique++; }      // true when it wasn't there yet
```

```
bool s.add(T x)
bool s.has(T x)
void s.remove(T x)      // MISSING
i64 s.len
void s.clear()
```

- **Built in, like `hashmap`**: the same layout without the values, the same key rules (`T` must be `hashable`, DESIGN §10.1), and the same reference rules (DESIGN §4.14, REFERENCES §9). `hashset` becomes a built-in type name.
- **For-each visits elements in insertion order.**

### 7.5 `pool` (v1)
DESIGN §3.5, made concrete:

```
pool<Conn> conns = [];
Handle<Conn> h = conns.add(new Conn(fd)); // reuses a freed slot, or grows
Conn& c @gone = conns.get(h);            // MISSING after h was freed
@_ = conns.free(h);                      // MISSING when already freed
for (Conn& c : conns) { ... }            // live slots only
```

- **A `Handle<T>` is a slot index and a generation**, 8 bytes in all. Its type argument is the pool's element type, so passing a handle to a pool of another type is a compile error. A handle from a different pool of the same type still type-checks: its generation check usually catches it, and otherwise it reads the wrong slot, a logic bug but never memory corruption.
  - Freeing a slot bumps its generation, so a stale handle fails with `MISSING` instead of reading the slot's next value.
  - On failure, `get` still returns a reference to the slot, which is safe because a pool slot always holds a `T` (REFERENCES §5.4).
- **`T&` references into a pool are exempt from rule R** (REFERENCES §5.4), and may be stored in fields (REFERENCES §7.4). A stale one reads the replacement: a logic bug, never memory corruption.
- **Layout**: one grow-only array of slots, each with an 8-byte header that holds its generation and, while the slot is free, the next free slot. An element with 8-byte alignment, as most are, would pad a 4-byte header to 8 anyway. A slot's generation is odd while it holds a value and even once freed.
- **A handle to a slot the pool never had fails with `INVALID`**: it comes from another pool, or is the zero value a failed call gave. `get` then gives a reference to a zero value of its own.
- **A for-each visits the live slots in slot order.** Slots added during the loop aren't visited; one freed before the loop reaches it is skipped.
- **Built in** like `hashmap`, so it is created with `[]` and is a built-in type name.

### 7.6 `Ragged<T>`: an array of arrays (v1)
An array of arrays of `T`, each its own length: owned strings, big integers, the lines of a file kept after it's closed. An array of growable arrays isn't possible, since a growable array needs a data stack of its own, and a `T[.]` element makes the array variable-size, which only grows at its end, loops and clears (REFERENCES §6, V3). `Ragged<T>`, a root in `zink.lang`, keeps every element's contents end to end in one buffer, and a fixed-size slot per element saying where its contents are:

```
class RaggedSlot {
    i64 start;      // where its contents begin in `items`
    i64 len;
    u8 tag;         // the program's, such as a sign
}

public root Ragged<T> {
    private T[..>] items;           // every element's contents, end to end
    private RaggedSlot[..>] slots;  // the first `count` are the elements
    private i64 count;
    private i64 garbage;            // elements of `items` no slot uses
}
```

```
Ragged<u8> names = new Ragged<u8>();
names.push("carol");                    // a copy
string first = names.get(0);            // a view: nothing is copied
names.set(0, "al");
names.sortBy((string s) => s);          // moves only the slots
for (string n : names) {
    println(n);
}
```

| Method | Notes |
|---|---|
| `i64 len()` | the number of elements |
| `void push(T[:] x)` | appends a copy of `x`, with tag 0 |
| `T[:] get(i64 i)` | element `i`, as a read-only view of its contents |
| `i64 lenOf(i64 i)` | element `i`'s length |
| `void set(i64 i, T[:] x)` | replaces element `i`'s contents with a copy of `x`, which may be a view of any element, this one included; its tag stays |
| `void remove(i64 i)` | removes element `i`, moving the later ones down one place |
| `void clear()` | removes every element |
| `u8 tag(i64 i)`, `void setTag(i64 i, u8 t)` | a byte the program keeps with each element |
| `void sort(less)`, `void sortBy(key)` | `less` is a `func(T[:], T[:] => bool)`, `key` a `func(T[:] => K)` with `K implements ordered` |
| `RaggedIterator<T> iterator()` | the views in order, for a for-each: `for (string n : names)` |

- **An index out of range stops the program**, as an array's does.
- **`set` writes in place** when the new contents fit the old space, and otherwise appends them and points the slot there, leaving the old space unused. `remove` leaves its element's contents unused too.
- **When the unused space passes half of `items`, it's compacted**: the live contents are copied together, in slot order. So `items` stays within twice what's live, and `push` and `set` are amortized O(1); `remove` also moves the later slots. `slots` keeps room for the most elements there have been at once, which `push` reuses.
- **Views**: both arrays only grow, and `clear` is their only removal, so a view from `get` or a for-each can be kept anywhere, a field included, and stays valid across `push`. A `set`, `remove` or `clear` may clear `items`, so using a view after one is a compile error, as after any removal (REFERENCES §5.2). The reference checker finds it in their bodies, with no rules of its own for `Ragged`:
  ```
  string a = names.get(0);
  names.remove(1);
  println(a);         // error: `remove(...)` removes from `names.items` while `a` may still refer into it
  ```
  So a for-each over one may `push` in its body, which it doesn't see, and may not `set`, `remove` or `clear`.
- **Sorting moves only the slots**: a million elements of any size are sorted by moving a million 24-byte slots.
- **It's a root** (DESIGN §6.6): a named local or static, passed by reference, as `void load(Ragged<u8>& names)`.
- `Ragged<u8>` is an array of owned strings. `BigIntArray` (§10.4) is built the same way, with its own buffer and slots, since a root can't hold another root.

### 7.7 Later containers
- **`sortedmap<K, V>`**: ordered by key, so `K` must be `ordered` (DESIGN §10.1).
  - Methods: `get`, `put`, `remove`, `first()`, `last()`, `floor(k)`, `ceiling(k)`, `range(lo, hi)` as an iterator, and for-each in key order.
  - Layout: entries are appended to an array that only grows, as in `hashmap`, and a B-tree of their indexes lives in a pool. So entries never move, and references survive inserts.
- **`bitset`**: grows to fit the largest index.
  - Methods: `set(i)`, `unset(i)`, `has(i)`, `count()`, `and(other)`, `or(other)`, and for-each over the set bits.

---

## 8. Math, random numbers, hashing and encoding (v1)

### 8.1 `math`
```
// F is f32 or f64: each of these is <F implements float>
F math.sqrt(F x)        cbrt, exp, log, log2, log10
F math.pow(F x, F y)
F math.hypot(F x, F y)
F math.sin(F x)         cos, tan, asin, acos, atan, sinh, cosh, tanh
F math.atan2(F y, F x)
F math.floor(F x)       ceil, trunc, round (half away from zero)
math.PI, math.TAU, math.E

<T implements int> T math.gcd(T a, T b)                 // RANGE: gcd(i64.MIN, 0), as the result doesn't fit
<T implements int> T math.lcm(T a, T b)                 // RANGE when the result doesn't fit
<T implements int> T math.ipow(T base, i64 exp)         // RANGE when the result doesn't fit; INVALID for exp < 0
<T implements int> T math.isqrt(T x)                    // the largest r with r * r <= x; INVALID for x < 0
<T implements int> T[..~B] math.primeFactors(T n)       // ascending, repeated: 360 gives [2, 2, 2, 3, 3, 5]; INVALID for n < 1
<T implements int> T math.fibonacci(T n)                // F(n): RANGE past T; INVALID for n < 0
<T implements int> T math.factorial(T n)                // n!: RANGE past T; INVALID for n < 0
<T implements int> T math.choose(T n, T k)              // C(n, k), 0 for k > n: RANGE past T; INVALID for a negative n or k
<T implements int> bool math.isPrime(T n)               // false below 2
<T implements int> T math.nextPrime(T n)                // the smallest prime above n: RANGE when none fits T
<T implements int> T math.modPow(T b, T e, T m)         // b^e mod m, in 0..m - 1: INVALID for m < 1 or e < 0
<T implements int> T math.floorDiv(T a, T b)            // a / b rounded down: DOMAIN for b == 0, RANGE for T.MIN / -1
<T implements int> T math.ceilDiv(T a, T b)             // a / b rounded up: the same
<T implements int> T math.floorMod(T a, T b)            // a - b * floorDiv(a, b), with b's sign: DOMAIN for b == 0
i64 math.roundToI64(f64 x)          // RANGE for NaN, infinities and values outside i64
```

- **The float functions are generic over `f32` and `f64`**, not overloaded: `<F implements float> F math.sqrt(F x)`.
- **They follow IEEE 754 and never stop the program**: `math.sqrt(-1.0)` is NaN.
- **`primeFactors` finds the factors of any integer type.** Small primes go by trial division, the rest by Brent's form of Pollard's rho, and each factor is tested with Baillie-PSW, which is exact below 2^64 and has no known counterexample above. A perfect power is taken apart directly. For a 64-bit type it takes a few milliseconds at most. For `i128` and `u128` the time grows with the square root of the second-largest prime factor: a 54-bit prime times a 65-bit one took 12 seconds, and two primes near 2^64 would take minutes. The result has a slot for each of T's bits, `B` above: an `i64[..~64]` for an `i64`, a `u8[..~8]` for a `u8`, more than any of its values has factors (2^63 has 63). In a generic body it's sized for the widest type the bound allows: `[..~128]` under `int`, `[..~32]` under `bits32 & int` (DESIGN §10.1). `hex()` sizes its text by its receiver the same way. `1` gives none.
- **`isPrime` and `nextPrime` use `primeFactors`'s test**: exact below 2^64, Baillie-PSW above. `choose` never computes anything past its result on the way, so `choose((u128) 130, 65)` works. `modPow` multiplies modulo `m` in 128 bits for every type.
- **`floorDiv`, `ceilDiv` and `floorMod` round down or up where `/` and `%` round toward zero**: `-7 / 2` is -3 and `-7 % 3` is -1, but `floorDiv(-7, 2)` is -4 and `floorMod(-7, 3)` is 2, as Python's `//` and `%` give. Grid coordinates and indexes that wrap around need these.
- **The integer functions are exact** for every integer type, `i128` and `u128` included. `gcd` and `lcm` are never negative, `gcd(0, 0)` and `lcm(0, x)` are 0, and `ipow(x, 0)` is 1. A result the type can't hold fails with `RANGE`, as `+#` does, rather than wrap. There is no power operator: `**` would need `#` and `|` forms, and a wrapping power is rarely what anyone wants (DESIGN §9.2).

Bit operations, as methods on every integer type:
```
i64 x.popCount()    i64 x.leadingZeros()    i64 x.trailingZeros()
T x.rotateLeft(i64 n)    T x.rotateRight(i64 n)    T x.reverseBytes()
bool x.isPowerOf2()
```

### 8.2 `random`
```
Rng random.seeded(u64 seed)          // the same sequence on every run
Rng random.fromOs()                  // seeded from getrandom
u64 r.nextU64()
f64 r.nextF64()                      // in [0, 1)
<T implements int> T r.range(T lo, T hi)    // in [lo, hi), unbiased; INVALID when lo >= hi
bool r.chance(f64 p)

void random.secureBytes(u8[..>]& out, i64 n)   // from the kernel: keys, tokens, salts; INVALID for a negative n
u64 random.secureU64()
```

- **`Rng` is xoshiro256\*\***: 32 bytes, fast, with good statistics. It is **not for secrets**; `random.secure*` is.
- **`getrandom` never fails** on a running Linux system; it can only block briefly at early boot.

### 8.3 `hash`
```
u64 hash.fnv1a(string bytes)
u64 hash.xxh3(string bytes, u64 seed)    // not written yet: it waits for a reference implementation to test against
u32 hash.crc32(string bytes)              // the IEEE polynomial, as gzip and zip use

// SHA-2 (FIPS 180-4)
u8[.28] hash.sha2_224(string bytes)
u8[.32] hash.sha2_256(string bytes)
u8[.48] hash.sha2_384(string bytes)
u8[.64] hash.sha2_512(string bytes)
u8[.28] hash.sha2_512_224(string bytes)
u8[.32] hash.sha2_512_256(string bytes)

// SHA-3 (FIPS 202), and SHAKE, its extendable-output functions: as many bytes as asked for
u8[.28] hash.sha3_224(string bytes)
u8[.32] hash.sha3_256(string bytes)
u8[.48] hash.sha3_384(string bytes)
u8[.64] hash.sha3_512(string bytes)
u8[.] hash.shake_128(string bytes, i64 n)
u8[.] hash.shake_256(string bytes, i64 n)
```

Incremental forms, for data that arrives in pieces:
```
Sha2_256 h = new Sha2_256();
h.update(chunk);
u8[.32] digest = h.finish();          // and h starts over
println("${digest.hex()}");

Shake_128 x = new Shake_128();
x.update(chunk);
u8[.] out = x.finish(64);
```
Each function has its class, named the same but capitalized (`Sha2_512_224`, `Sha3_384`, `Shake_256`), and `Crc32` works the same way.

- **`hashmap` doesn't use these.** It uses its own keyed hash with a per-run seed (DESIGN §4.14).
- **SHA-2 and SHA-3 are in portable C**: on one core of a recent x86, about 240 MB/s for SHA-256, 350 MB/s for SHA-512 and 330 MB/s for SHA3-256. OpenSSL's SHA-256 is about twice as fast, with the CPU's SHA instructions.
- **A negative length for SHAKE fails with `INVALID`**, and gives no bytes. A `Shake_128` or `Shake_256` is left as it was, so `finish` can be called again.
- **Later**: BLAKE3, HMAC, and SHA-1 and MD5 for checking old checksums.

### 8.4 `hex` and `base64`
```
u8[.] bytes.hex()                                  // on any u8 array or string: two lowercase digits per byte
void hex.decode(string text, u8[..>]& out)         // INVALID: an odd length or a non-hex digit; out is then as it was
u8[.] base64.encode(string bytes)                  // RFC 4648, with padding
void base64.decode(string text, u8[..>]& out)      // INVALID
u8[.] base64.encodeUrl(string bytes)               // the URL-safe alphabet, without padding
void base64.decodeUrl(string text, u8[..>]& out)   // INVALID
```

- **`hex()` depends on the receiver.** On an integer it formats the value (DESIGN §4.13). On a `u8` array it encodes the bytes, so `"hi".hex()` is `"6869"`.
- **base64 decoding is strict, and all or nothing.** INVALID is a character outside the alphabet, a length that can't be base64, padding that's missing or out of place, or leftover bits that aren't zero (RFC 4648 §3.5, so `"QR=="` is INVALID); `out` is then as it was.
- **The base64 loops are the runtime's**, written so the C compiler vectorizes them: on an x86-64 CPU with AVX2 or AVX-512, built by clang, they run as that vector code, and elsewhere as table lookups. Encoding and decoding 24 MB takes about 4 and 7 ms with AVX-512.

---

## 9. Data formats

### 9.1 CSV: `zink.csv` (v1)
```
CsvReader r = new CsvReader(text);
r.separator = ';';                         // ',' by default
u8[..>] strings = [];                      // fields that had "" inside quotes, decoded
string[..~] fields = [];                   // cleared by every call, so it must allow removal
while (true) {
    u8 st = @r.next(fields, strings);
    if (st == status.END) { break; }
    if (st) {
        ParseError e = r.error();
        errprintln("line ${e.line}: ${e.message}");
        return st;
    }
    println(fields[0]);
}
```

- **`r.next(string[..~]& fields, u8[..>]& strings)` clears `fields`**, then appends one view per field. Clearing is a removal, so `fields` must allow removal at the end (`[..~]`).
- **A field is a view into the input whenever it can be**: an unquoted field, or a quoted one with no `""` inside (the view leaves the quotes out).
- **Only fields with doubled quotes are decoded**, into `strings`. `next` never clears `strings`; clear it yourself once no earlier field is kept.
- **A blank line is a record with no fields**, as Python's `csv` reads it.
- **`ParseError` is `zink.data`'s** (§9.2), so naming it takes `import zink.data.*;`.
- **The format is RFC 4180's**:
  - quoted fields may contain the separator and newlines;
  - lines end in `\n` or `\r\n`;
  - a UTF-8 byte-order mark at the start is skipped.
- **It fails with `INVALID`** for a quote that is never closed, or for text after a closing quote (`"a"b`). With `r.strict = true`, every row must also have as many fields as the first.
- **Fields**: `final string input; u8 separator = ','; u8 quote = '"'; bool strict = false;`.
- **`csvsort.zn` can use it** to handle quoted fields, which it currently doesn't.

`CsvWriter`:
```
u8[..>] out = [];
CsvWriter w = new CsvWriter(out);
w.writeRow(["name", "note"]);
w.writeField(name);
w.writeField(note);
w.endRow();
u8 err = @File.writeAll("out.csv", out);
```

- **A field is quoted only when it needs to be**: when it contains the separator, a quote, `\r` or `\n`, starts or ends with a space, or starts with a byte-order mark, which a reader skips at the start of its input.
- **Rows end in `\n`.** `w.crlf = true` gives RFC 4180's `\r\n`.
- **`w.separator = '\t'`** writes tab-separated values.
- **It sets no status** (§1.3, rule 7).

### 9.2 Parsed trees: `zink.data`
**All four formats parse into the same tree**: JSON, JSON5, TOML and YAML.
- Code that reads configuration doesn't care which format the file was in.
- Converting between formats is a parse and a write (§9.8).

```
import zink.data.*;
import zink.toml.*;

u8[..>] text = [];
u8 err = @File.readAll("app.toml", text);
if (err) { ... }

u8[..>] strings = [];                    // strings that had escapes, decoded
Node[..>] tree = [];
TomlParser p = new TomlParser(text);
Value cfg @bad = p.parse(tree, strings);
if (bad) {
    ParseError e = p.error();
    errprintln("app.toml:${e.line}:${e.column}: ${e.message}");
    return bad;
}

string host @_ = cfg.get("server").get("host").asStringOr("localhost");
i64 port @badPort = cfg.get("server").get("port").asI64();    // MISSING, TYPE, RANGE
for (Value user : cfg.get("users").items()) {
    string name @_ = user.get("name").asStringOr("?");
    println(name);
}
```

**Memory**: three buffers, all the caller's.
- **`text`**, the input. Strings without escapes, and every number, are views into it.
- **`strings`**, where strings with escapes are decoded. Most keys and values have none, so it usually stays small.
- **`tree`**, an array of fixed-size `Node`s, one per key or value, in document order.
- **Views stay valid** because all three only grow while the tree is in use. Clearing all three reuses them for the next document (JSON Lines, §9.3).

**Navigation never fails.**
- A missing key or index gives an absent value, and so does `get` on something that isn't an object.
- Only reading a value sets a status.
- So a chain such as `cfg.get("server").get("port").asI64()` needs one check, at the end, and drops no status along the way.

`Value` is a view of one node, `{ final Node[:] tree; final i64 index; }`, 24 bytes, with `index` -1 for an absent value. It is rooted at the tree, and through the tree at `text` and `strings`.

| Method | Result | Fails with |
|---|---|---|
| `Kind kind()` | `NULL`, `BOOL`, `INT`, `FLOAT`, `STRING`, `DATETIME`, `ARRAY`, `OBJECT`, or `ABSENT`; `KEY` is a node's kind only | |
| `bool exists()` | false for an absent value | |
| `bool isNull()` | | |
| `Value get(string key)` | an object's value for `key`; the last one when the key repeats | |
| `Value at(i64 i)` | an array's element `i`; O(i), so iterate with `items()` | |
| `Value pointer(string p)` | an RFC 6901 path: `"/servers/0/port"` | |
| `i64 len()` | elements or entries; 0 for anything else | |
| `ValueIterator items()` | an array's elements | |
| `EntryIterator entries()` | an object's entries in document order, as `Entry { string key; Value value; }` | |
| `string asString()` | | `MISSING`, `TYPE` |
| `i64 asI64()`, `u64 asU64()` | | `MISSING`, `TYPE`, `RANGE` |
| `f64 asF64()` | an integer converts; a number beyond `f64`'s range reads as ±infinity | `MISSING`, `TYPE` |
| `bool asBool()` | | `MISSING`, `TYPE` |
| `DateTime asDateTime()` | TOML's dates and times (§5.3) | `MISSING`, `TYPE` |
| `asStringOr(fallback)`, `asI64Or`, `asF64Or`, `asBoolOr` | the fallback when the value is absent or null | `TYPE`, with the fallback |
| `string text()` | a scalar as written: a number's digits, even for one too big for `i64` | `MISSING`, `TYPE` |
| `i64 line()` | the line it starts on in the input; 0 for a built tree | |
| `string tag()` | its YAML tag, or `""` | |

- **`TYPE` is never a silent conversion.** The string `"8080"` isn't an `i64`, and `asI64()` on `3.0` fails.
- **`get` scans the object's entries**, which is fast for the small objects that configuration files have. For a big object read many times, build a `hashmap<string, Value>` from `entries()` once.

**`Node`**, for code that walks the tree itself (32 bytes):
```
class Node {
    Kind kind;        // u8
    u8 flags;         // how a number or string was written: hex, escaped, quoted, ...
    u16 column;       // where it starts, clamped at 65535
    u32 size;         // nodes in this subtree, itself included: the next sibling is at index + size
    u32 count;        // an array's elements or an object's entries; an alias's target index
    u32 line;
    string text;      // a key, a string, or a number's or date's text as written
}
```

- **An object's children are entries**, each a `KEY` node followed by its value's subtree.
- **Some nodes are wrappers**: YAML's `ALIAS`, `ANCHOR` and `TAG`. `Value` passes through them.

**`ParseError`**:
```
class ParseError { u8 code; i64 line; i64 column; string message; }
```

- **`code` is the status the parse failed with**, or 0 if it didn't fail.
- **`line` and `column` count from 1**, and the column counts bytes.
- **`message` is static text**, such as `"expected ',' or '}'"`.

**`Parser`**, for choosing a format at run time, such as by file extension:
```
interface Parser {
    mut Value parse(Node[..>]& tree, u8[..>]& strings);
    ParseError error();
}
```

**Limits and input**:
- **Nesting deeper than `maxDepth` fails with `FULL`.** Every parser has the field, 1024 by default.
- **The parsers don't recurse**, so a deeply nested file can't overflow the native stack.
- **Input must be UTF-8.** Invalid UTF-8 is `INVALID`.

**Reading into classes** is open (§11): `cfg.into<Config>()`, filling fields by name, and writing a class out the same way. Both need compile-time access to a class's fields, which Zinkite doesn't have (there is no reflection, DESIGN §1).

### 9.3 JSON: `zink.json`
The format is RFC 8259.

```
JsonParser p = new JsonParser(text);   // fields: final string input; i64 maxDepth = 1024; bool json5 = false, later
Value v @bad = p.parse(tree, strings);
```

- **Numbers keep their text.** `asI64` and `asF64` convert on demand, so a number beyond `i64` isn't lost: `text()` returns its digits.
- **Duplicate keys are kept**, and `get` returns the last one, as JavaScript and Python do. `entries()` shows them all.
- **`\u` escapes are decoded to UTF-8.** A lone surrogate (`"\ud800"`) becomes U+FFFD, as `utf8()` does (DESIGN §4.13).
- **A byte-order mark is skipped.** Anything other than whitespace after the value is `INVALID`.

**Streaming: `JsonReader`**, for input too big for a tree, or for reading straight into a program's own classes:

```
JsonReader r = new JsonReader(text);
while (JsonEvent e : r.next()) {
    switch (e.kind) {
        case KEY => { if (e.text != "id") { r.skipValue(); } }
        case NUMBER => { i64 id @_ = e.asI64(); ... }
        default => {}
    }
}
if (r.error().code) { ... }
```

- **`JsonEvent`** is `{ JsonToken kind; string text; i64 line; i64 column; }`, the column in bytes. The kinds are `BEGIN_OBJECT`, `END_OBJECT`, `BEGIN_ARRAY`, `END_ARRAY`, `KEY`, `STRING`, `NUMBER`, `TRUE`, `FALSE` and `NULL`.
- **`e.text` is the raw text**, without the quotes but with any escapes. That's enough for comparing keys, which rarely have escapes.
  - `string e.decode(u8[..>]& strings)` gives the decoded text.
  - It is a view into the input when there are no escapes, and is decoded into `strings` otherwise.
- **`e.asI64()` and `e.asF64()` read a `NUMBER`**, failing as the tree's accessors do (§9.2).
- **`r.skipValue()` skips the value after a `KEY`**, a whole object or array included.
- **The loop stops at the end of the input, or at an error.** Afterwards, `r.error().code` is 0 if the input was complete.
- **`r.skipValue()` acts on the reader the loop calls**, since the repeat loop names it (DESIGN §9.4).

**JSON Lines** (`.jsonl`), one value per line:
```
for (string line : text.lines()) {
    u8[..>] strings = [];
    Node[..>] tree = [];
    JsonParser p = new JsonParser(line);
    Value v @bad = p.parse(tree, strings);
    ...
}
```
- **Each line's buffers are declared in the loop.** Its data stack frees them with one store at the end of each pass, so reusing them would save nothing. Clearing `tree` and then `strings` instead is an error: the rules are per variable, so they can't see that `tree` no longer views `strings` (REFERENCES §3.5).

Writing JSON is in §9.7.

### 9.4 JSON5 (later)
JSON5 is JSON plus what people write in hand-edited configuration files. `JsonParser` reads it when `p.json5 = true`, which a `.json5` file usually wants.

What it adds to JSON:
- `//` and `/* */` comments;
- trailing commas in arrays and objects;
- unquoted keys that are identifiers: `{ port: 8080 }`;
- single-quoted strings, and strings continued onto the next line with a `\` at the end of the line;
- numbers: hexadecimal (`0x1F`), a leading or trailing decimal point (`.5`, `5.`), a leading `+`, `Infinity`, `-Infinity` and `NaN`;
- a few more whitespace characters, such as U+00A0.

**It parses into the same tree.**
- `Infinity` is a `FLOAT` that `asF64` reads.
- JSON has no form for it, so `JsonWriter` writes `null` in its place and `finish()` reports `TYPE`, unless the writer's `json5` is set.
- **JSON is valid JSON5**, so writing JSON already writes JSON5. With `w.json5 = true`, the writer also leaves keys unquoted where they are identifiers, and writes `Infinity` and `NaN`.

### 9.5 TOML: `zink.toml` (later)
The format is TOML 1.0.0.

```
TomlParser p = new TomlParser(text);
Value cfg @bad = p.parse(tree, strings);
```

| TOML | Tree |
|---|---|
| `[table]`, dotted keys (`a.b = 1`), inline tables (`{ x = 1 }`) | `OBJECT` |
| `[[array.of.tables]]` | `ARRAY` of `OBJECT` |
| arrays | `ARRAY` |
| basic, literal and multi-line strings | `STRING` |
| integers: decimal, `0x`, `0o`, `0b`, with `_` | `INT` |
| floats, `inf`, `nan` | `FLOAT` |
| booleans | `BOOL` |
| offset date-times, local date-times, local dates, local times | `DATETIME`; `asDateTime().parts` says which |

- **A table split across the file is joined.** In `[a]` … `[b]` … `[a.c]`, `c` ends up inside `a`.
  - Each table lists its keys in the order they first appear.
  - The parser groups them in a scratch array of its own, which is released when `parse` returns.
- **Breaking TOML's own rules is `INVALID`**, with the line:
  - a key defined twice;
  - a table defined twice;
  - adding to an inline table after it is closed;
  - a value with no key.
- **TOML has no null**, so a TOML tree never has `NULL` nodes.

### 9.6 YAML: `zink.yaml` (later)
The format is YAML 1.2.2, with the core schema.

```
YamlParser p = new YamlParser(text);
Value doc @bad = p.parse(tree, strings);         // exactly one document
```

**Supported**:
- block mappings and sequences, and flow `{ }` and `[ ]`;
- plain, single-quoted and double-quoted scalars;
- literal `|` and folded `>` block scalars, with chomping (`|-`, `|+`) and indentation indicators;
- comments, and the `%YAML` and `%TAG` directives;
- **several documents per file** (`---`, `...`). `p.parseNext(tree, strings)` returns each document in turn and fails with `END` after the last, so a list of Kubernetes manifests reads in a loop;
- **anchors `&name` and aliases `*name`.** A `Value` of an alias reads as the node it refers to, without copying it;
- **tags**:
  - the core ones (`!!str`, `!!int`, `!!float`, `!!bool`, `!!null`, `!!seq`, `!!map`) change how a scalar is read, as in `!!str 1.0`;
  - any other tag is kept, and `v.tag()` returns it;
- **merge keys** (`<<: *defaults`). They come from YAML 1.1, but are common in CI and Compose files.
  - `get` falls back to the merged mappings when a key isn't found directly.
  - `p.mergeKeys = false` turns this off.

**Plain scalars are typed by the core schema**:

| Written | Kind |
|---|---|
| `null`, `Null`, `NULL`, `~`, or nothing | `NULL` |
| `true`, `True`, `TRUE`, `false`, `False`, `FALSE` | `BOOL` |
| `123`, `-12`, `0o17`, `0x1F` | `INT` |
| `1.5`, `1e3`, `.inf`, `-.inf`, `.nan` | `FLOAT` |
| anything else, including `yes`, `no`, `on`, `off` and `1.0.3` | `STRING` |

- **So `country: NO` is the string `"NO"`, not false.** YAML 1.1's extra booleans, the source of the "Norway problem", aren't recognized.
- **Quoted scalars are always strings.**

**Left out**:
- **Keys that are collections** (`? [a, b] : value`) fail with `UNSUPPORTED`.
- **Keys that are numbers or booleans** are kept as their text, so `200:` in an OpenAPI file is the key `"200"`.

**Errors** are `INVALID`, with the line and column: bad indentation, a tab in indentation, an undefined alias, or a duplicate key.

**Safety**:
- **Parsing never runs code**, and never builds program objects from tags, unlike `yaml.load` in some libraries. A tag is only text.
- **Aliases aren't expanded in the tree**, so a "billion laughs" file stays small.
  - Writing it out as JSON or TOML expands them.
  - Writers stop expanding after `maxExpansion` nodes (1,000,000 by default) and report `FULL` at `finish()`.

**Comments aren't kept in the tree**, so a parse followed by a write loses them. Editing a YAML or TOML file while keeping its comments and layout needs a different, lossless tree, and is out of scope.

### 9.7 Writing
**`DataWriter`** is the interface every writer implements:

```
interface DataWriter {
    mut void beginObject();
    mut void beginArray();
    mut void end();                    // closes the innermost object or array
    mut void key(string k);
    mut void write(string s);
    mut void write(i64 n);
    mut void write(u64 n);
    mut void write(f64 x);
    mut void write(bool b);
    mut void write(DateTime d);
    mut void write(Value v);           // a whole parsed subtree
    mut void writeNull();
    mut void writeNumber(string text); // a number exactly as written, such as the text a reader gave
    mut void finish();                 // TYPE, FULL
}
```

- **`write` is overloaded** (DESIGN §6.5): `w.write(80)` writes an `i64`, a `u32` goes to `write(u64)`, and an `f32` to `write(f64)`.
- **Numbers keep their text through a copy.** `writeNumber(e.text)` and `write(Value)` write a number exactly as the input spelled it, so `12345678901234567890` and `1.50` survive reformatting.
- **Only `finish()` sets a status** (§1.3, rule 7).
- **Misuse fails with `INVALID`**: a value inside an object without a key, `end()` with nothing open, or `finish()` with something still open.
- **`finish()` fails with**:
  - `TYPE` when a value has no form in the output format, such as a NaN in JSON or a null in TOML. JSON gets `null` in its place, and TOML leaves the key out.
  - `FULL` when alias expansion hit its limit;
  - `INVALID` when `writeNumber` was given text that isn't a number in the output format.
- **The output is complete and well formed even then.**

**`JsonWriter`** streams JSON into a buffer:
```
u8[..>] out = [];
JsonWriter w = new JsonWriter(out);
w.indent = 2;                          // 0, the default, writes everything on one line
w.beginObject();
w.key("name");
w.write("zink");
w.key("ports");
w.beginArray();
w.write(80);
w.write(443);
w.end();
w.end();
u8 err = @w.finish();
println(out);
```

- **Fields**: `i64 indent = 0; bool asciiOnly = false;`, and later, with JSON5 and YAML, `bool json5 = false; i64 maxExpansion = 1000000;`.
- **Misuse is written so the output stays well formed**: a value in an object without a key gets the key `""`, a key with no value gets `null`, and `finish()` closes whatever is open. Writing a second value at the top level puts it on a new line, as JSON Lines does, and is reported too.
- **Strings are escaped as JSON requires**: `"`, `\` and control characters. `asciiOnly` escapes everything beyond ASCII too. A byte that isn't part of valid UTF-8 is written as U+FFFD, so the output stays JSON, and `finish()` reports `INVALID`.
- **Floats are written in the shortest form that reads back the same** (`0.1`).
- **`json.write(u8[..>]& out, Value v, i64 indent)`** writes a whole tree in one call (`TYPE`, `FULL`).

**TOML and YAML are written from a tree**, since TOML must group each table's keys and YAML picks its styles from what a value contains:
```
void toml.write(u8[..>]& out, Value root)    // TYPE: a root that isn't an object, or a null; FULL
void yaml.write(u8[..>]& out, Value root)    // FULL
```

- **`toml.write`**:
  - writes nested objects as `[a.b]` tables;
  - writes arrays whose elements are all objects as `[[a]]`;
  - writes other objects inside arrays as inline tables.
- **`yaml.write`**:
  - uses block style;
  - quotes a string whenever it would read back as something else: `"yes"`, `"no"`, `"1.0"`, `"null"`, `""`. That includes YAML 1.1's booleans, for older readers;
  - uses `|` for multi-line strings;
  - writes anchors and aliases back as `&` and `*`.

**`TreeBuilder`** (later) builds a tree from program data: for writing TOML or YAML, or for code that takes a `Value`.
```
u8[..>] strings = [];                  // the text of the numbers the program writes
Node[..>] tree = [];                   // its nodes view strings, so strings comes first (rule S)
TreeBuilder b = new TreeBuilder(tree, strings);
b.beginObject();
b.key("server");
b.beginObject();
b.key("host");
b.write("localhost");
b.key("port");
b.write(8080);
b.end();
b.end();
u8 built = @b.finish();

u8[..>] out = [];
u8 err = @toml.write(out, b.root());
```

- **`TreeBuilder` implements `DataWriter`.** So a function written once can either write JSON directly or build a tree for TOML and YAML:
  ```
  <W implements DataWriter> void writeConfig(W& w, Config c) { ... }
  ```
- **Strings passed to `write` are stored as views, not copied**, so they must outlive the tree, which rule S checks.
- **Numbers are formatted into `strings`.**

### 9.8 Example: YAML to JSON
```
#!/usr/bin/env zink
// yaml2json: read one YAML document on stdin, write it as JSON on stdout.
import zink.data.*;
import zink.json.*;
import zink.yaml.*;

void main() {
    u8[.] text @err = stdin.readAll();
    if (err) {
        errprintln("yaml2json: ${status.message(err)}");
        return #err;
    }

    u8[..>] strings = [];
    Node[..>] tree = [];
    YamlParser p = new YamlParser(text);
    Value doc @bad = p.parse(tree, strings);
    if (bad) {
        ParseError e = p.error();
        errprintln("yaml2json: line ${e.line}, column ${e.column}: ${e.message}");
        return #bad;
    }

    u8[..>] out = [];
    @err = json.write(out, doc, 2);
    if (err == status.TYPE) {
        errprintln("yaml2json: .inf and .nan have no JSON form; wrote null");
    }
    println(out);
}
```

Swapping `YamlParser` for `TomlParser`, or `json.write` for `yaml.write`, gives the other converters.

### 9.9 Glob patterns and regular expressions (later)
**`glob`**:
```
bool glob.match(string pattern, string name)          // INVALID for a malformed pattern, such as "[a-"
GlobIterator fs.glob(string pattern, u8[..~]& path)   // "src/**/*.zn"
```

- **Patterns**:
  - `*` matches anything except `/`, and `?` matches one character;
  - `[abc]`, `[a-z]` and `[!a-z]` match one character from a class;
  - `**` matches any number of directories.
- **Matching never backtracks exponentially.**
- **`fs.glob` is built on `fs.walk`** (§4.3), so its paths follow the same rules. It only descends into directories the pattern can match.

**`Regex`**:
```
Regex re @bad = Regex.compile("([a-z]+)=([0-9]+)");   // INVALID
bool re.matches(string s)                  // the whole of s
Match re.find(string s)                    // the first match; MISSING
MatchIterator re.findAll(string s)
string m.group(i64 i)                      // "" for a group that didn't take part
u8[.] re.replaceAll(string s, string with) // $1 in `with` refers to group 1
```

- **Matching is linear in the input** (a Pike VM, as in RE2 and Rust's `regex`), so no pattern can take exponential time. The price is no backreferences and no lookaround.
- **Syntax**:
  - character classes, plus `\d`, `\w` and `\s`;
  - anchors;
  - lazy quantifiers (`*?`, `+?`) and counted ones (`{m,n}`);
  - named groups (`(?<name>...)`);
  - flags such as `(?i)`.
- **Classes beyond ASCII come later**, with the Unicode tables.
- **A `Regex` is variable-size**, since it holds its compiled program inline. Keep it in a local or a field, not in an array that needs indexing (REFERENCES §6, V3).
- **A `Match` holds up to 16 groups.** A pattern with more fails to compile with `INVALID`.

---

## 10. Later

### 10.1 Networking: `zink.net`
- **TCP**:
  - `TcpStream.connect(string host, u16 port)` returns a handle like `File`, with `read`, `write` and `close`;
  - `TcpListener.listen(string address, u16 port)` and `accept()` serve connections;
  - then UDP.
- **Name lookup**: an own resolver that reads `/etc/hosts` and `/etc/resolv.conf`, since static binaries can't use glibc's NSS.
- **I/O style**: blocking calls with timeouts first, and an event loop (`poll` over several handles) after that. Programs stay single-threaded.
- **HTTP**: an HTTP/1.1 client, `http.get(url, out)` and `http.post(url, body, out)`. HTTPS needs TLS, the largest piece. Whether it is a C library inside the runtime (DESIGN §12.2) or Zinkite's own is open.
- **Status names**:

  | Name | Number | `errno` |
  |---|---|---|
  | `ADDRESS_IN_USE` | 98 | `EADDRINUSE` |
  | `CONNECTION_RESET` | 104 | `ECONNRESET` |
  | `CONNECTION_REFUSED` | 111 | `ECONNREFUSED` |
  | `HOST_UNREACHABLE` | 113 | `EHOSTUNREACH` |

### 10.2 Compression: `zink.compress`
- `gzip.decompress(string data, u8[..>]& out)` (`INVALID`) and `gzip.compress(string data, u8[..>]& out, i64 level)`.
- Raw deflate and zlib framing.
- Streaming forms for large files.
- zstd after that.

### 10.3 Threads: `zink.thread` (v1)
Workers share no memory, as in Goose (DESIGN §12.9): each has data stacks, statics and Files of its own, and takes flat values with it and through queues, so no reference ever crosses a thread.

```
Worker thread.spawn(func(void => void) work)   // AGAIN when the system can't start a thread
i64 thread.cores()                             // processors online, for sizing a pool
void w.join()                                  // waits; fails with the status work ended with

queue<T> q = [];                               // T flat
void q.put(T value)                            // FULL at the limit; END once closed
T q.get()                                      // waits; END once closed and empty
T q.get(Duration timeout)                      // TIMEOUT
T q.poll()                                     // EMPTY when there's nothing to take now
void q.close()
void q.limit(i64 n)                            // at most n queued, 0 for no limit; INVALID below 0
i64 q.len                                      // how many are queued now
```

```
import zink.thread.*;

class Job { i64 row; }
class Row { i64 row; u8[..~80] cells; }

queue<Job> jobs = [];
queue<Row> rows = [];
Worker[..>] pool = [];
for (i64 i = 0; i < thread.cores(); i++) {
    pool +> thread.spawn(() => {
        while (Job j : jobs.get()) { rows.put(render(j.row)); }
    });
}
for (i64 y = 0; y < 36; y++) { jobs.put(new Job(y)); }
jobs.close();
for (i64 y = 0; y < 36; y++) { Row r = rows.get(); ... }
for (Worker& w : pool) { w.join(); }
```

- **The lambda's captures are copied** into the new thread when it starts, and must be flat: numbers, `bool`, enums, queues, capped arrays, and classes made only of those. Text goes in a capped array, as `u8[..~4096] path` does in `examples/hashtree.zn`. A loop's counter gives each worker the value it had at its spawn.
- **Statics are copied too**: those of flat types, views of string literals, and arrays on data stacks of those, with their elements. Reaching any other static from a worker is a compile error.
- **A `Worker` is flat**, so it can be put in a queue and joined from any thread, any number of times. A failed spawn's zero value fails `join` with `INVALID`.
- **A queue is a handle**: copies share the queue, and it lasts for the whole run, so make queues once, not one per message. A queue that is a zero value fails `put`, `get`, `poll` and `limit` with `INVALID`; `close` does nothing to it. `put` never waits.
- **Failures**: a failure nothing reads in a worker stops the program, with its trail, as in `main`. `@^` in the worker's lambda keeps a failure inside it.
- **Files**: a worker's own Files are written out and closed when it ends. `stdin`, `stdout` and `stderr` work in every thread, and one thread's `println` is one whole line. `stdin` is one stream for them all: a line one thread's read buffered ahead is there for the next read in any thread.
- **The program ending writes out every thread's Files**, whichever thread ends it, as a failure nothing read in a worker does. Workers still running are stopped with it, so a write one was making may be cut short: join them first.
- **Later**: variable-size values through queues, and workers that read the parent's arrays in place for kernels over one large array (DESIGN §17).

### 10.4 Big integers: `zink.bigint` (v1, 2026-12-02)
Integers of any size, as long as memory allows: a data stack reserves 8 GB, room for billions of digits. `zink.bigint` has two classes, `BigInt`, a number, and `BigIntArray`, an array of them to index, change and sort.

```java
import zink.bigint.*;

void main() {
    BigInt f = BigInt.factorial(30);
    BigInt x = f / 7 + 1;
    x *= x;
    println("${f.text()} ${x.hex()} ${x > f} ${x % 10 == 1}");
}
```

**Representation**: a sign and a magnitude, the magnitude as `u64` limbs, least significant first, with no zero limbs at the top, so each number has one representation; zero has no limbs and is never negative. `12345678901234567890123` is `+` and `[0x42B64E76714244CB, 0x29D]`.
- **Least significant first**, because a number grows at its most significant end, and an array grows cheaply only at its end: a carry out of the top is a push. Most significant first, every new top limb would shift the whole number.
- **64-bit limbs**, not bytes: each step of a loop handles 64 bits instead of 8, so adding and comparing take 8 times fewer steps, and schoolbook multiplication, quadratic in the number of limbs, 64 times fewer. C multiplies two `u64`s exactly into a `u128`, one instruction. GMP, Python and Java store theirs alike.
- **Sign and magnitude**, not two's complement: negating is flipping the sign, and the magnitude is what the arithmetic loops work on.

**Values**: `BigInt` is a class with a `bool` and a frozen `u64[.]`, so it is variable-size (REFERENCES §6): built once, read where it is, and passed by pointer. `x += y` builds the sum and moves it into `x`'s storage, as any assignment of a variable-size value does. A temporary, such as `b * c` in `a + b * c`, is copied to the scratch stack and lasts to the end of its statement, as interpolated text does.
- **An array of `BigInt`** only grows at its end, loops and clears (rule V), since its elements are variable-size.
- **`BigIntArray`** is the array to index, change, remove from and sort: `push(x)`, `get(i)`, `set(i, x)`, `remove(i)`, `clear()`, `len()`, `sort()` and `sum()`. It keeps every number's limbs end to end in one buffer, with a slot per number saying where its limbs are and its sign, the way `Ragged<T>` keeps arrays (§7.6), and is built the same way rather than on one, since a root can't hold another root (DESIGN §6.6). `get` gives a copy; `set` writes in place when the new limbs fit, `remove` and `sort` move only the slots, and the unused space is reclaimed once it passes half the buffer.

**Operations**:
- **Operators**, declared with `overload(operators.X)` (DESIGN §6.7): `+`, `-`, `*`, `/` and `%`, each with a `BigInt` or an `i64` on either side, unary `-`, and `==` and `!=`, also with an `i64` on either side, so `x * 2 + 1` and `0 == x` need no conversion. `+=` and the other compound forms are `x = x + y`. `/` and `%` truncate, as on the integer types: `-7 / 2` is `-3`, `-7 % 3` is `-1`. Dividing by zero fails with `DOMAIN` and gives 0, which stops the program unless `@` reads it, as any status does.
- **Comparisons**: `BigInt` implements `ordered` with `compareTo`, so `<`, `<=`, `>` and `>=` compare numbers.
- **Methods**: `abs()`, `sign()` (-1, 0 or 1), `isZero()`, `pow(e)`, `isqrt()` (the largest `r` with `r * r <= x`), `gcd(o)`, `modPow(e, m)` (in 0 to `m - 1`), `shiftLeft(n)` and `shiftRight(n)` (`x / 2^n` rounded down, as `>>` on a negative integer is), and `bitLength()`. Those given a negative exponent, shift or root fail with `INVALID`.
- **Combinatorics**: `BigInt.factorial(n)`, `BigInt.fibonacci(n)` (by fast doubling) and `BigInt.choose(n, k)`. `math.factorial` and the others stay on the integer types, failing with `RANGE` past them (§8.1).

**Conversions**:
- **From an integer**: `BigInt.of(x)` takes any integer type's value, `i8` to `u128`.
- **From text**: `BigInt.parse(text)` reads decimal digits, or hex ones after `0x`, either after an optional `-` or `+`: `"-12345678901234567890123"`, `"0xff"`. Anything else, an empty text, a space, `"1e3"` or `"1_000"`, fails with `INVALID` and gives 0.
- **To text**: `text()` gives decimal digits, `hex()` lowercase hex ones with no prefix, each with a `-` for a negative number. `${x}` alone is an error, as for any class value (DESIGN §4.13); `${x.text()}` is what to write.
- **To an integer**: `toI64()`, `toU64()`, `toI128()` and `toU128()`, failing with `RANGE` when the number doesn't fit.
- **To `f64`**: `toF64()`, rounded to nearest with ties to even, and an infinity past the largest `f64`.
- JSON numbers beyond `i64` are read through `Value.text()` and `BigInt.parse`.

**Algorithms**: schoolbook multiplication, Knuth's long division (algorithm D), and decimal conversion by repeated division by 10^19, all quadratic, which is fine to tens of thousands of digits. Karatsuba multiplication and divide-and-conquer conversion can come later without changing the representation.
- **The inner loops are C in the runtime**, as the integer functions' are, each appending its result to a `u64[..>]` the class passes it. A magnitude inside a record may start at any address, so the C reaches limbs through a type aligned to 1, as zink's own code does (DESIGN §4.3).
- **Checked against Python's integers**, which are exact: 2,700 random pairs of up to 9 limbs, many of them a limb's edge values, through every operation, and the division cases where algorithm D adds the divisor back, found by simulating it; under ASan and UBSan.

**Not yet**:
- **Bitwise operators**, `&`, `|`, `^` and `~` on the two's-complement value, and `<<` and `>>`: a class can't declare them yet (DESIGN §6.7), so the shifts are methods.
- **`<` in generic code**: a body bounded by `ordered` and instantiated with `BigInt`, and `sort()` on an array of an ordered class, aren't compiled yet; `BigIntArray.sort()` and `compareTo` are what to use.

**A library class with operators**: `BigInt` declares its operators with `overload(operators.X)` (DESIGN §6.7), so `BigInt x = BigInt.factorial(1000) / 7 + 1;` reads as it would for a number, with no built-in type. `BigInt.parse("123...")` gives a number longer than any literal.
- **Rejected: a built-in `bigint`**, as `i128` and `string` are, which would have needed the compiler to treat it as a value whose size varies inside expressions, for one type; declared operators give every numeric class the same. **And a class with methods only**, `a.plus(b.times(c))`, which makes a type that exists to do arithmetic hard to use.

### 10.5 Tests: `zink.test`
```
// test/SplitTest.zn
class SplitTest {
    static void testKeepsEmptyParts() {
        string[..>] parts = "a,,b".split(",");
        assertEq(parts.len, 3);
        assertEq(parts[1], "");
    }
}
```

- **`zink test` runs every `static void test...()` method** in files whose names end in `Test.zn`.
- **`assert(cond)`, `assertEq(a, b)` and `assertNe(a, b)`**. On failure, `assertEq` prints both values.
- **Each test runs in its own child process.** A failed assertion stops the program like a bug (DESIGN §7.6), so this way it ends only that one test, and every test starts with fresh data stacks.
- **Whether `assert` is a statement** (`GRAMMAR.md` §8) or these functions is open.

### 10.6 Graphics: `vendor.glfw`, `vendor.sdl3`, `vendor.gl`, `vendor.vulkan`
Bindings to C libraries for windows, input and the GPU. They aren't part of the standard library. Each wraps a third-party library with its own releases, so they ship as separate packages under `vendor.*` (DESIGN §8.4). They are designed here because the language features they need (DESIGN §17) should be designed with them.

| Package | Wraps | Gives |
|---|---|---|
| `vendor.glfw` | GLFW 3.4 | windows, OpenGL contexts, Vulkan surfaces, keyboard, mouse, gamepads, time |
| `vendor.sdl3` | SDL 3.2 or later | windows, Vulkan surfaces, input, gamepads, audio, timers |
| `vendor.gl` | OpenGL 3.3 core to 4.6 | the OpenGL API |
| `vendor.vulkan` | Vulkan 1.3 and later | the Vulkan API and its extensions |

Three pairings are supported:

| Windows and input | Graphics | When to choose it |
|---|---|---|
| GLFW | OpenGL | the shortest way to a triangle: shaders are GLSL text that the driver compiles |
| GLFW | Vulkan | full control of the GPU, with only a window and input around it |
| SDL3 | Vulkan | the same, plus SDL's audio, gamepads and the rest |

**GLFW and OpenGL**:
```
import vendor.glfw.*;
import vendor.gl.*;

class Vertex { f32 x; f32 y; f32 r; f32 g; f32 b; }      // needs C layout (DESIGN §17)

void main() {
    u8 err = @glfw.init();
    if (err) { errprintln("no display: ${status.message(err)}"); return #err; }
    defer glfw.terminate();

    glfw.windowHint(glfw.CONTEXT_VERSION_MAJOR, 3);
    glfw.windowHint(glfw.CONTEXT_VERSION_MINOR, 3);
    glfw.windowHint(glfw.OPENGL_PROFILE, glfw.OPENGL_CORE_PROFILE);
    GlfwWindow w @noWindow = glfw.createWindow(800, 600, "triangle");
    if (noWindow) { return #noWindow; }
    defer w.destroy();
    w.makeContextCurrent();
    glfw.loadGl();                                         // OpenGL's functions, through glfwGetProcAddress

    Vertex[.3] tri = [new(0.0, 0.5, 1.0, 0.0, 0.0), new(-0.5, -0.5, 0.0, 1.0, 0.0), new(0.5, -0.5, 0.0, 0.0, 1.0)];
    GlBuffer vbo = gl.genBuffer();
    defer gl.deleteBuffer(vbo);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, tri, gl.STATIC_DRAW);  // the array's bytes, as they are
    ...                                                    // vertex layout, shaders, program

    while (!w.shouldClose()) {
        while (GlfwEvent e : w.nextEvent()) {
            if (e.kind == GlfwEventKind.KEY && e.key == glfw.KEY_ESCAPE) { w.setShouldClose(true); }
        }
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        w.swapBuffers();
    }
}
```

**SDL3 and Vulkan**, the first steps and the frame loop:
```
import vendor.sdl3.*;
import vendor.vulkan.*;

u8 err = @sdl.init(sdl.INIT_VIDEO);
SdlWindow w @noWindow = sdl.createWindow("game", 1280, 720, sdl.WINDOW_VULKAN);
sdl.loadVulkan();                                          // vkGetInstanceProcAddr, through SDL

VkInstanceCreateInfo info = new();                         // every generated field has an initializer
info.enabledExtensionNames = sdl.vulkanInstanceExtensions();   // a string[:], not a pointer and a count
VkInstance inst @noVulkan = vk.createInstance(info);
vk.loadInstance(inst);
VkSurfaceKHR surface @noSurface = w.createVulkanSurface(inst);
...                                                        // device, swapchain, pipeline

while (running) {
    while (SdlEvent e : sdl.pollEvent()) {
        if (e.kind == SdlEventKind.QUIT) { running = false; }
    }
    u32 image @acquire = vk.acquireNextImageKHR(device, swapchain, u64.MAX, imageReady);
    if (acquire == status.OUT_OF_DATE) { recreateSwapchain(); continue; }
    ...                                                    // record, submit, present
}
```

- **Names follow the C API, with the prefix moved to a namespace class**: `glClearColor` is `gl.clearColor`, `GL_TRIANGLES` is `gl.TRIANGLES`, `glfwCreateWindow` is `glfw.createWindow` and `vkCreateInstance` is `vk.createInstance`. Vulkan's structs and handles keep their names (`VkInstanceCreateInfo`, `VkDevice`). So tutorials and the official references translate line by line. Types of the other packages carry their library's name, as `JsonParser` does (§1.2): `GlfwWindow`, `SdlEvent`, `GlBuffer`.
- **The `gl` and `vulkan` bindings are generated** from Khronos's XML registries (`gl.xml`, `vk.xml`), as the C loaders glad and volk are. `glfw` and `sdl3` are generated from their headers. Each package also has a small C layer for what the generator can't do: event queues and building C structs.
- **No raw pointer reaches Zinkite code**, so the reference rules (`REFERENCES.md`) hold across the boundary:
  - a pointer and a count become a slice, such as `enabledExtensionNames`;
  - text C needs as a NUL-terminated string is copied, with the NUL, onto a scratch data stack for the call;
  - output arrays, such as the result of `vkEnumeratePhysicalDevices`, are appended to an array the caller passes (§1.3, rule 1);
  - Vulkan's `pNext` chains become optional fields of the create-info classes, and the C layer builds the real structs;
  - mapped GPU memory is written by copying (`mapped.write(offset, data)`), not through a view, since its life ends at `vkUnmapMemory`, outside the reference rules.
- **Every field of a generated Vulkan class has an initializer**, so `new()` builds the zeroed struct Vulkan code starts from, with `sType` already set (DESIGN §6.2).
- **Functions are loaded at run time**, once a context or instance exists: `glfw.loadGl()`, `glfw.loadVulkan()` or `sdl.loadVulkan()`, and then `vk.loadInstance(inst)` and `vk.loadDevice(dev)`. Calling a function the driver doesn't provide fails with `UNSUPPORTED`.
- **Events are drained with a repeat loop** (DESIGN §9.4). SDL3 already works that way, with `SDL_PollEvent`. GLFW reports input through C callbacks instead, so its C layer queues the events. `w.nextEvent()` calls `glfwPollEvents` when the queue is empty, and fails with `END` when nothing more has happened.
- **Handles are values.** `GlBuffer`, `GlTexture`, `VkDevice` and the rest are deleted explicitly, usually with `defer`: `defer gl.deleteBuffer(vbo);`, which follows the C name `glDeleteBuffers` (DESIGN §6.4). `delete` is reserved, so there is no `vbo.delete()`.
- **Uploads take slices**: `gl.bufferData(target, data, usage)` and the Vulkan copy functions send a slice's bytes as they are. Classes stored inline without headers already have the layout a GPU buffer expects, once their field order and padding are fixed to C's (DESIGN §17).
- **Statuses**:
  - each Vulkan call that returns a `VkResult` sets a status: 0 for success, `OUT_OF_DATE` for `VK_ERROR_OUT_OF_DATE_KHR` (recreate the swapchain), `NO_MEMORY` when host or device memory runs out, and `GPU` for anything else. `vk.lastResult()` gives the exact `VkResult`, `VK_SUBOPTIMAL_KHR` included;
  - OpenGL reports errors on request, not per call: `@gl.checkError()` fails with `GPU` and `gl.lastError()` gives the `GLenum`. With OpenGL 4.3 or `KHR_debug`, `gl.debugToStderr()` prints the driver's messages as they happen;
  - Vulkan's validation layers are enabled by naming them in `VkInstanceCreateInfo`, as in C, and their messages go to stderr.
- **Shaders**: OpenGL compiles GLSL text at run time, and `gl.getShaderInfoLog` gives the compiler's messages. Vulkan takes SPIR-V, compiled ahead of time from GLSL or HLSL with `glslc` or `glslangValidator` and read with `File.readAll`. Embedding the `.spv` file into the binary at compile time is open (DESIGN §17).
- **One thread**: OpenGL contexts, GLFW windows and SDL windows belong to the main thread. Workers (§10.3) can build meshes and textures as flat values and hand them back through a queue.
- **Per-frame memory is free.** What a frame allocates lives on data stacks and is released when the frame's block ends. There is no garbage collector to pause a frame, and no frame arena to write by hand.
- **Platforms**: Linux first, on X11 and Wayland through GLFW 3.4 and SDL3, then Windows. On macOS, OpenGL stops at 4.1, and Vulkan runs through MoltenVK.

---

## 11. Open questions

**Scope**
- **Which tier the data formats are in.** JSON, JSON5, TOML and YAML are "later" here, because CSV is the only format v1's examples need. Configuration files may make TOML or JSON worth moving into v1.
- **Unicode tables**: which version, and whether case mapping, properties and display width ship in v1.
- **TLS** for `zink.net`: a C library in the runtime, or Zinkite's own.

**Language features the library leans on**
- **Reading into classes**: filling a class from a tree by field name, and writing one out, need compile-time access to fields. That could be a restricted, compile-time-only reflection, or generated methods like Rust's `derive`.

**Library design**
- **Scratch space for `stableSort` and `radixSort`**: n/2 and n elements on a scratch data stack. In-place versions avoid it, at some cost in speed.
- **The `Args` option limit** of 64, and whether to check option names at compile time when they are literals.
- **Sorted walks**: `fs.walk` returns entries in directory order. Sorting each directory's names needs more buffer space.
