# PDF Pro CP 1.2.3

## Novità della 1.2.3
- **Editor, caratteri sballati**: molti PDF incorporano solo le lettere già usate nel documento. Se il nuovo testo contiene un carattere che lì non c'è (per esempio una cifra nuova in un importo), prima la sostituzione veniva forzata dentro quel carattere e uscivano quadratini o lettere sbagliate. Ora in quel caso la parte cambiata viene coperta e riscritta con un carattere **simile** all'originale (grassetto, corsivo o con grazie), non identico. È un miglioramento, non la correzione completa: per rifinire dimensione e allineamento serve ancora un PDF di esempio con valori fittizi.
- **Avvio su PC puliti**: il runtime Microsoft (VCRUNTIME) è ora incorporato nel programma, così non va più installato a parte su un computer appena formattato.

# PDF Pro CP 1.2.2

## Novità della 1.2.2
- **Protezione con password al salvataggio**: quando salvi un PDF compare una piccola finestra con la spunta «Proteggi con password» (non attiva di partenza). Se la attivi, il file salvato si apre solo con la password scelta (cifratura AES-256); dopo l'apertura stampa, copia e modifica restano consentite.

# PDF Pro CP 0.5.0 — prototipo con editor

## Novità della 0.5.0
- **Tastiera nelle finestre**: **Invio** conferma l'azione principale (per esempio Stampa), **Esc** annulla o chiude, **Tab** e **Maiusc+Tab** si spostano tra campi e pulsanti con il fuoco ben visibile. Invio non attiva mai da solo azioni distruttive come chiudere senza salvare; nel testo multilinea dell'editor Invio va a capo e **Ctrl+Invio** conferma.

## Novità della 0.3.0
- **STAMPA TUTTO più semplice**: finestra sobria con caratteri moderati; le copie che stanno per essere stampate sono in una sezione separata a sinistra e il **totale dei fogli** è in grande a destra.
- **Unione di pagine tra schede nella stampa normale**: nella finestra **Stampa** si scelgono le pagine di ogni scheda aperta (per esempio pagina 1 di un file e pagina 4 di un altro) e si possono stampare insieme (**Stampa gruppo**) oppure unire in un nuovo PDF (**Unisci in PDF**), anche con 2, 4, 6, 9 o 16 pagine per foglio. Le modifiche non salvate sono incluse.
- **Finestra di stampa regolata sul foglio**: foglio orizzontale, finestra più larga e anteprima orizzontale e dritta con le pagine affiancate; foglio verticale come prima.
- **Ingrandimento e riduzione personalizzati dal 10% al 400%**, con spostamento della pagina nel foglio anche fuori dai margini, per ingrandire solo la zona che serve; anche con più pagine per foglio.
- **Condividi nel menu File**: copia il file per incollarlo in WhatsApp o in una e-mail, apre WhatsApp o la posta, copia il percorso e mostra il file nella cartella. Con modifiche non salvate viene condivisa una copia con le modifiche, mai l'originale vecchio.

## Editor
- **Stampa senza salvare**: le modifiche si stampano subito e si vedono in anteprima,
  senza dover prima salvare la copia; anche «Salva in PDF» le include
- **Modifica testo**: clicca una riga già presente nel PDF e riscrivila; nella copia
  salvata il testo vecchio viene sostituito
- Aggiungi testo, evidenziazione, sottolineatura, barratura, note, rettangolo,
  cerchio, disegno a mano libera; sposta/elimina, annulla/ripristina
- Installer separato: convive con PDF Reader CP; icona semplificata e nitida come PDF Reader CP,
  «READ & EDIT» obliquo in alto a sinistra solo nel logo dentro il programma
- Tasto destro su un PDF → «Modifica con PDF Pro CP»

Prototipo da provare: modifica una riga alla volta, niente OCR sugli scansionati.


Novità 0.5.0: paragrafo come casella di testo, Firma, timbri pronti e personalizzati, immagine personalizzata, Copia area/Incolla, modalità lettura stile ebook. Scritte in inglese se la lingua è inglese. Nessuna analitica.
