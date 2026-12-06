#!/bin/sh
# Deploy di prova finto: nessuna rete. Esce 0 se c'è il segnale «deploy-ok», 3 altrimenti.
if [ -f deploy-ok ]; then echo "deploy di prova: ok"; exit 0; fi
echo "deploy di prova: manca deploy-ok" >&2
exit 3
