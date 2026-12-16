# PDF Pro CP

Prototipo con editor semplice, derivato da **PDF Reader CP**.
Programma opensource progettato da **Peppe CP** con l'aiuto della IA.

Lettura e stampa rapida come PDF Reader CP, più un editor per le modifiche più comuni.
Le modifiche **non toccano mai il PDF originale**: si salvano in una copia
(`nome (modificato).pdf`) come annotazioni PDF standard, leggibili anche da altri programmi.

## Editor (pulsante matita in alto, oppure File > Modifica PDF)

- **Testo**: clic o trascina sulla pagina e scrivi (dimensione e colore a scelta)
- **Evidenzia / Sottolinea / Barra**: trascina sull'area, oppure seleziona il testo e premi «Applica alla selezione»
- **Nota**: commento con icona gialla
- **Rettangolo / Cerchio / Disegna** (disegno a mano libera)
- **Seleziona/sposta**: sposta gli elementi aggiunti; «Elimina elemento» o tasto Canc per toglierli
- **Annulla / Ripristina** (Ctrl+Z / Ctrl+Y), **Salva copia con modifiche** (Ctrl+S)
- Punto ● sulla scheda = modifiche non salvate; chiudendo viene chiesta conferma

Limiti del prototipo: non modifica il testo già presente nel PDF (si aggiunge sopra),
non fa OCR sui PDF scansionati, e per stampare le modifiche bisogna aprire la copia salvata.

## Installazione

Installer separato `PDFProCP_Setup_0.1.0.exe`: PDF Pro CP convive con PDF Reader CP
(cartella, impostazioni e icona programma proprie; l'icona dei file PDF resta la stessa).
L'installer aggiunge al tasto destro dei PDF la voce **«Modifica con PDF Pro CP»**
(e la voce in «Apri con»), senza cambiare il programma predefinito.

## Compilazione

Windows: `build.bat` (scarica PDFium, compila con Cargo, crea l'installer con Inno Setup).
Le icone in `assets/` sono salvate come testo base64 (`*.b64`) e decodificate in compilazione.

Licenza MIT. Donazioni facoltative: https://paypal.me/PeppeCP
