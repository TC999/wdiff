//! Fluent .ftl 的受限子集：模板解析与渲染。
//!
//! 只实现 docs/ai-rules/03-i18n-ftl.md 与 ADR-0001 允许的语法：
//! 注释、key = value（含缩进续行）、变量插值 {$name}、选择
//! { $var -> [one] ... *[other] ... }、转义 \\ \{ \} \"。
//!
//! 不支持：term、attribute、消息引用、内联函数、嵌套选择。遇到时解析器
//! 返回错误，由加载器整条回退英文并警告一次，不得 panic。

use std::fmt;

/// 渲染一个变量所需的值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg<'a> {
    /// 原样输出的字符串。
    Str(&'a str),
    /// 十进制输出的整数。
    Int(i64),
}

impl Arg<'_> {
    fn render(self) -> String {
        match self {
            Arg::Str(text) => text.to_string(),
            Arg::Int(value) => value.to_string(),
        }
    }
}

/// 模板中的一个节点。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Text(String),
    Var(String),
    Select(Select),
}

/// 复数/选择块。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Select {
    pub var: String,
    pub branches: Vec<Branch>,
}

/// 一个分支，例如 [one] 或 *[other]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Branch {
    pub key: String,
    pub default: bool,
    pub nodes: Vec<Node>,
}

/// 模板解析错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TemplateError {
    pub message: String,
    pub offset: usize,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.message, self.offset)
    }
}

/// 去掉分支值首尾的空白（多行内部分隔仍保留），移除空文本节点。
fn trim_branch(mut nodes: Vec<Node>) -> Vec<Node> {
    let whitespace = [' ', '\t', '\n', '\r'];
    if let Some(Node::Text(text)) = nodes.first_mut() {
        let trimmed = text.trim_start_matches(whitespace);
        if trimmed.is_empty() {
            nodes.remove(0);
        } else {
            *text = trimmed.to_string();
        }
    }
    if let Some(Node::Text(text)) = nodes.last_mut() {
        let trimmed = text.trim_end_matches(whitespace);
        if trimmed.is_empty() {
            nodes.pop();
        } else {
            *text = trimmed.to_string();
        }
    }
    nodes
}

/// 解析一条消息的模板值。
pub(crate) fn parse_template(src: &str) -> Result<Vec<Node>, TemplateError> {
    let mut cursor = Cursor { src, pos: 0 };
    let nodes = cursor.parse_nodes(true, false, false)?;
    if cursor.pos < src.len() {
        return Err(cursor.error("unexpected trailing input"));
    }
    Ok(nodes)
}

/// 渲染模板。args 中找不到的变量原样输出 {$name}，并调用 warn 一次。
pub(crate) fn render(
    nodes: &[Node],
    args: &[(&str, Arg<'_>)],
    warn: &mut dyn FnMut(&str),
) -> String {
    let mut out = String::new();
    render_into(nodes, args, &mut out, warn);
    out
}

fn render_into(
    nodes: &[Node],
    args: &[(&str, Arg<'_>)],
    out: &mut String,
    warn: &mut dyn FnMut(&str),
) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Var(name) => match lookup(args, name) {
                Some(value) => out.push_str(&value.render()),
                None => {
                    warn(name);
                    out.push_str("{$");
                    out.push_str(name);
                    out.push('}');
                }
            },
            Node::Select(select) => {
                let value = lookup(args, &select.var);
                let selected = match value {
                    Some(Arg::Int(count)) => select.choose(count),
                    Some(Arg::Str(_)) => {
                        warn(&select.var);
                        select.default_branch()
                    }
                    None => {
                        warn(&select.var);
                        select.default_branch()
                    }
                };
                if let Some(branch) = selected {
                    render_into(&branch.nodes, args, out, warn);
                }
            }
        }
    }
}

fn lookup<'a>(args: &[(&str, Arg<'a>)], name: &str) -> Option<Arg<'a>> {
    args.iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| *value)
}

impl Select {
    /// 按 ADR-0001：整数 1 选中 [one]（若存在），否则用 *[other] 默认分支。
    ///
    /// [zero]/[few]/[many] 可被解析，但当前实现不使用；未来扩展需新 ADR。
    fn choose(&self, count: i64) -> Option<&Branch> {
        if count == 1 {
            if let Some(branch) = self.branches.iter().find(|b| b.key == "one") {
                return Some(branch);
            }
        }
        self.default_branch()
    }

    fn default_branch(&self) -> Option<&Branch> {
        self.branches.iter().find(|b| b.default)
    }
}

struct Cursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn error(&self, message: &str) -> TemplateError {
        TemplateError {
            message: message.to_string(),
            offset: self.pos,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_str(&self) -> &'a str {
        &self.src[self.pos..]
    }

    /// 返回当前字符之后第 n 个字符（n=1 表示下一个）。
    fn peek_after(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    /// 解析节点序列。
    ///
    /// allow_select 为 false 时拒绝选择块（用于分支内容，禁止嵌套）。
    /// stop_at_branch 为 true 时遇到顶层 '[' 停止（用于分支内容）。
    /// stop_at_close 为 true 时遇到顶层 '}' 停止，交由选择块消费。
    fn parse_nodes(
        &mut self,
        allow_select: bool,
        stop_at_branch: bool,
        stop_at_close: bool,
    ) -> Result<Vec<Node>, TemplateError> {
        let mut nodes = Vec::new();
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if stop_at_branch && (c == '[' || (c == '*' && self.peek_after(1) == Some('['))) {
                break;
            }
            if stop_at_close && c == '}' {
                break;
            }
            match c {
                '\\' => {
                    self.bump();
                    match self.peek() {
                        Some(next) if matches!(next, '\\' | '{' | '}' | '"') => {
                            self.bump();
                            text.push(next);
                        }
                        // ADR-0001：其他反斜杠转义按字面保留（含反斜杠本身）。
                        _ => text.push('\\'),
                    }
                }
                '{' => {
                    self.flush_text(&mut nodes, &mut text);
                    self.bump();
                    let node = self.parse_placeable(allow_select)?;
                    nodes.push(node);
                }
                '}' => {
                    return Err(self.error("unbalanced '}'"));
                }
                _ => {
                    self.bump();
                    text.push(c);
                }
            }
        }
        self.flush_text(&mut nodes, &mut text);
        Ok(nodes)
    }

    fn flush_text(&self, nodes: &mut Vec<Node>, text: &mut String) {
        if !text.is_empty() {
            nodes.push(Node::Text(std::mem::take(text)));
        }
    }

    fn parse_placeable(&mut self, allow_select: bool) -> Result<Node, TemplateError> {
        self.skip_whitespace();
        if self.peek() != Some('$') {
            return Err(self.error("unsupported placeable (only variables and simple selects)"));
        }
        self.bump();
        let name = self.parse_identifier()?;
        self.skip_whitespace();
        if self.peek_str().starts_with("->") {
            if !allow_select {
                return Err(self.error("nested selects are not supported"));
            }
            self.pos += 2;
            return self.parse_select(name);
        }
        if self.peek() != Some('}') {
            return Err(self.error("expected '}' after variable"));
        }
        self.bump();
        Ok(Node::Var(name))
    }

    fn parse_identifier(&mut self) -> Result<String, TemplateError> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.error("empty variable name"));
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_select(&mut self, var: String) -> Result<Node, TemplateError> {
        let mut branches = Vec::new();
        loop {
            self.skip_whitespace();
            let mut forced_default = false;
            if self.peek() == Some('*') && self.peek_after(1) == Some('[') {
                self.bump();
                forced_default = true;
            }
            match self.peek() {
                Some('}') => {
                    self.bump();
                    break;
                }
                Some('[') => {
                    self.bump();
                    let default = if forced_default {
                        true
                    } else if self.peek() == Some('*') {
                        self.bump();
                        true
                    } else {
                        false
                    };
                    let key_start = self.pos;
                    while let Some(c) = self.peek() {
                        if c == ']' || c.is_ascii_whitespace() {
                            break;
                        }
                        self.pos += c.len_utf8();
                    }
                    if self.pos == key_start {
                        return Err(self.error("empty variant key"));
                    }
                    let key = self.src[key_start..self.pos].to_string();
                    self.skip_whitespace();
                    if self.peek() != Some(']') {
                        return Err(self.error("expected ']' after variant key"));
                    }
                    self.bump();
                    let nodes = trim_branch(self.parse_nodes(false, true, true)?);
                    branches.push(Branch {
                        key,
                        default,
                        nodes,
                    });
                }
                Some(_) => {
                    return Err(self.error("expected variant key or '}' in select"));
                }
                None => {
                    return Err(self.error("unterminated select"));
                }
            }
        }
        if !branches.iter().any(|branch| branch.default) {
            return Err(self.error("select without default (*[other]) branch"));
        }
        Ok(Node::Select(Select { var, branches }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Result<Vec<Node>, TemplateError> {
        parse_template(src)
    }

    fn render_str(src: &str, args: &[(&str, Arg<'_>)]) -> String {
        let nodes = parse(src).expect("template should parse");
        let mut warnings = Vec::new();
        let mut warn = |name: &str| warnings.push(name.to_string());
        let text = render(&nodes, args, &mut warn);
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        text
    }

    #[test]
    fn plain_text() {
        assert_eq!(render_str("hello", &[]), "hello");
    }

    #[test]
    fn variable_substitution() {
        assert_eq!(
            render_str(
                "{$name}: {$count} words",
                &[("name", Arg::Str("a")), ("count", Arg::Int(2))]
            ),
            "a: 2 words"
        );
    }

    #[test]
    fn variable_with_spaces() {
        assert_eq!(render_str("{ $name }", &[("name", Arg::Str("x"))]), "x");
    }

    #[test]
    fn unknown_variable_is_literal_and_warns() {
        let nodes = parse("hi {$missing}!").expect("parse");
        let mut warnings = Vec::new();
        let mut warn = |name: &str| warnings.push(name.to_string());
        assert_eq!(render(&nodes, &[], &mut warn), "hi {$missing}!");
        assert_eq!(warnings, vec!["missing"]);
    }

    #[test]
    fn escapes() {
        assert_eq!(render_str(r#"\{x\} \\ "q" \n"#, &[]), r#"{x} \ "q" \n"#);
    }

    #[test]
    fn select_one_and_other() {
        let src = "{ $count ->\n  [one] one word\n *[other] many words\n}";
        assert_eq!(render_str(src, &[("count", Arg::Int(1))]), "one word");
        assert_eq!(render_str(src, &[("count", Arg::Int(2))]), "many words");
        assert_eq!(render_str(src, &[("count", Arg::Int(0))]), "many words");
    }

    #[test]
    fn select_without_one_uses_default() {
        let src = "{ $count ->\n *[other] words\n}";
        assert_eq!(render_str(src, &[("count", Arg::Int(1))]), "words");
    }

    #[test]
    fn select_branch_can_interpolate() {
        let src = "{ $count ->\n *[other] {$count} words\n}";
        assert_eq!(render_str(src, &[("count", Arg::Int(3))]), "3 words");
    }

    #[test]
    fn select_requires_default() {
        let err = parse("{ $count -> [one] x }").expect_err("must fail");
        assert!(err.message.contains("default"));
    }

    #[test]
    fn nested_select_is_rejected() {
        let err = parse("{ $a -> *[other] { $b -> *[other] x } }").expect_err("must fail");
        assert!(err.message.contains("nested"));
    }

    #[test]
    fn unsupported_placeable_is_rejected() {
        let err = parse("{ FUNC() }").expect_err("must fail");
        assert!(err.message.contains("unsupported"));
    }

    #[test]
    fn unbalanced_brace_is_rejected() {
        let err = parse("a } b").expect_err("must fail");
        assert!(err.message.contains("unbalanced"));
    }

    #[test]
    fn term_syntax_is_rejected() {
        let err = parse("{$name -term}").expect_err("must fail");
        assert!(err.message.contains("expected '}'"));
    }

    #[test]
    fn non_numeric_select_falls_back_to_default_with_warning() {
        let src = "{ $count ->\n  [one] one\n *[other] many\n}";
        let nodes = parse(src).expect("parse");
        let mut warnings = Vec::new();
        let mut warn = |name: &str| warnings.push(name.to_string());
        assert_eq!(
            render(&nodes, &[("count", Arg::Str("x"))], &mut warn),
            "many"
        );
        assert_eq!(warnings, vec!["count"]);
    }
}
