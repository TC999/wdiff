# French catalog for the wdiff rewrite.
# P0 seed: statistics messages only.

wdiff.stats.words = { $count ->
    [one] {$file} : {$count} mot
   *[other] {$file} : {$count} mots
}

wdiff.stats.common = {$count} {$percent} % communs
wdiff.stats.deleted = {$count} {$percent} % supprimés
wdiff.stats.inserted = {$count} {$percent} % insérés
wdiff.stats.changed = {$count} {$percent} % modifiés

# P3: mdiff (usage and errors from upstream po/fr.po; statistics translated here)
mdiff.usage.title1 = mdiff — Traiter plusieurs fichiers et chercher les séquences similaires,
mdiff.usage.title2 = possibilité de produire des listes détaillées de différences et similarités.
mdiff.usage.usage = Utilisation : {$program} [OPTION]... [FICHIER]...
mdiff.usage.operation = Modes opératoires :
mdiff.usage.help =   -h                     (ignoré)
mdiff.usage.verbose =   -v, --verbose          émet des statistiques sur la sortie d'erreur standard
mdiff.usage.help-option =       --help             affiche cette aide et quitte
mdiff.usage.version-option =       --version          affiche la version de programme et quitte
mdiff.usage.formatting = Format de sortie :
mdiff.usage.initial-tab =   -T, --initial-tab       émet TAB au lieu de l'espace initial
mdiff.usage.paginate =   -l, --paginate          pagine la sortie avec « pr »
mdiff.usage.string =   -S, --string[=CHAÎNE]   retient cette nouvelle CHAÎNE utilisateur
mdiff.usage.show-links =   -V, --show-links        affiche références de fichier et lignes en annotations
mdiff.usage.expand-tabs =   -t, --expand-tabs       change les tabulations en espaces à la sortie
mdiff.usage.debugging-header = Débogage :
mdiff.usage.debugging =   -0, --debugging   affiche beaucoup de détails durant le traitement
mdiff.usage.word-header = Options des mots :
mdiff.usage.no-deleted =   -1, --no-deleted           empêche la sortie des mots effacés
mdiff.usage.no-inserted =   -2, --no-inserted          empêche la sortie des mots insérés
mdiff.usage.no-common =   -3, --no-common            empêche la sortie des mots communs
mdiff.usage.auto-pager =   -A, --auto-pager           appelle automatiquement un présentateur
mdiff.usage.less-mode =   -k, --less-mode            variation du mode d'impression : « less »
mdiff.usage.avoid-wraps =   -m, --avoid-wraps          n'étend pas les champs au delà des sauts de ligne
mdiff.usage.printer =   -o, --printer              utilise les commandes de surimpression
mdiff.usage.terminal =   -z, --terminal             utilise « termcap » pour l'affichage sur terminal
mdiff.usage.item-regexp =   -O, --item-regexp=EXPRAT   compare les items définis par l'expr. rationnelle
mdiff.usage.word-mode =   -W, --word-mode            compare les mots au lieu des lignes
mdiff.usage.stdin = Sans FICHIER, ou lorsque FICHIER vaut -, lecture depuis l'entrée standard.
mdiff.usage.bugs = Signaler toute anomalie à <wdiff-bugs@gnu.org>.
mdiff.error.try-help = Exécutez « {$program} --help » pour obtenir des renseignements complémentaires.
mdiff.error.only-one-stdin = un seul fichier peut servir en entrée standard
mdiff.error.directories = répertoires non pris en charge
mdiff.error.word-two-files = fusion de mots pour deux fichiers seulement (jusqu'à maintenant)
mdiff.error.two-inputs-options = les options -123RSYZ n'ont de sens que s'il y a deux entrées
mdiff.option-unimplemented = option {$program} ignorée (non implémentée)
mdiff.stats.reading = { $count ->
    [one] Lecture de {$file}, {$count} élément
   *[other] Lecture de {$file}, {$count} éléments
}
mdiff.stats.file-count = { $count ->
    [one] {$count} fichier
   *[other] {$count} fichiers
}
mdiff.stats.item-count = { $count ->
    [one] {$count} élément
   *[other] {$count} éléments
}
mdiff.stats.cluster-count = { $count ->
    [one] {$count} groupe
   *[other] {$count} groupes
}
mdiff.stats.member-count = { $count ->
    [one] {$count} membre
   *[other] {$count} membres
}
mdiff.stats.overlap-count = { $count ->
    [one] {$count} chevauchement
   *[other] {$count} chevauchements
}
mdiff.stats.read-summary = Résumé de la lecture : {$files}, {$items}
mdiff.stats.work-summary = Résumé du travail : {$clusters}, {$members}
mdiff.stats.work-summary-overlaps = Résumé du travail : {$clusters}, {$members}, {$overlaps}
