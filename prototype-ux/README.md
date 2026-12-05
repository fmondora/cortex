# Cortex · prototipo UX

Prototipo cliccabile **a dati finti** per ragionare sul look della futura interfaccia.
Niente backend, niente agenti, niente persistenza: lo stato vive in memoria e si azzera ricaricando la pagina.
Note, chat e diff sono inventati; `cortex`, `gittana` e `finance` sono solo etichette.

Stack: Vite, React 19, TypeScript, Tailwind CSS 4, lucide-react (lo stesso previsto per la UI Tauri).

## Avvio

```sh
cd prototype-ux
npm install
npm run dev
```

Poi apri <http://localhost:5173> (se la porta è occupata Vite propone la successiva e la stampa nel terminale).

`npm run build` controlla i tipi e produce `dist/`. `npm run preview` serve la build.

## Cosa provare

- **Sidebar**: Attenzioni (con badge), i tre progetti espandibili (Chat, Note, Lavori), i due bot.
  In fondo: dove sta il terminale (nella chat o nella barra) e il tema (Auto, Chiaro, Scuro).
- **Chat**: Invio invia, ⇧Invio va a capo. La risposta arriva a pezzi, simulata.
  Sali a leggere durante lo streaming: non ti riporta giù, compare «Vai in fondo».
  La prima risposta della chat «Bozze del manifesto lorem» ha la riga «3 strumenti usati».
  Il piè di pagina «cartella: … · sola lettura» apre un piccolo menu.
- **Nuova chat**: il «+» accanto a Chat in ogni progetto. «Domande sul glossario» è già vuota.
- **Nota**: Lettura e Modifica.
- **Lavoro**: diff con Approva e Scarta (e Annulla). Approvare il lavoro di gittana toglie un'attenzione.
- **Bot**: rispondere al Revisore toglie l'altra attenzione.
- **Terminale**: finto, accetta `echo …`, `pwd`, `clear`.
