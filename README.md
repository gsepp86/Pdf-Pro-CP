# PDF Pro CP

## Anteprima

![PDF Pro CP su Windows: lettura e stampa rapida](docs/screenshots/interfaccia.svg)

![Editor di PDF Pro CP: modifica testo e annotazioni](docs/screenshots/editor.svg)

*Anteprima grafica dell’interfaccia.*

Prototipo con editor semplice, derivato da **PDF Reader CP**.
Programma opensource progettato da **Peppe CP** con l'aiuto della IA.

Lettura e stampa rapida come PDF Reader CP, più un editor per le modifiche più comuni.
Le modifiche **non toccano mai il PDF originale**: si salvano in una copia
(`nome (modificato).pdf`) come annotazioni PDF standard, leggibili anche da altri programmi.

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

Installer separato `PDFProCP_Setup_0.2.1.exe`: PDF Pro CP convive con PDF Reader CP
(cartella, impostazioni e icona programma proprie; l'icona dei file PDF resta la stessa).
L'installer aggiunge al tasto destro dei PDF la voce **«Modifica con PDF Pro CP»**
(e la voce in «Apri con»), senza cambiare il programma predefinito.

## Compilazione

Windows: `build.bat` (scarica PDFium, compila con Cargo, crea l'installer con Inno Setup).
Le icone in `assets/` sono salvate come testo base64 (`*.b64`) e decodificate in compilazione.

Licenza MIT. Donazioni facoltative: https://paypal.me/PeppeCP
