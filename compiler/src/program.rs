//! Every declaration in a program, collected from its files, and the
//! resolution of written types to semantic ones (DESIGN §8.4–§8.5, §10).

use std::collections::HashMap;

use crate::ast::{self, Member, Modifier, TopItem, TypeDeclKind};
use crate::diag::{Diagnostic, Severity};
use crate::source::Span;
use crate::token::Cond;
use crate::types::*;

/// Library packages the checker models. Names imported from any other `zink.*`
/// package get the type `Unknown` until the standard library exists.
pub const MODELLED_PACKAGES: &[&str] = &["zink.lang", "zink.math"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassKind {
    Class,
    Root,
    Interface,
    Enum,
    /// The hidden class holding a script file's top-level fields and methods (DESIGN §8.6).
    Script,
}

pub struct FieldInfo<'a> {
    pub name: String,
    pub ty: Ty,
    /// A self-relative link, `T&<i32>` or `T&<i32>?` (REFERENCES §7.2): the width of the
    /// offset it stores. Its type is the reference it holds.
    pub link: Option<crate::token::Prim>,
    /// A pool link, `T&<u32 in arr>` or `T&<u32 in arr>?` (REFERENCES §7.3): the width of
    /// its offset, and the static array it is measured from, by name, which the checker
    /// resolves. Its type is the reference it holds, as for a self-relative link.
    pub pool_link: Option<(crate::token::Prim, Vec<String>, Span)>,
    /// An array of self-relative links, `T&<i32>[..~k]` or `T&<i32>?[..~k]`
    /// (REFERENCES §7.2): the width of the offset each element stores, measured from
    /// that element. Its type is the array of the references they hold.
    pub elem_link: Option<crate::token::Prim>,
    pub is_static: bool,
    /// Set only when its value is made: by its initializer, or else by a constructor; a
    /// static one only by its initializer (DESIGN §6.1).
    pub is_final: bool,
    pub is_private: bool,
    /// Neither: package-private (DESIGN §6.1).
    pub is_public: bool,
    pub init: Option<&'a ast::Expr>,
    pub span: Span,
}

/// A `static final` field as declared, so its value can be worked out while types are
/// still being resolved, since a cap may name one (DESIGN §4.2, §6.1).
pub struct StaticFinal<'a> {
    pub class: ClassId,
    pub name: String,
    pub ty: &'a ast::Type,
    pub init: Option<&'a ast::Expr>,
}

/// A constant's value: a `static final` integer, `bool` or `string` whose initializer is
/// a constant expression (DESIGN §6.1).
#[derive(Clone, Debug, PartialEq)]
pub enum ConstVal {
    Int(i128),
    Bool(bool),
    Str(String),
}

/// A constant expression whose value can't be worked out, as one that overflows its type.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstErr {
    pub file: usize,
    pub span: Span,
    pub msg: String,
}

/// What a constant's initializer must give.
#[derive(Clone, Copy)]
enum Want {
    Int(crate::token::Prim),
    Bool,
    Str,
}

pub struct MethodInfo<'a> {
    pub name: String,
    pub type_params: Vec<TParam>,
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub is_static: bool,
    pub is_mut: bool,
    pub is_private: bool,
    pub is_public: bool,
    pub decl: &'a ast::MethodDecl,
    /// The body writes a nonzero status somewhere (`return #...`).
    pub can_fail: bool,
    /// A C function declared with `extern`: its C name (DESIGN §12.6).
    pub c_name: Option<String>,
    /// The operator it also is, from `overload(operators.ADD)` (DESIGN §6.7).
    pub op: Option<OpKind>,
}

/// An operator a class can declare (DESIGN §6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Negate,
    Equals,
}

impl OpKind {
    pub fn from_name(n: &str) -> Option<OpKind> {
        Some(match n {
            "ADD" => OpKind::Add,
            "SUBTRACT" => OpKind::Subtract,
            "MULTIPLY" => OpKind::Multiply,
            "DIVIDE" => OpKind::Divide,
            "REMAINDER" => OpKind::Remainder,
            "NEGATE" => OpKind::Negate,
            "EQUALS" => OpKind::Equals,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            OpKind::Add => "ADD",
            OpKind::Subtract => "SUBTRACT",
            OpKind::Multiply => "MULTIPLY",
            OpKind::Divide => "DIVIDE",
            OpKind::Remainder => "REMAINDER",
            OpKind::Negate => "NEGATE",
            OpKind::Equals => "EQUALS",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            OpKind::Add => "+",
            OpKind::Subtract | OpKind::Negate => "-",
            OpKind::Multiply => "*",
            OpKind::Divide => "/",
            OpKind::Remainder => "%",
            OpKind::Equals => "==",
        }
    }

    /// The operator a binary expression would declare, if a class can declare it.
    pub fn of_binary(op: ast::BinOp) -> Option<OpKind> {
        use ast::BinOp::*;
        Some(match op {
            Add => OpKind::Add,
            Sub => OpKind::Subtract,
            Mul => OpKind::Multiply,
            Div => OpKind::Divide,
            Rem => OpKind::Remainder,
            Eq | Ne => OpKind::Equals,
            _ => return None,
        })
    }
}

pub struct CtorInfo<'a> {
    pub params: Vec<Ty>,
    /// `None` for a default constructor (DESIGN §6.2).
    pub decl: Option<&'a ast::CtorDecl>,
    pub can_fail: bool,
    /// A default constructor is as visible as the least visible field it sets.
    pub is_private: bool,
    pub is_public: bool,
}

pub struct ClassInfo<'a> {
    pub name: String,
    pub kind: ClassKind,
    pub file: usize,
    pub package: String,
    pub span: Span,
    pub type_params: Vec<TParam>,
    pub implements: Vec<Ty>,
    /// `implements ordered`
    pub ordered: bool,
    /// Declared `packed`: its value has no padding, so its fields may sit at any address
    /// (DESIGN §6.1, §11).
    pub packed: bool,
    pub fields: Vec<FieldInfo<'a>>,
    pub methods: Vec<MethodInfo<'a>>,
    pub ctors: Vec<CtorInfo<'a>>,
    /// An enum's constants.
    pub constants: Vec<String>,
}

pub struct FileInfo<'a> {
    pub ast: &'a ast::File,
    pub package: String,
    pub script: Option<ClassId>,
    /// Has top-level fields or methods (DESIGN §8.6). Its classes are visible only inside it.
    pub is_script: bool,
    /// `zink.*` packages it imports that the checker doesn't model.
    pub unmodelled: Vec<String>,
    /// What its `extern import`s declare, and the libraries its `extern link`s name
    /// (DESIGN §12.6).
    pub c: Option<std::rc::Rc<crate::cheader::CScope>>,
    pub links: Vec<String>,
}

pub struct Program<'a> {
    pub files: Vec<FileInfo<'a>>,
    pub classes: Vec<ClassInfo<'a>>,
    pub diags: Vec<(usize, Diagnostic)>,
    /// Every `static final` field, from pass 1.
    pub finals: Vec<StaticFinal<'a>>,
}

/// What `#if` conditions mean while checking: Linux on x86-64, no build flags.
pub fn cond_true(c: &Cond) -> bool {
    match c {
        Cond::Name(n, None) => n == "release",
        Cond::Name(n, Some(arg)) => {
            (n == "os" && arg == "linux") || (n == "arch" && arg == "x86_64")
        }
        Cond::Not(c) => !cond_true(c),
        Cond::And(a, b) => cond_true(a) && cond_true(b),
        Cond::Or(a, b) => cond_true(a) || cond_true(b),
    }
}

/// The items of an `#if` block that are active.
pub fn active<T>(b: &ast::CondBlock<T>) -> &[T] {
    if cond_true(&b.cond) {
        &b.then
    } else {
        b.els.as_deref().unwrap_or(&[])
    }
}

fn flatten_top<'a>(items: &'a [TopItem], out: &mut Vec<&'a TopItem>) {
    for i in items {
        match i {
            TopItem::If(b) => flatten_top(active(b), out),
            _ => out.push(i),
        }
    }
}

pub fn flatten_members<'a>(items: &'a [Member], out: &mut Vec<&'a Member>) {
    for i in items {
        match i {
            Member::If(b) => flatten_members(active(b), out),
            _ => out.push(i),
        }
    }
}

fn flatten_iface<'a>(items: &'a [ast::InterfaceMember], out: &mut Vec<&'a ast::MethodDecl>) {
    for i in items {
        match i {
            ast::InterfaceMember::Method(m) => out.push(m),
            ast::InterfaceMember::If(b) => flatten_iface(active(b), out),
        }
    }
}

/// Whether a body writes a nonzero status: `return #...` other than `#0`.
fn writes_status(b: &ast::Block) -> bool {
    fn stmt(s: &ast::Stmt) -> bool {
        use ast::StmtKind::*;
        match &s.kind {
            Return {
                status: Some(st), ..
            } => !matches!(st, ast::StatusWrite::Int(0)),
            Block(b) => writes_status(b),
            If { then, els, .. } => stmt(then) || els.as_ref().is_some_and(|e| stmt(e)),
            While { body, .. }
            | Repeat { body, .. }
            | DoWhile { body, .. }
            | For { body, .. }
            | ForEach { body, .. } => stmt(body),
            Switch(sw) => sw
                .rules
                .iter()
                .any(|r| matches!(&r.body, ast::SwitchBody::Block(b) if writes_status(b))),
            Labeled { stmt: s, .. } => stmt(s),
            If_(b) => active(b).iter().any(stmt),
            _ => false,
        }
    }
    b.stmts.iter().any(stmt)
}

/// Where a type name is looked up from.
pub struct Scope<'s> {
    pub file: usize,
    pub tparams: &'s [TParam],
    /// The class whose constants a bare name in a cap may be (DESIGN §4.2).
    pub class: Option<ClassId>,
}

pub enum Lookup {
    Found(ClassId),
    /// From an imported `zink.*` package the checker doesn't model.
    Unmodelled,
    NotFound,
}

impl<'a> Program<'a> {
    /// What `@|c` gives: `u8[..~32]`, each failure's code (DESIGN §7.3).
    pub fn codes_ty(&self) -> Ty {
        Ty::Array(
            Box::new(Ty::u8()),
            ArrayKind {
                start: '.',
                cursor: '.',
                end: '~',
                cap: CapKind::Capped,
                size: 32,
            },
        )
    }

    /// What `@*t` gives: `Failure[..~32]`, from `zink.lang` (DESIGN §7.3).
    pub fn trail_ty(&self) -> Ty {
        match self
            .classes
            .iter()
            .position(|c| c.name == "Failure" && c.package == "zink.lang")
        {
            Some(id) => Ty::Array(
                Box::new(Ty::Class(id, Vec::new())),
                ArrayKind {
                    start: '.',
                    cursor: '.',
                    end: '~',
                    cap: CapKind::Capped,
                    size: 32,
                },
            ),
            None => Ty::Unknown,
        }
    }

    pub fn collect(files: &'a [ast::File]) -> Program<'a> {
        let mut prog = Program {
            files: Vec::new(),
            classes: Vec::new(),
            diags: Vec::new(),
            finals: Vec::new(),
        };
        // Pass 1: every type declaration, with its name, kind and type parameters' names.
        let mut decls: Vec<(ClassId, &'a ast::TypeDecl)> = Vec::new();
        let mut c_cache: HashMap<Vec<String>, std::rc::Rc<crate::cheader::CScope>> = HashMap::new();
        for (fi, f) in files.iter().enumerate() {
            let package = f.package.as_ref().map(|p| p.text()).unwrap_or_default();
            let mut unmodelled: Vec<String> = Vec::new();
            let mut first_span = None;
            for imp in &f.imports {
                let pkg = match imp.kind {
                    ast::ImportKind::Wildcard => imp.path.text(),
                    _ => imp.path.parts[..imp.path.parts.len().saturating_sub(1)]
                        .iter()
                        .map(|p| p.name.as_str())
                        .collect::<Vec<_>>()
                        .join("."),
                };
                if pkg.starts_with("zink.")
                    && !MODELLED_PACKAGES.contains(&pkg.as_str())
                    && !crate::stdlib::has_package(&pkg)
                    && !unmodelled.contains(&pkg)
                {
                    first_span.get_or_insert(imp.span);
                    unmodelled.push(pkg);
                }
            }
            if let Some(span) = first_span {
                let names: Vec<String> = unmodelled.iter().map(|p| format!("`{}`", p)).collect();
                let (list, verb) = match names.len() {
                    1 => (names[0].clone(), "isn't"),
                    n => (
                        format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
                        "aren't",
                    ),
                };
                let d = Diagnostic {
                    severity: Severity::Warning,
                    span,
                    message: format!(
                        "{} {} written yet, so the names this file uses from {} aren't type-checked",
                        list,
                        verb,
                        if names.len() == 1 { "it" } else { "them" }
                    ),
                    help: None,
                };
                prog.diags.push((fi, d));
            }
            let mut items = Vec::new();
            flatten_top(&f.items, &mut items);
            let is_script = items
                .iter()
                .any(|i| matches!(i, TopItem::Field(_) | TopItem::Method(_)));
            // C headers: read once for each list of them.
            let headers: Vec<String> = f
                .externs
                .iter()
                .filter(|e| e.kind == ast::ExternKind::Import)
                .map(|e| e.text.clone())
                .collect();
            let links: Vec<String> = f
                .externs
                .iter()
                .filter(|e| e.kind == ast::ExternKind::Link)
                .map(|e| e.text.clone())
                .collect();
            let c = if headers.is_empty() {
                None
            } else if let Some(s) = c_cache.get(&headers) {
                Some(s.clone())
            } else {
                match crate::cheader::read(&headers) {
                    Ok(s) => {
                        let s = std::rc::Rc::new(s);
                        c_cache.insert(headers.clone(), s.clone());
                        Some(s)
                    }
                    Err(msg) => {
                        let span = f
                            .externs
                            .iter()
                            .find(|e| e.kind == ast::ExternKind::Import)
                            .map_or(Span::default(), |e| e.span);
                        prog.diags.push((
                            fi,
                            Diagnostic::error(span, format!("can't read the C headers: {}", msg)),
                        ));
                        None
                    }
                }
            };
            prog.files.push(FileInfo {
                ast: f,
                package: package.clone(),
                script: None,
                is_script,
                unmodelled,
                c,
                links,
            });
            for item in items {
                match item {
                    TopItem::Type(t) => {
                        let packed = matches!(&t.kind, TypeDeclKind::Class(c) if c.packed);
                        let (name, kind, span, tps) = match &t.kind {
                            TypeDeclKind::Class(c) => {
                                (&c.name, ClassKind::Class, t.span, &c.type_params[..])
                            }
                            TypeDeclKind::Root(c) => {
                                (&c.name, ClassKind::Root, t.span, &c.type_params[..])
                            }
                            TypeDeclKind::Interface(i) => {
                                (&i.name, ClassKind::Interface, t.span, &i.type_params[..])
                            }
                            TypeDeclKind::Enum(e) => (&e.name, ClassKind::Enum, t.span, &[][..]),
                        };
                        let clash = |c: &ClassInfo| {
                            c.name == name.name
                                && c.package == package
                                && (c.file == fi || (!is_script && !prog.files[c.file].is_script))
                        };
                        if let Some(prev) = prog.classes.iter().find(|c| clash(c)) {
                            let msg = format!(
                                "`{}` is already declared{}",
                                name.name,
                                if prev.file == fi {
                                    " in this file"
                                } else {
                                    " in this package"
                                }
                            );
                            prog.diags.push((fi, Diagnostic::error(name.span, msg)));
                            continue;
                        }
                        if BoundKind::from_name(&name.name).is_some()
                            || ["hashmap", "hashset", "pool", "queue"].contains(&name.name.as_str())
                        {
                            prog.diags.push((fi, Diagnostic::error(name.span, format!("`{}` is a built-in name and can't be declared (GRAMMAR §1.3)", name.name))));
                        }
                        let type_params = tps
                            .iter()
                            .map(|tp| TParam {
                                name: tp.name.name.clone(),
                                bounds: Vec::new(),
                            })
                            .collect();
                        prog.classes.push(ClassInfo {
                            name: name.name.clone(),
                            kind,
                            file: fi,
                            package: package.clone(),
                            span,
                            type_params,
                            implements: Vec::new(),
                            ordered: false,
                            packed,
                            fields: Vec::new(),
                            methods: Vec::new(),
                            ctors: Vec::new(),
                            constants: Vec::new(),
                        });
                        let id = prog.classes.len() - 1;
                        if t.modifiers.contains(&Modifier::Final) {
                            prog.diags.push((fi, Diagnostic::error(name.span, "every class is final already: there are no subclasses (DESIGN §6.1)").with_help("drop `final`")));
                        }
                        if let TypeDeclKind::Class(c) | TypeDeclKind::Root(c) = &t.kind {
                            let mut members = Vec::new();
                            flatten_members(&c.members, &mut members);
                            for m in members {
                                if let Member::Field(f) = m
                                    && f.modifiers.contains(&Modifier::Final)
                                    && f.modifiers.contains(&Modifier::Static)
                                {
                                    prog.add_static_final(id, f);
                                }
                            }
                        }
                        decls.push((id, t));
                    }
                    TopItem::Field(_) | TopItem::Method(_) => {
                        if prog.files[fi].script.is_none() {
                            prog.classes.push(ClassInfo {
                                name: format!("<script {}>", fi),
                                kind: ClassKind::Script,
                                file: fi,
                                package: package.clone(),
                                span: Span::default(),
                                type_params: Vec::new(),
                                implements: Vec::new(),
                                ordered: false,
                                packed: false,
                                fields: Vec::new(),
                                methods: Vec::new(),
                                ctors: Vec::new(),
                                constants: Vec::new(),
                            });
                            prog.files[fi].script = Some(prog.classes.len() - 1);
                        }
                        if let TopItem::Field(f) = item
                            && f.modifiers.contains(&Modifier::Final)
                        {
                            let id = prog.files[fi].script.expect("a script class");
                            prog.add_static_final(id, f);
                        }
                    }
                    TopItem::If(_) => {}
                }
            }
        }

        // Pass 2: bounds, implements, and every member's signature.
        for (id, t) in decls {
            prog.fill_type_decl(id, t);
        }
        for fi in 0..files.len() {
            let Some(script) = prog.files[fi].script else {
                continue;
            };
            let mut items = Vec::new();
            flatten_top(&files[fi].items, &mut items);
            for item in items {
                match item {
                    TopItem::Field(f) => prog.add_field(script, f, true),
                    TopItem::Method(m) => prog.add_method(script, m, true),
                    _ => {}
                }
            }
        }
        prog.interface_failures();
        prog
    }

    /// An interface method has no body to write a status, so it can fail when any class
    /// that implements it has a method of that name that can (DESIGN §6.3, §7.3): the
    /// whole program is known, so `Shape.area()` warns about no dropped status, and a
    /// repeat loop over `Iterator.next()` ends.
    fn interface_failures(&mut self) {
        let mut fails: Vec<(ClassId, usize)> = Vec::new();
        for c in &self.classes {
            for imp in &c.implements {
                let Ty::Class(i, _) = imp else { continue };
                for (j, im) in self.classes[*i].methods.iter().enumerate() {
                    if c.methods.iter().any(|m| m.name == im.name && m.can_fail) {
                        fails.push((*i, j));
                    }
                }
            }
        }
        for (i, j) in fails {
            self.classes[i].methods[j].can_fail = true;
        }
    }

    fn error(&mut self, file: usize, span: Span, msg: impl Into<String>) {
        self.diags.push((file, Diagnostic::error(span, msg)));
    }

    fn error_help(
        &mut self,
        file: usize,
        span: Span,
        msg: impl Into<String>,
        help: impl Into<String>,
    ) {
        self.diags
            .push((file, Diagnostic::error(span, msg).with_help(help)));
    }

    fn add_static_final(&mut self, class: ClassId, f: &'a ast::FieldDecl) {
        for v in &f.vars {
            self.finals.push(StaticFinal {
                class,
                name: v.name.name.clone(),
                ty: &f.ty,
                init: v.init.as_ref(),
            });
        }
    }

    /// The method of class `cls` that implements method `m` of interface `iface`: the same
    /// name and, once the interface's type arguments are bound, the same parameter types,
    /// as the checker matched it (DESIGN §6.3).
    pub fn implementation(&self, cls: ClassId, iface: ClassId, m: usize) -> Option<usize> {
        let args = self.classes[cls].implements.iter().find_map(|t| match t {
            Ty::Class(i, a) if *i == iface => Some(a.clone()),
            _ => None,
        })?;
        let ic = &self.classes[iface];
        let map: Vec<(String, Ty)> = ic
            .type_params
            .iter()
            .map(|p| p.name.clone())
            .zip(args)
            .collect();
        let im = ic.methods.get(m)?;
        let want: Vec<Ty> = im.params.iter().map(|p| p.subst(&map)).collect();
        self.classes[cls]
            .methods
            .iter()
            .position(|x| x.name == im.name && !x.is_static && x.params == want)
    }

    /// The `static final` field `name` of class `cls`.
    pub fn static_final(&self, cls: ClassId, name: &str) -> Option<&StaticFinal<'a>> {
        self.finals
            .iter()
            .find(|f| f.class == cls && f.name == name)
    }

    /// The `static final` field a bare name or `Class.NAME` names, seen from `class` in
    /// `file`: a bare name is one of `class`, or a script's top-level one.
    pub fn final_named(
        &self,
        file: usize,
        class: Option<ClassId>,
        path: &[&str],
    ) -> Option<&StaticFinal<'a>> {
        match path {
            [n] => class
                .into_iter()
                .chain(self.files[file].script)
                .find_map(|c| self.static_final(c, n)),
            [c, n] => match self.find_class(file, c) {
                Lookup::Found(id) => self.static_final(id, n),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value of the `static final` field `name` of `cls`, when it is a constant: an
    /// integer, `bool` or `string` whose initializer is a constant expression (DESIGN
    /// §6.1). `Ok(None)` when it isn't one; an error when it is one that can't be worked
    /// out, as one that doesn't fit its type.
    pub fn const_value(&self, cls: ClassId, name: &str) -> Result<Option<ConstVal>, ConstErr> {
        self.const_value_in(cls, name, 0)
    }

    fn const_value_in(
        &self,
        cls: ClassId,
        name: &str,
        depth: u32,
    ) -> Result<Option<ConstVal>, ConstErr> {
        use crate::token::Prim;
        let Some(f) = self.static_final(cls, name) else {
            return Ok(None);
        };
        let Some(init) = f.init else {
            return Ok(None);
        };
        let want = match &f.ty.kind {
            ast::TypeKind::Prim(p) if p.is_int() => Want::Int(*p),
            ast::TypeKind::Prim(Prim::Bool) => Want::Bool,
            ast::TypeKind::String => Want::Str,
            _ => return Ok(None),
        };
        // A loop of constants naming each other is no constant.
        if depth > 32 {
            return Ok(None);
        }
        let file = self.classes[cls].file;
        let v = match self.const_eval(init, file, cls, want, depth)? {
            Some(v) => v,
            None => return Ok(None),
        };
        match (want, &v) {
            (Want::Int(p), ConstVal::Int(x)) => {
                if !fits(*x, p) {
                    return Err(ConstErr {
                        file,
                        span: init.span,
                        msg: format!("this constant is {}, which doesn't fit in {}", x, p.name()),
                    });
                }
            }
            (Want::Bool, ConstVal::Bool(_)) | (Want::Str, ConstVal::Str(_)) => {}
            // The checker reports a value of the wrong type.
            _ => return Ok(None),
        }
        Ok(Some(v))
    }

    /// A constant expression's value, worked out exactly: literals, constants, and the
    /// arithmetic, bitwise, shift, comparison and logical operators on them. `Ok(None)`
    /// when `e` isn't one.
    fn const_eval(
        &self,
        e: &ast::Expr,
        file: usize,
        cls: ClassId,
        want: Want,
        depth: u32,
    ) -> Result<Option<ConstVal>, ConstErr> {
        use ConstVal::*;
        use ast::ExprKind as X;
        let err = |msg: String| {
            Err(ConstErr {
                file,
                span: e.span,
                msg,
            })
        };
        let named = |path: &[&str]| -> Result<Option<ConstVal>, ConstErr> {
            match self.final_named(file, Some(cls), path) {
                Some(f) => self.const_value_in(f.class, &f.name, depth + 1),
                None => Ok(None),
            }
        };
        let width = match want {
            Want::Int(p) => Some(p),
            _ => None,
        };
        Ok(Some(match &e.kind {
            X::Int { value, .. } => match i128::try_from(*value) {
                Ok(v) => Int(v),
                Err(_) => return Ok(None),
            },
            X::Char(c) => Int(*c as i128),
            X::Bool(b) => Bool(*b),
            X::Str(parts) => {
                let mut t = String::new();
                for p in parts {
                    match p {
                        ast::StrPart::Text(x) => t.push_str(x),
                        ast::StrPart::Interp(_) => return Ok(None),
                    }
                }
                Str(t)
            }
            X::Paren(x) => return self.const_eval(x, file, cls, want, depth),
            X::Ident(n) => return named(&[n]),
            X::Member { expr, name } => match &expr.kind {
                X::Ident(c) => return named(&[c, &name.name]),
                _ => return Ok(None),
            },
            X::PrimMember { prim, name } if prim.is_int() => {
                let b = bits(*prim);
                let (lo, hi) = if signed(*prim) {
                    (-(1i128 << (b - 1)), (1i128 << (b - 1)).wrapping_sub(1))
                } else if b == 128 {
                    return Ok(None);
                } else {
                    (0, (1i128 << b) - 1)
                };
                match name.name.as_str() {
                    "MIN" => Int(lo),
                    "MAX" => Int(hi),
                    _ => return Ok(None),
                }
            }
            X::Unary { op, expr } => {
                let Some(v) = self.const_eval(expr, file, cls, want, depth)? else {
                    return Ok(None);
                };
                match (op, v) {
                    (ast::UnaryOp::Plus, Int(x)) => Int(x),
                    (ast::UnaryOp::Neg, Int(x)) => match x.checked_neg() {
                        Some(v) => Int(v),
                        None => return err("this constant is too large to work out".into()),
                    },
                    // On an unsigned type, `~` flips the type's own bits.
                    (ast::UnaryOp::BitNot, Int(x)) => match width {
                        Some(p) if !signed(p) && bits(p) < 128 => Int(((1i128 << bits(p)) - 1) ^ x),
                        Some(p) if !signed(p) => return Ok(None),
                        _ => Int(!x),
                    },
                    (ast::UnaryOp::Not, Bool(b)) => Bool(!b),
                    _ => return Ok(None),
                }
            }
            X::Binary { op, lhs, rhs } => {
                use ast::BinOp as B;
                let Some(a) = self.const_eval(lhs, file, cls, want, depth)? else {
                    return Ok(None);
                };
                let Some(b) = self.const_eval(rhs, file, cls, want, depth)? else {
                    return Ok(None);
                };
                match (a, b) {
                    (Int(x), Int(y)) => {
                        let big = || "this constant is too large to work out".to_string();
                        match op {
                            B::Add => Int(match x.checked_add(y) {
                                Some(v) => v,
                                None => return err(big()),
                            }),
                            B::Sub => Int(match x.checked_sub(y) {
                                Some(v) => v,
                                None => return err(big()),
                            }),
                            B::Mul => Int(match x.checked_mul(y) {
                                Some(v) => v,
                                None => return err(big()),
                            }),
                            B::Div | B::Rem if y == 0 => {
                                return err("this constant divides by zero".into());
                            }
                            B::Div => Int(x / y),
                            B::Rem => Int(x % y),
                            B::Shl | B::Shr => {
                                let Some(p) = width else {
                                    return Ok(None);
                                };
                                if y < 0 || y >= bits(p) as i128 {
                                    return err(format!(
                                        "this shifts by {}, and {} has {} bits",
                                        y,
                                        p.name(),
                                        bits(p)
                                    ));
                                }
                                if *op == B::Shr {
                                    Int(x >> y)
                                } else {
                                    match x.checked_mul(1i128 << y) {
                                        Some(v) => Int(v),
                                        None => return err(big()),
                                    }
                                }
                            }
                            B::BitAnd => Int(x & y),
                            B::BitOr => Int(x | y),
                            B::BitXor => Int(x ^ y),
                            B::Eq => Bool(x == y),
                            B::Ne => Bool(x != y),
                            B::Lt => Bool(x < y),
                            B::Gt => Bool(x > y),
                            B::Le => Bool(x <= y),
                            B::Ge => Bool(x >= y),
                            _ => return Ok(None),
                        }
                    }
                    (Bool(x), Bool(y)) => match op {
                        B::And => Bool(x && y),
                        B::Or => Bool(x || y),
                        B::Eq => Bool(x == y),
                        B::Ne => Bool(x != y),
                        _ => return Ok(None),
                    },
                    (Str(x), Str(y)) => match op {
                        B::Eq => Bool(x == y),
                        B::Ne => Bool(x != y),
                        _ => return Ok(None),
                    },
                    _ => return Ok(None),
                }
            }
            _ => return Ok(None),
        }))
    }

    fn resolve_bounds(
        &mut self,
        id: ClassId,
        tps: &[ast::TypeParam],
        outer: &[TParam],
    ) -> Vec<TParam> {
        let file = self.classes[id].file;
        let mut out: Vec<TParam> = tps
            .iter()
            .map(|tp| TParam {
                name: tp.name.name.clone(),
                bounds: Vec::new(),
            })
            .collect();
        for (i, tp) in tps.iter().enumerate() {
            let mut scope_params = outer.to_vec();
            scope_params.extend(out.iter().cloned());
            for b in &tp.bounds {
                let bound = self.resolve_bound(b, file, &scope_params);
                if let Some(bound) = bound {
                    out[i].bounds.push(bound);
                }
            }
            // `bits8 & float` or `sint & uint`: no number type is both.
            if out[i].prims().is_some_and(|ps| ps.is_empty()) {
                let names: Vec<String> = out[i]
                    .bounds
                    .iter()
                    .filter_map(|b| match b {
                        Bound::Builtin(k) => Some(format!("`{}`", k.name())),
                        Bound::Interface(_) => None,
                    })
                    .collect();
                self.error(
                    file,
                    tp.name.span,
                    format!(
                        "no number type is {} at once (DESIGN §10.1)",
                        names.join(" and ")
                    ),
                );
            }
        }
        out
    }

    fn resolve_bound(&mut self, b: &ast::Type, file: usize, tparams: &[TParam]) -> Option<Bound> {
        if let ast::TypeKind::Named { path, args } = &b.kind
            && path.parts.len() == 1
            && args.is_empty()
            && let Some(k) = BoundKind::from_name(&path.parts[0].name)
        {
            return Some(Bound::Builtin(k));
        }
        let ty = self.resolve_interface(
            b,
            &Scope {
                file,
                tparams,
                class: None,
            },
        );
        match &ty {
            Ty::Class(c, _) if self.classes[*c].kind == ClassKind::Interface => {
                Some(Bound::Interface(ty))
            }
            Ty::Unknown => None,
            _ => {
                self.error(file, b.span, "a bound must be an interface or a built-in bound such as `ordered` (DESIGN §10.1)");
                None
            }
        }
    }

    fn fill_type_decl(&mut self, id: ClassId, t: &'a ast::TypeDecl) {
        let file = self.classes[id].file;
        match &t.kind {
            TypeDeclKind::Class(c) | TypeDeclKind::Root(c) => {
                let tps = self.resolve_bounds(id, &c.type_params, &[]);
                self.classes[id].type_params = tps.clone();
                for imp in &c.implements {
                    if let ast::TypeKind::Named { path, args } = &imp.kind
                        && path.parts.len() == 1
                        && args.is_empty()
                    {
                        match BoundKind::from_name(&path.parts[0].name) {
                            Some(BoundKind::Ordered) => {
                                self.classes[id].ordered = true;
                                continue;
                            }
                            Some(k) => {
                                let msg = format!(
                                    "a class can't implement `{}`; only `ordered` is implemented by declaring `compareTo` (DESIGN §10.1)",
                                    k.name()
                                );
                                self.error(file, imp.span, msg);
                                continue;
                            }
                            None => {}
                        }
                    }
                    let ty = self.resolve_interface(
                        imp,
                        &Scope {
                            file,
                            tparams: &tps,
                            class: Some(id),
                        },
                    );
                    match &ty {
                        Ty::Class(i, _) if self.classes[*i].kind == ClassKind::Interface => {
                            self.classes[id].implements.push(ty)
                        }
                        Ty::Unknown => {}
                        _ => self.error(
                            file,
                            imp.span,
                            "a class can only implement interfaces (DESIGN §6.3)",
                        ),
                    }
                }
                let mut members = Vec::new();
                flatten_members(&c.members, &mut members);
                for m in members {
                    match m {
                        Member::Field(f) => self.add_field(id, f, false),
                        Member::Method(m) => self.add_method(id, m, false),
                        Member::Ctor(ctor) => {
                            let params = ctor
                                .params
                                .iter()
                                .map(|p| self.resolve_param(&p.ty, file, &tps, id))
                                .collect();
                            let can_fail = writes_status(&ctor.body);
                            if ctor.modifiers.contains(&Modifier::Final) {
                                self.error_help(
                                    file,
                                    ctor.span,
                                    "`final` goes on fields, not constructors",
                                    "drop `final` (DESIGN §6.1)",
                                );
                            }
                            if ctor.modifiers.contains(&Modifier::Simd) {
                                let file = self.classes[id].file;
                                self.error(
                                    file,
                                    ctor.span,
                                    "`simd` goes on functions and methods, not constructors (DESIGN §12.8)",
                                );
                            }
                            self.classes[id].ctors.push(CtorInfo {
                                params,
                                decl: Some(ctor),
                                can_fail,
                                is_private: ctor.modifiers.contains(&Modifier::Private),
                                is_public: ctor.modifiers.contains(&Modifier::Public),
                            });
                        }
                        Member::If(_) => {}
                    }
                }
                if self.classes[id].ctors.is_empty() {
                    // The default constructor: every field without an initializer that isn't
                    // an editable array, a hashmap, a hashset or a pool (DESIGN §6.2).
                    let set: Vec<&FieldInfo> = self.classes[id]
                        .fields
                        .iter()
                        .filter(|f| !f.is_static && f.init.is_none() && !starts_empty(&f.ty))
                        .collect();
                    let params = set.iter().map(|f| f.ty.clone()).collect();
                    let is_private = set.iter().any(|f| f.is_private);
                    let is_public = set.iter().all(|f| f.is_public);
                    self.classes[id].ctors.push(CtorInfo {
                        params,
                        decl: None,
                        can_fail: false,
                        is_private,
                        is_public,
                    });
                }
            }
            TypeDeclKind::Interface(i) => {
                let tps = self.resolve_bounds(id, &i.type_params, &[]);
                self.classes[id].type_params = tps;
                let mut methods = Vec::new();
                flatten_iface(&i.members, &mut methods);
                for m in methods {
                    self.add_method(id, m, false);
                }
            }
            TypeDeclKind::Enum(e) => {
                let mut seen = Vec::new();
                for c in &e.constants {
                    if seen.contains(&c.name) {
                        self.error(
                            file,
                            c.span,
                            format!("`{}` is already a constant of this enum", c.name),
                        );
                    }
                    seen.push(c.name.clone());
                }
                self.classes[id].constants = seen;
            }
        }
    }

    /// A parameter's type, which may be a reference or a writable view.
    fn resolve_param(
        &mut self,
        t: &ast::Type,
        file: usize,
        tparams: &[TParam],
        class: ClassId,
    ) -> Ty {
        self.resolve(
            t,
            &Scope {
                file,
                tparams,
                class: Some(class),
            },
        )
    }

    fn add_field(&mut self, id: ClassId, f: &'a ast::FieldDecl, script: bool) {
        let file = self.classes[id].file;
        let tps = self.classes[id].type_params.clone();
        // A link is written only in a field's type, so the type is resolved without it.
        let ty = self.resolve(
            &without_links(&f.ty),
            &Scope {
                file,
                tparams: &tps,
                class: Some(id),
            },
        );
        let is_static = script || f.modifiers.contains(&Modifier::Static);
        let is_final = f.modifiers.contains(&Modifier::Final);
        if is_final && is_static {
            for v in f.vars.iter().filter(|v| v.init.is_none()) {
                self.error_help(
                    file,
                    v.name.span,
                    format!(
                        "`{}` is a {} with no initializer, and nothing else can set it",
                        v.name.name,
                        if script {
                            "top-level `final`"
                        } else {
                            "`static final`"
                        }
                    ),
                    if script {
                        "give it its value here: `final i64 LIMIT = 64;` (DESIGN §6.1)"
                    } else {
                        "give it its value here: `static final i64 LIMIT = 64;` (DESIGN §6.1)"
                    },
                );
            }
        }
        if f.modifiers.contains(&Modifier::Simd)
            && let Some(v) = f.vars.first()
        {
            self.error(
                file,
                v.name.span,
                "`simd` goes on functions and methods: a field has no code to compile for wider vectors (DESIGN §12.8)",
            );
        }
        for v in &f.vars {
            if self.classes[id]
                .fields
                .iter()
                .any(|x| x.name == v.name.name)
            {
                self.error(
                    file,
                    v.name.span,
                    format!("`{}` is already a field of this class", v.name.name),
                );
                continue;
            }
            let is_private = f.modifiers.contains(&Modifier::Private);
            // A script's top-level fields are reached by bare name, inside its file.
            let is_public = script || f.modifiers.contains(&Modifier::Public);
            self.classes[id].fields.push(FieldInfo {
                name: v.name.name.clone(),
                ty: ty.clone(),
                link: self_link(&f.ty),
                pool_link: pool_link(&f.ty),
                elem_link: elem_link(&f.ty),
                is_static,
                is_final,
                is_private,
                is_public,
                init: v.init.as_ref(),
                span: v.name.span,
            });
        }
    }

    fn add_method(&mut self, id: ClassId, m: &'a ast::MethodDecl, script: bool) {
        let file = self.classes[id].file;
        let class_tps = self.classes[id].type_params.clone();
        let mtps = self.resolve_bounds(id, &m.type_params, &class_tps);
        let mut all = class_tps.clone();
        all.extend(mtps.iter().cloned());
        let params: Vec<Ty> = m
            .params
            .iter()
            .map(|p| self.resolve_param(&p.ty, file, &all, id))
            .collect();
        let ret = match &m.ret {
            ast::ReturnType::Void => Ty::Void,
            ast::ReturnType::Type(t) => self.resolve(
                t,
                &Scope {
                    file,
                    tparams: &all,
                    class: Some(id),
                },
            ),
            ast::ReturnType::Tuple(ts) => Ty::Tuple(
                ts.iter()
                    .map(|t| {
                        self.resolve(
                            t,
                            &Scope {
                                file,
                                tparams: &all,
                                class: Some(id),
                            },
                        )
                    })
                    .collect(),
            ),
        };
        let can_fail = m.body.as_ref().is_some_and(writes_status);
        let is_static = script || m.modifiers.contains(&Modifier::Static);
        let is_mut = m.modifiers.contains(&Modifier::Mut);
        if m.modifiers.contains(&Modifier::Final) {
            self.error_help(
                file,
                m.name.span,
                "`final` goes on fields: there are no subclasses, so nothing could override a method",
                "drop `final` (DESIGN §6.1)",
            );
        }
        if self.classes[id].kind == ClassKind::Interface && m.modifiers.contains(&Modifier::Static)
        {
            self.error(
                file,
                m.name.span,
                "static methods in interfaces are undecided (DESIGN §6.3, §17)",
            );
        }
        if m.name.name == "delete" {
            self.error(
                file,
                m.name.span,
                "there are no destructors; clean up with `defer` (DESIGN §6.4)",
            );
        }
        if m.modifiers.contains(&Modifier::Simd) {
            let why = if m.modifiers.iter().any(|md| matches!(md, Modifier::Extern(_))) {
                Some("a C function's code is compiled elsewhere")
            } else if m.body.is_none() {
                Some("it needs a body to compile")
            } else if script && m.name.name == "main" {
                Some("put the loops in a function of their own and mark that one")
            } else {
                None
            };
            if let Some(why) = why {
                self.error(
                    file,
                    m.name.span,
                    format!("`simd` can't go on `{}`: {} (DESIGN §12.8)", m.name.name, why),
                );
            }
        }
        let is_private = m.modifiers.contains(&Modifier::Private);
        // An interface's methods are as visible as the interface.
        let is_public = script
            || self.classes[id].kind == ClassKind::Interface
            || m.modifiers.contains(&Modifier::Public);
        let c_name = m.modifiers.iter().find_map(|md| match md {
            Modifier::Extern(n) => Some(n.clone().unwrap_or_else(|| m.name.name.clone())),
            _ => None,
        });
        let op = self.operator(id, file, m, &params, &ret, is_static, is_mut);
        self.classes[id].methods.push(MethodInfo {
            name: m.name.name.clone(),
            type_params: mtps,
            params,
            ret,
            is_static,
            is_mut,
            is_private,
            is_public,
            decl: m,
            can_fail,
            c_name,
            op,
        });
    }

    /// The operator a method declares with `overload(operators.X)`, checked against what
    /// the operator takes (DESIGN §6.7): a binary one an instance method with one
    /// parameter, or a `static` one with two, one of them the class; `NEGATE` no
    /// parameter; `EQUALS` one of the class, giving a `bool`. Its parameters are plain
    /// values and its result isn't a reference, as an operator's operands and result are.
    #[allow(clippy::too_many_arguments)]
    fn operator(
        &mut self,
        id: ClassId,
        file: usize,
        m: &ast::MethodDecl,
        params: &[Ty],
        ret: &Ty,
        is_static: bool,
        is_mut: bool,
    ) -> Option<OpKind> {
        let (name, span) = m.modifiers.iter().find_map(|md| match md {
            Modifier::Overload { op, span } => Some((op.clone(), *span)),
            _ => None,
        })?;
        let Some(op) = OpKind::from_name(&name) else {
            self.error(
                file,
                span,
                format!(
                    "there's no `operators.{}`: a class can declare ADD, SUBTRACT, MULTIPLY, DIVIDE, REMAINDER, NEGATE and EQUALS (DESIGN §6.7)",
                    name
                ),
            );
            return None;
        };
        let class = &self.classes[id];
        let own = |t: &Ty| matches!(t, Ty::Class(c, _) if *c == id);
        let why = if class.kind != ClassKind::Class {
            Some("a class declares operators, not a root, an interface or an enum".to_string())
        } else if !m.type_params.is_empty() {
            Some("an operator's method isn't generic".to_string())
        } else if is_mut {
            Some("an operator gives a new value, so its method isn't `mut`".to_string())
        } else if params
            .iter()
            .any(|p| matches!(p, Ty::Ref(_) | Ty::Nullable(_)))
            || matches!(ret, Ty::Ref(_) | Ty::Nullable(_) | Ty::Void)
        {
            Some("an operator's parameters are plain values, and it returns a value".to_string())
        } else {
            match op {
                OpKind::Negate if is_static || !params.is_empty() => Some(
                    "`NEGATE` is a method with no parameter, `-x` being `x.negate()`".to_string(),
                ),
                OpKind::Equals
                    if is_static || params.len() != 1 || !own(&params[0]) || *ret != Ty::bool() =>
                {
                    Some(format!(
                        "`EQUALS` is a method with one parameter of `{}`, returning `bool`",
                        class.name
                    ))
                }
                OpKind::Negate | OpKind::Equals => None,
                _ if is_static && (params.len() != 2 || !(own(&params[0]) || own(&params[1]))) => {
                    Some(format!(
                        "a `static` `{}` has two parameters, the operands, one of them a `{}`",
                        op.name(),
                        class.name
                    ))
                }
                _ if is_static && !class.type_params.is_empty() => {
                    Some("a `static` operator on a generic class isn't compiled yet".to_string())
                }
                _ if !is_static && params.len() != 1 => Some(format!(
                    "`{}` is a method with one parameter, the right operand, or a `static` one with two",
                    op.name()
                )),
                _ => None,
            }
        };
        if let Some(why) = why {
            self.error(file, span, format!("{} (DESIGN §6.7)", why));
            return None;
        }
        Some(op)
    }

    /// Finds a class by its simple name, as seen from a file.
    pub fn find_class(&self, file: usize, name: &str) -> Lookup {
        let f = &self.files[file];
        let visible = |c: &ClassInfo| c.file == file || !self.files[c.file].is_script;
        if let Some(i) = self.classes.iter().position(|c| {
            c.name == name && c.package == f.package && c.kind != ClassKind::Script && visible(c)
        }) {
            return Lookup::Found(i);
        }
        for imp in &f.ast.imports {
            let parts = &imp.path.parts;
            match &imp.kind {
                ast::ImportKind::Single | ast::ImportKind::Alias(_) => {
                    let local = match &imp.kind {
                        ast::ImportKind::Alias(a) => &a.name,
                        _ => &parts.last().unwrap().name,
                    };
                    if local == name {
                        let pkg = parts[..parts.len() - 1]
                            .iter()
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>()
                            .join(".");
                        let real = &parts.last().unwrap().name;
                        if let Some(i) = self
                            .classes
                            .iter()
                            .position(|c| &c.name == real && c.package == pkg)
                        {
                            return Lookup::Found(i);
                        }
                        if f.unmodelled.contains(&pkg) {
                            return Lookup::Unmodelled;
                        }
                    }
                }
                ast::ImportKind::Wildcard => {
                    let pkg = imp.path.text();
                    if let Some(i) = self
                        .classes
                        .iter()
                        .position(|c| c.name == name && c.package == pkg)
                    {
                        return Lookup::Found(i);
                    }
                }
            }
        }
        // `zink.lang` is imported into every file, after its own imports.
        if let Some(i) = self
            .classes
            .iter()
            .position(|c| c.name == name && c.package == "zink.lang")
        {
            return Lookup::Found(i);
        }
        if !f.unmodelled.is_empty() {
            return Lookup::Unmodelled;
        }
        Lookup::NotFound
    }

    /// Whether a new thread gets a copy of a static of this type (STDLIB §10.3): its bytes,
    /// and for an array on a data stack that changes only at its end, its elements too.
    /// A view is copied as it is, so the lifetimes pass lets a worker reach one only when
    /// it points at static data. The code generator copies exactly these.
    pub fn thread_copyable(&self, t: &Ty) -> bool {
        match t {
            Ty::Array(e, k)
                if k.cap == CapKind::None
                    && !k.has_cursor()
                    && !k.push_front()
                    && !k.pop_front() =>
            {
                !self.variable_size(e) && self.copyable_bytes(e)
            }
            _ => self.copyable_bytes(t),
        }
    }

    fn copyable_bytes(&self, t: &Ty) -> bool {
        match t {
            Ty::Prim(_) | Ty::Queue(_) | Ty::Slice(_) | Ty::Func(..) => true,
            Ty::Array(e, k) if k.cap == CapKind::Capped => self.copyable_bytes(e),
            Ty::Class(id, args) => {
                let c = &self.classes[*id];
                if c.kind == ClassKind::Enum {
                    return true;
                }
                if c.kind != ClassKind::Class
                    || self.variable_size(t)
                    || c.package == "zink.io" && (c.name == "File" || c.name == "Dir")
                {
                    return false;
                }
                let map: Vec<(String, Ty)> = c
                    .type_params
                    .iter()
                    .map(|p| p.name.clone())
                    .zip(args.iter().cloned())
                    .collect();
                c.fields
                    .iter()
                    .filter(|f| !f.is_static)
                    .all(|f| self.copyable_bytes(&f.ty.subst(&map)))
            }
            _ => false,
        }
    }

    /// Whether a file imports `zink.thread`, all of it or a class of it, or is part of it:
    /// `queue<T>` is that package's (STDLIB §10.3).
    pub fn imports_thread(&self, file: usize) -> bool {
        let f = &self.files[file];
        f.package == "zink.thread"
            || f.ast.imports.iter().any(|imp| {
                let parts = &imp.path.parts;
                let pkg = match imp.kind {
                    ast::ImportKind::Wildcard => parts.len(),
                    _ => parts.len().saturating_sub(1),
                };
                pkg == 2 && parts[0].name == "zink" && parts[1].name == "thread"
            })
    }

    /// Resolves a type that names an interface, after `implements`.
    fn resolve_interface(&mut self, t: &ast::Type, scope: &Scope) -> Ty {
        let mut diags = Vec::new();
        let ty = match &t.kind {
            ast::TypeKind::Named { .. } => self.resolve_named(t, scope, &mut diags, true),
            _ => self.resolve_quiet(t, scope, &mut diags),
        };
        for d in diags {
            self.diags.push((scope.file, d));
        }
        ty
    }

    /// Resolves a written type.
    pub fn resolve(&mut self, t: &ast::Type, scope: &Scope) -> Ty {
        let mut diags = Vec::new();
        let ty = self.resolve_quiet(t, scope, &mut diags);
        for d in diags {
            self.diags.push((scope.file, d));
        }
        ty
    }

    /// Resolves a written type, putting any errors in `diags`.
    /// The capacity a constant gives an array, `u8[..~MAX_NAME]` (DESIGN §4.2, §6.1); 0
    /// when it can't, which is reported.
    fn cap_constant(
        &self,
        q: &ast::QualName,
        scope: &Scope,
        span: Span,
        diags: &mut Vec<Diagnostic>,
    ) -> u64 {
        let parts: Vec<&str> = q.parts.iter().map(|p| p.name.as_str()).collect();
        let text = q.text();
        let span = match (q.parts.first(), q.parts.last()) {
            (Some(a), Some(b)) => a.span.to(b.span),
            _ => span,
        };
        let Some(f) = self.final_named(scope.file, scope.class, &parts) else {
            diags.push(
                Diagnostic::error(
                    span,
                    format!("`{}` isn't a constant, so it can't give an array's capacity", text),
                )
                .with_help("a capacity is a number or a constant, a `static final` set by a constant expression: `static final i64 MAX_NAME = 64;` (DESIGN §4.2, §6.1)"),
            );
            return 0;
        };
        match self.const_value(f.class, &f.name) {
            Ok(Some(ConstVal::Int(v))) if v >= 1 && v <= u64::MAX as i128 => v as u64,
            Ok(Some(ConstVal::Int(v))) => {
                diags.push(Diagnostic::error(
                    span,
                    format!("an array's capacity is at least 1, and `{}` is {}", text, v),
                ));
                0
            }
            // Reported where it is declared.
            Err(_) => 0,
            Ok(_) => {
                diags.push(
                    Diagnostic::error(
                        span,
                        format!("`{}` isn't an integer constant, so it can't give an array's capacity", text),
                    )
                    .with_help("a constant's initializer is literals, other constants and operators on them (DESIGN §6.1)"),
                );
                0
            }
        }
    }

    pub fn resolve_quiet(&self, t: &ast::Type, scope: &Scope, diags: &mut Vec<Diagnostic>) -> Ty {
        use ast::TypeKind as K;
        match &t.kind {
            K::Prim(p) => Ty::Prim(*p),
            K::String => Ty::string(),
            K::Func { params, result } => {
                let ps = params
                    .iter()
                    .map(|p| self.resolve_quiet(p, scope, diags))
                    .collect();
                let r = match result.as_ref() {
                    ast::ReturnType::Void => Ty::Void,
                    ast::ReturnType::Type(t) => self.resolve_quiet(t, scope, diags),
                    ast::ReturnType::Tuple(ts) => Ty::Tuple(
                        ts.iter()
                            .map(|t| self.resolve_quiet(t, scope, diags))
                            .collect(),
                    ),
                };
                Ty::Func(ps, Box::new(r))
            }
            K::Array { elem, slots } => {
                let e = self.resolve_quiet(elem, scope, diags);
                let (start, cursor, end) = match slots.chars.as_slice() {
                    [c] => (*c, *c, *c),
                    [a, b, c] => (*a, *b, *c),
                    _ => ('.', '.', '.'),
                };
                let cap = match &slots.cap {
                    None => CapKind::None,
                    Some(ast::Cap::Int(_)) | Some(ast::Cap::Const(_)) => CapKind::Capped,
                    Some(ast::Cap::Varint) => CapKind::Varint,
                    Some(ast::Cap::Chunked) => CapKind::Chunked,
                };
                let size = match &slots.cap {
                    Some(ast::Cap::Int(n)) => *n,
                    Some(ast::Cap::Const(q)) => self.cap_constant(q, scope, t.span, diags),
                    _ => 0,
                };
                let kind = ArrayKind {
                    start,
                    cursor,
                    end,
                    cap,
                    size,
                };
                if matches!(slots.cap, Some(ast::Cap::Int(0))) {
                    diags.push(
                        Diagnostic::error(
                            t.span,
                            "an array's capacity is at least 1, and this one is 0",
                        )
                        .with_help(
                            "an array that never holds anything needs no array (DESIGN §4.6)",
                        ),
                    );
                }
                if cap == CapKind::Varint && !kind.is_frozen() {
                    diags.push(Diagnostic::error(t.span, "`*` is allowed only on frozen arrays, whose slots are all `.` (DESIGN §4.6)"));
                }
                if cap == CapKind::Chunked && !kind.has_cursor() {
                    diags.push(Diagnostic::error(
                        t.span,
                        "`$` needs a cursor slot other than `.` (DESIGN §4.1)",
                    ));
                }
                if let Ty::Class(c, _) = &e
                    && self.classes[*c].kind == ClassKind::Interface
                {
                    diags.push(Diagnostic::error(elem.span, "an interface isn't a value type; store references (`Shape&[..>]`) (DESIGN §6.3)"));
                }
                Ty::Array(Box::new(e), kind)
            }
            K::Slice(e) => Ty::Slice(Box::new(self.resolve_quiet(e, scope, diags))),
            K::Ref { inner, link } => {
                if link.is_some() {
                    diags.push(Diagnostic::error(t.span, "a link is stored only in a field, `T&<i32>` or `T&<u32 in arr>`, or as the elements of a capped array field, `T&<i32>[..~k]`; anywhere else a reference is `T&` (REFERENCES §7.5)"));
                }
                let i = if let K::Named { .. } = &inner.kind {
                    self.resolve_named(inner, scope, diags, true)
                } else {
                    self.resolve_quiet(inner, scope, diags)
                };
                match i {
                    Ty::Slice(e) => Ty::View(e),
                    Ty::Ref(_) => {
                        diags.push(Diagnostic::error(
                            t.span,
                            "a reference can't refer to a reference",
                        ));
                        i
                    }
                    i => Ty::Ref(Box::new(i)),
                }
            }
            K::Nullable(i) => Ty::Nullable(Box::new(self.resolve_quiet(i, scope, diags))),
            K::Named { .. } => self.resolve_named(t, scope, diags, false),
        }
    }

    fn resolve_named(
        &self,
        t: &ast::Type,
        scope: &Scope,
        diags: &mut Vec<Diagnostic>,
        under_ref: bool,
    ) -> Ty {
        let ast::TypeKind::Named { path, args } = &t.kind else {
            unreachable!()
        };
        let args: Vec<Ty> = args
            .iter()
            .map(|a| self.resolve_quiet(a, scope, diags))
            .collect();
        let arity = |n: usize, diags: &mut Vec<Diagnostic>| {
            if args.len() != n {
                diags.push(Diagnostic::error(
                    t.span,
                    format!(
                        "`{}` takes {} type argument{}",
                        path.text(),
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                ));
                false
            } else {
                true
            }
        };
        if path.parts.len() == 1 {
            let name = path.parts[0].name.as_str();
            if scope.tparams.iter().any(|p| p.name == name) {
                return Ty::Param(name.to_string());
            }
            match name {
                "hashmap" if arity(2, diags) => {
                    return Ty::Map(Box::new(args[0].clone()), Box::new(args[1].clone()));
                }
                "hashset" if arity(1, diags) => return Ty::Set(Box::new(args[0].clone())),
                "pool" if arity(1, diags) => return Ty::Pool(Box::new(args[0].clone())),
                "Handle" if arity(1, diags) => return Ty::Handle(Box::new(args[0].clone())),
                // A queue between threads is zink.thread's, so it needs the import.
                "queue" if self.imports_thread(scope.file) => {
                    if arity(1, diags) {
                        return Ty::Queue(Box::new(args[0].clone()));
                    }
                    return Ty::Unknown;
                }
                "queue" => {
                    diags.push(
                        Diagnostic::error(t.span, "`queue` is a type of `zink.thread`")
                            .with_help("add `import zink.thread.*;` (STDLIB §10.3)"),
                    );
                    return Ty::Unknown;
                }
                "hashmap" | "hashset" | "pool" | "Handle" => return Ty::Unknown,
                _ => {}
            }
            if let Some(k) = BoundKind::from_name(name) {
                let help = match k {
                    BoundKind::Int => "for a type, write `i64` or `i32`",
                    BoundKind::Float => "for a type, write `f64`",
                    k if k.width().is_some() => match k.width() {
                        Some(8) => "for a type, write `i8` or `u8`",
                        Some(16) => "for a type, write `i16` or `u16`",
                        Some(32) => "for a type, write `i32`, `u32` or `f32`",
                        Some(64) => "for a type, write `i64`, `u64` or `f64`",
                        _ => "for a type, write `i128` or `u128`",
                    },
                    _ => "bounds appear only after `implements` in type parameters",
                };
                diags.push(
                    Diagnostic::error(
                        t.span,
                        format!("`{}` is a generic bound, not a type (DESIGN §10.1)", name),
                    )
                    .with_help(help),
                );
                return Ty::Unknown;
            }
            return match self.find_class(scope.file, name) {
                Lookup::Found(id) => self.class_type(id, args, t.span, under_ref, diags),
                Lookup::Unmodelled => Ty::Unknown,
                // A C struct type from an `extern import`, used through pointers.
                Lookup::NotFound
                    if self.files[scope.file]
                        .c
                        .as_ref()
                        .is_some_and(|c| c.handles.contains(name)) =>
                {
                    Ty::CHandle(name.to_string())
                }
                Lookup::NotFound => {
                    diags.push(Diagnostic::error(
                        t.span,
                        format!("unknown type `{}`", name),
                    ));
                    Ty::Unknown
                }
            };
        }
        let pkg = path.parts[..path.parts.len() - 1]
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let name = &path.parts.last().unwrap().name;
        if let Some(id) = self
            .classes
            .iter()
            .position(|c| &c.name == name && c.package == pkg)
        {
            return self.class_type(id, args, t.span, under_ref, diags);
        }
        if pkg.starts_with("zink.") && !MODELLED_PACKAGES.contains(&pkg.as_str()) {
            return Ty::Unknown;
        }
        diags.push(Diagnostic::error(
            t.span,
            format!("unknown type `{}`", path.text()),
        ));
        Ty::Unknown
    }

    fn class_type(
        &self,
        id: ClassId,
        args: Vec<Ty>,
        span: Span,
        under_ref: bool,
        diags: &mut Vec<Diagnostic>,
    ) -> Ty {
        let c = &self.classes[id];
        if c.type_params.len() != args.len() {
            let n = c.type_params.len();
            diags.push(Diagnostic::error(
                span,
                format!(
                    "`{}` takes {} type argument{}, not {}",
                    c.name,
                    n,
                    if n == 1 { "" } else { "s" },
                    args.len()
                ),
            ));
            return Ty::Unknown;
        }
        if c.kind == ClassKind::Interface && !under_ref {
            diags.push(
                Diagnostic::error(
                    span,
                    format!("`{}` is an interface, which isn't a value type", c.name),
                )
                .with_help(format!("refer to one with `{}&` (DESIGN §6.3)", c.name)),
            );
        }
        Ty::Class(id, args)
    }

    /// A type's name for messages.
    /// A value whose size isn't fixed by its type (REFERENCES §6): a frozen array with a
    /// runtime length, `T[.]` or `T[.*]`, or a class with a field that is one. Such a value
    /// is stored inline where it lives, as one run of bytes (DESIGN §3.2).
    pub fn variable_size(&self, t: &Ty) -> bool {
        self.variable_size_in(t, 0)
    }

    /// Whether a value of `t` holds a self-relative link (REFERENCES §7.2), itself or in
    /// a field it holds by value. Its links are measured from where it sits, so it is
    /// built where it is stored and never copied (L2). An array of them can be copied
    /// whole, as its links stay inside it (L1), so an array type isn't one.
    pub fn link_bearing(&self, t: &Ty) -> bool {
        self.link_bearing_in(t, 0)
    }

    fn link_bearing_in(&self, t: &Ty, depth: u32) -> bool {
        if depth > 32 {
            return false;
        }
        let Ty::Class(id, args) = t else {
            return false;
        };
        let c = &self.classes[*id];
        if !matches!(c.kind, ClassKind::Class | ClassKind::Root) {
            return false;
        }
        let map: Vec<(String, Ty)> = c
            .type_params
            .iter()
            .zip(args)
            .map(|(p, a)| (p.name.clone(), a.clone()))
            .collect();
        c.fields.iter().filter(|f| !f.is_static).any(|f| {
            f.link.is_some()
                || f.elem_link.is_some()
                || self.link_bearing_in(&f.ty.subst(&map), depth + 1)
        })
    }

    fn variable_size_in(&self, t: &Ty, depth: u32) -> bool {
        // A class can't hold itself by value; the limit only stops a runaway.
        if depth > 32 {
            return false;
        }
        match t {
            Ty::Array(_, k) => k.is_frozen() && matches!(k.cap, CapKind::None | CapKind::Varint),
            Ty::Class(id, args) => {
                let c = &self.classes[*id];
                if !matches!(c.kind, ClassKind::Class) {
                    return false;
                }
                let map: Vec<(String, Ty)> = c
                    .type_params
                    .iter()
                    .zip(args)
                    .map(|(p, a)| (p.name.clone(), a.clone()))
                    .collect();
                c.fields
                    .iter()
                    .filter(|f| !f.is_static)
                    .any(|f| self.variable_size_in(&f.ty.subst(&map), depth + 1))
            }
            _ => false,
        }
    }

    pub fn show(&self, t: &Ty) -> String {
        match t {
            Ty::Prim(p) => p.name().to_string(),
            Ty::CHandle(n) => n.clone(),
            Ty::Void => "void".into(),
            Ty::Null => "null".into(),
            Ty::IntLit { is_char: true, .. } => "a character literal".into(),
            Ty::IntLit { .. } => "an integer literal".into(),
            Ty::FloatLit => "a float literal".into(),
            Ty::Class(id, args) => {
                let c = &self.classes[*id];
                if args.is_empty() {
                    c.name.clone()
                } else {
                    format!(
                        "{}<{}>",
                        c.name,
                        args.iter()
                            .map(|a| self.show(a))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
            Ty::Param(n) => n.clone(),
            Ty::Array(e, k) => {
                let cap = match k.cap {
                    CapKind::None => String::new(),
                    // The capacity when it's a number; `k` for one given by a constant.
                    CapKind::Capped if k.size > 0 => k.size.to_string(),
                    CapKind::Capped => "k".into(),
                    CapKind::Varint => "*".into(),
                    CapKind::Chunked => "$".into(),
                };
                format!("{}[{}{}]", self.show(e), k.slots(), cap)
            }
            Ty::Slice(e) if **e == Ty::u8() => "string".into(),
            Ty::Slice(e) => format!("{}[:]", self.show(e)),
            Ty::View(e) => format!("{}[:]&", self.show(e)),
            Ty::Ref(e) => format!("{}&", self.show(e)),
            Ty::Nullable(e) => format!("{}?", self.show(e)),
            Ty::Func(ps, r) => {
                let ps = if ps.is_empty() {
                    "void".to_string()
                } else {
                    ps.iter()
                        .map(|p| self.show(p))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                format!("func({} => {})", ps, self.show(r))
            }
            Ty::Tuple(ts) => format!(
                "({})",
                ts.iter()
                    .map(|t| self.show(t))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Ty::Map(k, v) => format!("hashmap<{}, {}>", self.show(k), self.show(v)),
            Ty::Set(e) => format!("hashset<{}>", self.show(e)),
            Ty::Pool(e) => format!("pool<{}>", self.show(e)),
            Ty::Handle(e) => format!("Handle<{}>", self.show(e)),
            Ty::Queue(e) => format!("queue<{}>", self.show(e)),
            Ty::MapEntry(k, v) => {
                format!("an entry of hashmap<{}, {}>", self.show(k), self.show(v))
            }
            Ty::TypeName(t) => format!("the type {}", self.show(t)),
            Ty::Namespace(n) => (*n).to_string(),
            Ty::Unknown => "an unknown type".into(),
        }
    }
}

/// Fields that start empty and so take no constructor parameter (DESIGN §6.2).
pub fn starts_empty(t: &Ty) -> bool {
    match t {
        Ty::Array(_, k) => k.is_editable(),
        Ty::Map(..) | Ty::Set(_) | Ty::Pool(_) => true,
        _ => false,
    }
}

/// The width of a self-relative link field's offset, from its declared type: `T&<i32>` or
/// `T&<i32>?`. A pool link, `T&<u32 in arr>`, isn't one: it is kept as a plain reference.
fn self_link(t: &ast::Type) -> Option<crate::token::Prim> {
    match &t.kind {
        ast::TypeKind::Ref {
            link: Some(l), ..
        } if l.pool.is_none() => Some(l.width),
        ast::TypeKind::Nullable(inner) => self_link(inner),
        _ => None,
    }
}

/// The width of the offsets an array of self-relative links stores, from a field's
/// declared type: `T&<i32>[..~k]`. Which arrays can hold them is the checker's to say.
fn elem_link(t: &ast::Type) -> Option<crate::token::Prim> {
    match &t.kind {
        ast::TypeKind::Array { elem, .. } => self_link(elem),
        _ => None,
    }
}

/// A field's declared type without the links it may be written with: a link field,
/// `T&<i32>`, `T&<u32 in arr>` and their nullable forms, and the elements of an array of
/// self-relative links. What a link holds is a reference, and anywhere else a link is
/// an error (`resolve_quiet`).
fn without_links(t: &ast::Type) -> std::borrow::Cow<'_, ast::Type> {
    use std::borrow::Cow;
    fn bare(t: &ast::Type, pools: bool) -> Option<ast::Type> {
        match &t.kind {
            ast::TypeKind::Ref {
                inner,
                link: Some(l),
            } if pools || l.pool.is_none() => Some(ast::Type {
                kind: ast::TypeKind::Ref {
                    inner: inner.clone(),
                    link: None,
                },
                span: t.span,
            }),
            ast::TypeKind::Nullable(inner) => bare(inner, pools).map(|i| ast::Type {
                kind: ast::TypeKind::Nullable(Box::new(i)),
                span: t.span,
            }),
            _ => None,
        }
    }
    if let Some(b) = bare(t, true) {
        return Cow::Owned(b);
    }
    if let ast::TypeKind::Array { elem, slots } = &t.kind
        && let Some(e) = bare(elem, false)
    {
        return Cow::Owned(ast::Type {
            kind: ast::TypeKind::Array {
                elem: Box::new(e),
                slots: slots.clone(),
            },
            span: t.span,
        });
    }
    Cow::Borrowed(t)
}

/// A pool link field's width and array, from its declared type: `T&<u32 in arr>`.
fn pool_link(t: &ast::Type) -> Option<(crate::token::Prim, Vec<String>, Span)> {
    match &t.kind {
        ast::TypeKind::Ref {
            link: Some(ast::Link {
                width,
                pool: Some(q),
            }),
            ..
        } => Some((
            *width,
            q.parts.iter().map(|p| p.name.clone()).collect(),
            q.span,
        )),
        ast::TypeKind::Nullable(inner) => pool_link(inner),
        _ => None,
    }
}
