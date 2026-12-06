# Domande bloccanti

Ogni domanda ha un default e ferma un passo finché non rispondi (o tieni il default).

## q1 · Un database D1 per utente, o uno solo con tenant_id?
- blocca: ops
- default: Uno solo, con tenant_id in ogni tabella e il controllo ON di AICyberSec.
- risposta:

## q2 · Accesso con link via email o con un fornitore d'identità?
- blocca: g-ux
- default: Link via email: meno dipendenze per 50 utenti.
- risposta:

## q3 · Ogni spazio su un sottodominio o su un percorso?
- blocca: ops
- default: Percorso (/s/<nome>): un certificato solo.
- risposta:
