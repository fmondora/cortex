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
- **Progetti**: clic sul nome (o sulla freccia, se il progetto è chiuso) riprende l'ultima chat del progetto.
- **Chat recenti e archiviate**: per progetto si vedono al massimo 5 chat recenti; quelle ferme da più di
  4 giorni finiscono in «Archiviate», richiudibile. Cortex ne ha 7, di cui 3 archiviate; finance 1.
  Scrivere in una chat archiviata la riporta tra le recenti.
- **Nuova chat**: «+ Nuova chat» in cima alle chat di ogni progetto, un clic. Il titolo «Nuova chat» si
  sostituisce da solo con le prime parole del primo messaggio. «Domande sul glossario» è già vuota.
- **Nota**: Lettura e Modifica.
- **Lavoro**: diff con Approva e Scarta (e Annulla). Approvare il lavoro di gittana toglie un'attenzione.
- **Bot**: schede Profilo e Chat. Nel Profilo: Soul modificabile, pianificazione, permesso (Chiedi /
  Accetta modifiche), un interruttore per progetto (il Tester agisce su cortex e gittana, non su finance)
  e il feed. «Fai un giro adesso» simula un giro rispettando gli interruttori di quel momento.
  Rispondere al Revisore nella scheda Chat toglie la sua attenzione.
- **Sveglia del Tester**: 4 secondi dopo l'avvio (una volta per caricamento) il Tester si sveglia: una riga
  nel suo feed, il badge sale di due, in Attenzioni arrivano una proposta su cortex (Approva avvia il
  Lavoro e ci porta lì, Scarta la chiude) e una segnalazione su finance, dove non ha il permesso
  (Ricevuto o Scarta, nessun Lavoro aperto). Ricarica la pagina per rivederla.
  Se spegni cortex prima di approvare, Approva si disattiva: la proposta si può solo scartare.
  I Lavori aperti dai bot girano 6 secondi, poi diventano «da rivedere» con un diff finto.
- **Terminale**: finto, accetta `echo …`, `pwd`, `clear`.
