# English catalog for the wdiff rewrite.
#
# This file mirrors the English constants used as fallback in the source.
# Keys follow <prog>.<area>.<slug> (docs/ai-rules/03-i18n-ftl.md).

# P0: common statistics
wdiff.stats.words = { $count ->
    [one] {$file}: {$count} word
   *[other] {$file}: {$count} words
}

wdiff.stats.common = {$count} {$percent}% common
wdiff.stats.deleted = {$count} {$percent}% deleted
wdiff.stats.inserted = {$count} {$percent}% inserted
wdiff.stats.changed = {$count} {$percent}% changed

# P1: unify
unify.usage.title = unify - Transforms context diffs into unidiffs, or vice-versa.
unify.usage.usage = Usage: {$program} [OPTION]... [FILE]
unify.usage.context-diffs =   -c, --context-diffs    force output to context diffs
unify.usage.echo-comments =   -e, --echo-comments    echo comments to standard error
unify.usage.old-diffs =   -o, --old-diffs        output old-style diffs, no matter what
unify.usage.patch-format =   -p, --patch-format     generate patch format
unify.usage.same-as-p =   -P                     same as -p
unify.usage.strip-comments =   -s, --strip-comments   strip comment lines
unify.usage.unidiffs =   -u, --unidiffs         force output to unidiffs
unify.usage.same-as-p-and-u =   -U                     same as -p and -u
unify.usage.use-equals =   -=, --use-equals       replace spaces by equal signs in unidiffs
unify.usage.help =       --help             display this help then exit
unify.usage.version =       --version          display program version then exit
unify.usage.stdin = If FILE is not specified, read standard input.
unify.usage.bugs = Report bugs to <wdiff-bugs@gnu.org>.

unify.error.try-help = try `{$program} --help' for more information
unify.error.no-name = could not find a name for the diff at line {$line}
unify.error.invalid-unified-header = invalid unified diff header at line {$line}
unify.error.malformed-unified = malformed unified diff at line {$line}
unify.error.missing-old-header = context diff missing `old' header at line {$line}
unify.error.malformed-context = malformed context diff at line {$line}
unify.error.missing-new-header = context diff missing `new' header at line {$line}
unify.error.open = unable to open `{$file}'
unify.error.only-one-file = only one filename allowed

# P2: wdiff
wdiff.usage.title = wdiff - Compares words in two files and report differences.
wdiff.usage.usage1 = Usage: {$program} [OPTION]... FILE1 FILE2
wdiff.usage.usage2 =    or: {$program} -d [OPTION]... [FILE]
wdiff.usage.mandatory = Mandatory arguments to long options are mandatory for short options too.
wdiff.usage.copyright =   -C, --copyright            display copyright then exit
wdiff.usage.no-deleted =   -1, --no-deleted           inhibit output of deleted words
wdiff.usage.no-inserted =   -2, --no-inserted          inhibit output of inserted words
wdiff.usage.no-common =   -3, --no-common            inhibit output of common words
wdiff.usage.auto-pager =   -a, --auto-pager           automatically calls a pager
wdiff.usage.diff-input =   -d, --diff-input           use single unified diff as input
wdiff.usage.help =   -h, --help                 display this help then exit
wdiff.usage.ignore-case =   -i, --ignore-case          fold character case while comparing
wdiff.usage.less-mode =   -l, --less-mode            variation of printer mode for "less"
wdiff.usage.avoid-wraps =   -n, --avoid-wraps          do not extend fields through newlines
wdiff.usage.printer =   -p, --printer              overstrike as for printers
wdiff.usage.statistics =   -s, --statistics           say how many words deleted, inserted etc.
wdiff.usage.terminal =   -t, --terminal             use termcap as for terminal displays
wdiff.usage.version =   -v, --version              display program version then exit
wdiff.usage.start-delete =   -w, --start-delete=STRING  string to mark beginning of delete region
wdiff.usage.end-delete =   -x, --end-delete=STRING    string to mark end of delete region
wdiff.usage.start-insert =   -y, --start-insert=STRING  string to mark beginning of insert region
wdiff.usage.end-insert =   -z, --end-insert=STRING    string to mark end of insert region
wdiff.usage.bugs = Report bugs to <wdiff-bugs@gnu.org>.
wdiff.error.try-help = Try `{$program} --help' for more information.
wdiff.error.term = select a terminal through the TERM environment variable
wdiff.error.input-killed = {$program}: input program killed by signal {$signal}
wdiff.error.output-killed = {$program}: output program killed by signal {$signal}
wdiff.error.missing-files = missing file arguments
wdiff.error.too-many-files = too many file arguments
wdiff.error.one-stdin = only one file may be standard input

# P2: wdiff2
wdiff2.usage.title = wdiff - Compute word differences by internally launching `mdiff -W'.
wdiff2.usage.subtitle = This program exists mainly to support the now oldish `wdiff' syntax.
wdiff2.usage.usage = Usage: {$program} [OPTION]... FILE1 FILE2
wdiff2.usage.mandatory = Mandatory arguments to long options are mandatory for short options too.
wdiff2.usage.copyright =   -C, --copyright            display copyright then exit
wdiff2.usage.no-deleted =   -1, --no-deleted           inhibit output of deleted words
wdiff2.usage.no-inserted =   -2, --no-inserted          inhibit output of inserted words
wdiff2.usage.no-common =   -3, --no-common            inhibit output of common words
wdiff2.usage.auto-pager =   -a, --auto-pager           automatically calls a pager
wdiff2.usage.help =   -h, --help                 display this help then exit
wdiff2.usage.ignore-case =   -i, --ignore-case          fold character case while comparing
wdiff2.usage.less-mode =   -l, --less-mode            variation of printer mode for "less"
wdiff2.usage.avoid-wraps =   -n, --avoid-wraps          do not extend fields through newlines
wdiff2.usage.printer =   -p, --printer              overstrike as for printers
wdiff2.usage.quiet =   -q, --quiet                inhibit the `mdiff' call message
wdiff2.usage.statistics =   -s, --statistics           say how many words deleted, inserted etc.
wdiff2.usage.terminal =   -t, --terminal             use termcap as for terminal displays
wdiff2.usage.version =   -v, --version              display program version then exit
wdiff2.usage.start-delete =   -w, --start-delete=STRING  string to mark beginning of delete region
wdiff2.usage.end-delete =   -x, --end-delete=STRING    string to mark end of delete region
wdiff2.usage.start-insert =   -y, --start-insert=STRING  string to mark beginning of insert region
wdiff2.usage.end-insert =   -z, --end-insert=STRING    string to mark end of insert region
wdiff2.usage.direct = This program also tells how `mdiff' could have been called directly.
wdiff2.usage.bugs = Report bugs to <wdiff-bugs@gnu.org>.
wdiff2.error.try-help = Try `{$program} --help' for more information.
wdiff2.error.missing-files = missing file arguments



# P3: mdiff (usage/errors from upstream po; statistics in English)
mdiff.usage.title1 = mdiff - Studerer flere filer og søker etter liknende sekvenser.  Deretter
mdiff.usage.title2 = produseres muligens detaljerte lister med forskjeller og likheter.
mdiff.usage.usage = Bruk: {$program} [FLAGG]... [FIL]...
mdiff.usage.operation = Arbeidsmodus:
mdiff.usage.help =   -h                     (ignorert)
mdiff.usage.verbose =   -v, --verbose          Rapportere en del statistikk på standardfeil
mdiff.usage.help-option =       --help             vis denne hjelpeteksten og avslutt
mdiff.usage.version-option =       --version          vis versjonsinformasjon og avslutt
mdiff.usage.formatting = Formaterer utdata:
mdiff.usage.initial-tab =   -T, --initial-tab       lag TAB i steden for innledende mellomrom
mdiff.usage.paginate =   -l, --paginate          send utdata gjennom «pr»
mdiff.usage.string =   -S, --string[=STRENG]   ta hensyn til enda en brukerstreng
mdiff.usage.show-links =   -V, --show-links        gi fil- og linjereferanser i merknader
mdiff.usage.expand-tabs =   -t, --expand-tabs       ekspander tab til mellomrom i utdata
mdiff.usage.debugging-header = Feilsøking:
mdiff.usage.debugging =   -0, --debugging   skriv ut mange detaljer om hva som foregår
mdiff.usage.word-header = Ordmodus-opsjoner:
mdiff.usage.no-deleted =   -1, --no-deleted           ikke vis slettede ord
mdiff.usage.no-inserted =   -2, --no-inserted          ikke vis innsatte ord
mdiff.usage.no-common =   -3, --no-common            ikke vis vanlige ord
mdiff.usage.auto-pager =   -A, --auto-pager           kaller automatisk en sideviser
mdiff.usage.less-mode =   -k, --less-mode            variasjon av -o for «less»
mdiff.usage.avoid-wraps =   -m, --avoid-wraps          ikke la felt gå over flere linjer
mdiff.usage.printer =   -o, --printer              overstryke som for skrivere
mdiff.usage.terminal =   -z, --terminal             bruk termcap som for terminal-skjermer
mdiff.usage.item-regexp =   -O, --item-regexp=REG   sammenlign elementer som definert av REG
mdiff.usage.word-mode =   -W, --word-mode            sammenlign ord i stedet for linjer
mdiff.usage.stdin = Uten FIL, eller hvis FIL er -, les fra standard inndata.
mdiff.usage.bugs = Rapporter feil til <wdiff-bugs@gnu.org>.
mdiff.error.try-help = Prøv «{$program} --help» for mer informasjon.
mdiff.error.only-one-stdin = bare én fil kan være standard inndata.
mdiff.error.directories = mapper er ikke støttet
mdiff.error.word-two-files = ordfletting kun for to filer (så langt)
mdiff.error.two-inputs-options = valgene -123RSYZ gir bare mening med to inndatakilder.
mdiff.option-unimplemented = ignorerer valg {$program} (ikke implementert)
