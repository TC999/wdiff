//! 手写 Fluent .ftl 加载器（不引入任何 Fluent crate）。
//!
//! 方案见 docs/ai-rules/03-i18n-ftl.md 与 ADR-0001：
//! - 翻译文件外置，运行时从磁盘加载；英文原文以代码常量兜底；
//! - 语言链与 gettext 对齐：LANGUAGE，其次 LC_ALL、LC_MESSAGES、LANG；
//! - 查找顺序：$WDIFF_LOCALEDIR，可执行文件旁 locale/，编译期 LOCALEDIR；
//! - 加载失败、语法错误、缺 key、未知变量只警告一次并回退英文，绝不退出。

mod template;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

pub use template::Arg;

/// 编译期默认 locale 目录（对应 gettext 的 LOCALEDIR）。
///
/// 不通过 build.rs 生成：构建时可用环境变量 WDIFF_LOCALEDIR 覆盖，
/// 未设置时跳过该查找层级。P4 安装阶段会把它固定为实际 prefix。
const COMPILED_LOCALEDIR: Option<&str> = option_env!("WDIFF_LOCALEDIR");

/// 一个语言目录中成功加载的消息。
struct LoadedLanguage {
    messages: HashMap<String, Vec<template::Node>>,
}

/// 翻译目录：按语言链顺序查找 key，最后回退调用点提供的英文常量。
pub struct Catalog {
    program: String,
    languages: Vec<LoadedLanguage>,
    warned: RefCell<HashSet<String>>,
    english_cache: RefCell<HashMap<String, Option<Vec<template::Node>>>>,
}

impl Catalog {
    /// 启动时调用一次；找不到翻译文件时静默回退英文。
    pub fn load(program: &str) -> Self {
        let chain = resolve_languages(|name| std::env::var(name).ok());
        Self::load_with(program, chain, find_catalog)
    }

    /// 用显式语言链和读取函数构造（测试与工具使用）。
    fn load_with<F>(program: &str, chain: Vec<String>, mut read: F) -> Self
    where
        F: FnMut(&str) -> Option<(PathBuf, std::io::Result<String>)>,
    {
        let mut catalog = Self {
            program: program.to_string(),
            languages: Vec::new(),
            warned: RefCell::new(HashSet::new()),
            english_cache: RefCell::new(HashMap::new()),
        };
        let mut any_file = false;
        for language in &chain {
            let Some((path, result)) = read(language) else {
                continue;
            };
            any_file = true;
            match result {
                Ok(content) => {
                    let path_text = path.to_string_lossy().into_owned();
                    let (messages, warnings) = parse_catalog(&content, &path_text);
                    for warning in warnings {
                        catalog.warn_once(&format!("parse:{path_text}:{warning}"), &warning);
                    }
                    catalog.languages.push(LoadedLanguage { messages });
                }
                Err(error) => {
                    let path_text = path.to_string_lossy().into_owned();
                    catalog.warn_once(
                        &format!("file:{path_text}"),
                        &format!("cannot read '{path_text}': {error}"),
                    );
                }
            }
        }
        if !any_file && !chain.is_empty() {
            catalog.warn_once(
                "no-catalog",
                &format!("no translation catalog found for '{}'", chain.join(":")),
            );
        }
        catalog
    }

    /// 只使用英文兜底构造（测试或显式禁用翻译时使用）。
    pub fn english(program: &str) -> Self {
        Self::load_with(program, Vec::new(), |_language| None)
    }

    /// 单数/普通消息：先按语言链查找，最后用 english 常量兜底。
    ///
    /// english 使用与本模块相同的模板语法（例如 %s 改为 {$name}）。
    pub fn t(&self, key: &str, english: &str, args: &[(&str, Arg<'_>)]) -> String {
        if let Some(nodes) = self.lookup(key) {
            let mut warn = |name: &str| self.warn_unknown_var(name);
            return template::render(nodes, args, &mut warn);
        }
        if !self.languages.is_empty() {
            self.warn_once(
                &format!("key:{key}"),
                &format!("missing translated message '{key}'"),
            );
        }
        self.render_english(english, args)
    }

    /// 复数消息：key 对应单个 { $count -> ... } 模板；英文按 count == 1
    /// 选择 singular/plural（等价 ngettext）。
    pub fn tn(
        &self,
        key: &str,
        singular: &str,
        plural: &str,
        count: i64,
        args: &[(&str, Arg<'_>)],
    ) -> String {
        let mut all: Vec<(&str, Arg<'_>)> = Vec::with_capacity(args.len() + 1);
        all.push(("count", Arg::Int(count)));
        all.extend_from_slice(args);
        if let Some(nodes) = self.lookup(key) {
            let mut warn = |name: &str| self.warn_unknown_var(name);
            return template::render(nodes, &all, &mut warn);
        }
        if !self.languages.is_empty() {
            self.warn_once(
                &format!("key:{key}"),
                &format!("missing translated message '{key}'"),
            );
        }
        let english = if count == 1 { singular } else { plural };
        self.render_english(english, &all)
    }

    fn lookup(&self, key: &str) -> Option<&[template::Node]> {
        for language in &self.languages {
            if let Some(nodes) = language.messages.get(key) {
                return Some(nodes);
            }
        }
        None
    }

    fn render_english(&self, english: &str, args: &[(&str, Arg<'_>)]) -> String {
        let cached = {
            let mut cache = self.english_cache.borrow_mut();
            cache
                .entry(english.to_string())
                .or_insert_with(|| template::parse_template(english).ok())
                .clone()
        };
        match cached {
            Some(nodes) => {
                let mut warn = |name: &str| self.warn_unknown_var(name);
                template::render(&nodes, args, &mut warn)
            }
            None => {
                debug_assert!(false, "English fallback template does not parse: {english}");
                english.to_string()
            }
        }
    }

    fn warn_unknown_var(&self, name: &str) {
        let mut marker = String::from("$");
        marker.push_str(name);
        self.warn_once(
            &format!("var:{name}"),
            &format!("unknown translation variable '{{{marker}}}'"),
        );
    }

    fn warn_once(&self, dedup_key: &str, message: &str) {
        if self.warned.borrow_mut().insert(dedup_key.to_string()) {
            let _ = writeln!(std::io::stderr(), "{}: warning: {}", self.program, message);
        }
    }
}

/// 规范化 locale 名：去 charset/modifier，'-' 统一为 '_'。
///
/// zh_CN.UTF-8@mod -> zh_CN。
fn normalize_locale(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let base = raw.split('@').next().unwrap_or(raw);
    let base = base.split('.').next().unwrap_or(base);
    let base = base.replace('-', "_");
    if base.is_empty() {
        None
    } else {
        Some(base)
    }
}

/// 生成语言的逐级回退：zh_CN -> zh_CN, zh。
fn expand_language(language: &str) -> Vec<String> {
    let mut result = vec![language.to_string()];
    if let Some((base, _region)) = language.split_once('_') {
        if !base.is_empty() {
            result.push(base.to_string());
        }
    }
    result
}

/// 按 gettext 语义解析语言链。
///
/// 优先级：LANGUAGE（冒号列表）> LC_ALL > LC_MESSAGES > LANG。
/// C/POSIX 表示不翻译。参数 env 便于测试注入。
pub fn resolve_languages<F>(env: F) -> Vec<String>
where
    F: Fn(&str) -> Option<String>,
{
    let mut chain: Vec<String> = Vec::new();
    if let Some(language) = non_empty(env("LANGUAGE")) {
        for item in language.split(':') {
            let Some(language) = normalize_locale(item) else {
                continue;
            };
            if is_untranslated(&language) {
                continue;
            }
            for candidate in expand_language(&language) {
                if !chain.contains(&candidate) {
                    chain.push(candidate);
                }
            }
        }
        return chain;
    }
    for variable in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(value) = non_empty(env(variable)) {
            let Some(language) = normalize_locale(&value) else {
                continue;
            };
            if is_untranslated(&language) {
                return Vec::new();
            }
            for candidate in expand_language(&language) {
                if !chain.contains(&candidate) {
                    chain.push(candidate);
                }
            }
            return chain;
        }
    }
    chain
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

fn is_untranslated(language: &str) -> bool {
    language == "C" || language == "POSIX"
}

/// 某个语言候选的查找路径，按规范顺序。
///
/// 1. $WDIFF_LOCALEDIR/<lang>/wdiff.ftl
/// 2. 可执行文件同目录 locale/<lang>/wdiff.ftl
/// 3. 编译期 LOCALEDIR/<lang>/wdiff.ftl
fn catalog_paths(
    language: &str,
    localedir: Option<&Path>,
    executable_dir: Option<&Path>,
    compiled_localedir: Option<&str>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = localedir {
        paths.push(dir.join(language).join("wdiff.ftl"));
    }
    if let Some(dir) = executable_dir {
        paths.push(dir.join("locale").join(language).join("wdiff.ftl"));
    }
    if let Some(dir) = compiled_localedir {
        paths.push(Path::new(dir).join(language).join("wdiff.ftl"));
    }
    paths
}

/// 运行时查找并读取某个语言的目录文件。
fn find_catalog(language: &str) -> Option<(PathBuf, std::io::Result<String>)> {
    let localedir = std::env::var_os("WDIFF_LOCALEDIR").map(PathBuf::from);
    let executable_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    for path in catalog_paths(
        language,
        localedir.as_deref(),
        executable_dir.as_deref(),
        COMPILED_LOCALEDIR,
    ) {
        if path.is_file() {
            let result = std::fs::read_to_string(&path);
            return Some((path, result));
        }
    }
    None
}

/// 解析一个 .ftl 文件为 key -> 模板；单条错误只记录警告（整条丢弃）。
fn parse_catalog(content: &str, path: &str) -> (HashMap<String, Vec<template::Node>>, Vec<String>) {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut messages = HashMap::new();
    let mut warnings = Vec::new();
    let mut current_key: Option<String> = None;
    let mut current_value = String::new();
    let mut skipping = false;

    for (index, line) in content.lines().enumerate() {
        let line_number = index + 1;
        // 未闭合的插值/选择块允许顶格续行（多行 select 的结尾 '}' 通常顶格）。
        if current_key.is_some() && brace_depth(&current_value) > 0 {
            current_value.push('\n');
            let content = if line.starts_with(' ') || line.starts_with('\t') {
                line.trim_start_matches([' ', '\t'])
            } else {
                line
            };
            current_value.push_str(content);
            continue;
        }
        if is_blank(line) {
            flush_message(
                &mut current_key,
                &mut current_value,
                &mut messages,
                path,
                &mut warnings,
            );
            skipping = false;
            continue;
        }
        if line.starts_with('#') {
            flush_message(
                &mut current_key,
                &mut current_value,
                &mut messages,
                path,
                &mut warnings,
            );
            skipping = false;
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if skipping {
            if indented {
                continue;
            }
            skipping = false;
        }
        if indented {
            if current_key.is_some() {
                if !current_value.is_empty() {
                    current_value.push('\n');
                }
                current_value.push_str(line.trim_start_matches([' ', '\t']));
            } else {
                warnings.push(format!(
                    "{path}:{line_number}: continuation line without a message"
                ));
            }
            continue;
        }
        flush_message(
            &mut current_key,
            &mut current_value,
            &mut messages,
            path,
            &mut warnings,
        );
        match parse_message_line(line) {
            Some((key, value)) => {
                current_key = Some(key);
                current_value = value;
            }
            None => {
                warnings.push(format!("{path}:{line_number}: invalid message line"));
                skipping = true;
            }
        }
    }
    flush_message(
        &mut current_key,
        &mut current_value,
        &mut messages,
        path,
        &mut warnings,
    );
    (messages, warnings)
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c == ' ' || c == '\t')
}

/// 统计未转义的 '{' 减 '}' 的深度，用于把多行 select 的续行接起来。
fn brace_depth(value: &str) -> usize {
    let mut depth = 0usize;
    let mut escaped = false;
    for c in value.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn parse_message_line(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim_end_matches([' ', '\t']);
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
    {
        return None;
    }
    Some((
        key.to_string(),
        value.trim_start_matches([' ', '\t']).to_string(),
    ))
}

fn flush_message(
    key: &mut Option<String>,
    value: &mut String,
    messages: &mut HashMap<String, Vec<template::Node>>,
    path: &str,
    warnings: &mut Vec<String>,
) {
    let Some(key) = key.take() else {
        value.clear();
        return;
    };
    if messages.contains_key(&key) {
        warnings.push(format!("{path}: duplicate message '{key}'"));
    }
    match template::parse_template(value) {
        Ok(nodes) => {
            messages.insert(key, nodes);
        }
        Err(error) => {
            warnings.push(format!("{path}: message '{key}': {error}"));
        }
    }
    value.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(program: &str, sources: &[(&str, &str)]) -> Catalog {
        let chain: Vec<String> = sources
            .iter()
            .map(|(lang, _)| (*lang).to_string())
            .collect();
        let mut index = 0;
        Catalog::load_with(program, chain, |_lang| {
            let (language, content) = sources[index];
            index += 1;
            Some((
                PathBuf::from(format!("/fake/{language}/wdiff.ftl")),
                Ok(content.to_string()),
            ))
        })
    }

    #[test]
    fn normalize_locale_variants() {
        assert_eq!(normalize_locale("zh_CN.UTF-8"), Some("zh_CN".to_string()));
        assert_eq!(normalize_locale("fr_FR@euro"), Some("fr_FR".to_string()));
        assert_eq!(normalize_locale("en-US"), Some("en_US".to_string()));
        assert_eq!(normalize_locale("  "), None);
    }

    #[test]
    fn language_chain_priority() {
        let chain = resolve_languages(|name| match name {
            "LANGUAGE" => Some("zh_CN:fr".to_string()),
            "LC_ALL" => Some("de_DE".to_string()),
            _ => None,
        });
        assert_eq!(chain, vec!["zh_CN", "zh", "fr"]);
    }

    #[test]
    fn language_chain_falls_back_to_locale_vars() {
        let chain = resolve_languages(|name| match name {
            "LC_ALL" => Some("de_DE.UTF-8".to_string()),
            "LANG" => Some("fr_FR".to_string()),
            _ => None,
        });
        assert_eq!(chain, vec!["de_DE", "de"]);
    }

    #[test]
    fn c_locale_disables_translation() {
        assert!(resolve_languages(|name| (name == "LC_ALL").then(|| "C".to_string())).is_empty());
        assert!(resolve_languages(|_| None).is_empty());
    }

    #[test]
    fn language_list_skips_c() {
        let chain = resolve_languages(|name| (name == "LANGUAGE").then(|| "C:fr".to_string()));
        assert_eq!(chain, vec!["fr"]);
    }

    #[test]
    fn parses_messages_and_comments() {
        let (messages, warnings) =
            parse_catalog("# comment\n\ngreeting = hello\nbye = bye\n", "test.ftl");
        assert!(warnings.is_empty());
        assert_eq!(messages.len(), 2);
        assert!(messages.contains_key("greeting"));
    }

    #[test]
    fn continuation_lines_join_with_newline() {
        let (messages, warnings) = parse_catalog("msg = first\n  second\n  third\n", "test.ftl");
        assert!(warnings.is_empty());
        let nodes = messages.get("msg").expect("msg");
        assert_eq!(
            nodes,
            &vec![template::Node::Text("first\nsecond\nthird".to_string())]
        );
    }

    #[test]
    fn blank_line_ends_message() {
        let (messages, _) = parse_catalog("a = one\n\nb = two\n", "test.ftl");
        assert_eq!(messages.len(), 2);
    }

    #[test]
    fn crlf_and_bom_are_accepted() {
        let (messages, warnings) = parse_catalog("\u{feff}a = one\r\nb = two\r\n", "test.ftl");
        assert!(warnings.is_empty());
        assert_eq!(messages.len(), 2);
    }

    #[test]
    fn duplicate_key_warns_and_last_wins() {
        let (messages, warnings) = parse_catalog("a = one\na = two\n", "test.ftl");
        assert!(warnings.iter().any(|w| w.contains("duplicate")));
        assert_eq!(
            messages.get("a"),
            Some(&vec![template::Node::Text("two".to_string())])
        );
    }

    #[test]
    fn invalid_message_is_skipped_with_warning() {
        let (messages, warnings) = parse_catalog("bad line\ngood = ok\n", "test.ftl");
        assert!(warnings.iter().any(|w| w.contains("invalid message")));
        assert!(messages.contains_key("good"));
    }

    #[test]
    fn unsupported_syntax_drops_message_only() {
        let (messages, warnings) = parse_catalog("bad = { FUNC() }\ngood = ok\n", "test.ftl");
        assert!(warnings.iter().any(|w| w.contains("bad")));
        assert!(!messages.contains_key("bad"));
        assert!(messages.contains_key("good"));
    }

    #[test]
    fn duplicate_key_after_continuation_is_still_detected() {
        let (messages, warnings) = parse_catalog("a = one\n  more\na = two\n", "test.ftl");
        assert!(warnings.iter().any(|w| w.contains("duplicate")));
        assert_eq!(messages.len(), 1);
    }

    #[test]
    fn catalog_uses_first_language_then_falls_back() {
        let catalog = catalog(
            "wdiff",
            &[
                ("zh_CN", "greeting = 你好\nonly_zh = 只有中文\n"),
                ("zh", "greeting = 喂\nfallback = 回退\n"),
            ],
        );
        assert_eq!(catalog.t("greeting", "hello", &[]), "你好");
        assert_eq!(catalog.t("only_zh", "x", &[]), "只有中文");
        assert_eq!(catalog.t("fallback", "x", &[]), "回退");
        assert_eq!(catalog.t("missing", "English", &[]), "English");
    }

    #[test]
    fn variables_and_select_in_translation() {
        let catalog = catalog(
            "wdiff",
            &[(
                "fr",
                "words = { $count -> [one] {$count} mot\n *[other] {$count} mots\n}",
            )],
        );
        assert_eq!(catalog.tn("words", "word", "words", 1, &[]), "1 mot");
        assert_eq!(catalog.tn("words", "word", "words", 3, &[]), "3 mots");
    }

    #[test]
    fn english_tn_chooses_singular_and_plural() {
        let catalog = catalog("wdiff", &[]);
        assert_eq!(
            catalog.tn("k", "{$count} word", "{$count} words", 1, &[]),
            "1 word"
        );
        assert_eq!(
            catalog.tn("k", "{$count} word", "{$count} words", 2, &[]),
            "2 words"
        );
    }

    #[test]
    fn english_fallback_supports_variables() {
        let catalog = catalog("wdiff", &[]);
        assert_eq!(
            catalog.t(
                "k",
                "{$name}: {$count}",
                &[("name", Arg::Str("a")), ("count", Arg::Int(2))]
            ),
            "a: 2"
        );
    }

    #[test]
    fn unknown_variable_in_translation_is_literal() {
        let catalog = catalog("wdiff", &[("fr", "msg = hi {$who}")]);
        assert_eq!(catalog.t("msg", "x", &[]), "hi {$who}");
    }

    #[test]
    fn catalog_path_order() {
        let paths = catalog_paths(
            "fr",
            Some(Path::new("/env")),
            Some(Path::new("/exe")),
            Some("/compiled"),
        );
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/env/fr/wdiff.ftl"),
                PathBuf::from("/exe/locale/fr/wdiff.ftl"),
                PathBuf::from("/compiled/fr/wdiff.ftl"),
            ]
        );
    }

    #[test]
    fn no_catalog_means_english_without_key_warnings() {
        let catalog = catalog("wdiff", &[]);
        assert_eq!(catalog.t("any", "Plain", &[]), "Plain");
    }

    #[test]
    fn missing_key_in_loaded_catalog_falls_back() {
        let catalog = catalog("wdiff", &[("fr", "other = x")]);
        assert_eq!(catalog.t("missing", "Plain", &[]), "Plain");
    }
}
