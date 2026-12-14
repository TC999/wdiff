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
mdiff.usage.title1 = mdiff - Estudia múltiples fitxers i cerca sequències similars, i
mdiff.usage.title2 = produeix llistes possiblement detallades de diferències i similituds.
mdiff.usage.usage = Forma d'ús: {$program} [OPCIÓ]… [FITXER]…
mdiff.usage.operation = Modes d'operació:
mdiff.usage.help =   -h                     (descartada)
mdiff.usage.verbose =   -v, --verbose          mostra algunes estadístiques en l'eixida d'error
mdiff.usage.help-option =       --help             mostra aquest missatge d'ajuda i ix
mdiff.usage.version-option =       --version          mostra la versió del programa i ix
mdiff.usage.formatting = Format de l'eixida:
mdiff.usage.initial-tab =   -T, --initial-tab       produeix una tabulació en lloc d'un espai inicial
mdiff.usage.paginate =   -l, --paginate          pagina l'eixida a través de «pr»
mdiff.usage.string =   -S, --string[=CADENA]   pren nota d'una altra CADENA d'usuari
mdiff.usage.show-links =   -V, --show-links        dóna referències del fitxer i línia en les anotacions
mdiff.usage.expand-tabs =   -t, --expand-tabs       expandeix tabulacions a espais a l'eixida
mdiff.usage.debugging-header = Depuració:
mdiff.usage.debugging =   -0, --debugging   mostra molts detalls sobre el que està passant
mdiff.usage.word-header = Opcions del mode de paraula:
mdiff.usage.no-deleted =   -1, --no-deleted           no mostres les paraules suprimides
mdiff.usage.no-inserted =   -2, --no-inserted          no mostres les paraules inserides
mdiff.usage.no-common =   -3, --no-common            no mostres les paraules comunes
mdiff.usage.auto-pager =   -A, --auto-pager           crida a un paginador automàticament
mdiff.usage.less-mode =   -k, --less-mode            variació del mode d'impressió per a «less»
mdiff.usage.avoid-wraps =   -m, --avoid-wraps          no estengues els camps més enllà del final                              de línia
mdiff.usage.printer =   -o, --printer              empra la sobreimpresió com a les impressores
mdiff.usage.terminal =   -z, --terminal             empra termcap com les pantalles dels terminals
mdiff.usage.item-regexp =   -O, --item-regexp=EXPREG   compara elements tal i com es defineixen a EXPREG
mdiff.usage.word-mode =   -W, --word-mode            compara paraules en lloc de línies
mdiff.usage.stdin = Sense FITXER, o quan FITXER és -, llig l'entrada estàndard.
mdiff.usage.bugs = Informeu dels errors a <wdiff-bugs@gnu.org>.
mdiff.error.try-help = Proveu «{$program} --help» per a obtenir més informació.
mdiff.error.only-one-stdin = només un fitxer pot ser l'entrada estàndar.
mdiff.error.directories = els directoris no estan suportats
mdiff.error.word-two-files = fusió de paraules per a només dos fitxers (de moment)
mdiff.error.two-inputs-options = les opcions -123RSYZ només tenen sentit quan hi ha dos entrades
mdiff.option-unimplemented = s'està descartant l'opció {$program} (no implementada)
