//! 词数统计的计数与渲染。
//!
//! 对应 upstream/wdiff-1.2.3/src/wdiff.c:print_statistics。
//! 百分比按 C 的 "%.0f" 语义由调用侧预格式化为字符串（加载器不做浮点格式化，
//! 见 ADR-0001），再作为 {$percent} 传入模板。

use std::io::{self, Write};

use crate::i18n::{Arg, Catalog};

/// 一侧（左或右）的计数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideCounts {
    /// 显示名；stdin 由管线设为 "<stdin>"。
    pub filename: String,
    pub total: i64,
    pub isolated: i64,
    pub changed: i64,
}

impl SideCounts {
    /// 公共词数，对应 C 的 count_total - count_isolated - count_changed。
    pub fn common(&self) -> i64 {
        self.total - self.isolated - self.changed
    }
}

/// 两侧的统计，对应 print_statistics 使用的六个全局计数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub left: SideCounts,
    pub right: SideCounts,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Statistics {
    /// 输出统计块，逐字节对齐 C 版（含末尾空行）。
    pub fn render<W: Write>(&self, out: &mut W, catalog: &Catalog) -> io::Result<()> {
        render_side(out, &self.left, Side::Left, catalog)?;
        out.write_all(b"\n")?;
        render_side(out, &self.right, Side::Right, catalog)?;
        out.write_all(b"\n")?;
        Ok(())
    }

    /// 是否有任何差异（用于退出码 1 的判定：四类计数任一非零）。
    pub fn has_differences(&self) -> bool {
        self.left.isolated != 0
            || self.right.isolated != 0
            || self.left.changed != 0
            || self.right.changed != 0
    }
}

fn render_side<W: Write>(
    out: &mut W,
    side: &SideCounts,
    kind: Side,
    catalog: &Catalog,
) -> io::Result<()> {
    let words = catalog.tn(
        "wdiff.stats.words",
        "{$file}: {$count} word",
        "{$file}: {$count} words",
        side.total,
        &[("file", Arg::Str(&side.filename))],
    );
    out.write_all(words.as_bytes())?;
    if side.total > 0 {
        let common = side.common();
        write_category(
            out,
            catalog,
            "wdiff.stats.common",
            "{$count} {$percent}% common",
            common,
            side.total,
        )?;
        let isolated = match kind {
            Side::Left => ("wdiff.stats.deleted", "{$count} {$percent}% deleted"),
            Side::Right => ("wdiff.stats.inserted", "{$count} {$percent}% inserted"),
        };
        write_category(
            out,
            catalog,
            isolated.0,
            isolated.1,
            side.isolated,
            side.total,
        )?;
        write_category(
            out,
            catalog,
            "wdiff.stats.changed",
            "{$count} {$percent}% changed",
            side.changed,
            side.total,
        )?;
    }
    Ok(())
}

fn write_category<W: Write>(
    out: &mut W,
    catalog: &Catalog,
    key: &str,
    english: &str,
    count: i64,
    total: i64,
) -> io::Result<()> {
    let percent = format_percent(count, total);
    let line = catalog.tn(
        key,
        english,
        english,
        count,
        &[("percent", Arg::Str(&percent))],
    );
    // C 的 msgid 以两个空格开头；此处显式写出，翻译文件无需携带前导空白。
    out.write_all(b"  ")?;
    out.write_all(line.as_bytes())
}

/// C 的 "%.0f"：四舍五入到整数。预格式化为字符串以逐字节对齐。
fn format_percent(count: i64, total: i64) -> String {
    let value = count as f64 * 100.0 / total as f64;
    format!("{value:.0}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::english("wdiff")
    }

    fn render(stats: &Statistics) -> String {
        let mut out = Vec::new();
        stats.render(&mut out, &catalog()).expect("write");
        String::from_utf8(out).expect("utf8")
    }

    #[test]
    fn full_statistics_block() {
        let stats = Statistics {
            left: SideCounts {
                filename: "a".to_string(),
                total: 10,
                isolated: 2,
                changed: 1,
            },
            right: SideCounts {
                filename: "b".to_string(),
                total: 4,
                isolated: 1,
                changed: 0,
            },
        };
        assert_eq!(
            render(&stats),
            "a: 10 words  7 70% common  2 20% deleted  1 10% changed\n\
             b: 4 words  3 75% common  1 25% inserted  0 0% changed\n"
        );
    }

    #[test]
    fn zero_total_prints_only_header() {
        let stats = Statistics {
            left: SideCounts {
                filename: "-".to_string(),
                ..SideCounts::default()
            },
            right: SideCounts {
                filename: "-".to_string(),
                ..SideCounts::default()
            },
        };
        assert_eq!(render(&stats), "-: 0 words\n-: 0 words\n");
    }

    #[test]
    fn singular_word_count() {
        let stats = Statistics {
            left: SideCounts {
                filename: "a".to_string(),
                total: 1,
                isolated: 1,
                changed: 0,
            },
            right: SideCounts {
                filename: "b".to_string(),
                total: 1,
                isolated: 0,
                changed: 0,
            },
        };
        let text = render(&stats);
        assert_eq!(
            text,
            "a: 1 word  0 0% common  1 100% deleted  0 0% changed\n\
             b: 1 word  1 100% common  0 0% inserted  0 0% changed\n"
        );
    }

    #[test]
    fn differences_flag() {
        let mut stats = Statistics::default();
        assert!(!stats.has_differences());
        stats.right.changed = 1;
        assert!(stats.has_differences());
    }

    #[test]
    fn percent_rounding_matches_printf_style() {
        // 1/3 -> 33，2/3 -> 67（与 glibc printf %.0f 的舍入一致）。
        assert_eq!(format_percent(1, 3), "33");
        assert_eq!(format_percent(2, 3), "67");
    }
}
