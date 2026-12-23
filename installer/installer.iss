; Inno Setup 6 - https://jrsoftware.org/isinfo.php
; PDF Pro CP (prototipo con editor): installazione separata da PDF Reader CP,
; icona programma con matita, icona dei file PDF invariata.
#define AppName "PDF Pro CP"
#define AppVer "0.2.2"
#define Exe "PDFProCP.exe"

[Setup]
AppId={{356CFC19-D414-4C15-ABB3-3FAA1A114355}
AppName={#AppName}
AppVersion={#AppVer}
AppPublisher=Peppe CP
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
OutputDir=..\dist
OutputBaseFilename=PDFProCP_Setup_{#AppVer}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#Exe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "Crea un'icona sul Desktop"; GroupDescription: "Icone aggiuntive:"
Name: "pdfmenu"; Description: "Aggiungi «Modifica con PDF Pro CP» al menu tasto destro dei PDF (e a «Apri con»)"; GroupDescription: "Menu contestuale:"

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\pdf-file.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Registry]
; Voce in "Apri con" + icona dei file PDF invariata (pdf-file.ico).
; Non cambia il programma predefinito: quello lo sceglie l'utente in Windows.
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "PDFProCP.pdf"; ValueData: ""; Flags: uninsdeletevalue; Tasks: pdfmenu
Root: HKA; Subkey: "Software\Classes\PDFProCP.pdf"; ValueType: string; ValueData: "Documento PDF"; Flags: uninsdeletekey; Tasks: pdfmenu
Root: HKA; Subkey: "Software\Classes\PDFProCP.pdf\DefaultIcon"; ValueType: string; ValueData: "{app}\pdf-file.ico,0"; Tasks: pdfmenu
Root: HKA; Subkey: "Software\Classes\PDFProCP.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""; Tasks: pdfmenu
; Tasto destro su un PDF -> "Modifica con PDF Pro CP", anche se il predefinito e' un altro programma.
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\PDFProCP.edit"; ValueType: string; ValueName: "MUIVerb"; ValueData: "Modifica con PDF Pro CP"; Flags: uninsdeletekey; Tasks: pdfmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\PDFProCP.edit"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#Exe},0"; Tasks: pdfmenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\PDFProCP.edit\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""; Tasks: pdfmenu

[Run]
Filename: "{app}\{#Exe}"; Description: "Avvia {#AppName}"; Flags: nowait postinstall skipifsilent
