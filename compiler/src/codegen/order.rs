//! Left-to-right evaluation (DESIGN §9.6). C leaves the order of a call's arguments, and
//! of most operands, unspecified, so where it could show, each operand but the last is
//! held in a temporary of its own, in order, inside a statement expression at the
//! expression's own place: `pair(next(), next())` is
//! `({ __auto_type _o1 = next(); pair(_o1, next()); })`.

use super::*;

/// What an operand's place in the order can matter to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Operand {
    /// Nothing can change it, and it does nothing: a literal, a constant, `this`, or the
    /// address of a local.
    Fixed,
    /// It reads what something else could change, and does nothing itself.
    Quiet,
    /// It can stop the program, with an index, a division or a checked operation, and
    /// does nothing else.
    Stops,
    /// It can change something: a call, an assignment, an increment, a removal.
    Acts,
}

impl<'p, 'a> Gen<'p, 'a> {
    /// What `e`'s place in the order can matter to. Only what's written is looked at: a
    /// call `Acts` whatever it does.
    pub(super) fn operand(&self, e: &Expr) -> Operand {
        use Operand::*;
        let e = self.desugared(e);
        let all = |me: &Self, xs: &[&Expr]| xs.iter().map(|x| me.operand(x)).max().unwrap_or(Fixed);
        match &e.kind {
            E::Int { .. } | E::Float { .. } | E::Char(_) | E::Bool(_) | E::Null => Fixed,
            E::PrimMember { .. } | E::This => Fixed,
            E::Str(parts) if parts.iter().all(|p| matches!(p, StrPart::Text(_))) => Fixed,
            E::Ident(_) => match self.facts.names.get(&key(e.span)) {
                Some(NameRes::CConst(_)) => Fixed,
                _ => Quiet,
            },
            E::Paren(x) => self.operand(x),
            E::Member { expr: base, .. } => match settle(&self.ty(base)) {
                Ty::TypeName(t) => match settle(&t) {
                    Ty::Class(c, _) if self.prog.classes[c].kind == ClassKind::Enum => Fixed,
                    _ => Quiet,
                },
                _ => self.operand(base).max(Quiet),
            },
            E::Unary {
                op: UnaryOp::Plus | UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot,
                expr,
            } => self.operand(expr),
            E::Binary { op, lhs, rhs } => match op {
                BinOp::InsertEnd | BinOp::InsertFront | BinOp::InsertCursor => Acts,
                BinOp::Div | BinOp::Rem | BinOp::CheckAdd | BinOp::CheckSub | BinOp::CheckMul => {
                    all(self, &[lhs, rhs]).max(Stops)
                }
                _ => all(self, &[lhs, rhs]),
            },
            E::Index { expr, index, .. } => all(self, &[expr, index]).max(Stops),
            E::Slice { expr, lo, hi } => {
                let mut xs: Vec<&Expr> = vec![expr];
                xs.extend([lo, hi].into_iter().flatten().map(|b| &*b.expr));
                all(self, &xs).max(Stops)
            }
            E::Cond { cond, then, els } => all(self, &[cond, then, els]),
            E::Cast { mode, expr, .. } => match (mode, self.operand(expr)) {
                (_, Fixed) => Fixed,
                (ast::CastMode::Checked, o) => o.max(Stops),
                (_, o) => o,
            },
            E::InstanceOf {
                expr, bind: None, ..
            } => self.operand(expr),
            E::ArrayLit(xs) | E::Tuple(xs) => {
                let xs: Vec<&Expr> = xs.iter().collect();
                all(self, &xs).max(Quiet)
            }
            E::Lambda { .. } => Quiet,
            _ => Acts,
        }
    }

    /// Whether operands of these kinds could show their order: one changes something and
    /// another isn't `Fixed`, or two could stop the program, which would then say which.
    pub(super) fn order_shows(kinds: &[Operand]) -> bool {
        let live = kinds.iter().filter(|&&o| o != Operand::Fixed).count();
        let loud = kinds.iter().filter(|&&o| o >= Operand::Stops).count();
        (kinds.contains(&Operand::Acts) && live >= 2) || loud >= 2
    }

    /// The operand a call's receiver is: the address of a local or of `this`'s field
    /// can't change, so it's `Fixed`.
    pub(super) fn receiver_operand(&self, base: &Expr, bt: &Ty) -> Operand {
        if !is_ref(bt) && self.fixed_place(base) {
            Operand::Fixed
        } else {
            self.operand(base)
        }
    }

    /// Whether `e` is a place whose address can't change while the statement runs: a
    /// local, a field, `this`, or a field of one, reached without an index or a reference.
    pub(super) fn fixed_place(&self, e: &Expr) -> bool {
        match &e.kind {
            E::This => true,
            E::Paren(x) => self.fixed_place(x),
            E::Ident(_) => {
                matches!(
                    self.facts.names.get(&key(e.span)),
                    Some(NameRes::Local(_) | NameRes::Field(..))
                ) && !is_ref(&self.ty(e))
                    && self.is_place(e)
            }
            E::Member { expr: base, .. } => {
                !is_ref(&self.ty(base))
                    && !matches!(settle(&self.ty(base)), Ty::TypeName(_) | Ty::Namespace(_))
                    && self.is_place(e)
                    && self.fixed_place(base)
            }
            _ => false,
        }
    }

    /// Holds operands in temporaries so they run in order (DESIGN §9.6), given each one's
    /// C and what its place in the order can matter to; any past the end of `kinds` are
    /// `Fixed`. When the order could show (`order_shows`), each that isn't `Fixed`, but
    /// the last, is held: its C is replaced by the temporary's name. Gives the
    /// declarations, in order, to put ahead of the code that uses the operands, with
    /// `held`.
    pub(super) fn in_order(&mut self, codes: &mut [String], kinds: &[Operand]) -> String {
        let mut pre = String::new();
        if !Self::order_shows(kinds) {
            return pre;
        }
        let live: Vec<usize> = (0..codes.len())
            .filter(|&k| kinds.get(k).is_some_and(|&o| o != Operand::Fixed))
            .collect();
        if let Some((_, first)) = live.split_last() {
            for &k in first {
                let t = self.tmp("o");
                let _ = write!(pre, "__auto_type {} = {}; ", t, codes[k]);
                codes[k] = t;
            }
        }
        pre
    }
}

impl<'p, 'a> Gen<'p, 'a> {
    /// A binary operator's operands, as types `lt` and `rt`, in order: the left one is
    /// held when that matters, by a declaration added to `order_pre`.
    pub(super) fn both(&mut self, l: &Expr, lt: &Ty, r: &Expr, rt: &Ty) -> (String, String) {
        let mut ops = vec![self.expr(l, lt), self.expr(r, rt)];
        let kinds = [self.operand(l), self.operand(r)];
        let pre = self.in_order(&mut ops, &kinds);
        self.order_pre.push_str(&pre);
        let b = ops.pop().unwrap_or_default();
        let a = ops.pop().unwrap_or_default();
        (a, b)
    }
}

impl<'p, 'a> Gen<'p, 'a> {
    /// `target = value` when the order of their parts could show (DESIGN §9.6): the
    /// place's parts, then the value, then the checks and the write. An element's index is
    /// checked against the length the array has when it's written, so `xs[3] = xs.pop()`
    /// stops. None when the plain C is in order already.
    pub(super) fn assign_in_order(
        &mut self,
        target: &Expr,
        value: &Expr,
        span: Span,
    ) -> Option<String> {
        let tt = settle(self.ty(target).unref());
        if self.vs_class(&tt) || on_stack(&tt) {
            return None;
        }
        let vk = self.operand(value);
        let tk = if self.fixed_place(target) {
            Operand::Fixed
        } else {
            self.operand(target)
        };
        if !Self::order_shows(&[tk, vk]) {
            return None;
        }
        if let Some((pre, place)) = self.held_place(target) {
            let v = self.expr(value, &tt);
            let t = self.tmp("av");
            return Some(format!(
                "({{ {}__auto_type {} = {}; {} = {}; }})",
                pre, t, v, place, t
            ));
        }
        let (p, pt) = self.place(target);
        let ct = self.cty(&pt, span);
        let ptr = self.update_ptr(&ct, &p);
        let v = self.expr(value, &pt);
        Some(format!("({{ {} *_p = {}; }})", ptr, v))
    }

    /// The place `e` with what it's found from held in order (DESIGN §9.6): its root,
    /// when that isn't a variable, then each index on its path. Each index is checked
    /// where the place's C is used, against the length its array has then. Gives the
    /// declarations and the place's C, or None when no index is on its path.
    pub(super) fn held_place(&mut self, e: &Expr) -> Option<(String, String)> {
        let mut path = Vec::new();
        let mut at = e;
        loop {
            match &at.kind {
                E::Paren(x) => at = x,
                E::Index { expr: base, .. } => {
                    if self.link_array(base).is_some() {
                        return None;
                    }
                    path.push(at);
                    at = base;
                }
                E::Member { expr: base, .. }
                    if self.is_place(at)
                        && !is_ref(&self.ty(base))
                        && !matches!(
                            settle(&self.ty(base)),
                            Ty::TypeName(_) | Ty::Namespace(_)
                        ) =>
                {
                    at = base
                }
                _ => break,
            }
        }
        if path.is_empty() {
            return None;
        }
        let variable =
            self.fixed_place(at) || (matches!(at.kind, E::Ident(_)) && is_ref(&self.ty(at)));
        if !variable && !self.is_place(at) && !is_ref(&self.ty(at)) {
            return None;
        }
        let saved = std::mem::take(&mut self.held_ops);
        let mut pre = String::new();
        if !variable {
            self.hold_rv(at, true, &mut pre);
        }
        for ix in path.iter().rev() {
            let E::Index {
                expr: base,
                mode,
                index,
            } = &ix.kind
            else {
                continue;
            };
            let it = settle(self.ty(index).unref());
            let raw = self.expr(index, &it);
            let t = self.tmp("ai");
            let _ = write!(pre, "__auto_type {} = {}; ", t, raw);
            let (el, et) = self.index_at(base, None, *mode, &t, index, ix.span);
            self.held_ops.insert(key(ix.span), (el, et, false));
        }
        let (place, _) = self.place(e);
        self.held_ops = saved;
        Some((pre, place))
    }
}

impl<'p, 'a> Gen<'p, 'a> {
    /// A built-in's call with its receiver and arguments in order (DESIGN §9.6). Each
    /// built-in makes its own C from them, so those to hold are generated first, and
    /// `expr` and `rv` give the temporaries for them while the built-in is made. When it
    /// made one some other way, which would run it twice, it's made again as before.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn builtin_in_order(
        &mut self,
        e: &Expr,
        callee: &Expr,
        name: &str,
        args: &[ast::Arg],
        params: &[Ty],
        ret: Ty,
        into: Option<String>,
    ) -> CallOut {
        let mut ops: Vec<&Expr> = Vec::new();
        let mut kinds = Vec::new();
        if let E::Member { expr: recv, .. } = &callee.kind {
            let rt = settle(&self.ty(recv));
            if !matches!(rt, Ty::TypeName(_) | Ty::Namespace(_)) {
                ops.push(recv);
                kinds.push(self.receiver_operand(recv, &rt));
            }
        }
        for a in args {
            ops.push(&a.expr);
            kinds.push(match strip_paren(&a.expr).kind {
                // A lambda is inlined where the built-in uses it.
                E::Lambda { .. } => Operand::Fixed,
                _ => self.operand(&a.expr),
            });
        }
        let live: Vec<usize> = (0..ops.len())
            .filter(|&k| kinds[k] != Operand::Fixed)
            .collect();
        let hold = match live.split_last() {
            Some((_, first)) if Self::order_shows(&kinds) => first.to_vec(),
            _ => Vec::new(),
        };
        if hold.is_empty() || !hold.iter().all(|&k| self.holdable(ops[k])) {
            return self.builtin_inner(e, callee, name, args, params, ret, into);
        }
        // What to put back if the built-in is made again.
        let (out, errs, reported) = (self.out.len(), self.errs.len(), self.reported.clone());
        let mut pre = String::new();
        let saved = std::mem::take(&mut self.held_ops);
        let recv = usize::from(ops.len() > args.len());
        for &k in &hold {
            // The receiver, and an argument for a `&` parameter, are held by their
            // address, so the built-in changes the original; any other argument by its
            // value, as it is now.
            let by_address = k < recv || params.get(k - recv).is_some_and(is_ref);
            self.hold_rv(ops[k], by_address, &mut pre);
        }
        let c = self.builtin_inner(e, callee, name, args, params, ret.clone(), into.clone());
        let holds = std::mem::replace(&mut self.held_ops, saved);
        let read: HashSet<&String> = holds
            .values()
            .filter(|(_, _, r)| *r)
            .map(|(c, _, _)| c)
            .collect();
        if holds.values().all(|(c, _, _)| read.contains(c)) {
            return CallOut {
                code: held(&pre, c.code),
                ..c
            };
        }
        self.out.truncate(out);
        self.errs.truncate(errs);
        self.reported = reported;
        self.builtin_inner(e, callee, name, args, params, ret, into)
    }

    /// Holds `x` for `rv` and `expr` to give while `held_ops` is in force: by its address
    /// when it's a place and `by_address` says so, or when it's a variable-size record,
    /// whose bytes go past its struct; otherwise by its value, as it is now. A reference
    /// is held as the address it holds, or as the value there.
    pub(super) fn hold_rv(&mut self, x: &Expr, by_address: bool, pre: &mut String) {
        let (code, t) = self.rv(x);
        let v = self.tmp("o");
        let (read, t) = match t {
            Ty::Ref(r) if !by_address && !self.vs_class(&r) => {
                let _ = write!(pre, "__auto_type {} = (*{}); ", v, code);
                (v, *r)
            }
            t if !is_ref(&t) && ((by_address && self.is_place(x)) || self.vs_class(&t)) => {
                let _ = write!(pre, "__auto_type {} = &({}); ", v, code);
                (format!("(*{})", v), t)
            }
            t => {
                let _ = write!(pre, "__auto_type {} = {}; ", v, code);
                (v, t)
            }
        };
        let mut at = x;
        loop {
            self.held_ops
                .insert(key(at.span), (read.clone(), t.clone(), false));
            match &at.kind {
                E::Paren(y) => at = y,
                _ => break,
            }
        }
    }

    /// `base[lo:hi]` when a bound does something, as `xs[1:xs.pop()]`: the array's
    /// address, then the bounds, and only then its length is read and the bounds checked
    /// (DESIGN §9.6). None when the plain C is in order already.
    pub(super) fn slice_in_order(
        &mut self,
        base: &Expr,
        lo: Option<&ast::Bound>,
        hi: Option<&ast::Bound>,
        span: Span,
    ) -> Option<(String, Ty)> {
        let bounds: Vec<&Expr> = [lo, hi].into_iter().flatten().map(|b| &*b.expr).collect();
        if !bounds.iter().any(|b| self.operand(b) == Operand::Acts)
            || !(self.is_place(base) || is_ref(&self.ty(base)))
        {
            return None;
        }
        let saved = std::mem::take(&mut self.held_ops);
        let mut pre = String::new();
        if !self.fixed_place(base) {
            self.hold_rv(base, true, &mut pre);
        }
        for b in bounds {
            self.hold_rv(b, false, &mut pre);
        }
        let (code, t) = self.slice_of(base, lo, hi, span);
        self.held_ops = saved;
        Some((held(&pre, code), t))
    }

    /// Whether `e` can be held for a built-in: `rv` makes it as `expr` would.
    fn holdable(&self, e: &Expr) -> bool {
        let x = strip_paren(e);
        !self.is_text(x)
            && settle(&self.ty(x)) != Ty::Void
            && match &x.kind {
                E::Binary { op, .. } => !matches!(
                    op,
                    BinOp::InsertEnd | BinOp::InsertFront | BinOp::InsertCursor
                ),
                E::Ident(_)
                | E::This
                | E::Member { .. }
                | E::Index { .. }
                | E::Slice { .. }
                | E::Call { .. }
                | E::Unary { .. }
                | E::Cast { .. }
                | E::Postfix { .. } => true,
                _ => false,
            }
    }

    /// The temporary holding `e` for the built-in being made, if it's held.
    pub(super) fn held_op(&mut self, e: &Expr) -> Option<(String, Ty)> {
        if self.held_ops.is_empty() {
            return None;
        }
        let h = self.held_ops.get_mut(&key(e.span))?;
        h.2 = true;
        Some((h.0.clone(), h.1.clone()))
    }
}

/// `code`, run after the declarations `pre` that `in_order` gave.
pub(super) fn held(pre: &str, code: String) -> String {
    if pre.is_empty() {
        code
    } else {
        format!("({{ {}{}; }})", pre, code)
    }
}
