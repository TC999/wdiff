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
