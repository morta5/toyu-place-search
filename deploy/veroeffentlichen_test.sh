#!/bin/bash
# Prüft geo-veroeffentlichen ohne Cluster: eine kubectl-Attrappe führt "exec" in Verzeichnissen je Pod aus.
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir -p "$t/bin" "$t/lokal/releases/20261224T000000Z/index" "$t/pods/geo-adressen-0/releases" "$t/pods/geo-adressen-1/releases"
echo inhalt > "$t/lokal/releases/20261224T000000Z/index/meta.json"
echo '{}' > "$t/lokal/releases/20261224T000000Z/protokoll.json"
ln -s releases/20261224T000000Z "$t/lokal/aktiv"
cat > "$t/bin/kubectl" <<'K'
#!/bin/bash
# Aufruf: kubectl -n geo exec [-i] <pod> -- sh -c <befehl> [name args...]
while [[ $1 != exec ]]; do shift; done; shift
[[ $1 == -i ]] && shift
pod=$1; shift 2
[[ -e $PODS/$pod/weg ]] && exit 1
cd "$PODS/$pod"
befehl=$3; shift 3
exec env PATH="$PODS/bin:$PATH" DATEN="$PODS/$pod" sh -c "${befehl//\/daten/$PODS/$pod}" "$@"
K
mkdir -p "$t/pods/bin"
cat > "$t/pods/bin/geo-pipeline" <<'K'
#!/bin/sh
# "uebernehmen <id>"
[ -e "$DATEN/kaputt" ] && exit 1
ln -sfn "releases/$2" "$DATEN/aktiv"
echo "$2" >> "$DATEN/uebernommen"
echo "$GEO_RELOAD_URL" >> "$DATEN/reload_url"
K
chmod +x "$t/bin/kubectl" "$t/pods/bin/geo-pipeline"
export GEO_RELOAD_URL=http://dienst/reload
lauf() { PODS="$t/pods" GEO_ROOT="$t/lokal" KUBECTL="$t/bin/kubectl" GEO_NTFY_URL= sh "$hier/geo-veroeffentlichen"; }
# erste Lieferung: im Pod läuft noch kein Dienst, es darf nicht neu geladen werden (sonst "Connection refused" und verworfen)
lauf >/dev/null
[[ -z "$(cat "$t/pods/geo-adressen-0/reload_url")" ]] || { echo "erste Lieferung will neu laden" >&2; exit 1; }
rm "$t"/pods/geo-adressen-?/aktiv "$t"/pods/geo-adressen-?/uebernommen "$t"/pods/geo-adressen-?/reload_url
pruefe() { if ! eval "$1"; then echo "FEHLER: $2" >&2; exit 1; fi; }

lauf
for p in 0 1; do
  pruefe "[ \$(readlink $t/pods/geo-adressen-$p/aktiv) = releases/20261224T000000Z ]" "Pod $p nicht umgeschaltet"
  pruefe "cmp -s $t/pods/geo-adressen-$p/releases/20261224T000000Z/index/meta.json $t/lokal/aktiv/index/meta.json" "Pod $p: Inhalt fehlt"
done
lauf
pruefe "[ \$(wc -l < $t/pods/geo-adressen-0/uebernommen) = 1 ]" "unveränderter Stand wurde erneut übertragen"
# ein Pod fehlt: der andere wird trotzdem versorgt, der Lauf meldet den Fehler
rm "$t/pods/geo-adressen-0/aktiv" "$t/pods/geo-adressen-1/aktiv"; touch "$t/pods/geo-adressen-0/weg"
if lauf 2>/dev/null; then echo "FEHLER: fehlender Pod blieb unbemerkt" >&2; exit 1; fi
pruefe "[ -L $t/pods/geo-adressen-1/aktiv ]" "zweiter Pod nicht versorgt"
echo ok
