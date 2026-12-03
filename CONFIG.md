# Zinkite Config Language (draft)

> Companion to `DESIGN.md`. A configuration language in Zinkite's syntax: a **template** declares the settings, their types and defaults, and helper functions; a **config** fills it in. Evaluating the two gives plain data.
> **Updated:** 2026-12-01. First version, from the sketch of 2026-11-30 and the decisions that followed it; enums added the same day. The language has no name yet (§9).
> **Built:** `zink.config` and the `zink config` command (§7.2): compiling templates and configs from their source, functions included, and writing, reading and showing compiled data. What's still open is in §9.

**Status labels**, as in `DESIGN.md`:
- **Decided**: settled, in the sketch or in the discussion after it.
- **Proposed**: recommended while writing this up, not yet confirmed.
- **Open**: still to be decided (§9).

---

## 1. Goals

- **More than JSON, TOML and YAML.** They hold data, but can't say which settings must be given, check their types, share a value between settings, or compute one with a function.
- **Less than a programming language, and not Nix.** Nix's syntax is hard to read and its errors are far from their causes. A config should always finish loading, quickly, with errors that point at the line to fix.
- **Zinkite's syntax and types**, so a program and its config read alike: `u8`, `string`, `"${a}${b}"`, `//` comments.
- **Plain data out.** A program never sees functions or templates, only the values they produced.

## 2. An example

The template, `game.zt` (the extensions are placeholders, §9):

```
local string profile_prefix = "Profile ";

local string addStrings(string a, string b) {
    return "${a}${b}";
}

public string addStringsButPublic(string a, string b) {
    return "${a}${b}";
}

u32 max_mem_mb;
obj profiles.[small, medium, max] = {
    u8 render_distance;
    u8 graphics_level = 0;
}
string profiles.small.name = addStrings(profile_prefix, "Small");
string profiles.medium.name = "${profile_prefix}Medium";
string profiles.max.name = "${profile_prefix}Max";
```

A config, `game.zc`:

```
template "game.zt";

max_mem_mb = 2048;
profiles.small = {
    render_distance = 16;
}
profiles.medium.render_distance = 32;
profiles.max = {
    render_distance = 64;
    name = addStringsButPublic("Largest ", "Render Dist");
}
```

The result, as JSON would show it:

```
"max_mem_mb": 2048,
"profiles": {
    "small":  { "name": "Profile Small",       "render_distance": 16, "graphics_level": 0 },
    "medium": { "name": "Profile Medium",      "render_distance": 32, "graphics_level": 0 },
    "max":    { "name": "Largest Render Dist", "render_distance": 64, "graphics_level": 0 }
}
```

`profile_prefix`, `addStrings` and `addStringsButPublic` aren't in it: functions and `local` and `public` fields are the template's tools, not settings (§4.3).

## 3. Files

### 3.1 Templates and configs (Decided)
- **A template declares**: settings, with their types and, optionally, defaults; objects that group settings; and functions.
- **A config only assigns** settings the template declares. It declares nothing, and writes no types: they come from the template.
- **A file has no outer `{ }`** (Decided 2026-12-01). It is one object already, so its declarations or assignments are written at the top level. The first sketch had them.

### 3.2 A config names its template (Proposed)
- **`template "path";` comes first.** The path is relative to the config's own file.
- **One template per config.** Templates that import other templates are open (§9).
- **The line is for finding the template's source**: `zink config compile` and editors use it. A program that compiles a config against its compiled template doesn't need it (§7.2).

### 3.3 Syntax (Decided)
- **Expressions, literals, string escapes, interpolation and comments are Zinkite's** (`GRAMMAR.md`): `"${a}${b}"`, `0x1F`, `// ...`, `a < b ? a : b`.
- **Function bodies are Zinkite's statements without `while`, `do` and the three-part `for`** (§4.5): declarations, assignments, `if`, `switch`, for-each and `return`.
- **A template is a list of declarations** (settings, objects, enums, functions) **and assignments; a config is a list of assignments**, each ending in `;`, or in the `}` of a block. A `;` after a block is allowed, and means nothing.
- **Numbers are written as in Zinkite**, `1_000`, `0x1F`, `0b101`, `1.5e3`, **but with no suffix**: `255u8` is an error, since the setting gives the type.
- **Arithmetic on integers is exact**, as Zinkite's arithmetic on literals is (DESIGN §9.1): `200 + 100` is 300, and is an error only when it's given to a `u8`. It never wraps. A result beyond `i128` is an error. Integers and floats mix, as a literal does with a float in Zinkite.
- **Strings are joined with interpolation**; `+` on strings is an error that says so (§4.6).

## 4. Templates

### 4.1 Settings (Decided)
```
u32 max_mem_mb;              // required: the config must set it
u8 graphics_level = 0;       // a default: the config may change it
```

- **A setting without a value is required.** Loading fails if neither the template nor the config gives it one, with an error that names each one missing.
- **The types are Zinkite's**: the integer and float types, `bool` and `string`, arrays of them (§4.7), entries under keys the config chooses (§4.8), and enums, which allow only some values (§4.9).
- **Values are checked against the type as Zinkite checks literals** (DESIGN §9.1): `render_distance = 300;` is an error, since 300 doesn't fit a `u8`.

### 4.2 Objects (Decided)
```
obj window = {
    u32 width = 1280;
    u32 height = 720;
}
obj profiles.[small, medium, max] = {
    u8 render_distance;
    u8 graphics_level = 0;
}
string profiles.small.name = "Small";
string profiles.max.name;
profiles.medium.graphics_level = 2;
```

- **`obj` groups settings.** A path reaches inside: `window.width`, `profiles.small.name`.
- **`.[a, b, c]` is shorthand** for a fixed set of names, chosen by the template; `.*` is an open set, whose names the config chooses (§4.8). `.[a, b, c]` stands for one `obj` declaration per name, each with a copy of the block. `profiles.small`, `profiles.medium` and `profiles.max` are three independent objects, which start with the same fields.
- **A path with a type declares a field; a path without one assigns a field.** This is Zinkite's declaration and assignment:
  - `string profiles.small.name = "Small";` adds `name` to `small` only, with a default;
  - `string profiles.max.name;` adds a required `name` to `max` only, which the config must set;
  - `profiles.medium.graphics_level = 2;` changes the default of a field `medium` already has.
- **So objects made by one shorthand can differ.** Above, `medium` has no `name`, and a program reading the profiles finds `name` only in `small` and `max`.
- **A misspelled assignment is an error, not a new field**: `profiles.small.nmae = "x";` has no type, so it must name a field that exists. Declaring a field an object already has, in its block or by an earlier path, is an error too.

### 4.3 Visibility (Decided)

| Marked | In the template | In a config | In the result |
|---|---|---|---|
| nothing | declared, maybe with a default | **set**: required ones must be | yes |
| `public` | a field with its value, or a function | **read** or **called**, never changed | no |
| `local` | a field with its value, or a function | not visible | no |

- **`public` and `local` fields must have a value**, since nothing else can give them one.
- **`public` is what a template offers a config to work with**: shared names, prefixes, helper functions. `local` is for the template's own use.

### 4.4 What a template's expressions can read (Decided)
- **Only `public` and `local` fields, and functions.** A template's expression never reads a setting, the fields marked with neither, since a config may change them or give them their only value.
- **So a template is evaluated completely before any config is read**, and nothing it computed goes stale. If a template could read `graphics_level` to compute `render_distance = graphics_level * 8`, a config setting `graphics_level = 2` would leave `render_distance` computed from the default 0.
- **A setting can't be derived from another.** Where a program needs that, it computes it from the result.
- **Fields are evaluated in dependency order**, as Zinkite's static initializers are (DESIGN §8.7): one may use another declared later. A value that needs itself, directly or through others, is an error.
- **A name is found in the object its value is in first**, then in the objects around it, out to the top level (Proposed), as a Java name is in its nested scopes: in `obj window = { u32 height = default_height; local u32 default_height = 720; }`, `default_height` is `window`'s. `a.b` reads `b` in the object `a`.
- **Rejected: late binding**, as in Nix and Nickel, where defaults are recomputed after every override. It allows deriving settings from each other, but what a value is depends on every file that touches it, which is the kind of action at a distance this language is meant to avoid.

### 4.5 Functions (Decided)
```
local string addStrings(string a, string b) {
    return "${a}${b}";
}
```

- **Written as in Zinkite**, with a result type, typed parameters, statements and `return`.
- **No recursion**, direct or through other functions: the calls between a template's functions must form no loop. This is checked when the template is loaded.
- **No unbounded loops.** Only a for-each, over the elements of an array or a string, is allowed; `while`, `do` and the three-part `for` are errors. With no recursion either, every call finishes.
- **No effects**: no output, files, environment or time. A function reads its parameters and `public` and `local` fields, and returns a value, so the same inputs always give the same config.
- **Declared at the top of a template**, not in an object; a function marked neither `public` nor `local` is `local` (Proposed).

What a body has (Proposed):

```
public string describe(u32 mb, quality q) {
    u32 total = 0;
    for (u32 s : steps) {
        total += s;
    }
    string word = "";
    switch (q) {
        case "low" => {
            word = "small";
        }
        case "medium", "high" => {
            word = mb > 1000 ? "large" : "medium";
        }
    }
    return "${word} ${mb}${unit}, step ${roundUp(mb / scale)}, total ${total}";
}
```

- **Locals** are declared with a type and given their value where they're declared, and changed with `=`, `+=`, `-=`, `*=`, `/=` or `%=`. A function changes only its own locals; the template's values it only reads.
- **`if` and `else`, for-each, `switch` and `return`**, their bodies in braces. A `switch` compares its value with each `case`'s values, and runs the first that matches, or `default`. A for-each over a string goes over its bytes.
- **Calls** name the function: `roundUp(n)`. A value has no methods, only `.len`, an array's or a string's length, and `a[i]`, an element or a byte; an index out of range is an error.
- **Types are checked as the function runs**: each argument against its parameter's type, each local's value against the local's, and the result against the function's. So `u8 f(u8 x) { return x * 100; }` is an error where `f(3)` is called, "`f`'s result is a u8, and 300 doesn't fit in it".
- **An error in a function a config calls is put at the call**, `in `pick`: the index 7 is out of range for a length of 2`, since the function's source is the template's, not the config's.
- **Calls nest at most 64 deep.** A template's functions never do, as none calls itself; the limit is for a compiled template made some other way.

### 4.6 Strings (Decided)
- **Text is joined with interpolation**, `"${a}${b}"`, as in Zinkite. There is no `+` on strings, so a config reads like the program that uses it.

### 4.7 Arrays (Decided: Java's arrays; the details Proposed)
```
string[] hosts = ["alpha", "beta"];
u16[] ports;                         // required
obj[] servers = {                    // the fields of each element
    string host;
    u16 port = 80;
}
```

A config gives them whole:

```
hosts = ["gamma"];
ports = [8080, 8081];
servers = [
    { host = "a.example"; },
    { host = "b.example"; port = 8443; },
];
```

- **`T[]`, as in Java** (Decided). There are none of Zinkite's slots, caps or kinds of growth (DESIGN §4.1): a config's array is a value given whole, which nothing grows or shrinks, so its type needs only the element type.
- **Literals are `[a, b, c]`**, as in Zinkite and JSON, with a trailing comma allowed. Java's `{a, b, c}` would read as an object block here, where `{ }` holds fields.
- **Elements have the declared type**: `[1, 300]` for a `u8[]` is an error at the 300.
- **An array of objects declares its elements' fields once**: `obj[] servers = { ... }`. Each element a config gives is a block merged with those fields, so `port` is 80 in every element that doesn't set it, and `host` is required in every element.
- **Arrays of arrays** are written as in Java: `u16[][] ranges = [[80, 90], [443]];`.
- **`=` replaces the whole array.** A config's `hosts = ["gamma"];` leaves nothing of the template's default. Adding to a template's array instead is open (§9).
- **A config assigns an array whole**, never one element: `hosts[0] = "x";` is an error. An index means little to someone who didn't write the template's default, and the template may change it.
- **Reading one**: `a.len`, as in Zinkite rather than Java's `a.length`, since functions are written in Zinkite; `a[i]`, where an index out of range is an error at that line when the config loads; and for-each, the one loop functions have (§4.5).
- **In the result** an array is an array of the `zink.data` tree, as a JSON array is.

### 4.8 Entries under keys the config chooses (Decided: `.*` and quoted keys; the details Proposed)
As Nix's `users."bob".extraGroups`. The template declares what each entry holds, and the config names the entries:

```
obj profiles.* = {
    u8 render_distance;
    u8 graphics_level = 0;
}
string env.*;
```

```
profiles."max" = {
    render_distance = 64;
}
profiles."low-end".render_distance = 8;
env."PATH" = "/usr/bin";
```

- **`.*` in a template declares an open set of entries** (Decided). `obj profiles.* = { ... }` gives each entry the block's fields, and required fields are required in every entry. With any other type, `string env.*;`, each entry is one value of that type.
- **A quoted key names an entry** (Decided): `profiles."max"`. The key is any string, so `"low-end"` and `"1"` work, with Zinkite's escapes and no interpolation: the keys a config creates can be read off its text.
- **Only entries are quoted, and entries are always quoted.** `profiles.max` without quotes names a field the template declared, and is an error under `.*`, which declares none; `"max"` under `.[small, medium, max]` is an error too, since those are fields. So a misspelled field can't become an entry, and a reader can tell which names the config chose.
- **An entry is created by the first assignment that names it**, a block or a path into it. The rules of §5.2 hold: an entry's field is set at most once, and an entry missing a required field is an error that names the entry.
- **A template can give entries too**, with quoted keys, and a config merges into them as into any object: a template's `profiles."default" = { render_distance = 8; }` is there whether or not the config mentions it. Removing one is open (§9).
- **A `.*` the config doesn't mention has the template's entries, or none** (Proposed): it is never required.
- **One object has either fields or `.*`**, not both: `obj profiles.[small]` beside `obj profiles.*` is an error.
- **In the result, entries keep their order**: the template's first, then the config's, as they first appear. In the `zink.data` tree, an object with `.*` is an object whose keys are the entries' names, as a JSON object is.

### 4.9 Enums (Decided: the syntax and its meaning; the details Proposed)
An enum is a type whose values are a fixed set of values of another type:

```
enum u32 renderDists {1, 2, 4, 8, 12, 16}
enum string quality {"low", "medium", "high"}

obj profiles.[small, med, max] = {
    renderDists render_distance;
    quality textures = "medium";
}
```

```
profiles.small.render_distance = 8;
profiles.max.textures = "high";
profiles.med.render_distance = 10;     // an error: 10 isn't one of them
```

- **`enum T name {a, b, c}` declares the type** (Decided), and a field of that type takes only those values. It is written as Zinkite's and Java's enums are, `enum Color { RED, GREEN, BLUE }`, with no `=` and no `;` after the `}`, but with the underlying type first and values instead of names. `{ }` holds a set of values here, separated by commas, where a block holds declarations ending in `;`.
- **The underlying type is a number type or `string`** (Proposed). Strings give the named choices of Java's enums, `"low"`, `"medium"` and `"high"`, written in the config as any string is.
- **The values must fit the type, at least one is given, and none twice**, or the template is an error.
- **The result holds the underlying value**: `render_distance` is the `u32` 8 in the `zink.data` tree, and `textures` the string `"high"`. A program sees no enum, only the value, so it reads the config as it would read JSON.
- **An enum is a type like any other**: of a field, of an array's elements (`renderDists[] steps;`), of `.*` entries (`quality layers.*;`), and of a function's parameters and result. A default must be one of the values.
- **A value is checked where it's given**, always while the config loads, since everything is evaluated then: a literal at its line, and a function's result where it's called, so `render_distance = scaled(3);` is an error at that line if `scaled` returns 10. Arithmetic on an enum's value gives the underlying type, which is checked again when it's assigned to an enum field.
- **The error lists the values**:
  ```
  game.zc:3:32: error: 10 isn't a renderDists
      profiles.med.render_distance = 10;
                                     ^^
      help: a renderDists is one of 1, 2, 4, 8, 12 and 16
  ```

## 5. Configs

### 5.1 Assignments (Decided)
```
max_mem_mb = 2048;
profiles.medium.render_distance = 32;
profiles.max = {
    render_distance = 64;
    name = addStringsButPublic("Largest ", "Render Dist");
}
```

- **A path assigns one setting**; a block assigns several inside one object.
- **A block merges.** `profiles.max = { ... }` sets the fields it names and keeps every other field's value from the template. Nested blocks merge at every level.
- **Expressions can call `public` functions and read `public` fields.**

### 5.2 Rules (Proposed)
- **A config reads only `public` values**, never settings, for the same reason as a template (§4.4): `profiles.max.name = profiles.small.name;` would depend on the order of the config's lines.
- **Each setting is set at most once in a config.** `profiles.small = { render_distance = 16; }` followed by `profiles.small.render_distance = 20;` is an error, not a silent override.
- **Unknown names are errors, with a suggestion**: `profiles.smal` suggests `profiles.small`. Assigning a `public` or `local` field is an error that says it can only be read, or isn't visible.

## 6. Evaluation

### 6.1 Steps (Proposed)
1. Read the template. Check its types, that its expressions read only `public` and `local` fields (§4.4), and that its functions don't recurse or loop without bound (§4.5).
2. Evaluate the template's values, in dependency order. Steps 1 and 2 happen when the program is built, and give the compiled template (§7.3).
3. Read the config, evaluate its expressions, check each assignment against the template's types, and merge it in.
4. Check that every required setting has a value.
5. Write the result as the compiled data (§7.4): settings only, no functions or `public` or `local` fields. Steps 3 to 5 happen when the config is compiled.
6. When the program runs, it decodes the compiled data by walking the compiled template. Nothing is parsed, evaluated or checked then: the config was checked when it was compiled.

Loading always finishes: nothing recurses, every loop is bounded, and nothing waits on input.

### 6.2 Errors (Proposed)
In the compiler's style, at the line to fix, naming the setting and what the template says of it. Template lines aren't named: the compiled template doesn't keep them (§7.3). §2's config with `max_mem_mb` left out and `300` for `medium`'s render distance gives:

```
game.zc: error: `max_mem_mb` isn't set
game.zc:6:35: error: `profiles.medium.render_distance` is a u8, and 300 doesn't fit in it
    profiles.medium.render_distance = 300;
                                      ^
```

- **Every problem is reported**, in the order of the template's settings. A template is compiled in steps, its enums, its declarations, its assignments, then its values, and each step reports every problem it finds; the next runs only if there were none, since it builds on what the step before made.
- **A setting that isn't set has no place**, so its error names only the file.

## 7. Programs

### 7.1 Reading a config (Proposed)
- **The program decodes the compiled data (§7.4) with `config.read` (§7.2) into a `zink.data` tree** (`STDLIB.md` §9.2), the one JSON, TOML and YAML are parsed into. Every program and tool that reads those reads this too, and converting a config to JSON is a tree written back out.
- **Generated classes come later**: a Zinkite class per `obj`, filled in by field name, so a program gets `cfg.profiles.small.render_distance` with its type checked at compile time. This needs what STDLIB §11 leaves open as "reading into classes".

### 7.2 `zink.config` and `zink config` (Decided: the package, `compile`, `read` and the command; the signatures Proposed)
**A package of the standard library**, `zink.config`, written in Zinkite as `zink.json` is. It compiles configs and reads compiled data, and the `zink config` command uses it, so a program and the command compile alike.

```
import zink.config.*;

// A template file's compiled template (§7.3), its hash first, for a program to hold as a
// constant; INVALID, with every error appended to `errors` in the compiler's style.
u8[.] config.compileTemplate(string templatePath, u8[..>]& errors)

// A config into its compiled data (§7.4), header included, against a compiled template; INVALID
// as above; a file that can't be read fails with its status, as File.readAll does.
void config.compile(string configPath, string compiledTemplate, u8[..>]& data, u8[..>]& errors)

// Compiled data into a tree, through the compiled template the program holds. OUT_OF_DATE when
// the header names another template, so the config needs compiling again; INVALID when the data
// is malformed (§7.4).
Value config.read(string compiledTemplate, string data, Node[..>]& tree, u8[..>]& strings)

// Compiled data printed as a config, every setting assigned, appended to out: what `zink config
// show` prints. Compiling it against the same template gives the same data. OUT_OF_DATE and
// INVALID as read gives them.
void config.show(string compiledTemplate, string data, u8[..>]& out)

// A tree's values into compiled data, against a compiled template: what compile does once a
// config is evaluated, and a way to compile any tree that fits the template, such as one read
// from JSON. A setting the tree doesn't give takes the template's default. INVALID, with every
// error appended to errors, one a line, naming the setting by its path.
void config.encode(string compiledTemplate, Value v, u8[..>]& data, u8[..>]& errors)
```

- **Built** (2026-12-01), in Zinkite in `compiler/lib/zink/config/`, with the command in `compiler/tools/config.zn`: `read` and `encode`, whose bytes are checked against an encoder written separately from §7.4, and `read` against corrupted and cut data; and `compileTemplate` and `compile`, functions included. A config's data is checked to be the bytes `encode` makes from the same values written as JSON; both compilers against mutated templates and configs; and every function printed into a compiled template against parsing back. The command is tested as a user runs it.

- **The programmer pastes the compiled template in** (Decided). `zink config template game.zt` prints it, and it goes in the program's source as a constant, which both calls take:
  ```
  static final string GAME = "k3V9wTq0ZbAx7Lm2Imem_max_mb;oprofiles>osmall,med,large>Irender_distance;...";

  config.compile("game.zc", GAME, data, errors);
  Value cfg @bad = config.read(GAME, data, tree, strings);
  ```
  So no template file ships with the program, and the template a config is compiled against is always the one the program reads it with.
- **`compile` reads the config's file, and `read` takes bytes.** A config's `template` line (§3.2) isn't needed when the compiled template is given; the command and editors use it to find the template's source. Compiled data can come from anywhere: a file, a resource, a network.
- **Only `compile` runs template code**: the `public` functions a config calls, which the compiled template carries (§7.3), interpreted. `read` decodes bits and nothing else.
- **A program that only reads carries no compiler.** Dead-code elimination drops whatever it doesn't call, so `config.read` alone brings in a decoder, not the parser and the interpreter.
- **`OUT_OF_DATE` is the status the graphics bindings use** when a swapchain must be rebuilt (`STDLIB.md` §1.4): here too it means "made for something that has since changed; make it again".
- **A program can compile its own config** when its text is newer than its compiled data, or when `read` fails with `OUT_OF_DATE`, so its users only ever edit text. It compiles against the compiled template it holds, so the data then always matches.

**The command** runs the same code:

```
zink config template game.zt                 // prints the compiled template, to paste into a program
zink config compile game.zc                  // writes the compiled data beside it
zink config compile game.zc -o out.zcd       // or where -o says
zink config compile --template game.zt game.zc
zink config check game.zc other.zc           // compiles them as compile does, and writes nothing
zink config show game.zcd --template game.zt // prints compiled data as a config, to read it
```

- **`compile` finds the template's source** from the config's `template` line, or `--template`, and makes its compiled template with `config.compileTemplate`, then the data with `config.compile`: the two calls a program makes, in one command. It prints the errors they appended, and exits with 1 when there are any.
- **`check` compiles each config as `compile` does, and writes nothing**, for an editor or a CI job to run. It says `checked game.zc with no errors`, or prints the errors, and with several configs how many had errors.
- **`show` decodes compiled data** and prints it back as a config, since raw bits can't be read otherwise, with every setting assigned. Compiling what it prints against the same template gives the same bytes.
- **Exit status**: 0, 1 when a template or config has errors or a file can't be read or written, 2 for a command written wrongly.
- **The command is a Zinkite program built into `zink`**, which uses `zink.config` as any program can. The first time it runs, it's compiled into `zink`'s cache, as `zink run` compiles a program, which takes a few seconds; after that it starts in well under a tenth of one. A rebuilt `zink` compiles it again.
- **The data's file extension** is a placeholder, as the others are (§9).

### 7.3 The compiled template (Decided, except where marked)
When the program is built, its template is evaluated, and what a config needs from it, the settings with their types and defaults, is written as one string. The program holds that string as a constant, and the library reads a config against it, with no template parser or evaluator at run time and no need to embed a file.

The template

```
u32 mem_max_mb;
obj profiles.[small, med, large] = {
    u32 render_distance;
    u32 graphics_level = 0;
}
string profiles.small.name = "Profile Small";
u8 some_cfg_outside_of_profiles;
```

compiles to

```
Imem_max_mb;oprofiles>osmall,med,large>Irender_distance;Igraphics_level=0<osmall>tname="Profile Small"<<Bsome_cfg_outside_of_profiles
```

**The hash comes first** (Decided). The first 16 characters are base64 for the first 96 bits of the SHA-256 (`hash.sha2_256`, `STDLIB.md` §8.3) of the rest of the string. 96 bits are 12 bytes, and base64 writes every 3 bytes as 4 characters, so the hash fills 16 characters exactly, with no padding and no unused bits; a 64-bit hash would take 11, with 2 bits of the last unused. Compiled data's header holds the same 96 bits (§7.4), so `read` compares the two without hashing anything, and `compile` hashes the rest again, which catches a template damaged while it was pasted. The examples here leave the hash out.

- **SHA-256, not a faster hash** (Decided). The hash only tells data compiled for one template from data compiled for another, so any good hash would do: with 96 bits, two templates match by chance about once in 2⁹⁶. SHA-256 is already in the standard library, where xxh3 isn't yet, and every language computes it, so a tool in another language can check a compiled config's header. Its speed doesn't matter: it hashes a few hundred bytes, once, when a template or config is compiled, and `read` hashes nothing.
- **It is a check, not a protection.** The hash isn't secret: it's in the program and in every compiled config. Anyone who can write a compiled config can give it the right header, so a hash can't stop a forged one; configs that must not be altered would need a key, a MAC or a signature, which is open (§9).

**Objects are grouped where they share their first fields** (Proposed). A run of objects side by side, with the same first field, is written as a group with the fields all of them share, and then each object that has more is entered alone for the rest, as `<osmall>` does above; any other object is written alone. A template's local values and fields aren't written at all. So the same template always compiles to the same string. Fields keep the order they're declared in, so declaring them in another order gives another string, and another hash.

**The `public` functions come with it** (Decided): the functions a config can call, and the `local` functions they call, so `compile` needs nothing but the string (below).

**No template line numbers** (Decided). They would lengthen the string a programmer pastes, and an error can say what it needs without them: "`profiles.medium.render_distance` is a u8" (§6.2).

**Items and terminators.** The string lists the template's settings and objects in order. Every item is ended by one of three terminators, which says where the next item is:

| Terminator | The next item is |
|---|---|
| `;` | at the same level |
| `>` | one level down, inside what this item named |
| `<` | one level up |

- **A setting** ends with `;` or `<`. **An object** ends with `>`, and the items up to the `<` that returns are inside it. Several names share what follows: after `osmall,med,large>`, each item is in all three. To give one of them something of its own, return and enter it alone, as `<osmall>` does above.
- **An empty item** goes up one more level, so `<<` leaves two. It ends only with `<`.
- **The last item has no terminator**, and the end of the string closes every level still open, so a string never ends in `;` or `<`.

**An item is a type letter, then its flags, then its name**, then `=` and a value for a default. A setting without `=` is required.

| Letter | Type | | Letter | Type |
|---|---|---|---|---|
| `b`, `B` | `i8`, `u8` | | `f` | `f32` |
| `s`, `S` | `i16`, `u16` | | `d` | `f64` |
| `i`, `I` | `i32`, `u32` | | `z` | `bool` |
| `l`, `L` | `i64`, `u64` | | `t` | `string` |
| `x`, `X` | `i128`, `u128` | | `o` | an object |
| | | | `e` | a value of an enum |
| | | | `m` | a function (below) |

- **The letters are Java's where it has the type**, as its class files write field types: `b` byte, `s` short, `i` int, `l` long, `f` float, `d` double, `z` boolean. Java has no unsigned integers, so a capital letter is the unsigned type of the same width, and `x` is the 128-bit one. `t` is text and `o` an object.
- **The type is always one character**, so a reader knows where it ends; flags are punctuation, and a name starts with a letter or `_`.

| Flag | Means | Example |
|---|---|---|
| `$` | `public`: a config can read it, and it isn't in the result | `t$prefix="Profile "` |
| `%` | entries under keys the config chooses, `.*` (§4.8) | `o%profiles>Lrender_distance` |
| `\|` | an enum's definition, with its values | `I\|renderDists=1,2,4,8,12,16` |
| `#` | an array of the type; one `#` per dimension | `t#hosts="alpha","beta"` |

- **Flags are written in that order**, so each template compiles to one string: `t$#prefixes` is a `public` array.
- **An array of objects** is `o#` with its elements' fields inside: `o#servers>thost;Sport=80`.

**Values** (Proposed, except arrays):
- **Numbers** are written in decimal, as Zinkite's literals are. A `bool` is `1` or `0`.
- **Strings are quoted**, with Zinkite's escapes, so a value can hold `;`, `<`, `>` and `,`.
- **An array's values are listed without the outer brackets** (Decided): `t#hosts="alpha","beta"`. The `#` already says it's an array. Inner arrays keep theirs, to show where each ends: `S##ranges=[80,90],[443]`. `t#hosts=`, with nothing after the `=`, defaults to an empty array, where `t#hosts` is required.

**Enums** are numbered in the order they're defined, from 0. A definition is its underlying type's letter with the `|` flag, the enum's name and its values. A value of it is `e`, then the number, then the setting's name: `e0render_distance` is a setting of the first enum. A name can't start with a digit, so the number ends where the name starts. The definition keeps the name for errors, which still say "10 isn't a renderDists". Definitions come first in the string (Proposed), so a reader knows every enum before it meets a value of one.

A template using every form:

```
enum u32 renderDists {1, 2, 4, 8, 12, 16}
public string prefix = "Profile ";
string[] hosts = ["alpha", "beta"];
u16[][] ranges;
obj[] servers = {
    string host;
    u16 port = 80;
}
obj profiles.* = {
    renderDists render_distance = 8;
    bool vsync = true;
}
```

```
I|renderDists=1,2,4,8,12,16;t$prefix="Profile ";t#hosts="alpha","beta";S##ranges;o#servers>thost;Sport=80<o%profiles>e0render_distance=8;zvsync=1
```

**Functions** (Decided: as their source; the details Proposed) are items with the type letter `m`, as Java's class files call them methods:

```
m$addStringsButPublic="string(string a,string b){return\"\${a}\${b}\";}"
```

- **The value is the declaration after the name**, its result type, parameters and body, as a quoted string, its `"`, `\` and `$` escaped. `compile` parses it with the parser it reads templates with, so there is no second format to read.
- **The source is printed back from its syntax, compacted**: no comments, a space only where two words would otherwise run together, and parentheses only where precedence needs them. It parses back to the same function, and a config's calls of it give what the template's give.
- **`$` marks the ones a config can call.** A `local` function a public one calls comes without it, and a config can't call it.
- **A `local` value a function reads is written into its source as a literal** when the template is compiled, and so is its `.len`: `steps[steps.len - 1]` becomes `[1,2,4,8,16][5-1]`. `local` values aren't otherwise in the string, so this keeps them out of it; a `public` one is there already, as a `$` item.

**Default entries and elements** (Proposed) come after the fields of the object they belong to:

```
obj profiles.* = { u8 render_distance; u8 graphics_level = 0; }
profiles."default" = { render_distance = 8; }
obj[] servers = { string host; u16 port = 80; }
servers = [{ host = "a"; }, { host = "b"; port = 8443; }];
string env.*;
env."PATH" = "/usr/bin";
```

```
o%profiles>Brender_distance;Bgraphics_level=0;"default">render_distance=8<<o#servers>thost;Sport=80;>host="a"<>host="b";port=8443<<t%env="PATH"="/usr/bin"
```

- **A default entry is its key, quoted, ended by `>`**, with its values inside.
- **A default element is an empty item ended by `>`**, since an element has no name. Elsewhere an empty item ends only with `<`.
- **Inside either, an item is `name=value` with no type letter**: the object's fields give the types. Fields left out take the fields' defaults, and a required field left out is an error when the template is compiled.
- **Entries that aren't objects list `"key"=value` pairs**, separated by commas, as an array lists its values: `t%env="PATH"="/usr/bin","HOME"="/root"`.

**Reading it**:
- **A reader rejects** a setting ended by `>`, an object ended by `;` or `<`, an empty item ended by `;`, or by `>` outside an array of objects, a `<` at the top level, a letter that isn't a type, flags out of order, an enum number with no definition, and a value that doesn't fit its type.
- **In memory, the string is read once** into the nodes a config is checked against, which are in the same order: a node's subtree is the items between its `>` and the matching `<`. Nothing reads the string itself while the config is used.
- **A command prints it back as a template** (Proposed), for reading one while debugging.

### 7.4 The compiled data (Decided: raw bits, read through the compiled template, and the lengths; the rest Proposed)
Compiling a config gives a second file: its values as raw bits, with no names, types or separators. The compiled template says what each value is, so a program decodes the data by walking its template, item by item.

- **Values come in the template's order, each object's fields together.** A group's objects come in the order it lists them, and an object entered again, as `<osmall>` does, has its later fields after its first ones: in §7.3's example, `small`'s `render_distance`, `graphics_level` and `name`, then `med`'s fields, then `large`'s. So a reader builds the tree as it reads, never moving a value it has read.
- **Every setting is written, defaults included**, since after a config is merged every setting has a value. So no bit says whether a value is present. `public` values aren't written: they aren't in the result.
- **Bits are packed with no padding**, each value least significant bit first, filling each byte from its lowest bit. A value that happens to start on a byte boundary is then its little-endian bytes. The last byte is padded with zero bits.

| Type | Written as |
|---|---|
| integers | their width: 8 bits for a `u8`, 32 for a `u32`, 128 for an `i128` |
| `f32`, `f64` | their IEEE 754 bits |
| `bool` | 1 bit |
| an enum | its value's position in the enum's list, in as few bits as count the list: 3 bits for 6 values, none for 1 |
| `string` | a length (below), then its bytes, as UTF-8 |
| an array | a count (below), then its elements |
| `.*` entries | a count, then each entry's key, as a string, and its value |
| an object | its fields, in order; it has nothing of its own |

**Lengths and counts** (Decided) are a 2-bit prefix that says how wide the number after it is:

| Prefix | Then | In all | Holds |
|---|---|---|---|
| `00` | 4 bits | 6 bits | 0 to 15 |
| `01` | 8 bits | 10 bits | 16 to 255 |
| `10` | 16 bits | 18 bits | 256 to 65,535 |
| `11` | 32 bits | 34 bits | 65,536 to 4,294,967,295 |

- **The writer uses the narrowest that holds the number**, so each value has one form. A string's length counts its bytes, not its characters.
- **4 bits first, rather than 8**: most arrays in a config are short, and an array of up to 15 elements then costs 6 bits. Lengths up to 255 cost 10, as they would with 8 first. 4,294,967,295 bytes is the limit, far beyond any config.
- **Rejected: groups of a few bits that each say whether another follows**, as protobuf's 8-bit groups do. The prefix is read once, and then one number of a known width, so it is simpler to decode, and it costs as little or less for the lengths a config has.

The config

```
mem_max_mb = 2048;
profiles.small.render_distance = 16;
profiles.med.render_distance = 32;
profiles.large.render_distance = 64;
some_cfg_outside_of_profiles = 5;
```

of the template in §7.3 compiles to 342 bits, 43 bytes:

| Values | Bits |
|---|---|
| `mem_max_mb`, 2048 | 32 |
| `small`: `render_distance` 16, `graphics_level` 0, then `name`, its length 13 and `Profile Small` | 32 + 32 + 6 + 13 × 8 = 174 |
| `med` and `large`: 32 and 0, 64 and 0 | 4 × 32 = 128 |
| `some_cfg_outside_of_profiles`, 5 | 8 |

**A header** of 16 bytes comes before the values: `ZCD`, the format's version, 1, and the compiled template's 96-bit hash, the one its first 16 characters spell in base64 (§7.3). The values start at byte 16. Data of another version reads as `OUT_OF_DATE`, as data for another template does, since compiling the config again is the remedy for both. When a program's template changes, data compiled for the old one would decode as nonsense with no error. The hash shows it was compiled for another template, and the config is compiled again from its text. Which hash is open (§9).

**When the data is decoded**:
- **A reader rejects** a header for another template, data that ends before the template does, more than 7 bits left over at the end or padding that isn't zero, an enum position past the end of its list, and text that isn't valid UTF-8. It never checks a type or a range otherwise: the config compiler did, and every other pattern of bits is some value of its type.
- **Decoding is one pass**, with no lookups, since the template gives each value's place.

## 8. Relation to other config languages
- **Pkl** (Apple): templates and amending are the same idea; Pkl's classes are this language's `obj` blocks.
- **CUE**: also checks types and finds missing values. It combines configs by unification, where two different values for one field are an error; here a config's value replaces the template's default.
- **Nickel**: built to fix Nix. It's lazy and allows late binding, which this language rejects (§4.4).
- **Dhall**: also always finishes, by its type system; here by rules on loops and recursion, with Zinkite's familiar statements.
- **Jsonnet**: functions and object inheritance, with no types and no required fields.

## 9. Open questions
- **The name, and the file extensions.** `.zt` and `.zc` above are placeholders.
- **Adding to a template's array**, rather than replacing it (§4.7): an operator such as `hosts += ["gamma"];`, and whether it's worth having.
- **Building arrays in functions.** Literals work; Java's `new T[n]` filled by index would need a counted loop, which §4.5 doesn't allow. A for-each that also gives the index, or a `map` method, are the candidates.
- **Limits on an array's length** in the template, such as at least one host.
- **Removing an entry** a template gave (§4.8), and limits on keys: a pattern, or a fixed list that still lets the config choose which to use.
- **Named object types**, so one block can be used for several settings: `type Profile { ... }` and `Profile profiles.[small, medium, max];`.
- **Ranges**, the counterpart of enums for an interval: a port from 1024 to 65535 without listing every value.
- **Optional settings**, with no value and not required, and how a program sees one.
- **Templates that import other templates**, and whether a config can have its own `local` helpers.
- **A `config.load` that does both steps**: compile when the text is newer or `read` says `OUT_OF_DATE`, then read, so a program that compiles its own config needs one call.
- **Signed configs**, for configs that must not be altered: a MAC or a signature in the compiled data's header, and where its key comes from.
- **Environment variables**: none, for reproducible configs, or read through a `public` function the program provides.
