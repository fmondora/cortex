# T8: parità, prestazioni, release

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`.*

## Obiettivo

Chiudere la parità con l'app Swift (piano §4), misurare i target (piano §1), fare la build Release firmata ad hoc e decidere con Francesco l'installazione affiancata. Togliere la protezione «sola lettura sui dati reali» solo con il suo ok.

## Contenuto

- **Checklist di parità** riga per riga (piano §4), ciascuna con test o prova a mano documentata.
- **Misure** sul binario Release: avvio a freddo < 1 s, RAM a riposo < 200 MB, nota 2 MB < 100 ms, streaming 60 fps / < 8 ms, `.app` < 20 MB. Numeri veri nel resoconto, stime segnate come tali.
- **Andata e ritorno con Swift** su una copia in `/tmp` dei dati di prova: Tauri scrive, Swift legge, e viceversa (chat, progetti, terminali, Sessioni).
- **Build Release** `npm run tauri build` con `signingIdentity: "-"`; nessuna notarizzazione salvo richiesta.
- **Installazione** in `~/Applications/Cortex Tauri.app` solo con l'ok di Francesco, solo se l'app Swift non è aperta, con backup; l'app Swift resta.
- Interruttore «scrivi sui dati reali» in Impostazioni › Dati, attivo solo dopo questa fase.

## Criteri di accettazione

Checklist firmata da Francesco; misure entro i target o spiegate; andata e ritorno senza perdite; app installata e avviata senza toccare l'app Swift.

## Rischi

Differenze di comportamento nascoste: la checklist si fa con le sue chat e i suoi progetti reali **solo** quando lo decide lui.
