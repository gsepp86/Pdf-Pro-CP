# PDF Pro CP

🇬🇧 [English version](README.en.md)

#### Editor semplice, derivato da **PDF Reader CP**.
#### Programma opensource progettato da **Peppe CP** con l'aiuto della IA.

Lettura e stampa rapida come PDF Reader CP, più un editor per le modifiche più comuni.
Le modifiche **non toccano mai il PDF originale**: si salvano in una copia
(`nome (modificato).pdf`) come annotazioni PDF standard, leggibili anche da altri programmi.

#### Se vuoi contribuire al mio lavoro visto il tempo che ti farò risparmiare nella stampa di tanti file, modifiche rapide, compilazione pdf e funzioni extra esclusive ti lascio in basso il pulsante per contribuire anche con una piccola donazione simbolica visto che una app così utile gratis per sempre non la trovi ovunque apprezzo il gesto ;-)

<a href="https://paypal.me/PeppeCP"><img src="https://img.shields.io/badge/Donate-PayPal-blue.svg?logo=paypal&style=for-the-badge" alt="Donate via PayPal" width="220"></a>


## Screenshot

![Interfaccia di PDF Pro CP](docs/screenshots/interfaccia.png)

![Editor di PDF Pro CP](docs/screenshots/editor.png)

![STAMPA TUTTO semplificata, copie a sinistra e totale fogli a destra](docs/screenshots/stampa-tutto.png)

![Unione di pagine tra schede nella stampa normale, 2 su 1 orizzontale](docs/screenshots/unione-pagine-schede.png)

![Ingrandimento personalizzato al 250% con pagina spostata oltre i margini](docs/screenshots/ingrandimento-250.png)

![Modifica del paragrafo come casella di testo](docs/screenshots/editor-paragrafo.png)

![Timbri APPROVATO e PAGATO sulla pagina](docs/screenshots/timbri.png)

![Finestra per disegnare la firma](docs/screenshots/firma.png)

![Modalità lettura stile ebook](docs/screenshots/modalita-lettura.png)

![Compilazione di un modulo PDF](docs/screenshots/modulo-pdf.png)

## Novità della 1.2.3
- **Editor, caratteri sballati**: molti PDF incorporano solo le lettere già usate nel documento. Se il nuovo testo contiene un carattere che lì non c'è (per esempio una cifra nuova in un importo), prima la sostituzione veniva forzata dentro quel carattere e uscivano quadratini o lettere sbagliate. Ora in quel caso la parte cambiata viene coperta e riscritta con un carattere **simile** all'originale (grassetto, corsivo o con grazie), non identico. È un miglioramento, non la correzione completa: per rifinire dimensione e allineamento serve ancora un PDF di esempio con valori fittizi.
- **Avvio su PC puliti**: il runtime Microsoft (VCRUNTIME) è ora incorporato nel programma, così non va più installato a parte su un computer appena formattato.

## Novità della 1.2.2

- **Protezione con password al salvataggio**: quando salvi un PDF compare una piccola finestra con la spunta «Proteggi con password» (non attiva di partenza). Se la attivi, il file salvato si apre solo con la password scelta (cifratura AES-256); dopo l'apertura stampa, copia e modifica restano consentite.

## Novità della 0.5.0

- **Paragrafo come casella di testo**: «Modifica testo» apre tutto il paragrafo, con il testo che va a capo da solo nella copia salvata.
- **Firma**: disegni la firma col mouse e la metti sulla pagina; resta solo nel programma.
- **Timbri**: APPROVATO, PAGATO, RICEVUTO, CONFORME, URGENTE, COPIA (in inglese APPROVED, PAID, RECEIVED, CONFORMING, URGENT, COPY), scritta personalizzata e **immagine personalizzata** da file PNG/JPG.
- **Copia area e Incolla**: copi un pezzo di pagina e lo incolli dove vuoi, anche in un'altra scheda.
- **Modalità lettura stile ebook** (menu File): solo le parole riadattate, caratteri regolabili, dove il PDF contiene testo vero.
- Nuove scritte in inglese quando la lingua selezionata è inglese. **Nessuna analitica**: niente viene inviato fuori.

## Novità della 0.4.0

- **Tastiera nelle finestre**: **Invio** conferma l'azione principale (per esempio Stampa), **Esc** annulla o chiude, **Tab** e **Maiusc+Tab** si spostano tra campi e pulsanti con il fuoco ben visibile. Invio non attiva mai da solo azioni distruttive come chiudere senza salvare; nel testo multilinea dell'editor Invio va a capo e **Ctrl+Invio** conferma.

## Novità della 0.3.0

- **STAMPA TUTTO più semplice**: finestra sobria con caratteri moderati; le copie che stanno per essere stampate sono in una sezione separata a sinistra e il **totale dei fogli** è in grande a destra.
- **Unione di pagine tra schede nella stampa normale**: nella finestra **Stampa** si scelgono le pagine di ogni scheda aperta (per esempio pagina 1 di un file e pagina 4 di un altro) e si possono stampare insieme (**Stampa gruppo**) oppure unire in un nuovo PDF (**Unisci in PDF**), anche con 2, 4, 6, 9 o 16 pagine per foglio. Le modifiche non salvate sono incluse.
- **Finestra di stampa regolata sul foglio**: foglio orizzontale, finestra più larga e anteprima orizzontale e dritta con le pagine affiancate; foglio verticale come prima.
- **Ingrandimento e riduzione personalizzati dal 10% al 400%**, con spostamento della pagina nel foglio anche fuori dai margini, per ingrandire solo la zona che serve; anche con più pagine per foglio.
- **Condividi nel menu File**: copia il file per incollarlo in WhatsApp o in una e-mail, apre WhatsApp o la posta, copia il percorso e mostra il file nella cartella. Con modifiche non salvate viene condivisa una copia con le modifiche, mai l'originale vecchio.

## Editor (pulsante matita in alto, oppure File > Modifica PDF)

- **Modifica testo**: clicca una riga già presente e riscrivila; nella copia il testo vecchio viene sostituito
- **Aggiungi testo**: clic o trascina sulla pagina e scrivi (dimensione e colore a scelta)
- **Evidenzia / Sottolinea / Barra**: trascina sull'area, oppure seleziona il testo e premi «Applica alla selezione»
- **Nota**: commento con icona gialla
- **Rettangolo / Cerchio / Disegna** (disegno a mano libera)
- **Seleziona/sposta**: sposta gli elementi aggiunti; «Elimina elemento» o tasto Canc per toglierli
- **Annulla / Ripristina** (Ctrl+Z / Ctrl+Y), **Salva copia con modifiche** (Ctrl+S)
- Punto ● sulla scheda = modifiche non salvate; chiudendo viene chiesta conferma

Limiti del prototipo: la modifica del testo esistente lavora una riga alla volta e il testo
nuovo non si riadatta da solo (se è molto più lungo può uscire dai margini); nei PDF con
righe spezzate in più pezzi il vecchio testo viene coperto e riscritto sopra. Niente OCR
sui PDF scansionati, e le modifiche si stampano subito, senza salvare prima.

## Installazione

Installer separato `PDFProCP_Setup_0.4.0.exe`: PDF Pro CP convive con PDF Reader CP
(cartella e impostazioni proprie; icona programma e file PDF semplificata e nitida come PDF Reader CP,
«READ & EDIT» obliquo in alto a sinistra solo nel logo dentro il programma).
L'installer aggiunge al tasto destro dei PDF la voce **«Modifica con PDF Pro CP»**
(e la voce in «Apri con»), senza cambiare il programma predefinito.

## Compilazione

Windows: `build.bat` (scarica PDFium, compila con Cargo, crea l'installer con Inno Setup).
Le icone in `assets/` sono salvate come testo base64 (`*.b64`) e decodificate in compilazione.

Licenza MIT.


