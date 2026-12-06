# Cortex Tauri: checklist di parità con l'app Swift (T8)

*6/12/2026, round T8. Fonte delle righe: `../docs/piano-tauri.md` §4. Parità = stesso comportamento
osservabile, stessi file, stesse scorciatoie dove ha senso. Da firmare: Francesco, dopo le prove a mano
(tutte con dati isolati in `/tmp`; con i suoi dati veri solo quando lo decide lui, dopo il passaggio).*

Stato: **fatto** (c'è, con un test automatico) · **parziale** (c'è, ma un pezzo manca o si prova solo a
mano) · **mancante**. I test Rust sono in `src-tauri/tests/<file>.rs` (nome della funzione), quelli
dell'interfaccia in `src/test/<file>` (titolo del caso). «A mano» = prova da fare, non ancora fatta da
me se non dove è detto.

## Progetti

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Elenco da `projects.json` identico a Swift | fatto | `chat_format.rs` `projects_json_identico_a_swift`, `projects_json_scritto_da_tauri_ha_il_formato_swift`; `projects.rs` `legge_il_file_scritto_da_swift`; `t8_andata_ritorno.rs` (Swift → Tauri → Swift, `ProjectStore` vero) | — |
| Aggiungi cartella | fatto | `chat.test.tsx` «+ aggiunge un progetto scelto con la finestra di sistema»; `t8_andata_ritorno.rs` (`projects::add`, poi letto da `ProjectStore` Swift) | — |
| Tema per progetto | fatto | `chat.test.tsx` «il tema del progetto si cambia dalla barra 2»; `projects.rs` `ipc_usa_camel_case_themeid` | `sacredspace` è solo Tauri: Swift ripiega su `system` (piano §5.8) |
| Cartella mancante | fatto | `shell.test.tsx` «mostra 3 progetti … segna quello mancante»; `smoke-t0.sh` (`missing:1`) | — |
| File rotto → backup, mai sovrascritto | fatto | `projects.rs` `corrotto_scrivibile_va_in_backup`, `corrotto_in_sola_lettura_resta_dov_e` | — |

## Knowledge (scheda File)

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Albero, filtro, cartelle vuote | fatto | `files.rs` `cartelle_vuote_si_ma_non_nascoste_ne_escluse`; `files.test.tsx` «albero, filtro, tastiera…», «il filtro tiene i file che combaciano…»; `smoke-t4.sh` | — |
| Scanner in Rust fuori dal thread UI, 5.000 note al massimo | fatto | `files.rs` `segnala_il_troncamento_oltre_il_massimo_di_note`; `smoke-t4.sh` (2.004 note, task più lungo sul thread UI 4 ms) | — |
| Metadati dai primi 16 KB, file > 2 MB saltati | fatto | `files.rs` `metadati_solo_dal_prefisso_e_niente_oltre_2_mb`, `binari_e_troppo_grandi_non_portano_testo` | — |
| **Wikilink** (`[[Nota]]`: elenco sotto la nota, risolti, cliccabili) | **mancante** | — | Swift (`NoteParser.wikilinks`, `NoteDetailView`) li mostra e li apre; Tauri li ignora (T4: «niente grafo»). Da fare: parser + risoluzione per titolo/nome + elenco e clic in Lettura/Live |
| Server MCP «in lista» | parziale | `agentic.rs` `progetto_ricco_conteggi_e_percorsi`, `prova_mcp_con_server_finto`, `la_scansione_non_avvia_i_server_mcp` | In Tauri stanno nella mappa Agenti (T6), non nell'elenco della Knowledge come in Swift; lo stato si vede solo dopo «Prova la connessione» |

## Editor

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Live / Sorgente / Lettura | fatto | `files.test.tsx` «Live, Sorgente e Lettura cambiano l'editor senza ricrearlo» | Live «abbastanza Obsidian», non identico allo styler Swift: **a mano** |
| Autosave, ricarica da disco, conflitti | fatto | `files.rs` `una_modifica_esterna_fra_lettura_e_salvataggio_e_un_conflitto`, `un_touch_non_e_un_conflitto`, `modifica_scrive_una_volta_e_poi_piu_niente`; `files.test.tsx` «cambiato fuori con modifiche locali: banner di conflitto…» | — |
| Rinomina che segue il file | fatto | `files.rs` `segue_lo_stesso_file_per_identita`, `una_nota_aperta_segue_lo_spostamento_di_una_cartella`; `files.test.tsx` «una nota rinominata fuori segue il nuovo percorso…» | — |
| Newline / BOM / codifica | fatto | `files.rs` `bom_e_a_capo_si_conservano`, `legge_file_non_utf8`, `testo_non_rappresentabile_passa_a_utf8` | — |
| Primo fotogramma < 100 ms anche a 2 MB | fatto | `smoke-t4.sh` (WebView, debug): 17–18 ms a 200 KB, 49–52 ms a 2 MB; bench `files-bench.test.ts`: montaggio 7–9 ms | misurato sul binario **di debug** (lo smoke dei file non esiste in Release); Release sarà uguale o meglio: **stima** |

## Chat

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Tante chat per progetto, un file + indice | fatto | `chat_turns.rs` `tre_chat_con_turni_alternati_restano_separate`; `chat_format.rs` `le_chat_swift_si_leggono_e_si_riscrivono_identiche`, `l_indice_swift_si_legge_e_si_riscrive_identico`; `t8_andata_ritorno.rs` | — |
| Migrazione dal file unico (pre-v11) | fatto | `chat_format.rs` `migrazione_dal_file_unico_senza_perdite_e_idempotente`; `t8_andata_ritorno.rs` (pre-v11 scritto da Swift, migrato da Tauri, riletto da `ConversationArchive` Swift) | — |
| Ripresa `--session-id` / `--resume` | fatto | `chat_turns.rs` `session_id_poi_resume_anche_dopo_il_riavvio`; `smoke-t1.sh` | col CLI vero: **a mano** |
| «Riparti con un riassunto» locale | fatto | `chat_turns.rs` `sessione_sparita_poi_riparti_con_un_riassunto`; `chat.test.tsx` «sessione sparita → Riparti con un riassunto» | — |
| Spazio di lavoro, lock | fatto | `chat_turns.rs` `il_processo_gira_nella_cartella_mostrata`, `seconda_chat_in_modifica_gira_in_sola_lettura_e_lo_dice`, `il_lock_si_libera_su_fine_stop_crash_e_sigkill` | — |
| Permessi Bash/MCP, riquadro Consenti/Rimanda | fatto (più stretti di Swift) | `permissions.rs` (25 test); `chat_turns.rs` `un_rifiuto_un_evento_poi_consenti_rilancia_con_la_regola`, `rimanda_chiude_il_riquadro_senza_rilanciare`; `chat.test.tsx` «un solo riquadro sotto il messaggio giusto…» | regole larghe salvate da Swift si scartano alla lettura (`regole_larghe_salvate_da_swift_si_scartano_alla_lettura`): voluto, ma è una differenza |
| Timeout 120 s, Stop | fatto | `chat_turns.rs` `silenzio_produce_stalled_poi_attendi_e_stop`, `stop_entro_2_secondi_e_conserva_il_testo`; `chat.test.tsx` ««bloccato?» con Attendi e Stop» | — |
| Diagnostica senza segreti | fatto | `chat_turns.rs` `ogni_errore_ha_tipo_e_suggerimento`; argomenti e stderr passati da `summary::redacted_*` | — |
| `CORTEX_DATA_DIR` | fatto | `data_dir.rs` (21 test); tutti gli smoke | — |
| Claude Code vero | **a mano** | — | mai lanciato nei round (regola): argomenti provati solo col finto. Prima prova vera con un progetto in `/tmp` |

## Terminale

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Shell di login e agenti | fatto | `terminal_command.rs` `shell_di_login_nella_cartella`, `claude_nuova_ripresa_e_continua`, `codex_e_qwen_tengono_solo_il_modello_locale`, `grok_e_gemini_partono_nudi`; `terminal_pty.rs` `pty_echo_e_uscita`; `smoke-t2.sh` | agenti veri: **a mano** |
| ⇧Invio = ESC+CR | fatto | `terminal_pty.rs` `maiusc_invio_arriva_come_esc_cr` | — |
| session-id / Riapri con `--resume` | fatto | `terminal_pty.rs` `riapri_dopo_il_riavvio_riprende_claude` | — |
| Persistenza senza scrollback | fatto | `t2_format.rs` `lo_store_dei_terminali_riscrive_il_file_swift_identico`; `t8_andata_ritorno.rs` (terminale aperto da Tauri letto da Swift) | — |
| Campanella / 8 s di silenzio → Attenzione | fatto | `terminal_pty.rs` `campanella_di_un_agente_crea_un_attenzione_e_tornare_la_risolve`; unit `silenzio_dopo_output_vuol_dire_attesa`; `smoke-t3.sh` | — |
| Lock se è un agente | fatto | `terminal_pty.rs` `agente_prende_il_lock_e_lo_rilascia_all_uscita` | — |
| WebGL o DOM senza ghosting | parziale | `terminal.test.tsx` (ripiego al DOM) | ghosting con l'output di un agente vero: **a mano** (criterio 6 di T2, mai fatto) |

## Sessioni

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| `cortex/<slug>`, worktree, agente, log, diff | fatto | `sessions_git.rs` `crea_diff_e_approva_con_merge_no_ff`, `log_riagganciato_a_meta_senza_buchi_ne_doppioni`; `smoke-t2.sh` | — |
| Approva (`merge --no-ff`) / Scarta | fatto | `sessions_git.rs` `crea_diff_e_approva…`, `scarta_toglie_worktree_e_branch_anche_con_modifiche`, `conflitto_annullato_e_nulla_cambia` | — |
| Stesso `sessions.json` | fatto | `t2_format.rs` `sessioni_swift_lette_e_riscritte_identiche`, `sessioni_v1_senza_turni_e_agenti_interrotti_al_riavvio`; `t8_andata_ritorno.rs` (in corso → interrotta, riletta da Swift) | — |
| Codex / Qwen / Grok / Gemini | parziale | `terminal_command.rs` (comandi); `sessions_git.rs` con agente finto | con gli agenti veri: **a mano** |

## Attenzioni

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Elenco (terminali, chat, Sessioni) | fatto (più di Swift: file `attentions.json`) | `attentions.rs` (10 test); `attention.test.tsx`; `smoke-t3.sh` | Swift non legge `attentions.json`: le Attenzioni create in Tauri non si vedono in Swift (e viceversa le sue restano in memoria) |

## Impostazioni

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Tema | fatto | `shell.test.tsx` «le Impostazioni cambiano il tema subito»; `themes.rs` | — |
| Agenti (`agents.json`) | fatto | `t2_format.rs` `agenti_swift_letti_e_riscritti_identici`, `agenti_legacy_migrati_e_file_rotto_messo_da_parte`; `t8_andata_ritorno.rs` | — |
| Chat (modo predefinito, timeout) in `agents.json` | fatto | `attentions.rs` `impostazioni_chat_in_agents_json_senza_toccare_il_resto` | archiviazione automatica (giorni) solo Tauri (`tauri-settings.json`) |
| Terminale (`terminal-settings.json`) | fatto | `t2_format.rs` `impostazioni_del_terminale_come_swift`; `t8_andata_ritorno.rs` (cambiata da Tauri, letta da Swift) | — |
| Permessi predefiniti (`chat-permissions.json`) | fatto | `chat_format.rs` `chat_permissions_identico_a_swift`; `t8_andata_ritorno.rs` (`ChatPermissionDefaults` Swift vero nei due sensi) | — |
| **Dati › Scrivi sui dati reali** (T8) | fatto | `passaggio.rs` (7 test sul marcatore, 3 sulla verifica); `passaggio.test.tsx` (6 casi); `smoke-t8.sh` | spento; si accende solo con `scripts/passaggio-dati.sh --esegui --abilita` |

## Agenti

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Rilevamento dal PATH della shell di login | parziale | usato da tutti i test con `fixed_search_path` | la shell di login vera (`login_shell_path`) non ha un test automatico: **a mano** (Impostazioni › Agenti › Rileva di nuovo, con HOME finto) |
| Modelli locali (Codex, Qwen) | fatto | `terminal_command.rs` `codex_e_qwen_tengono_solo_il_modello_locale` | — |
| Flag pericolosi rifiutati | fatto | `terminal_command.rs` `nessun_programma_salta_i_permessi`; unit `nessun_default_salta_i_permessi`; `sessions_git.rs` `un_flag_nel_prompt_non_e_un_argomento_pericoloso` | — |

## Temi

| Cosa | Stato | Prova | Gap |
|---|---|---|---|
| Token JSON, system + TeamSystem, chiaro/scuro, `Themes/` | fatto | `themes.rs` `tema_valido_con_ripieghi_di_sistema`, `temi_non_validi_con_i_messaggi_di_swift`, `import_valido_si_installa_e_si_elenca_non_valido_no`; `theme.test.ts` | aspetto fianco a fianco con Swift: **a mano** |

## Stub che restano stub

| Cosa | Stato | Note |
|---|---|---|
| Server MCP «veri» dentro Cortex | come Swift | in Tauri c'è il server `cortex_*` dei bot (T5), solo per i loro turni |
| Titolare delle Attenzioni oltre ai terminali | superato | Tauri le ha per chat, Sessioni, bot, pipeline (T3–T7) |

## Dati e passaggio (T8)

| Cosa | Stato | Prova |
|---|---|---|
| Andata e ritorno Swift ↔ Tauri (chat, indice, pre-v11, progetti, terminali, Sessioni, permessi, agenti, impostazioni) | fatto | `t8_andata_ritorno.rs`; `smoke-t8.sh` punto 8: `genera-t8.swift` (store Swift veri) scrive, Tauri legge (stesso riassunto) e lavora, Swift rilegge **e riscrive ogni file identico byte per byte** |
| Verifica di una cartella dati in sola lettura | fatto | `passaggio.rs` `verifica_trova_rotti_piu_recenti_legacy_e_link_senza_toccare_nulla`, `verifica_permessi_e_chat_dei_bot_con_le_regole_dell_app`, `verifica_della_cartella_swift_pulita_e_del_cli` |
| Backup, verifica, marcatore, spegnimento, ripristino (anche fallito a metà) | fatto | `smoke-t8.sh` punti 1–7 (solo `/tmp`) |
| Due app sugli stessi dati | fatto (lato Tauri) | `instance.rs`, `data_dir.rs`, `chat_turns.rs` `app_swift_aperta_prima_di_una_scrittura_blocca_e_lo_dice`. Swift non scrive `.instance.lock`: Tauri la vede solo da `ps` |

## Prove a mano da fare (Francesco)

1. Chat con il **Claude vero** su un progetto in `/tmp` (README › Provare la chat a mano, senza
   `CORTEX_CLAUDE_BIN`): ripresa, rifiuto di un permesso, Stop.
2. Terminale con Claude/Codex veri: ghosting WebGL, ⇧Invio, Riapri.
3. Sessione con un agente vero, Approva e Scarta.
4. Impostazioni › Agenti › Rileva di nuovo (PATH della shell di login).
5. Live di una nota vera (copiata in `/tmp`) accanto a Swift.
6. Il passaggio (`README` › Passaggio ai dati veri) prima in prova, poi solo se tutto torna.

Firma: ______________________ data: __________
