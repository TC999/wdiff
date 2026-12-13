//! GNU getopt_long 的兼容解析器（手写，仅依赖 std）。
//!
//! 上游四个程序都通过 getopt_long 解析参数，行为细节（短选项聚合、
//! 长选项唯一前缀缩写、可选/必需参数、-- 终止、非选项重排）会直接
//! 影响错误文案与退出码，因此这里按 glibc 语义复刻，而不是使用
//! std::env::args 手工扫描。
//!
//! 与 C 的差异仅限表示层：解析结果是结构化的 OptMatch / OptError，
//! 错误文案由 OptError::message 按 glibc 的英文原文生成，程序可再交给
//! i18n 层翻译。C 版通过 flag 指针写全局变量，这里用 OptMatch::flag
//! 返回待写入的值。
//!
//! 上游未使用 getopt 的 '-'（RETURN_IN_ORDER）模式；本模块不支持该模式。
//!
//! 对应上游调用点：
//! - upstream/wdiff-1.2.3/src/wdiff.c:1320
//! - upstream/wdiff-1.2.3/src/mdiff.c:4026
//! - upstream/wdiff-1.2.3/src/unify.c:342
//! - upstream/wdiff-1.2.3/src/wdiff2.c:235

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};

/// 长选项是否携带参数，对应 C 的 no_argument / required_argument / optional_argument。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgKind {
    /// 不接受参数；出现 --name=value 是错误。
    None,
    /// 必须带参数；参数可来自 '=' 或下一个 argv。
    Required,
    /// 可选参数；参数只能来自 '=' 形式（短选项为紧跟的同一簇字符）。
    Optional,
}

/// 一个长选项的定义，对应 C 的 struct option。
///
/// flag 为 None 时匹配返回 val；为 Some(value) 时匹配返回
/// OptMatch::val == 0，并让 OptMatch::flag 携带 value
/// （C 版写 *flag = val）。
#[derive(Clone, Copy, Debug)]
pub struct LongOption {
    /// 长选项名，不含前导 --。
    pub name: &'static str,
    /// 参数类型。
    pub arg: ArgKind,
    /// 对应 C 的 flag；Some(v) 时 val 被忽略。
    pub flag: Option<i32>,
    /// 对应 C 的 val（短选项字符码或程序自定义整数）。
    pub val: i32,
}

impl LongOption {
    /// 构造一个普通长选项（C 中 flag == NULL）。
    pub const fn new(name: &'static str, arg: ArgKind, val: i32) -> Self {
        Self {
            name,
            arg,
            flag: None,
            val,
        }
    }

    /// 构造一个通过 flag 回写长选项（C 中 flag != NULL）。
    pub const fn with_flag(name: &'static str, arg: ArgKind, value: i32) -> Self {
        Self {
            name,
            arg,
            flag: Some(value),
            val: 0,
        }
    }
}

/// 一次成功匹配。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptMatch {
    /// 短选项字符码，或长选项的 val；flag 模式时为 0。
    pub val: i32,
    /// 参数；ArgKind::None 时恒为 None。
    pub arg: Option<OsString>,
    /// 命中的长选项名；短选项为 None。
    pub name: Option<&'static str>,
    /// 长选项 flag 模式下待写入的值。
    pub flag: Option<i32>,
}

impl OptMatch {
    fn short(val: u8) -> Self {
        Self {
            val: i32::from(val),
            arg: None,
            name: None,
            flag: None,
        }
    }
}

/// 解析错误，对应用户可感知的 getopt_long 报错。
///
/// 程序通常把 OptError::message 写入 stderr，然后 usage(2)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptError {
    /// -x 中的未知短选项。
    UnknownShort(char),
    /// 短选项缺少必需参数。
    MissingShortArg(char),
    /// 未知长选项；字符串保留原始 argv 项（含 =value）。
    UnknownLong(String),
    /// 长选项缺少必需参数（参数为长选项名）。
    MissingLongArg(&'static str),
    /// 不接受参数的长选项带了 =value（参数为长选项名）。
    UnexpectedLongArg(&'static str),
    /// 长选项前缀有歧义。
    AmbiguousLong {
        given: String,
        candidates: Vec<&'static str>,
    },
}

impl OptError {
    /// 按 glibc 的英文原文生成报错文本（术语保持原文，供 i18n 层翻译）。
    ///
    /// 文本格式与 glibc 2.39 一致；golden 对拍若发现差异，以 C 版实际输出为准。
    pub fn message(&self, program_name: &str) -> String {
        match self {
            OptError::UnknownShort(c) => {
                format!("{program_name}: invalid option -- '{c}'\n")
            }
            OptError::MissingShortArg(c) => {
                format!("{program_name}: option requires an argument -- '{c}'\n")
            }
            OptError::UnknownLong(raw) => {
                format!("{program_name}: unrecognized option '{raw}'\n")
            }
            OptError::MissingLongArg(name) => {
                format!("{program_name}: option '--{name}' requires an argument\n")
            }
            OptError::UnexpectedLongArg(name) => {
                format!("{program_name}: option '--{name}' doesn't allow an argument\n")
            }
            OptError::AmbiguousLong { given, candidates } => {
                let mut text =
                    format!("{program_name}: option '--{given}' is ambiguous; possibilities:");
                for name in candidates {
                    text.push_str(&format!(" '--{name}'"));
                }
                text.push('\n');
                text
            }
        }
    }
}

/// 短选项串里的一项。
struct ShortSpec {
    byte: u8,
    arg: ArgKind,
}

/// 解析 getopt_long 的短选项串。
///
/// 支持 glibc 的前导 '+'（遇到非选项即停止）与 ':'（缺参时返回 ':' 的
/// 调用约定由上层处理；上游未使用）。上游都未使用前导 '-' 模式。
fn parse_short_specs(optstring: &str) -> (Vec<ShortSpec>, bool) {
    let bytes = optstring.as_bytes();
    let mut pos = 0;
    let mut plus = false;
    while let Some(&b) = bytes.get(pos) {
        match b {
            b'+' => {
                plus = true;
                pos += 1;
            }
            b':' => {
                // 前导 ':' 只影响缺参时的返回值；本模块始终返回结构化错误，
                // 由调用方决定文案，因此这里跳过。
                pos += 1;
            }
            _ => break,
        }
    }
    let mut specs = Vec::new();
    while let Some(&b) = bytes.get(pos) {
        pos += 1;
        let arg = match bytes.get(pos) {
            Some(b':') => {
                pos += 1;
                if bytes.get(pos) == Some(&b':') {
                    pos += 1;
                    ArgKind::Optional
                } else {
                    ArgKind::Required
                }
            }
            _ => ArgKind::None,
        };
        specs.push(ShortSpec { byte: b, arg });
    }
    (specs, plus)
}

/// 一个短选项簇的读取位置（指向尚未处理的字符）。
struct Cluster {
    argv_index: usize,
    offset: usize,
}

/// 命令行解析器，语义对齐 glibc getopt_long。
///
/// 用法：
///
/// ```text
/// let argv: Vec<OsString> = std::env::args_os().collect();
/// let mut parser = Parser::new(&argv, "abc:", LONG_OPTIONS);
/// while let Some(item) = parser.next() {
///     match item {
///         Ok(m) => { /* 处理 */ }
///         Err(e) => { /* e.message("wdiff") */ }
///     }
/// }
/// for operand in parser.operands() { /* ... */ }
/// ```
pub struct Parser<'a> {
    argv: &'a [OsString],
    shorts: Vec<ShortSpec>,
    long: &'a [LongOption],
    index: usize,
    ended: bool,
    posixly_correct: bool,
    cluster: Option<Cluster>,
    operands: Vec<&'a OsStr>,
}

impl<'a> Parser<'a> {
    /// 按环境创建解析器；POSIXLY_CORRECT 存在时采用 POSIX 停止规则。
    pub fn new(argv: &'a [OsString], optstring: &str, long: &'a [LongOption]) -> Self {
        let posixly_correct = std::env::var_os("POSIXLY_CORRECT").is_some();
        Self::with_posixly_correct(argv, optstring, long, posixly_correct)
    }

    /// 显式指定 POSIX 停止规则（测试与不受环境影响的场景使用）。
    pub fn with_posixly_correct(
        argv: &'a [OsString],
        optstring: &str,
        long: &'a [LongOption],
        posixly_correct: bool,
    ) -> Self {
        let (shorts, plus) = parse_short_specs(optstring);
        Self {
            argv,
            shorts,
            long,
            index: 0,
            ended: false,
            posixly_correct: posixly_correct || plus,
            cluster: None,
            operands: Vec::new(),
        }
    }

    /// 已收集的非选项参数，保持原始相对顺序。
    ///
    /// glibc 会把非选项重排到 argv 末尾；这里的返回值等价于重排后
    /// argv[optind..] 的内容。
    pub fn operands(&self) -> &[&'a OsStr] {
        &self.operands
    }

    /// 推进到下一个选项；操作数被内部收集，不在此返回。
    fn advance(&mut self) -> Option<Result<OptMatch, OptError>> {
        loop {
            if let Some(result) = self.step_cluster() {
                return Some(result);
            }
            if self.index >= self.argv.len() {
                return None;
            }
            let item = &self.argv[self.index];
            let bytes = os_as_bytes(item);
            if self.ended {
                self.operands.push(item);
                self.index += 1;
                continue;
            }
            if bytes.as_ref() == b"--" {
                self.ended = true;
                self.index += 1;
                continue;
            }
            if bytes.len() > 2 && bytes.starts_with(b"--") {
                return Some(self.parse_long());
            }
            if bytes.len() > 1 && bytes[0] == b'-' {
                let argv_index = self.index;
                self.index += 1;
                self.cluster = Some(Cluster {
                    argv_index,
                    offset: 1,
                });
                continue;
            }
            // 非选项（含空串与单独的 "-"）。
            if self.posixly_correct {
                while self.index < self.argv.len() {
                    self.operands.push(&self.argv[self.index]);
                    self.index += 1;
                }
                return None;
            }
            self.operands.push(item);
            self.index += 1;
        }
    }

    /// 处理短选项簇中的下一个字符。
    fn step_cluster(&mut self) -> Option<Result<OptMatch, OptError>> {
        let cluster = self.cluster.take()?;
        let bytes = os_as_bytes(&self.argv[cluster.argv_index]);
        let rest = &bytes[cluster.offset..];
        if rest.is_empty() {
            return None;
        }
        let byte = rest[0];
        let kind = self
            .shorts
            .iter()
            .find(|spec| spec.byte == byte)
            .map(|spec| spec.arg);
        match kind {
            None => {
                self.advance_cluster(cluster, 1);
                Some(Err(OptError::UnknownShort(byte as char)))
            }
            Some(ArgKind::None) => {
                self.advance_cluster(cluster, 1);
                Some(Ok(OptMatch::short(byte)))
            }
            Some(ArgKind::Optional) => {
                if rest.len() > 1 {
                    Some(Ok(OptMatch {
                        val: i32::from(byte),
                        arg: Some(bytes_to_osstr(&rest[1..])),
                        name: None,
                        flag: None,
                    }))
                } else {
                    Some(Ok(OptMatch::short(byte)))
                }
            }
            Some(ArgKind::Required) => {
                if rest.len() > 1 {
                    Some(Ok(OptMatch {
                        val: i32::from(byte),
                        arg: Some(bytes_to_osstr(&rest[1..])),
                        name: None,
                        flag: None,
                    }))
                } else if self.index < self.argv.len() {
                    let arg = self.argv[self.index].clone();
                    self.index += 1;
                    Some(Ok(OptMatch {
                        val: i32::from(byte),
                        arg: Some(arg),
                        name: None,
                        flag: None,
                    }))
                } else {
                    Some(Err(OptError::MissingShortArg(byte as char)))
                }
            }
        }
    }

    fn advance_cluster(&mut self, cluster: Cluster, chars: usize) {
        let next = cluster.offset + chars;
        let bytes = os_as_bytes(&self.argv[cluster.argv_index]);
        if next < bytes.len() {
            self.cluster = Some(Cluster {
                argv_index: cluster.argv_index,
                offset: next,
            });
        }
    }

    /// 解析当前索引处的长选项，并推进索引。
    fn parse_long(&mut self) -> Result<OptMatch, OptError> {
        let raw = self.argv[self.index].clone();
        // 与 glibc 一致：长选项出错时 optind 也会前进，避免调用方继续时死循环。
        self.index += 1;
        let bytes = os_as_bytes(&raw);
        let body = &bytes[2..];
        let (name_bytes, inline_arg) = match body.iter().position(|&b| b == b'=') {
            Some(pos) => (&body[..pos], Some(&body[pos + 1..])),
            None => (body, None),
        };
        let name_valid = std::str::from_utf8(name_bytes).is_ok();
        let mut exact: Option<&'a LongOption> = None;
        let mut prefix: Vec<&'a LongOption> = Vec::new();
        if name_valid {
            for opt in self.long {
                if opt.name.as_bytes() == name_bytes {
                    exact = Some(opt);
                } else if opt.name.as_bytes().starts_with(name_bytes) {
                    prefix.push(opt);
                }
            }
        }
        let opt = match (exact, prefix.len()) {
            (Some(opt), _) => opt,
            (None, 0) => {
                return Err(OptError::UnknownLong(raw.to_string_lossy().into_owned()));
            }
            (None, 1) => prefix[0],
            (None, _) => {
                return Err(OptError::AmbiguousLong {
                    given: String::from_utf8_lossy(name_bytes).into_owned(),
                    candidates: prefix.iter().map(|opt| opt.name).collect(),
                });
            }
        };
        let arg = match opt.arg {
            ArgKind::None => {
                if inline_arg.is_some() {
                    return Err(OptError::UnexpectedLongArg(opt.name));
                }
                None
            }
            ArgKind::Optional => inline_arg.map(bytes_to_osstr),
            ArgKind::Required => {
                if let Some(value) = inline_arg {
                    Some(bytes_to_osstr(value))
                } else if self.index < self.argv.len() {
                    let value = self.argv[self.index].clone();
                    self.index += 1;
                    Some(value)
                } else {
                    return Err(OptError::MissingLongArg(opt.name));
                }
            }
        };
        if let Some(value) = opt.flag {
            Ok(OptMatch {
                val: 0,
                arg,
                name: Some(opt.name),
                flag: Some(value),
            })
        } else {
            Ok(OptMatch {
                val: opt.val,
                arg,
                name: Some(opt.name),
                flag: None,
            })
        }
    }
}

impl Iterator for Parser<'_> {
    type Item = Result<OptMatch, OptError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.advance()
    }
}

/// 取 OsStr 的字节视图；非 Unix 平台退化为 UTF-8 有损字节。
///
/// 上游 C 版在 Unix 上按 char * 处理参数；这里的退化只影响 Windows
/// 下的非 Unicode 参数（上游本就不以 Windows 为原生目标，差异登记于
/// docs/ai-rules/02-tech-stack.md 的平台约定）。
fn os_as_bytes(value: &OsStr) -> Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(value.as_bytes())
    }
    #[cfg(not(unix))]
    {
        Cow::Owned(value.to_string_lossy().into_owned().into_bytes())
    }
}

/// 把字节切片还原为 OsString；Unix 下无损，其他平台按 UTF-8 有损。
fn bytes_to_osstr(bytes: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        OsStr::from_bytes(bytes).to_os_string()
    }
    #[cfg(not(unix))]
    {
        OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    const OPTS: &[LongOption] = &[
        LongOption::new("auto-pager", ArgKind::None, 'a' as i32),
        LongOption::new("help", ArgKind::None, 'h' as i32),
        LongOption::new("start-delete", ArgKind::Required, 'w' as i32),
        LongOption::new("start-insert", ArgKind::Required, 'y' as i32),
        LongOption::new("statistics", ArgKind::None, 's' as i32),
        LongOption::new("context", ArgKind::Optional, 'c' as i32),
        LongOption::new("show-help", ArgKind::None, 'H' as i32),
        LongOption::with_flag("version", ArgKind::None, 1),
        LongOption::new("stat", ArgKind::None, 'S' as i32),
    ];

    fn parse_all(args: &[&str]) -> (Vec<OptMatch>, Vec<String>, Vec<OptError>) {
        let argv = argv(args);
        let mut parser = Parser::with_posixly_correct(&argv, "ahw:y:c::s", OPTS, false);
        let mut matches = Vec::new();
        let mut errors = Vec::new();
        for item in parser.by_ref() {
            match item {
                Ok(m) => matches.push(m),
                Err(e) => errors.push(e),
            }
        }
        let operands = parser
            .operands()
            .iter()
            .map(|o| o.to_string_lossy().into_owned())
            .collect();
        (matches, operands, errors)
    }

    #[test]
    fn short_options() {
        let (m, ops, errs) = parse_all(&["-a", "-h"]);
        assert!(errs.is_empty());
        assert!(ops.is_empty());
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].val, 'a' as i32);
        assert_eq!(m[1].val, 'h' as i32);
    }

    #[test]
    fn short_cluster() {
        let (m, ops, errs) = parse_all(&["-ash"]);
        assert!(errs.is_empty());
        assert!(ops.is_empty());
        let vals: Vec<i32> = m.iter().map(|m| m.val).collect();
        assert_eq!(vals, vec!['a' as i32, 's' as i32, 'h' as i32]);
    }

    #[test]
    fn short_attached_required_argument() {
        let (m, ops, errs) = parse_all(&["-wfoo"]);
        assert!(errs.is_empty());
        assert!(ops.is_empty());
        assert_eq!(m[0].val, 'w' as i32);
        assert_eq!(m[0].arg.as_deref(), Some(OsStr::new("foo")));
    }

    #[test]
    fn short_separate_required_argument() {
        let (m, ops, errs) = parse_all(&["-w", "-x"]);
        assert!(errs.is_empty());
        assert!(ops.is_empty());
        assert_eq!(m[0].arg.as_deref(), Some(OsStr::new("-x")));
    }

    #[test]
    fn short_missing_argument() {
        let (m, _, errs) = parse_all(&["-w"]);
        assert!(m.is_empty());
        assert_eq!(errs, vec![OptError::MissingShortArg('w')]);
        assert_eq!(
            errs[0].message("wdiff"),
            "wdiff: option requires an argument -- 'w'\n"
        );
    }

    #[test]
    fn short_optional_argument_attached_only() {
        let (m, ops, errs) = parse_all(&["-c3", "-c", "x"]);
        assert!(errs.is_empty());
        assert_eq!(m[0].arg.as_deref(), Some(OsStr::new("3")));
        assert_eq!(m[1].arg, None);
        // 可选参数不消费下一个 argv。
        assert_eq!(ops, vec!["x".to_string()]);
    }

    #[test]
    fn long_required_argument() {
        for args in [&["--start-delete=x"][..], &["--start-delete", "x"][..]] {
            let (m, ops, errs) = parse_all(args);
            assert!(errs.is_empty());
            assert!(ops.is_empty());
            assert_eq!(m[0].val, 'w' as i32);
            assert_eq!(m[0].name, Some("start-delete"));
            assert_eq!(m[0].arg.as_deref(), Some(OsStr::new("x")));
        }
    }

    #[test]
    fn long_unique_prefix() {
        let (m, _, errs) = parse_all(&["--statis"]);
        assert!(errs.is_empty());
        assert_eq!(m[0].name, Some("statistics"));
    }

    #[test]
    fn long_exact_beats_prefix() {
        // "stat" 精确匹配 "stat"，不因同时是 "statistics" 的前缀而报歧义。
        let (m, _, errs) = parse_all(&["--stat"]);
        assert!(errs.is_empty());
        assert_eq!(m[0].name, Some("stat"));
    }

    #[test]
    fn long_ambiguous_prefix() {
        let (m, _, errs) = parse_all(&["--start"]);
        assert!(m.is_empty());
        assert_eq!(
            errs,
            vec![OptError::AmbiguousLong {
                given: "start".to_string(),
                candidates: vec!["start-delete", "start-insert"],
            }]
        );
        assert!(errs[0]
            .message("wdiff")
            .contains("is ambiguous; possibilities:"));
    }

    #[test]
    fn long_unknown() {
        let (m, _, errs) = parse_all(&["--nope"]);
        assert!(m.is_empty());
        assert_eq!(errs, vec![OptError::UnknownLong("--nope".to_string())]);
        assert_eq!(
            errs[0].message("wdiff"),
            "wdiff: unrecognized option '--nope'\n"
        );
    }

    #[test]
    fn long_unexpected_argument() {
        let (m, _, errs) = parse_all(&["--help=1"]);
        assert!(m.is_empty());
        assert_eq!(errs, vec![OptError::UnexpectedLongArg("help")]);
    }

    #[test]
    fn long_optional_argument() {
        let (m, ops, errs) = parse_all(&["--context=3", "--context"]);
        assert!(errs.is_empty());
        assert_eq!(m[0].arg.as_deref(), Some(OsStr::new("3")));
        assert_eq!(m[1].arg, None);
        assert!(ops.is_empty());
    }

    #[test]
    fn long_missing_argument() {
        let (_, _, errs) = parse_all(&["--start-delete"]);
        assert_eq!(errs, vec![OptError::MissingLongArg("start-delete")]);
        assert_eq!(
            errs[0].message("wdiff"),
            "wdiff: option '--start-delete' requires an argument\n"
        );
    }

    #[test]
    fn flag_long_option() {
        let (m, _, errs) = parse_all(&["--version"]);
        assert!(errs.is_empty());
        assert_eq!(m[0].val, 0);
        assert_eq!(m[0].flag, Some(1));
        assert_eq!(m[0].name, Some("version"));
    }

    #[test]
    fn terminator_and_operands() {
        let (m, ops, errs) = parse_all(&["a", "-s", "b", "--", "-h", "--"]);
        assert!(errs.is_empty());
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].val, 's' as i32);
        // 非选项保持在原来的相对顺序，-- 之后按字面收集。
        assert_eq!(
            ops,
            vec![
                "a".to_string(),
                "b".to_string(),
                "-h".to_string(),
                "--".to_string()
            ]
        );
    }

    #[test]
    fn single_dash_is_operand() {
        let (_, ops, errs) = parse_all(&["-"]);
        assert!(errs.is_empty());
        assert_eq!(ops, vec!["-".to_string()]);
    }

    #[test]
    fn unknown_short_reports_and_continues() {
        let (m, _, errs) = parse_all(&["-z"]);
        assert!(m.is_empty());
        assert_eq!(errs, vec![OptError::UnknownShort('z')]);
        assert_eq!(errs[0].message("wdiff"), "wdiff: invalid option -- 'z'\n");
    }

    #[test]
    fn posixly_correct_stops_at_first_operand() {
        let argv = argv(&["a", "-s"]);
        let mut parser = Parser::with_posixly_correct(&argv, "s", &[], true);
        assert!(parser.next().is_none());
        assert_eq!(parser.operands(), &[OsStr::new("a"), OsStr::new("-s")]);
    }

    #[test]
    fn plus_prefix_enables_posix_mode() {
        let argv = argv(&["a", "-s"]);
        let mut parser = Parser::with_posixly_correct(&argv, "+s", &[], false);
        assert!(parser.next().is_none());
        assert_eq!(parser.operands().len(), 2);
    }

    #[test]
    fn option_like_after_terminator_is_operand() {
        let (m, ops, errs) = parse_all(&["--", "--help"]);
        assert!(errs.is_empty());
        assert!(m.is_empty());
        assert_eq!(ops, vec!["--help".to_string()]);
    }
}
