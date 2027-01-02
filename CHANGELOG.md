# Changelog

## 1.2.3 — editor: niente più caratteri sballati con i font incorporati parziali; VCRUNTIME incorporato (2027-01-02)

- **Editor, caratteri sballati**: molti PDF incorporano solo le lettere già usate nel documento. Se il nuovo testo contiene un carattere che lì non c'è (per esempio una cifra nuova in un importo), prima la sostituzione veniva forzata dentro quel carattere e uscivano quadratini o lettere sbagliate. Ora in quel caso la parte cambiata viene coperta e riscritta con un carattere **simile** all'originale (grassetto, corsivo o con grazie), non identico. È un miglioramento, non la correzione completa: per rifinire dimensione e allineamento serve ancora un PDF di esempio con valori fittizi.
- **Avvio su PC puliti**: il runtime Microsoft (VCRUNTIME) è ora incorporato nel programma, così non va più installato a parte su un computer appena formattato.

## 1.2.2 — protezione con password al salvataggio (2026-12-29)

- **Protezione con password al salvataggio**: quando salvi un PDF compare una piccola finestra con la spunta «Proteggi con password» (non attiva di partenza). Se la attivi, il file salvato si apre solo con la password scelta (cifratura AES-256); dopo l'apertura stampa, copia e modifica restano consentite.

## 1.2.1 — campi a tendina nei moduli (2026-12-28)

- La scelta nei campi a tendina (combo/list) dei moduli viene scritta nel campo vero del PDF, leggibile anche dai sistemi automatici come con Adobe.

## 1.2.0 — compilazione moduli PDF (2026-12-28)

Salto di versione deciso da Jos: base solida, molte funzioni già utilizzabili (lettura, stampa, editor, firma, timbri, lettura ebook, moduli), anche se la modifica del testo esistente non è ancora perfetta.

- Compilazione dei moduli PDF (AcroForm): clic su un campo testo o scelta per scrivere/scegliere il valore, checkbox e radio si commutano al clic. I valori si vedono in anteprima, si stampano anche senza salvare e si salvano in una copia (originale mai sovrascritto). Scritte in inglese se la lingua è inglese.

## 0.5.5 — dimensione carattere nella modifica (2026-12-28)

- Il dato riscritto non esce più grande dell'originale: la dimensione del
  carattere è limitata all'altezza reale del rigo.

## 0.5.4 — anteprima modifica fedele, orizzontale più piccola (2026-12-28)

- L'anteprima della modifica copre solo la parte cambiata (prima ridisegnava
  tutto il rigo in normale, facendo sembrare perso il grassetto) e la mostra
  in grassetto; rilevamento del grassetto originale rafforzato.
- Anteprima di stampa orizzontale più piccola.

## 0.5.3 — grassetto nella modifica e stampa compatta (2026-12-28)

- «Modifica testo» copre e riscrive solo la parte cambiata della riga, con un
  carattere simile all'originale (grassetto, corsivo, con grazie, larghezza fissa):
  il resto della riga, grassetto compreso, resta quello originale.
- Finestra di stampa più compatta: unione schede, poster, colore e salva in PDF
  stanno in «Impostazioni extra» a tendina; anteprima orizzontale meno larga.

## 0.5.2 — numeri fogli anteprima più grandi (2026-12-28)

- L'area dei numeri dei fogli in anteprima di stampa usa tutto lo spazio fino in
  fondo alla finestra; sotto, il totale dei fogli è scritto più grande.

## 0.5.1 — correzione Modifica testo (2026-12-28)

- «Modifica testo» torna a correggere la riga cliccata con il carattere originale;
  trascinando sul testo si sceglie solo il pezzo da correggere.
- L'intero paragrafo come casella di testo è una scelta nella finestra
  («Modifica intero paragrafo»), non più il comportamento automatico.
- Anteprima di stampa: i numeri dei fogli non si fermano più a 40; si vedono tutti
  (scorrevoli) con il totale scritto sopra, così non sembra che le pagine siano meno.

## 0.5.0 — firma, timbri, copia area, lettura ebook (2026-12-28)

- «Modifica testo» apre tutto il paragrafo come una casella di testo, con a capo automatico.
- Nuovo strumento Firma: disegni la firma col mouse e la metti sulla pagina.
- Timbri pronti (APPROVATO, PAGATO, RICEVUTO, CONFORME, URGENTE, COPIA; in inglese
  APPROVED, PAID, RECEIVED, CONFORMING, URGENT, COPY), timbro con scritta personalizzata
  e immagine personalizzata (timbro/logo da file PNG/JPG).
- Copia area e Incolla: copi un pezzo di pagina e lo incolli dove vuoi, anche in un'altra scheda.
- Modalità lettura stile ebook (File > Modalità lettura): solo le parole riadattate,
  caratteri regolabili, dove il PDF contiene testo vero.
- Nuove scritte in inglese quando la lingua selezionata è inglese. Nessuna analitica.

## 0.4.0 — Invio, Esc e Tab nelle finestre (2026-12-24)

- **Tastiera nelle finestre**: **Invio** conferma l'azione principale (per esempio Stampa), **Esc** annulla o chiude, **Tab** e **Maiusc+Tab** si spostano tra campi e pulsanti con il fuoco ben visibile. Invio non attiva mai da solo azioni distruttive come chiudere senza salvare; nel testo multilinea dell'editor Invio va a capo e **Ctrl+Invio** conferma.

## 0.3.0 — stampa tutto semplice, unione tra schede, condividi (2026-12-24)

- **STAMPA TUTTO più semplice**: finestra sobria con caratteri moderati; le copie che stanno per essere stampate sono in una sezione separata a sinistra e il **totale dei fogli** è in grande a destra.
- **Unione di pagine tra schede nella stampa normale**: nella finestra **Stampa** si scelgono le pagine di ogni scheda aperta (per esempio pagina 1 di un file e pagina 4 di un altro) e si possono stampare insieme (**Stampa gruppo**) oppure unire in un nuovo PDF (**Unisci in PDF**), anche con 2, 4, 6, 9 o 16 pagine per foglio. Le modifiche non salvate sono incluse.
- **Finestra di stampa regolata sul foglio**: foglio orizzontale, finestra più larga e anteprima orizzontale e dritta con le pagine affiancate; foglio verticale come prima.
- **Ingrandimento e riduzione personalizzati dal 10% al 400%**, con spostamento della pagina nel foglio anche fuori dai margini, per ingrandire solo la zona che serve; anche con più pagine per foglio.
- **Condividi nel menu File**: copia il file per incollarlo in WhatsApp o in una e-mail, apre WhatsApp o la posta, copia il percorso e mostra il file nella cartella. Con modifiche non salvate viene condivisa una copia con le modifiche, mai l'originale vecchio.

## 0.2.5 — icona definitiva (2026-12-23)

- Icona come l'originale: foglio con angolo tagliato, rosso acceso, scritta PDF
  grande e in basso, niente righe grigie e niente matita.
- Logo dentro il programma: «READ & EDIT» obliquo in alto a sinistra.

## 0.2.4 — logo in alto a destra, icona nitida (2026-12-23)

- Logo dentro il programma: «READ & EDIT» su due righe, obliquo in alto a destra.
- Icona programma/barra e file PDF ridisegnata semplice e nitida a ogni dimensione
  (niente effetto sfocato in barra applicazioni).

## 0.2.3 — logo Read & Edit (2026-12-23)

- Logo dentro il programma senza matita davanti alla scritta PDF:
  «Read & Edit» piccolo e obliquo sulla sinistra. Icona standard invariata.

## 0.2.2 — icona standard (2026-12-16)

- Icona programma, barra e file PDF: standard semplice come PDF Reader CP
  (la matita piccola non si notava). Matita grande stilizzata, con linea disegnata,
  solo nel logo dentro il programma aperto.

## 0.2.1 — stampa senza salvare (2026-12-16)

- Le modifiche non salvate vanno in stampa (e in anteprima di stampa) senza dover
  prima salvare la copia; anche «Salva in PDF» le include.

## 0.2.0 — modifica testo esistente (2026-12-16)

- Nuovo strumento «Modifica testo»: clic su una riga già presente, si corregge e
  nella copia salvata il testo vecchio viene sostituito (oggetto PDF riscritto;
  se la riga è spezzata in più pezzi, copertura e riscrittura sopra).
- Icona programma ridisegnata: matita in alto a sinistra, scritta PDF ben leggibile.

## 0.1.0 — prototipo (2026-12-16)

- Prima versione di PDF Pro CP, derivata da PDF Reader CP 3.16.
- Editor semplice: testo, evidenziazione, sottolineatura, barratura, note,
  rettangolo, cerchio, disegno a mano libera; sposta/elimina elementi,
  annulla/ripristina, salvataggio in copia con annotazioni PDF standard.
- L'originale non viene mai sovrascritto; conferma alla chiusura con modifiche non salvate.
- Installer separato, icona programma con matita, icona file PDF invariata,
  voce «Modifica con PDF Pro CP» nel menu tasto destro dei PDF.
