//! Small backtracking regular expression engine for `gkt release`.
//!
//! `tools/release.json` uses real regular expressions and the release tool
//! builds patterns from templates, so the port needs a matcher. The workspace
//! uses the standard library only, so this is a hand-written engine for the
//! constructs the release contract needs:
//!
//! * literals and escapes (`\.`, `\\`, `\"`, `\d`, `\D`, `\w`, `\W`, `\s`,
//!   `\S`, `\n`, `\t`, `\r`, `\f`, `\v` and `\` before punctuation);
//! * `.`, character classes `[0-9]`, `[a-z_]` and negated classes `[^...]`;
//! * capturing groups (group 1 and the others), non-capturing groups `(?:...)`
//!   and alternation `|` with Python's leftmost-first order;
//! * greedy and lazy `*`, `+`, `?`, `{n}`, `{n,}` and `{n,m}`;
//! * the anchors `^` and `$` in multiline mode;
//! * the negative lookahead `(?![0-9])`;
//! * `search`, `match`, `fullmatch`, `finditer`, `subn` (template with `\1`
//!   and `\g<1>` group references) and a literal replacement variant.
//!
//! Every other construct is rejected at compile time with an error instead of
//! being mis-matched: lookbehind, positive lookahead, named groups, inline
//! flags, backreferences in the pattern, possessive quantifiers and unknown
//! escapes. Matching follows Python's `re` semantics for the supported
//! constructs; the fixture table in `tests/fixtures/release/regex.json` was
//! captured from Python and is checked by the unit tests.
//!
//! `\d` and `\w` treat ASCII digits and letters as in the Python tool's
//! patterns; `\w` also accepts non-ASCII alphanumerics and `\s` non-ASCII
//! whitespace, which is close to Python's Unicode classes.

/// Maximum repetition count accepted in `{n}`, `{n,}` and `{n,m}`.
///
/// Larger counts are rejected so that unrolling a counted repetition cannot
/// exhaust memory or hang the release tool.
const MAX_REPEAT: usize = 1000;

/// A compiled regular expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regex {
    program: Program,
    groups: usize,
    multiline: bool,
}

/// One match: the whole match at index 0 and every capturing group.
#[derive(Debug, Clone)]
pub struct Match<'t> {
    text: &'t str,
    spans: Vec<Option<(usize, usize)>>,
}

impl<'t> Match<'t> {
    /// Byte offset where the match starts.
    pub fn start(&self) -> usize {
        self.spans[0].map(|span| span.0).unwrap_or(0)
    }

    /// Byte offset where the match ends.
    pub fn end(&self) -> usize {
        self.spans[0].map(|span| span.1).unwrap_or(0)
    }

    /// Byte span of the match.
    pub fn span(&self) -> (usize, usize) {
        (self.start(), self.end())
    }

    /// The matched text of group 0 or a capturing group; `None` for a group
    /// that did not participate in the match.
    pub fn group(&self, index: usize) -> Option<&'t str> {
        self.spans
            .get(index)
            .and_then(|span| *span)
            .map(|(start, end)| &self.text[start..end])
    }

    /// Number of capturing groups (excluding group 0).
    pub fn groups(&self) -> usize {
        self.spans.len().saturating_sub(1)
    }

    /// The text of the whole match.
    pub fn as_str(&self) -> &'t str {
        self.group(0).unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Program {
    insts: Vec<Inst>,
    loops: usize,
    groups: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Inst {
    Literal(char),
    Any,
    Class(Class),
    StartAnchor,
    EndAnchor,
    Save(usize),
    Split(usize, usize),
    Jump(usize),
    Mark(usize),
    Lookahead(Box<Program>),
    Match,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Class {
    negated: bool,
    items: Vec<ClassItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ClassItem {
    Char(char),
    Range(char, char),
    Digit(bool),
    Word(bool),
    Space(bool),
}

impl Class {
    fn matches(&self, ch: char) -> bool {
        let hit = self.items.iter().any(|item| match item {
            ClassItem::Char(expected) => ch == *expected,
            ClassItem::Range(start, end) => ch >= *start && ch <= *end,
            ClassItem::Digit(positive) => ch.is_ascii_digit() == *positive,
            ClassItem::Word(positive) => is_word(ch) == *positive,
            ClassItem::Space(positive) => ch.is_whitespace() == *positive,
        });
        hit != self.negated
    }
}

fn is_word(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Expr {
    Empty,
    Literal(char),
    Any,
    Class(Class),
    StartAnchor,
    EndAnchor,
    Seq(Vec<Expr>),
    Alt(Vec<Expr>),
    Group(usize, Box<Expr>),
    Repeat {
        expr: Box<Expr>,
        min: usize,
        max: Option<usize>,
        lazy: bool,
    },
    NotAhead(Box<Expr>),
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    groups: usize,
}

impl Parser {
    fn new(pattern: &str) -> Self {
        Parser {
            chars: pattern.chars().collect(),
            pos: 0,
            groups: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn parse(mut self) -> Result<(Expr, usize), String> {
        let expr = self.parse_alternation()?;
        if self.pos < self.chars.len() {
            if self.chars[self.pos] == ')' {
                return Err("unbalanced parenthesis".to_string());
            }
            return Err(format!(
                "unexpected character '{}' at position {}",
                self.chars[self.pos], self.pos
            ));
        }
        Ok((expr, self.groups))
    }

    fn parse_alternation(&mut self) -> Result<Expr, String> {
        let mut branches = vec![self.parse_sequence()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            branches.push(self.parse_sequence()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap_or(Expr::Empty))
        } else {
            Ok(Expr::Alt(branches))
        }
    }

    fn parse_sequence(&mut self) -> Result<Expr, String> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            items.push(self.parse_repeat()?);
        }
        if items.is_empty() {
            Ok(Expr::Empty)
        } else if items.len() == 1 {
            Ok(items.pop().unwrap_or(Expr::Empty))
        } else {
            Ok(Expr::Seq(items))
        }
    }

    fn parse_repeat(&mut self) -> Result<Expr, String> {
        let atom = self.parse_atom()?;
        let Some((min, max, lazy)) = self.try_parse_quantifier()? else {
            return Ok(atom);
        };
        if self.starts_quantifier() {
            return Err(format!("multiple repeat at position {}", self.pos));
        }
        Ok(Expr::Repeat {
            expr: Box::new(atom),
            min,
            max,
            lazy,
        })
    }

    fn starts_quantifier(&self) -> bool {
        match self.peek() {
            Some('*') | Some('+') | Some('?') => true,
            Some('{') => self.brace_quantifier_end(self.pos).is_some(),
            _ => false,
        }
    }

    /// Returns the position after a `{n}`, `{n,}` or `{n,m}` quantifier at
    /// `start`, or `None` when the brace does not form a valid quantifier
    /// (Python treats such a `{` as a literal).
    fn brace_quantifier_end(&self, start: usize) -> Option<usize> {
        let mut index = start + 1;
        let digits_start = index;
        while index < self.chars.len() && self.chars[index].is_ascii_digit() {
            index += 1;
        }
        if index == digits_start || index >= self.chars.len() {
            return None;
        }
        if self.chars[index] == '}' {
            return Some(index + 1);
        }
        if self.chars[index] != ',' {
            return None;
        }
        index += 1;
        while index < self.chars.len() && self.chars[index].is_ascii_digit() {
            index += 1;
        }
        if index < self.chars.len() && self.chars[index] == '}' {
            Some(index + 1)
        } else {
            None
        }
    }

    fn try_parse_quantifier(&mut self) -> Result<Option<(usize, Option<usize>, bool)>, String> {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('{') => {
                let Some(end) = self.brace_quantifier_end(self.pos) else {
                    return Ok(None);
                };
                let body: String = self.chars[self.pos + 1..end - 1].iter().collect();
                self.pos = end;
                parse_brace_body(&body)?
            }
            _ => return Ok(None),
        };
        if min > MAX_REPEAT || max.is_some_and(|value| value > MAX_REPEAT) {
            return Err(format!(
                "repetition count larger than {MAX_REPEAT} is not supported"
            ));
        }
        let lazy = if self.peek() == Some('?') {
            self.pos += 1;
            true
        } else {
            false
        };
        Ok(Some((min, max, lazy)))
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        let Some(ch) = self.peek() else {
            return Err("unexpected end of pattern".to_string());
        };
        match ch {
            '*' | '+' | '?' => Err(format!("nothing to repeat at position {}", self.pos)),
            '(' => self.parse_group(),
            '[' => self.parse_class().map(Expr::Class),
            '.' => {
                self.pos += 1;
                Ok(Expr::Any)
            }
            '^' => {
                self.pos += 1;
                Ok(Expr::StartAnchor)
            }
            '$' => {
                self.pos += 1;
                Ok(Expr::EndAnchor)
            }
            '\\' => {
                self.pos += 1;
                match self.parse_escape()? {
                    Escape::Char(literal) => Ok(Expr::Literal(literal)),
                    Escape::Class(class) => Ok(Expr::Class(class)),
                }
            }
            other => {
                self.pos += 1;
                Ok(Expr::Literal(other))
            }
        }
    }

    fn parse_group(&mut self) -> Result<Expr, String> {
        self.pos += 1; // '('
        if self.peek() == Some('?') {
            match (self.peek_at(1), self.peek_at(2)) {
                (Some(':'), _) => {
                    self.pos += 2;
                    let inner = self.parse_alternation()?;
                    self.expect_close()?;
                    Ok(inner)
                }
                (Some('!'), _) => {
                    self.pos += 2;
                    let inner = self.parse_alternation()?;
                    self.expect_close()?;
                    Ok(Expr::NotAhead(Box::new(inner)))
                }
                _ => {
                    let rest: String = self.chars[self.pos..].iter().take(3).collect();
                    Err(format!(
                        "unsupported group syntax '(?{rest}': only (?:...) and (?!...) are supported"
                    ))
                }
            }
        } else {
            self.groups += 1;
            let index = self.groups;
            let inner = self.parse_alternation()?;
            self.expect_close()?;
            Ok(Expr::Group(index, Box::new(inner)))
        }
    }

    fn expect_close(&mut self) -> Result<(), String> {
        if self.peek() == Some(')') {
            self.pos += 1;
            Ok(())
        } else {
            Err("missing ), unterminated subpattern".to_string())
        }
    }

    fn parse_escape(&mut self) -> Result<Escape, String> {
        let Some(ch) = self.peek() else {
            return Err("bad escape (end of pattern)".to_string());
        };
        self.pos += 1;
        match ch {
            'd' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Digit(true)],
            })),
            'D' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Digit(false)],
            })),
            'w' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Word(true)],
            })),
            'W' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Word(false)],
            })),
            's' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Space(true)],
            })),
            'S' => Ok(Escape::Class(Class {
                negated: false,
                items: vec![ClassItem::Space(false)],
            })),
            'n' => Ok(Escape::Char('\n')),
            't' => Ok(Escape::Char('\t')),
            'r' => Ok(Escape::Char('\r')),
            'f' => Ok(Escape::Char('\x0c')),
            'v' => Ok(Escape::Char('\x0b')),
            '0'..='9' => Err("backreferences in the pattern are not supported".to_string()),
            'b' | 'B' | 'A' | 'Z' | 'z' => {
                Err(format!("unsupported escape '\\{ch}' in the pattern"))
            }
            other if other.is_ascii_alphanumeric() => {
                Err(format!("bad escape '\\{other}' in the pattern"))
            }
            other => Ok(Escape::Char(other)),
        }
    }

    fn parse_class(&mut self) -> Result<Class, String> {
        self.pos += 1; // '['
        let mut negated = false;
        if self.peek() == Some('^') {
            negated = true;
            self.pos += 1;
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(ch) = self.peek() else {
                return Err("unterminated character class".to_string());
            };
            if ch == ']' && !first {
                self.pos += 1;
                break;
            }
            if ch == ']' && first {
                self.pos += 1;
                items.push(ClassItem::Char(']'));
                first = false;
                continue;
            }
            let atom = self.parse_class_atom()?;
            first = false;
            if let ClassAtom::Char(start) = atom {
                let is_range =
                    self.peek() == Some('-') && self.peek_at(1).is_some_and(|next| next != ']');
                if is_range {
                    self.pos += 1; // '-'
                    let end_atom = self.parse_class_atom()?;
                    match end_atom {
                        ClassAtom::Char(end) => {
                            if end < start {
                                return Err(format!("bad character range {start}-{end}"));
                            }
                            items.push(ClassItem::Range(start, end));
                        }
                        ClassAtom::Class(_) => {
                            return Err("bad character range".to_string());
                        }
                    }
                } else {
                    items.push(ClassItem::Char(start));
                }
            } else if let ClassAtom::Class(item) = atom {
                items.push(item);
            }
        }
        Ok(Class { negated, items })
    }

    fn parse_class_atom(&mut self) -> Result<ClassAtom, String> {
        let Some(ch) = self.peek() else {
            return Err("unterminated character class".to_string());
        };
        if ch == '\\' {
            self.pos += 1;
            return match self.parse_escape()? {
                Escape::Char(literal) => Ok(ClassAtom::Char(literal)),
                Escape::Class(class) => {
                    if class.negated || class.items.len() != 1 {
                        Err("unsupported character class escape".to_string())
                    } else {
                        Ok(ClassAtom::Class(class.items[0].clone()))
                    }
                }
            };
        }
        self.pos += 1;
        Ok(ClassAtom::Char(ch))
    }
}

enum Escape {
    Char(char),
    Class(Class),
}

enum ClassAtom {
    Char(char),
    Class(ClassItem),
}

fn parse_brace_body(body: &str) -> Result<(usize, Option<usize>), String> {
    let mut parts = body.splitn(2, ',');
    let first = parts.next().unwrap_or("");
    let min: usize = first
        .parse()
        .map_err(|_| format!("invalid repetition count '{{{body}}}'"))?;
    let max = match parts.next() {
        None => Some(min),
        Some("") => None,
        Some(second) => Some(
            second
                .parse::<usize>()
                .map_err(|_| format!("invalid repetition count '{{{body}}}'"))?,
        ),
    };
    if let Some(max) = max {
        if min > max {
            return Err(format!(
                "min repeat greater than max repeat in '{{{body}}}'"
            ));
        }
    }
    Ok((min, max))
}

// ---------------------------------------------------------------------------
// Compiler
// ---------------------------------------------------------------------------

struct Compiler {
    insts: Vec<Inst>,
    loops: usize,
}

impl Compiler {
    fn new() -> Self {
        Compiler {
            insts: Vec::new(),
            loops: 0,
        }
    }
}

fn compile_expr(expr: &Expr, compiler: &mut Compiler, total_groups: usize) {
    match expr {
        Expr::Empty => {}
        Expr::Literal(ch) => compiler.insts.push(Inst::Literal(*ch)),
        Expr::Any => compiler.insts.push(Inst::Any),
        Expr::Class(class) => compiler.insts.push(Inst::Class(class.clone())),
        Expr::StartAnchor => compiler.insts.push(Inst::StartAnchor),
        Expr::EndAnchor => compiler.insts.push(Inst::EndAnchor),
        Expr::Seq(items) => {
            for item in items {
                compile_expr(item, compiler, total_groups);
            }
        }
        Expr::Alt(branches) => {
            if branches.is_empty() {
                return;
            }
            let mut jump_patches = Vec::new();
            let last = branches.len() - 1;
            for (index, branch) in branches.iter().enumerate() {
                if index == last {
                    compile_expr(branch, compiler, total_groups);
                } else {
                    let split_at = compiler.insts.len();
                    compiler.insts.push(Inst::Split(0, 0));
                    let body_start = compiler.insts.len();
                    compile_expr(branch, compiler, total_groups);
                    let jump_at = compiler.insts.len();
                    compiler.insts.push(Inst::Jump(0));
                    let next = compiler.insts.len();
                    if let Inst::Split(first, second) = &mut compiler.insts[split_at] {
                        *first = body_start;
                        *second = next;
                    }
                    jump_patches.push(jump_at);
                }
            }
            let end = compiler.insts.len();
            for jump_at in jump_patches {
                if let Inst::Jump(target) = &mut compiler.insts[jump_at] {
                    *target = end;
                }
            }
        }
        Expr::Group(index, inner) => {
            compiler.insts.push(Inst::Save(2 * index));
            compile_expr(inner, compiler, total_groups);
            compiler.insts.push(Inst::Save(2 * index + 1));
        }
        Expr::Repeat {
            expr,
            min,
            max,
            lazy,
        } => {
            for _ in 0..*min {
                compile_expr(expr, compiler, total_groups);
            }
            match max {
                Some(max) => {
                    for _ in *min..*max {
                        let split_at = compiler.insts.len();
                        compiler.insts.push(Inst::Split(0, 0));
                        let body_start = compiler.insts.len();
                        compile_expr(expr, compiler, total_groups);
                        let end = compiler.insts.len();
                        if let Inst::Split(first, second) = &mut compiler.insts[split_at] {
                            if *lazy {
                                *first = end;
                                *second = body_start;
                            } else {
                                *first = body_start;
                                *second = end;
                            }
                        }
                    }
                }
                None => {
                    let split_at = compiler.insts.len();
                    compiler.insts.push(Inst::Split(0, 0));
                    let loop_id = compiler.loops;
                    compiler.loops += 1;
                    compiler.insts.push(Inst::Mark(loop_id));
                    let body_start = compiler.insts.len();
                    compile_expr(expr, compiler, total_groups);
                    compiler.insts.push(Inst::Jump(split_at));
                    let end = compiler.insts.len();
                    if let Inst::Split(first, second) = &mut compiler.insts[split_at] {
                        if *lazy {
                            *first = end;
                            *second = body_start;
                        } else {
                            *first = body_start;
                            *second = end;
                        }
                    }
                }
            }
        }
        Expr::NotAhead(inner) => {
            let mut sub = Compiler::new();
            compile_expr(inner, &mut sub, total_groups);
            sub.insts.push(Inst::Match);
            compiler.insts.push(Inst::Lookahead(Box::new(Program {
                insts: sub.insts,
                loops: sub.loops,
                groups: total_groups,
            })));
        }
    }
}

// ---------------------------------------------------------------------------
// Matcher
// ---------------------------------------------------------------------------

struct Input {
    chars: Vec<char>,
    offsets: Vec<usize>,
}

impl Input {
    fn new(text: &str) -> Self {
        let mut chars = Vec::new();
        let mut offsets = Vec::new();
        for (offset, ch) in text.char_indices() {
            offsets.push(offset);
            chars.push(ch);
        }
        offsets.push(text.len());
        Input { chars, offsets }
    }

    fn char_index_at_or_after(&self, byte_offset: usize) -> usize {
        self.offsets.partition_point(|offset| *offset < byte_offset)
    }
}

struct Frame {
    pc: usize,
    pos: usize,
    caps: Vec<Option<usize>>,
    loops: Vec<usize>,
}

fn run(
    program: &Program,
    input: &Input,
    start: usize,
    require_end: bool,
    multiline: bool,
) -> Option<Vec<Option<usize>>> {
    let length = input.chars.len();
    let mut caps = vec![None; 2 * (program.groups + 1)];
    let mut loops = vec![usize::MAX; program.loops];
    let mut pc = 0usize;
    let mut pos = start;
    let mut stack: Vec<Frame> = Vec::new();
    loop {
        let failed = match &program.insts[pc] {
            Inst::Literal(expected) => {
                if pos < length && input.chars[pos] == *expected {
                    pos += 1;
                    pc += 1;
                    false
                } else {
                    true
                }
            }
            Inst::Any => {
                if pos < length && input.chars[pos] != '\n' {
                    pos += 1;
                    pc += 1;
                    false
                } else {
                    true
                }
            }
            Inst::Class(class) => {
                if pos < length && class.matches(input.chars[pos]) {
                    pos += 1;
                    pc += 1;
                    false
                } else {
                    true
                }
            }
            Inst::StartAnchor => {
                let ok = if multiline {
                    pos == 0 || input.chars[pos - 1] == '\n'
                } else {
                    pos == 0
                };
                if ok {
                    pc += 1;
                    false
                } else {
                    true
                }
            }
            Inst::EndAnchor => {
                let ok = if multiline {
                    pos == length || input.chars[pos] == '\n'
                } else {
                    pos == length || (pos + 1 == length && input.chars[pos] == '\n')
                };
                if ok {
                    pc += 1;
                    false
                } else {
                    true
                }
            }
            Inst::Save(slot) => {
                caps[*slot] = Some(pos);
                pc += 1;
                false
            }
            Inst::Split(first, second) => {
                stack.push(Frame {
                    pc: *second,
                    pos,
                    caps: caps.clone(),
                    loops: loops.clone(),
                });
                pc = *first;
                false
            }
            Inst::Jump(target) => {
                pc = *target;
                false
            }
            Inst::Mark(loop_id) => {
                if loops[*loop_id] == pos {
                    true
                } else {
                    loops[*loop_id] = pos;
                    pc += 1;
                    false
                }
            }
            Inst::Lookahead(sub) => {
                if run(sub, input, pos, false, multiline).is_some() {
                    true
                } else {
                    pc += 1;
                    false
                }
            }
            Inst::Match => {
                if require_end && pos != length {
                    true
                } else {
                    return Some(caps);
                }
            }
        };
        if failed {
            let frame = stack.pop()?;
            pc = frame.pc;
            pos = frame.pos;
            caps = frame.caps;
            loops = frame.loops;
        }
    }
}

impl Regex {
    /// Compiles a pattern without multiline anchors.
    pub fn new(pattern: &str) -> Result<Regex, String> {
        compile(pattern, false)
    }

    /// Compiles a pattern with `^` and `$` matching at line boundaries.
    pub fn new_multiline(pattern: &str) -> Result<Regex, String> {
        compile(pattern, true)
    }

    fn match_caps(
        &self,
        input: &Input,
        start: usize,
        require_end: bool,
    ) -> Option<Vec<Option<usize>>> {
        run(&self.program, input, start, require_end, self.multiline)
    }

    fn search_caps(&self, input: &Input, start_char: usize) -> Option<(Vec<Option<usize>>, usize)> {
        for start in start_char..=input.chars.len() {
            if let Some(caps) = self.match_caps(input, start, false) {
                return Some((caps, start));
            }
        }
        None
    }

    fn build_match<'t>(&self, text: &'t str, input: &Input, caps: &[Option<usize>]) -> Match<'t> {
        let mut spans = Vec::with_capacity(self.groups + 1);
        for group in 0..=self.groups {
            let start = caps.get(2 * group).copied().flatten();
            let end = caps.get(2 * group + 1).copied().flatten();
            match (start, end) {
                (Some(start), Some(end)) => {
                    spans.push(Some((input.offsets[start], input.offsets[end])));
                }
                _ => spans.push(None),
            }
        }
        let _ = text;
        Match { text, spans }
    }

    /// Finds the leftmost match anywhere in `text`.
    pub fn search<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        let input = Input::new(text);
        let (caps, _start) = self.search_caps(&input, 0)?;
        Some(self.build_match(text, &input, &caps))
    }

    /// Finds the leftmost match starting at or after `start` (a byte offset).
    pub fn search_from<'t>(&self, text: &'t str, start: usize) -> Option<Match<'t>> {
        if start > text.len() {
            return None;
        }
        let input = Input::new(text);
        let start_char = input.char_index_at_or_after(start);
        let (caps, _match_start) = self.search_caps(&input, start_char)?;
        Some(self.build_match(text, &input, &caps))
    }

    /// Matches only at the beginning of `text` (Python's `re.match`).
    pub fn r#match<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        let input = Input::new(text);
        let caps = self.match_caps(&input, 0, false)?;
        Some(self.build_match(text, &input, &caps))
    }

    /// Matches only when the whole of `text` is consumed (Python's
    /// `re.fullmatch`).
    pub fn fullmatch<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        let input = Input::new(text);
        let caps = self.match_caps(&input, 0, true)?;
        Some(self.build_match(text, &input, &caps))
    }

    /// Whether the pattern matches anywhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        let input = Input::new(text);
        self.search_caps(&input, 0).is_some()
    }

    /// All non-overlapping matches, like Python's `re.finditer`.
    pub fn finditer<'t>(&self, text: &'t str) -> Vec<Match<'t>> {
        let input = Input::new(text);
        let length = input.chars.len();
        let mut matches = Vec::new();
        let mut pos = 0usize;
        while pos <= length {
            let Some((caps, start)) = self.search_caps(&input, pos) else {
                break;
            };
            let end = caps[1].unwrap_or(start);
            matches.push(self.build_match(text, &input, &caps));
            if start == end {
                pos = start + 1;
            } else {
                pos = end;
            }
        }
        matches
    }

    fn subn_impl<F>(&self, text: &str, mut replace: F) -> Result<(String, usize), String>
    where
        F: FnMut(&Match<'_>) -> Result<String, String>,
    {
        let input = Input::new(text);
        let length = input.chars.len();
        let mut out = String::new();
        let mut last_byte = 0usize;
        let mut pos = 0usize;
        let mut count = 0usize;
        while let Some((caps, start)) = self.search_caps(&input, pos) {
            let end = caps[1].unwrap_or(start);
            let match_object = self.build_match(text, &input, &caps);
            let match_start_byte = input.offsets[start];
            let match_end_byte = input.offsets[end];
            out.push_str(&text[last_byte..match_start_byte]);
            out.push_str(&replace(&match_object)?);
            count += 1;
            if start == end {
                if end < length {
                    let next_byte = input.offsets[end + 1];
                    out.push_str(&text[match_end_byte..next_byte]);
                    last_byte = next_byte;
                    pos = end + 1;
                } else {
                    last_byte = match_end_byte;
                    break;
                }
            } else {
                last_byte = match_end_byte;
                pos = end;
            }
        }
        out.push_str(&text[last_byte..]);
        Ok((out, count))
    }

    /// Replaces every match with a Python `re.sub` replacement template
    /// (`\1`, `\g<1>`, `\\`), returning the new text and the match count.
    pub fn subn(&self, replacement: &str, text: &str) -> Result<(String, usize), String> {
        self.subn_impl(text, |found| expand_template(replacement, found))
    }

    /// Replaces every match with a literal string (no escape processing), like
    /// `re.sub(pattern, lambda _m: replacement, text)`.
    pub fn subn_literal(&self, replacement: &str, text: &str) -> (String, usize) {
        self.subn_impl(text, |_found| Ok(replacement.to_string()))
            .unwrap_or_else(|_| (text.to_string(), 0))
    }
}

/// Compiles `pattern`; with `multiline`, `^` and `$` match at line boundaries.
pub fn compile(pattern: &str, multiline: bool) -> Result<Regex, String> {
    let (expr, groups) = Parser::new(pattern).parse()?;
    let mut compiler = Compiler::new();
    compiler.insts.push(Inst::Save(0));
    compile_expr(&expr, &mut compiler, groups);
    compiler.insts.push(Inst::Save(1));
    compiler.insts.push(Inst::Match);
    Ok(Regex {
        program: Program {
            insts: compiler.insts,
            loops: compiler.loops,
            groups,
        },
        groups,
        multiline,
    })
}

fn expand_template(template: &str, found: &Match<'_>) -> Result<String, String> {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        if chars[index] != '\\' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        index += 1;
        let Some(&next) = chars.get(index) else {
            return Err("bad escape (end of pattern)".to_string());
        };
        match next {
            'n' => {
                out.push('\n');
                index += 1;
            }
            't' => {
                out.push('\t');
                index += 1;
            }
            'r' => {
                out.push('\r');
                index += 1;
            }
            'f' => {
                out.push('\x0c');
                index += 1;
            }
            'v' => {
                out.push('\x0b');
                index += 1;
            }
            '\\' => {
                out.push('\\');
                index += 1;
            }
            'g' => {
                index += 1;
                if chars.get(index) != Some(&'<') {
                    return Err("missing < in group reference".to_string());
                }
                index += 1;
                let start = index;
                while index < chars.len() && chars[index] != '>' {
                    index += 1;
                }
                if index >= chars.len() {
                    return Err("unterminated group reference".to_string());
                }
                let digits: String = chars[start..index].iter().collect();
                index += 1;
                let group: usize = digits
                    .parse()
                    .map_err(|_| format!("bad group reference '\\g<{digits}>'"))?;
                append_group(&mut out, found, group)?;
            }
            digit @ '0'..='9' => {
                let mut number = digit.to_digit(10).unwrap_or(0) as usize;
                index += 1;
                if let Some(second) = chars.get(index).and_then(|ch| ch.to_digit(10)) {
                    number = number * 10 + second as usize;
                    index += 1;
                }
                append_group(&mut out, found, number)?;
            }
            other if other.is_ascii_alphabetic() => {
                return Err(format!("bad escape '\\{other}' in replacement"));
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    Ok(out)
}

fn append_group(out: &mut String, found: &Match<'_>, group: usize) -> Result<(), String> {
    if group > found.groups() {
        return Err(format!("invalid group reference {group}"));
    }
    if let Some(text) = found.group(group) {
        out.push_str(text);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use gkt_core::json::{self, Value};
    use std::fs;
    use std::path::PathBuf;

    fn fixture_cases() -> Vec<Value> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("release")
            .join("regex.json");
        let text =
            fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let value = json::parse(&text).expect("regex fixture json");
        value.as_array().expect("regex fixture array").to_vec()
    }

    fn match_value(text: &str, found: &Match<'_>) -> Value {
        let start_char = text[..found.start()].chars().count();
        let end_char = text[..found.end()].chars().count();
        let groups: Vec<Value> = (1..=found.groups())
            .map(|index| match found.group(index) {
                Some(group) => Value::String(group.to_string()),
                None => Value::Null,
            })
            .collect();
        Value::Object(vec![
            (
                "span".to_string(),
                Value::Array(vec![
                    Value::Number(start_char as f64),
                    Value::Number(end_char as f64),
                ]),
            ),
            (
                "full".to_string(),
                Value::String(found.group(0).unwrap_or("").to_string()),
            ),
            ("groups".to_string(), Value::Array(groups)),
        ])
    }

    fn option_match(text: &str, found: Option<Match<'_>>) -> Value {
        match found {
            Some(found) => match_value(text, &found),
            None => Value::Null,
        }
    }

    #[test]
    fn matches_python_re_on_fixture_table() {
        for case in fixture_cases() {
            let name = case.get("name").and_then(Value::as_str).expect("name");
            let pattern = case
                .get("pattern")
                .and_then(Value::as_str)
                .expect("pattern");
            let multiline = case
                .get("multiline")
                .and_then(Value::as_bool)
                .expect("multiline");
            let text = case.get("text").and_then(Value::as_str).expect("text");
            let op = case.get("op").and_then(Value::as_str).expect("op");
            let regex = compile(pattern, multiline)
                .unwrap_or_else(|error| panic!("{name}: compile {pattern:?}: {error}"));
            let expected = case.get("expected").expect("expected");
            let actual = match op {
                "search" => option_match(text, regex.search(text)),
                "match" => option_match(text, regex.r#match(text)),
                "fullmatch" => option_match(text, regex.fullmatch(text)),
                "finditer" => {
                    let matches: Vec<Value> = regex
                        .finditer(text)
                        .iter()
                        .map(|found| match_value(text, found))
                        .collect();
                    Value::Array(matches)
                }
                "subn" => {
                    let replacement = case.get("repl").and_then(Value::as_str).expect("repl");
                    let (result, count) = regex
                        .subn(replacement, text)
                        .unwrap_or_else(|error| panic!("{name}: subn: {error}"));
                    Value::Object(vec![
                        ("result".to_string(), Value::String(result)),
                        ("count".to_string(), Value::Number(count as f64)),
                    ])
                }
                other => panic!("{name}: unknown op {other}"),
            };
            assert_eq!(&actual, expected, "{name}: {op} {pattern:?} on {text:?}");
        }
    }

    #[test]
    fn rejects_invalid_and_unsupported_patterns() {
        for pattern in [
            "(",
            "[a-",
            "[]",
            "*a",
            "a**",
            "a{3,2}",
            "[z-a]",
            "(?!a",
            "(a)\\1",
            "(?<=a)b",
            "(?<!a)b",
            "(?=a)b",
            "(?P<x>a)",
            "(?i)a",
            "\\q",
            "\\b",
            "\\",
            "a{1001}",
            "a{1,1001}",
            "a?+",
        ] {
            let result = compile(pattern, false);
            let error = result.expect_err(&format!("pattern {pattern:?} must be rejected"));
            assert!(!error.is_empty(), "pattern {pattern:?} needs a message");
        }
        // Escaped punctuation and literal braces without digits are accepted.
        assert!(compile(r"\.", false).is_ok());
        assert!(compile(r"a{", false).is_ok());
        assert!(compile(r"a{,2}", false).is_ok());
    }

    #[test]
    fn subn_literal_does_not_expand_backreferences() {
        let regex = compile(r"(a)", false).expect("regex");
        let (result, count) = regex.subn_literal(r"\1", "a b");
        assert_eq!(result, r"\1 b");
        assert_eq!(count, 1);
    }
}
