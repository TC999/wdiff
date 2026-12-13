//! P0 集成测试：项目内 locales/ 夹具可被运行时加载，并遵循语言回退。

use std::path::PathBuf;

use wdiff::i18n::{Arg, Catalog};

fn locales_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn stats_args() -> [(&'static str, Arg<'static>); 2] {
    [("count", Arg::Int(3)), ("percent", Arg::Str("30"))]
}

#[test]
fn project_locales_load_with_fallback() {
    std::env::set_var("WDIFF_LOCALEDIR", locales_dir());

    std::env::set_var("LANGUAGE", "zh_CN");
    let catalog = Catalog::load("wdiff");
    assert_eq!(
        catalog.t(
            "wdiff.stats.common",
            "{$count} {$percent}% common",
            &stats_args()
        ),
        "3 30% 相同"
    );
    assert_eq!(
        catalog.tn(
            "wdiff.stats.words",
            "{$file}: {$count} word",
            "{$file}: {$count} words",
            3,
            &[("file", Arg::Str("a"))]
        ),
        "a：3 个词"
    );

    std::env::set_var("LANGUAGE", "fr");
    let catalog = Catalog::load("wdiff");
    assert_eq!(
        catalog.t(
            "wdiff.stats.deleted",
            "{$count} {$percent}% deleted",
            &stats_args()
        ),
        "3 30 % supprimés"
    );

    std::env::remove_var("LANGUAGE");
    std::env::set_var("LC_ALL", "C");
    let catalog = Catalog::load("wdiff");
    assert_eq!(
        catalog.t(
            "wdiff.stats.common",
            "{$count} {$percent}% common",
            &stats_args()
        ),
        "3 30% common"
    );
}
