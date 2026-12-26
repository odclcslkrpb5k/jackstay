//! The text yet to be read, and the parts of TOML with no structure: blanks, comments, strings.

use crate::Error;

/// What is wrong, at a byte offset into the text.
pub(crate) struct Problem {
    offset: usize,
    reason: &'static str,
    unsupported: bool,
}

impl Problem {
    pub(crate) fn at(offset: usize, reason: &'static str) -> Self {
        Problem { offset, reason, unsupported: false }
    }

    pub(crate) fn unsupported(offset: usize, reason: &'static str) -> Self {
        Problem { offset, reason, unsupported: true }
    }

    /// The error, with the line and column of the offset in `text`.
    pub(crate) fn place(self, text: &str) -> Error {
        let before = text.get(..self.offset).unwrap_or(text);
        let before = before.strip_prefix('\u{feff}').unwrap_or(before);
        let line = before.rsplit('\n').next().unwrap_or(before);
        Error {
            line: before.matches('\n').count().saturating_add(1),
            column: line.chars().count().saturating_add(1),
            reason: self.reason,
            unsupported: self.unsupported,
        }
    }
}

/// What a comment or a string may hold as it is: no control character but the tab.
fn printable(c: char) -> bool {
    c == '\t' || !c.is_ascii_control()
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Every read is of what is left, and takes it off the front.
pub(crate) struct Reader<'a> {
    len: usize,
    rest: &'a str,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Reader { len: text.len(), rest: text }
    }

    /// The byte offset reached.
    pub(crate) fn at(&self) -> usize {
        self.len.saturating_sub(self.rest.len())
    }

    pub(crate) fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    pub(crate) fn next(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next();
        self.rest = chars.as_str();
        c
    }

    /// Takes `s` if it is next.
    pub(crate) fn eat(&mut self, s: &str) -> bool {
        match self.rest.strip_prefix(s) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    pub(crate) fn expect(&mut self, s: &str, reason: &'static str) -> Result<(), Problem> {
        if self.eat(s) { Ok(()) } else { Err(self.problem(reason)) }
    }

    pub(crate) fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let end = self.rest.find(|c| !wanted(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at_checked(end).unwrap_or((self.rest, ""));
        self.rest = rest;
        taken
    }

    fn problem(&self, reason: &'static str) -> Problem {
        Problem::at(self.at(), reason)
    }

    fn newline(&mut self) -> bool {
        self.eat("\n") || self.eat("\r\n")
    }

    /// Spaces and tabs.
    pub(crate) fn blanks(&mut self) {
        self.take_while(blank);
    }

    fn comment(&mut self) {
        if self.eat("#") {
            self.take_while(printable);
        }
    }

    /// The rest of a line with nothing more on it but a comment.
    pub(crate) fn end_of_line(&mut self) -> Result<(), Problem> {
        self.blanks();
        self.comment();
        if self.rest.is_empty() || self.newline() {
            Ok(())
        } else {
            Err(self.problem("expected the end of the line"))
        }
    }

    /// Blanks, comments and newlines, as many as there are.
    pub(crate) fn blank_lines(&mut self) -> Result<(), Problem> {
        loop {
            self.blanks();
            if self.peek() == Some('#') {
                self.end_of_line()?;
            } else if !self.newline() {
                return Ok(());
            }
        }
    }

    /// `"…"`, on one line, with escapes.
    pub(crate) fn basic_string(&mut self) -> Result<String, Problem> {
        self.expect("\"", "expected a quote")?;
        let mut out = String::new();
        loop {
            out.push_str(self.take_while(|c| printable(c) && c != '"' && c != '\\'));
            if self.eat("\"") {
                return Ok(out);
            }
            if self.peek() != Some('\\') {
                return Err(self.unclosed());
            }
            out.push(self.escape()?);
        }
    }

    /// `'…'`, on one line, as it is.
    pub(crate) fn literal_string(&mut self) -> Result<String, Problem> {
        self.expect("'", "expected a quote")?;
        let text = self.take_while(|c| printable(c) && c != '\'');
        if self.eat("'") { Ok(text.to_owned()) } else { Err(self.unclosed()) }
    }

    /// The rest of `"""…"""`: a newline right after the opening is not part of it, and a backslash
    /// at the end of a line takes away everything blank after it.
    pub(crate) fn multi_line_basic(&mut self) -> Result<String, Problem> {
        self.newline();
        let mut out = String::new();
        loop {
            out.push_str(self.take_while(|c| printable(c) && c != '"' && c != '\\'));
            match self.peek() {
                Some('"') => {
                    if self.quotes('"', &mut out) {
                        return Ok(out);
                    }
                }
                Some('\\') => {
                    let mut ahead = Reader { len: self.len, rest: self.rest };
                    ahead.next();
                    ahead.blanks();
                    if ahead.newline() {
                        while {
                            ahead.blanks();
                            ahead.newline()
                        } {}
                        self.rest = ahead.rest;
                    } else {
                        out.push(self.escape()?);
                    }
                }
                _ => self.line_break(&mut out)?,
            }
        }
    }

    /// The rest of `'''…'''`, as it is but for a newline right after the opening.
    pub(crate) fn multi_line_literal(&mut self) -> Result<String, Problem> {
        self.newline();
        let mut out = String::new();
        loop {
            out.push_str(self.take_while(|c| printable(c) && c != '\''));
            if self.peek() != Some('\'') {
                self.line_break(&mut out)?;
            } else if self.quotes('\'', &mut out) {
                return Ok(out);
            }
        }
    }

    /// Quotes in a string that three end: up to two right before those belong to it. Says whether
    /// it ended.
    fn quotes(&mut self, quote: char, out: &mut String) -> bool {
        let mut run: usize = 0;
        while run < 5 && self.peek() == Some(quote) {
            self.next();
            run = run.saturating_add(1);
        }
        let ended = run >= 3;
        let kept = if ended { run.saturating_sub(3) } else { run };
        out.extend(std::iter::repeat_n(quote, kept));
        ended
    }

    /// A newline inside a string, kept as it is written.
    fn line_break(&mut self, out: &mut String) -> Result<(), Problem> {
        if self.eat("\n") {
            out.push('\n');
        } else if self.eat("\r\n") {
            out.push_str("\r\n");
        } else {
            return Err(self.unclosed());
        }
        Ok(())
    }

    /// Why a string stops here.
    fn unclosed(&self) -> Problem {
        self.problem(match self.peek() {
            None | Some('\r' | '\n') => "the string is not closed",
            Some(_) => "a control character, which a string holds only as an escape",
        })
    }

    /// A backslash and what it stands for.
    fn escape(&mut self) -> Result<char, Problem> {
        let start = self.at();
        let bad = || Problem::at(start, "not an escape TOML has (a backslash is written \\\\)");
        self.next();
        let digits = match self.next().ok_or_else(bad)? {
            'b' => return Ok('\u{8}'),
            'e' => return Ok('\u{1b}'),
            'f' => return Ok('\u{c}'),
            'n' => return Ok('\n'),
            'r' => return Ok('\r'),
            't' => return Ok('\t'),
            c @ ('"' | '\\') => return Ok(c),
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => return Err(bad()),
        };
        let mut code: u32 = 0;
        for _ in 0..digits {
            let digit = self.next().and_then(|c| c.to_digit(16)).ok_or_else(bad)?;
            // Eight digits at most, so nothing is shifted out.
            code = (code << 4) | digit;
        }
        char::from_u32(code).ok_or_else(bad)
    }
}
