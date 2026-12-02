# Zinkite Config Language (draft)

> Companion to `DESIGN.md`. A configuration language in Zinkite's syntax: a **template** declares the settings, their types and defaults, and helper functions; a **config** fills it in. Evaluating the two gives plain data.
> **Updated:** 2026-12-01. First version, from the sketch of 2026-11-30 and the decisions that followed it; enums added the same day. The language has no name yet (§9).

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
{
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
}
```

A config, `game.zc`:

```
template "game.zt";

{
    max_mem_mb = 2048;
    profiles.small = {
        render_distance = 16;
    }
    profiles.medium.render_distance = 32;
    profiles.max = {
        render_distance = 64;
        name = addStringsButPublic("Largest ", "Render Dist");
    }
}
```

The result, as JSON would show it:

```
{
    "max_mem_mb": 2048,
    "profiles": {
        "small":  { "name": "Profile Small",       "render_distance": 16, "graphics_level": 0 },
        "medium": { "name": "Profile Medium",      "render_distance": 32, "graphics_level": 0 },
        "max":    { "name": "Largest Render Dist", "render_distance": 64, "graphics_level": 0 }
    }
}
```

`profile_prefix`, `addStrings` and `addStringsButPublic` aren't in it: functions and `local` and `public` fields are the template's tools, not settings (§4.3).

## 3. Files

### 3.1 Templates and configs (Decided)
- **A template declares**: settings, with their types and, optionally, defaults; objects that group settings; and functions.
- **A config only assigns** settings the template declares. It declares nothing, and writes no types: they come from the template.
- **Each file's contents are in `{ }`**, as in the sketch.

### 3.2 A config names its template (Proposed)
- **`template "path";` comes first**, before the braces. The path is relative to the config's own file.
- **One template per config.** Templates that import other templates are open (§9).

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
- **Fields are evaluated in dependency order**, as Zinkite's static initializers are (DESIGN §8.7): one may use another declared later. Fields that depend on each other in a loop are an error that lists the loop.
- **Rejected: late binding**, as in Nix and Nickel, where defaults are recomputed after every override. It allows deriving settings from each other, but what a value is depends on every file that touches it, which is the kind of action at a distance this language is meant to avoid.

### 4.5 Functions (Decided; the loop rule Proposed)
```
local string addStrings(string a, string b) {
    return "${a}${b}";
}
```

- **Written as in Zinkite**, with a result type, typed parameters, statements and `return`.
- **No recursion**, direct or through other functions: the calls between a template's functions must form no loop. This is checked when the template is loaded.
- **No unbounded loops.** Only a for-each, over the elements of an array or a string, is allowed (Proposed); `while`, `do` and the three-part `for` are errors. With no recursion either, every call finishes.
- **No effects**: no output, files, environment or time. A function reads its parameters and `public` and `local` fields, and returns a value, so the same inputs always give the same config.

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
      help: a renderDists is one of 1, 2, 4, 8, 12 and 16 (game.zt:1)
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
2. Evaluate the template's values, in dependency order.
3. Read the config, check each assignment against the template's types, and merge it in.
4. Check that every required setting has a value.
5. Give the program the result: settings only, no functions or `public` or `local` fields.

Loading always finishes: nothing recurses, every loop is bounded, and nothing waits on input.

### 6.2 Errors (Proposed)
In the compiler's style, at the line to fix, naming the template line that explains it:

```
game.zc:8:39: error: 300 doesn't fit in u8
        profiles.medium.render_distance = 300;
                                          ^^^
    help: `render_distance` is a u8 (game.zt:14)
game.zc: error: `max_mem_mb` isn't set
    help: game.zt:12 declares it without a value, so the config must set it
```

## 7. Programs

### 7.1 Reading a config (Proposed)
- **The result is a `zink.data` tree** (`STDLIB.md` §9.2), the one JSON, TOML and YAML are parsed into. Every program and tool that reads those reads this too, and converting a config to JSON is a tree written back out.
- **Generated classes come later**: a Zinkite class per `obj`, filled in by field name, so a program gets `cfg.profiles.small.render_distance` with its type checked at compile time. This needs what STDLIB §11 leaves open as "reading into classes".

### 7.2 Where it lives (Proposed)
- **A package of the standard library**, written in Zinkite, as `zink.json` is. Implementing it in Zinkite also tests the compiler on a lexer, a parser, a checker and an evaluator.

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
- **Whether the outer `{ }` are needed**, since a file is one object.
- **Environment variables**: none, for reproducible configs, or read through a `public` function the program provides.
