# Registro delle modifiche

[English](../CHANGELOG.md) · altre lingue: vedi il [registro in inglese](../CHANGELOG.md).

## BetterGameExperience 0.18.0

In multigiocatore, tutti i giocatori umani devono avere la 0.18.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.17.0 e 0.18.0 le disattiva.

### Opzioni di partita, scelte dall'host
- **Fair Wonders & Great People (BGE)** [tutti i giocatori], disattivata per impostazione
  predefinita: quando più giocatori completano la stessa meraviglia mondiale allo stesso cambio di
  turno, la ottiene quello con più produzione in eccedenza, e un Grande Personaggio viene proposto
  al giocatore con più punti. Cambia anche la vittoria culturale: la difesa viene sempre prima
  dell'attacco. Prima si conta la cultura di tutti, poi il turismo di tutti, e solo allora il gioco
  cerca un vincitore; se più giocatori soddisfano la condizione, vince il maggior vantaggio in
  turisti. L'ordine della sala serve solo in caso di parità. Non ancora provato in una vera partita.
- **Minimum War Duration (BGE)** [tutti i giocatori]: quanto deve durare una guerra prima di poter
  fare la pace, da 5 a 20 turni a velocità online. Per impostazione predefinita resta il valore del
  gioco o delle sue mod. Non ancora provato in una vera partita.
- **Accetta le delegazioni dei compagni (BGE)**, disattivata per impostazione predefinita: nelle
  partite a squadre, la delegazione di un compagno umano viene accettata subito, senza aprire la
  schermata del leader. Per ora nessun effetto per i giocatori Mac. Contributo di KiWidaSmil3r.

### Correzioni multigiocatore [tutti i giocatori]
- **IA delle città e desincronizzazioni**: l'IA valutava alcuni edifici (le Piramidi, o il canale di
  Panama di una mod) su dati che nel frattempo cambiavano, in modo diverso su ogni computer. Ora legge
  lo stato di inizio turno. Contributo di KiWidaSmil3r.
- **Script delle mod e desincronizzazioni**: gli script che reagiscono agli eventi del gioco vengono
  ora eseguiti nello stesso ordine e nello stesso momento su ogni computer. I turni durano
  leggermente di più. Contributo di KiWidaSmil3r.
- **Congresso mondiale dopo un caricamento**: le IA non dimenticano più come volevano votare quando un
  giocatore ricarica o ritorna. Contributo di vonox7.

### Multigiocatore
- **Meno ricaricamenti completi** (Windows, con un host Windows): un'unità, una città, un distretto
  o una rotta commerciale presente su un solo computer viene ora creata o rimossa durante il
  controllo di sincronizzazione, senza ricaricare la partita. Anche la lealtà delle città viene
  controllata e riparata. Le riparazioni durano solo se tutti i giocatori umani hanno la 0.18.0.
  Contributo di KiWidaSmil3r.
- **Riparazioni che durano** (Windows): dopo una riparazione le navi possono di nuovo entrare nelle
  città, l'IA mantiene i suoi piani e le differenze che tornavano a ogni turno restano riparate.
  Contributo di KiWidaSmil3r.
- **Fine turno più rapida** (Windows): il controllo di sincronizzazione invia un breve riassunto
  invece dell'intera tabella. Si nota soprattutto con molte mod. Contributo di KiWidaSmil3r.
- **Ricaricamento di tutti**: l'host lo avvia solo dopo due riparazioni troppo grandi di seguito. Un
  giocatore che aveva finito di caricare poteva poi essere ignorato, e il turno non finiva mai:
  corretto. Contributo in parte di KiWidaSmil3r.
- **Ospitare una seconda partita** (Windows): i controlli di sincronizzazione rimasti dalla partita
  precedente non causano più false desincronizzazioni nella successiva. Contributo di KiWidaSmil3r.
- **Primo turno dopo un caricamento**: si può annullare la fine del turno quando il timer è scaduto, e
  il timer resta dopo un ricaricamento di tutti.
- **Sala d'attesa**: il primo "Pronto" resta valido. Contributo di vonox7.
- **Congresso mondiale**: i giocatori usciti risultano assenti nella schermata di attesa, invece di
  sembrare la causa del ritardo del voto.

### Interfaccia e velocità
- **Scorciatoie dei segnalini della mappa**: Maiusc+A mette o modifica un segnalino, Maiusc+D elimina
  il proprio, Maiusc+S li nasconde o li mostra tutti, e un doppio clic su un'icona conferma. Invio
  nella finestra del segnalino non termina più il turno. Contributo di Rettend.
- **Fiumi in 3D**: ora vengono disegnati i fiumi che non finiscono nell'acqua.
- **Menu** (Windows): aprire una sala d'attesa o tornare al menu è più rapido, e l'elenco delle
  partite non blocca più il menu quando ne arrivano molte insieme.
- **Notifiche**: corretto un blocco o un arresto anomalo quando un elenco pieno viene ricostruito, per
  esempio alla fine dell'autoplay. Contributo di vonox7.

### macOS
Contributi soprattutto di vonox7 e KiWidaSmil3r.
- **Apple Silicon**: la riparazione della sincronizzazione dell'host e la cache del controllo non
  erano mai attive; ora lo sono.
- **Arresti anomali e desincronizzazioni**: corretti un arresto anomalo nelle attività in background
  del gioco e una desincronizzazione dopo l'apertura della schermata di scambio con un'IA.
- **Nuove correzioni [tutti i giocatori]**: attive per impostazione predefinita su Apple Silicon, non
  ancora provate tra un Mac e un PC. Su un Mac Intel quelle dell'IA delle città e degli script delle
  mod sono disattivate, e quindi lo sono per tutta la partita. In quella partita anche le riparazioni
  senza ricaricamento potrebbero non durare.
- **Caricamento più rapido**: pause più brevi, conversione dei nomi dei file più veloce, loghi
  iniziali saltati per impostazione predefinita (il loro blocco è stato corretto da theflogat) ed
  elenco delle partite ridisegnato una volta per fotogramma.
- **Salvataggio automatico in background**, disattivato per impostazione predefinita:
  `background_saves=on` in `rollover_proxy.cfg`.

## BetterGameExperience 0.17.0

In multigiocatore, tutti i giocatori umani devono avere la 0.17.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.16.0 e 0.17.0 le disattiva.

### Installazione e aggiornamenti
- **Epic Games Store (anteprima)**: BetterGameExperience ora supporta la versione Epic Games del gioco
  (1.0.12.54). L'installer la trova tramite il launcher di Epic e mette i suoi file accanto all'exe del
  gioco. Due aggiunte di rete restano solo per Steam, perché il trasporto di Epic non ne ha bisogno o
  non le consente: la suddivisione dei messaggi grandi e l'inoltro tramite l'host di un collegamento
  perso. Non ancora provato in una partita vera: diteci cosa vedete.
- **Avvio da Steam su macOS**: il gioco non partiva dall'opzione di avvio di Steam, perché Steam passa
  il pacchetto dell'app invece del suo eseguibile. Il launcher ora avvia l'eseguibile del pacchetto.
  Contributo di theflogat.
- **Installer**: meno falsi positivi degli antivirus (l'installer non cancella più i vecchi installer
  nella cartella dei download e rileva il gioco avviato in modo più semplice), il logo di
  BetterGameExperience come icona su Windows e macOS, e l'installer di Windows è pubblicato anche da
  solo accanto al suo zip.

### Correzioni multigiocatore [tutti i giocatori]
- **IA religiosa e desincronizzazioni**: a ogni turno, ogni computer ricalcolava gli obiettivi di
  conversione dell'IA religiosa per tutte le civiltà, umani compresi, in un momento che dipende dal
  computer. Questa lista era quasi tutte le desincronizzazioni dei rapporti di bug, e la usa solo l'IA.
  Non viene più calcolata per i giocatori umani; i giocatori IA la mantengono. Windows e macOS.

### Multigiocatore
- **Partita bloccata sul turno di un giocatore morto**: una civiltà eliminata poteva vedere il suo turno
  tornare attivo, e nessuno lo terminava, quindi il turno di gioco non finiva mai. L'host ora lo
  termina come quello di un giocatore assente.
- **I giocatori espulsi mantengono un posto umano**: un giocatore espulso passava all'IA, che ogni
  computer giocava poi per conto suo. Ora resta umano come un giocatore che si disconnette, e l'host
  termina i suoi turni fino al suo ritorno. La gestione delle disconnessioni è cambiata: una sala
  d'attesa che mescola 0.16.0 e 0.17.0 non la condivide più, serve a tutti la 0.17.0.
- **"Game settings differ from the host's" tra Mac e PC**: questo avviso compariva in ogni sala d'attesa
  con giocatori Mac e Windows, perché tre opzioni di BetterGameExperience erano contate solo su
  Windows. Ora sono contate ovunque. Contributo di theflogat.
- **Ping bloccati a 0 ms sul trasporto Epic e crossplay**: la correzione che mantiene misurati i ping su
  Steam ora copre anche questo trasporto.
- **Preset di Multiplayer Helper**: i preset PPL sono corretti (PPL Team in Small, livello del mare,
  Pangaea Ultima, villaggi tribali, nome francese), PPL Team non impone più 12 città-stato, e il numero
  di città-stato scelto dall'host resta quando cambia la dimensione della mappa. Con i preset CWC,
  CivFR Squadrons, CPL Premier League, PPL Duel e PPL Team, gli slot ricevono la squadra in ordine
  (1-2-2-1 in 2v2), e con PPL Duel e PPL Team l'host passa al 2° slot (impostazione **Squadre e slot
  dell'host automatici per i preset di MPH**, attiva per impostazione predefinita). Windows e macOS.

### macOS
La maggior parte delle aggiunte che erano solo per Windows ora c'è anche su Mac. Contributo in parte
di theflogat.
- **Interfaccia**: avanzamento della tecnologia e del principio come x/y (+z), distintivo dei distretti
  e produzione in riserva nel banner della città, turni delle rotte commerciali sulle bandiere delle
  unità, turni di produzione con i bonus fissi di governo, rese dell'impero aggiornate dopo governatori
  e grandi personaggi, minimappa e telecamera su tutta la mappa fin dall'inizio, animazione dell'attacco
  nucleare più rapida, ping di squadra, le mod di interfaccia integrate (banner della città, politiche,
  rapporti…) e le correzioni di testo di Windows. La versione di BetterGameExperience compare nel menu
  principale e nei rapporti di bug.
- **Rete e sincronizzazione**: protezione dai messaggi di rete malformati, controllo e riparazione della
  sincronizzazione da parte dell'host, collegamenti persi inoltrati tramite l'host, ping senza risposta
  rinviati, nessun accordo verso un umano durante l'elaborazione del turno, e il primo caricamento
  alleggerito con Multiplayer Helper.
- **Velocità**: elaborazione del turno più rapida (aggiornamenti di città e diplomazia raggruppati,
  triangolazione della mappa più rapida, rese delle caselle in cache, controllo dei miglioramenti più
  rapido).

## BetterGameExperience 0.16.0

In multigiocatore, tutti i giocatori umani devono avere la 0.16.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.15.0 e 0.16.0 le disattiva.

### Installazione e aggiornamenti
- **macOS (anteprima)**: BetterGameExperience ora funziona su Mac, Apple Silicon e Intel. L'app di
  installazione (`BetterGameExperience_V0.16.0_macOS.zip`) trova il gioco nelle tue librerie Steam,
  scarica la release, ne verifica la firma e imposta le opzioni di avvio Steam del gioco (vedi il
  README). Tutte le correzioni **[tutti i giocatori]** sono portate, quindi giocatori Mac e Windows
  possono giocare insieme con le correzioni attive. La scheda BetterGameExperience è nelle opzioni del
  gioco; la maggior parte delle aggiunte all'interfaccia per ora è solo per Windows. Contributo di
  theflogat.
- **Installer di Windows in uno zip**: l'installer ora è pubblicato come
  `BetterGameExperience_V0.16.0_Windows.zip`, così i browser non bloccano più il download.
  Estrailo e avvia l'installer che contiene.

### Correzioni multigiocatore [tutti i giocatori]
- **Unità aggiornata nella coda di produzione**: quando il gioco sostituiva l'unità in cima alla coda
  di una città con il suo aggiornamento, la vecchia unità restava con un progresso negativo. Questo
  residuo ora viene cancellato, e un progresso negativo già presente in un salvataggio viene azzerato.

### Multigiocatore
- **Disconnessioni tra versioni**: un giocatore che si disconnette ora mantiene un posto umano (nessuna
  IA gioca le sue unità, l'host termina i suoi turni) anche quando i giocatori hanno versioni diverse di
  BetterGameExperience, purché gestiscano tutte le disconnessioni allo stesso modo. Vale dalla 0.16.0:
  con la 0.15.0 o precedenti serve ancora la stessa versione per tutti. Contributo di OzrielTheLost.
- **Movimenti raddoppiati dopo una disconnessione (Multiplayer Helper)**: MPH azzerava i movimenti di un
  giocatore che usciva e glieli restituiva al ritorno, in aggiunta a quelli di un nuovo turno: un
  giocatore caduto durante il caricamento tornava con un colono da 4 movimenti. Quando il posto resta
  umano, MPH non tocca più queste unità.
- **Collegamento perso tra due giocatori**: quando due giocatori perdevano la connessione diretta pur
  raggiungendo ancora entrambi l'host, l'host li espelleva. I loro messaggi ora passano dall'host fino
  al successivo inizio del turno, che li ricollega. Per ora solo Windows, e non ancora visto in una
  partita reale: raccontaci cosa osservi.
- **Nessun ricaricamento per tutti in un turno con un'uscita**: quando un giocatore è uscito durante il
  turno, l'host non ricarica più la partita per tutti in quel turno; viene riparato o ricaricato solo
  il giocatore interessato.
- **Ricaricamento per tutti bloccato**: l'host poteva attendere all'infinito dopo un ricaricamento per
  tutti. Contributo di yodha.
- **Turno di un assente e Congresso Mondiale**: il turno di un assente riaperto dal Congresso Mondiale
  nello stesso turno viene di nuovo terminato. Contributo di yodha.
- **Inizio simultaneo**: un giocatore ancora in attesa rinvia il segnale di pronto ogni 10 s, e un host
  già partito risponde di nuovo, il che copre anche un segnale di inizio perso.
- **Regali nel primo turno dopo un ricaricamento**: il blocco degli accordi rifiutava i regali per
  tutto il primo turno dopo un ricaricamento, perché il timer era scaduto anche se quel turno non
  finisce mai da solo. Ora blocca solo quando il gioco sta davvero per terminare il turno.
- **Stessi calcoli in ogni partita**: l'impostazione che fa calcolare tutti i processori allo stesso
  modo ora vale in ogni partita, anche con le correzioni **[tutti i giocatori]** disattivate. I
  giocatori Mac non disattivano più le correzioni per questo motivo.
- **Scelta del leader più rapida nella sala d'attesa**: scegliere un leader richiedeva da 540 a 600 ms
  per clic, ora circa 100 ms (Windows).

### Interfaccia
- **Ricerca del leader**: un campo di ricerca in cima agli elenchi dei leader, nella configurazione
  in singolo e nelle sale multigiocatore, con o senza Multiplayer Helper. Ignora maiuscole e accenti.
  Contributo di Rettend.
- **Salta i loghi iniziali**: il gioco va direttamente al menu principale, senza i due video dei
  loghi. Attivo per impostazione predefinita su Windows e Linux, disattivato su Mac; ha effetto dopo
  un riavvio. Contributo di Rettend.
- **Lussi non scambiabili negli accordi**: nella schermata degli accordi, un lusso che un giocatore
  possiede ma non può scambiare (ricevuto da un altro accordo o da una città-stato) appare in grigio
  nella colonna dei disponibili, e il suo suggerimento indica da dove vengono le copie. Attivo per
  impostazione predefinita. Contributo di huchenlei.
- **Risorse della squadra**: una risorsa che un compagno di squadra vede ma tu non ancora appare sulla
  mappa con un'icona sbiadita. Integrata da Team Resource Visibility Sharing di 号码菌; la mod del
  Workshop viene disattivata finché l'impostazione è attiva. Attiva per impostazione predefinita.

## BetterGameExperience 0.15.0

In multigiocatore, tutti i giocatori umani devono avere la 0.15.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.14.0 e 0.15.0 le disattiva.

### Installazione e aggiornamenti
- **Linux (Steam Play / Proton)**: BetterGameExperience ora si installa e si aggiorna su Linux, per
  la versione Windows del gioco avviata con Proton. Un comando nel terminale scarica la release,
  verifica la sua firma e lo SHA-256 di ogni file, poi la installa (vedi il README). Contributo di
  etbala.
- **Controllo degli aggiornamenti senza curl**: il controllo degli aggiornamenti e le segnalazioni di
  bug usano ora le funzioni di rete di Windows invece di curl.exe, quindi funzionano anche con Wine e
  Proton. Contributo di etbala.

### Versioni del gioco
- **Civilization VI 1.0.12.72 non è più supportata**: i suoi giocatori sono passati alla 1.0.12.74.
  Su 1.0.12.72, BetterGameExperience non installa alcuna correzione e lo dice nel menu principale,
  nella sala d'attesa e sul pulsante della segnalazione di bug.
- **1.0.12.58 con i file di gioco di giugno 2024**: dalla 0.14.0, questa combinazione non riceveva
  più alcuna correzione. Viene di nuovo riconosciuta.

### Correzioni multigiocatore [tutti i giocatori]
- **Turno di un giocatore assente**: quando un altro giocatore terminava il turno di un assente, il
  gioco poteva riaprirlo da solo (un'unità con movimenti rimasti), e nessuno lo terminava più: il
  turno restava bloccato. Un turno terminato da un altro giocatore ora resta terminato.
- **Visione di una città-stato dopo una guerra**: un giocatore tornato sovrano di una città-stato dopo
  una guerra contro di essa (frequente nelle partite Teamer) non ne recuperava mai la visione. Ora la
  visione torna, e le partite già colpite vengono riparate al turno successivo.
- **Villaggi tribali invisibili dopo un ricaricamento**: dalla 0.14.0, i villaggi tribali nella nebbia
  sparivano dalla mappa dopo un ricaricamento o una risincronizzazione. Ora vengono di nuovo mostrati.
- **Pezzi di rete più grandi**: i grandi messaggi di rete (salvataggi, controlli di sincronizzazione)
  vengono ora inviati in pezzi da 16 KB invece di 1,2 KB, solo in una partita in cui ogni giocatore
  connesso ha la 0.15.0. Un giocatore senza BetterGameExperience, o con un'altra versione, riporta
  subito la dimensione del gioco.

### Multigiocatore
- **Controlli di sincronizzazione più rapidi per l'host**: alla fine di ogni turno, l'host non
  ricalcola più gli stessi dati di sincronizzazione per ogni giocatore. Solo l'host ha bisogno della
  0.15.0 per questo.
- **Ricaricamento automatico quando un giocatore resta desincronizzato**: quando un controllo di
  sincronizzazione invierebbe a un giocatore più di 500 KB di riparazioni, o riparerebbe 30 oggetti (un
  giocatore rientrato a metà turno poteva ricevere quasi 6 MB a ogni turno), l'host ora ricarica la
  partita per tutti. Al massimo una volta ogni 10 turni; oltre, la chat lo segnala.
- **Cambi di turno lunghi dopo un rientro**: i tre cambiamenti qui sopra mirano ai cambi di turno
  lunghi visti dopo il rientro di un giocatore (fino a 45 s per turno). Il guadagno va ancora
  confermato in partite reali: diteci cosa vedete.
- **Meno desincronizzazioni dopo una riparazione**: quando l'host invia di nuovo un oggetto per
  riparare una desincronizzazione, il gioco del giocatore ora lo rilegge esattamente come l'host l'ha
  scritto. Le operazioni delle unità, i potenziamenti di ricerca e cultura dell'IA e un'analisi del
  Congresso Mondiale conservavano parte del loro vecchio contenuto, e gli alberi di comportamento
  dell'IA restavano scollegati. In una prova con civiltà IA, i ricaricamenti completi sono passati da
  2 a 0. Solo il giocatore ha bisogno della 0.15.0 per questo. Impostazione nelle opzioni avanzate,
  attiva per impostazione predefinita. Contributo di OzrielTheLost.
- **Scambio di posti con un giocatore senza BetterGameExperience**: uno scambio di posti nella sala
  d'attesa poteva far contare all'host un giocatore senza BetterGameExperience come equipaggiato, e
  attivargli le correzioni. Ogni annuncio è ora legato all'account Steam del giocatore.
- **Pronto mantenuto nella sala d'attesa**: una modifica dell'host che lascia invariate le
  impostazioni della partita non toglie più il Pronto ai giocatori. Se le impostazioni di un
  giocatore differiscono ancora da quelle dell'host quando l'host è Pronto, la chat lo dice e chiede
  a quel giocatore di rientrare.
- **Sala d'attesa dopo un riavvio annullato (MPH)**: dopo l'annullamento di un riavvio lanciato dalla
  sala d'attesa, la partita successiva creata o caricata dalla sala veniva caricata due volte da ogni
  giocatore. Ora viene caricata una volta.
- **Sala d'attesa di una partita salvata**: entrarvi poteva mostrare «opzioni giocatore non valide»
  per i leader dei DLC o delle mod finché non si riapriva la configurazione della partita. L'elenco
  dei giocatori viene ora ricostruito.

### Congresso Mondiale
- **Secondo ritorno al voto**: un giocatore tornato al voto una seconda volta non poteva più dare
  tutti i suoi voti. I voti già inviati vengono ora conservati.

### Caricamenti più rapidi
- **Uso del processore nella schermata di caricamento**: dalla 0.14.0, la schermata di caricamento
  poteva continuare senza pausa tra i fotogrammi né VSync una volta pronta la mappa, con il
  processore al massimo. Questa fase rapida ora finisce appena il terreno è pronto (al massimo 3 s).

### Interfaccia
- **Probabilità di successo delle spie**: la probabilità mostrata alla scelta di una missione di spia
  conta ora la fuga: un successo che richiede una fuga rende solo se la spia scappa. Presuppone la
  via di fuga migliore e nessun controspionaggio, come il gioco. Attivo per impostazione predefinita
  (impostazioni dell'interfaccia).
- **Segnali di squadra**: il volume e le scorciatoie dei segnali vengono conservati tra caricamenti e
  riavvii del gioco.
- **Scheda delle impostazioni**: riaprire la scheda BetterGameExperience poteva mostrare valori
  vecchi.

## BetterGameExperience 0.14.0

In multigiocatore, tutti i giocatori umani devono avere la 0.14.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.13.0 e 0.14.0 le disattiva.

### Installazione e aggiornamenti
- **File firmati**: il programma di installazione e le due DLL di BetterGameExperience hanno ora un
  certificato di firma del codice (Certum, sviluppatore open source). Windows mostra l'editore nelle
  proprietà del file e nella richiesta del programma di installazione, e gli avvisi di SmartScreen e
  degli antivirus dovrebbero diventare più rari.

### Versioni del gioco
- **Civilization VI 1.0.12.58**: BetterGameExperience riconosce ora questa versione precedente del
  gioco, in DX12 e DX11. Ogni versione del gioco usa i propri indirizzi, e un gioco i cui file non
  corrispondono alla sua versione non installa alcuna correzione.
- **Versione del gioco non supportata**: un giocatore la cui versione del gioco non è supportata da
  BetterGameExperience viene annunciato in chat al suo arrivo (il messaggio diceva che la sua copia
  non era la versione attuale di Steam).

### Correzioni multigiocatore [tutti i giocatori]
- **Meno desincronizzazioni dopo un ricaricamento**: una partita caricata su una macchina calcolava in
  modo leggermente diverso dalla partita in corso sulle altre. I miglioramenti memorizzati dei
  giocatori venivano riscritti al caricamento, i listener degli eventi giravano in un altro ordine,
  l'IA manteneva per sempre le preferenze del suo leader (Sejong: -75% di punti Grande Profeta) e le
  unità date alla creazione di un distretto (bonus di difficoltà dell'IA, partenze in ere avanzate)
  venivano create in un altro ordine. Una partita caricata ora calcola come una partita in corso.
  Contributo di OzrielTheLost.
- **Stessi calcoli su ogni processore**: alcuni calcoli (esponenziali, potenze) potevano arrotondare
  diversamente su processori con e senza istruzioni FMA3. Tutte le macchine ora li calcolano allo
  stesso modo. Contributo di OzrielTheLost.
- **Scambio di unità**: scambiare due unità poteva lasciarne una a metà strada, impilata su una casella
  con un'altra unità (uno spadaccino su una tigre accovacciata). Entrambe le unità ora completano il
  loro movimento.

### Multigiocatore
- **Desincronizzazioni riparate senza ricaricamento**: quando un oggetto resta desincronizzato,
  l'host ora invia tutti i suoi dati, e la partita del giocatore lo ripara sul posto invece di
  allontanarsi fino a un ricaricamento completo. Per questo serve la 0.14.0 solo all'host. Contributo
  di OzrielTheLost.

### Congresso Mondiale
- **Turno del congresso dopo una fine turno forzata**: quando la fine turno simultanea forzava la fine
  del turno di un giocatore, il turno del congresso poteva finire due secondi dopo l'apertura, senza
  voto. Il turno del congresso ora parte con il timer pieno, la finestra di voto si riapre se il turno
  è finito senza voto e il pulsante del congresso mostra la sessione in corso.

### Caricamenti più rapidi
- **Ricaricamenti più rapidi**: con le stesse mod, un ricaricamento mantiene la fase di configurazione
  e lascia i testi delle mod così come sono, l'ultima fase del caricamento non aspetta più tra i suoi
  passaggi e l'attesa della VSync viene tolta anche in DX11. Misurato su una mappa piccola: da 13 s a
  9 s. Impostazioni nelle opzioni avanzate, attive per impostazione predefinita. Contributo di
  OzrielTheLost.

### Interfaccia
- **Scorciatoie della schermata degli accordi**: nella colonna "disponibile", Maiusc+clic aggiunge
  quanto l'accordo accetta e Ctrl+clic aggiunge dieci volte un clic, per risorse, oro, oro per turno e
  favore. Attivo per impostazione predefinita. Contributo di huchenlei.
- **Badge di sconto dei distretti**: dopo aver piazzato un distretto scontato in una città, un'altra
  città già vista continuava a mostrare lo sconto mentre costava il prezzo pieno.
- **Produzione in eccesso**: il "+N" sul banner della città restava visibile dopo che il turno lo
  aveva speso.

### Impostazioni
- **Novità dell'interfaccia dagli aggiornamenti**: una nuova impostazione in cima alla sezione
  Interfaccia. Su "Disattivato", le novità dell'interfaccia degli aggiornamenti successivi arrivano
  disattivate, e quelle che hai mantengono il loro stato attuale.

## BetterGameExperience 0.13.0

In multigiocatore, tutti i giocatori umani devono avere la 0.13.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.12.0 e 0.13.0 le disattiva.

### Aggiornamento del gioco 1.0.12.74
- **Aggiornamento di Civilization VI del 19 novembre (1.0.12.74)**: BetterGameExperience ora
  riconosce il gioco aggiornato, in DX12 e DX11. Le versioni precedenti non vi installano nessuna
  delle loro correzioni. Contributo di yodha.

### Correzioni multigiocatore [tutti i giocatori]
- **Giocatore che si disconnette**: il gioco affidava all'IA un giocatore disconnesso su ogni
  macchina separatamente, senza alcun messaggio tra di esse, quindi le macchine potevano giocare quel
  turno in modo diverso e desincronizzarsi. Ora lo slot resta umano, e l'host termina il turno del
  giocatore assente quando tutti gli umani connessi hanno terminato il proprio. Un giocatore espulso
  passa ancora all'IA. Contributo di yodha.
- **Ricaricamento di tutti**: quando la partita di un giocatore non corrisponde più, ora è l'host ad
  avviare il ricaricamento e tutti i giocatori caricano la stessa copia della sua partita; il turno
  inizia solo quando ogni giocatore l'ha caricata e la sua partita è stata controllata. Un giocatore
  ancora diverso viene ricaricato un'altra volta. Contributo di yodha.

## BetterGameExperience 0.12.0

In multigiocatore, tutti i giocatori umani devono avere la 0.12.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.11.0 e 0.12.0 le disattiva.

### Correzioni multigiocatore [tutti i giocatori]
- **Desincronizzazione dopo una riconnessione**: un giocatore che si riconnetteva, o che veniva
  ricaricato da solo, eseguiva una partita appena caricata contro le partite in corso degli altri.
  Le due differiscono in dati che il controllo di sincronizzazione non copre, quindi la partita
  tornava a divergere e ricaricava quel giocatore più e più volte. Ora, quando la partita di un
  giocatore non corrisponde più, l'host ne spiega il motivo nella chat e tutti ricaricano subito la
  partita dell'host; l'host attende il controllo di ogni giocatore sulla partita ricaricata, poi il
  turno inizia per tutti. Contributo di yodha.
- **Riconnessione a fine turno**: un giocatore che si riconnetteva durante una fine del turno veniva
  confrontato con il turno successivo, il che causava una riparazione inutile e poi un
  ricaricamento ogni due turni. Contributo di yodha.
- **Remap di Multiplayer Helper**: dopo un remap, l'host eseguiva la partita appena generata e tutti
  gli altri giocatori la stessa partita caricata dal salvataggio dell'host, e l'IA faceva scelte
  leggermente diverse da ciascun lato (riparazioni di diversi MB per turno in una partita da 8
  giocatori). Ora anche l'host carica il proprio salvataggio, così tutte le macchine eseguono la
  stessa partita. Costo: una schermata di caricamento in più per l'host, una volta per remap.
  Contributo di yodha.
- **Ogni partita riparte pulita**: alcuni contatori del gioco passavano da una partita alla
  successiva nella stessa sessione, e gli oggetti venivano numerati diversamente rispetto agli
  altri giocatori. Contributo di yodha.

### Multigiocatore
- **Doppio caricamento all'avvio di un salvataggio**: l'host non invia più una seconda copia della
  partita ai giocatori che stanno ancora caricando, che ne faceva caricare alcuni due volte. Quando
  una copia viene ancora rifiutata, la chat mostra «Doppio caricamento evitato». Contributo di yodha.
- **Messaggi di rete danneggiati**: anche un messaggio che cancellerebbe le impostazioni della
  partita ora viene rifiutato. La chat indica il giocatore e cosa è stato evitato («Blocco della
  partita evitato», «Cancellazione delle impostazioni della partita evitata»). Contributo di yodha.
- **Messaggi tagliati a fine caricamento**: un messaggio messo in attesa durante un caricamento non
  viene più attaccato a un messaggio che sta ancora arrivando a pezzi. Contributo di yodha.
- **Correzioni di BetterGameExperience decise al caricamento**: la decisione di attivare le
  correzioni **[tutti i giocatori]** viene ricontrollata al caricamento e alla chiusura della
  schermata di caricamento, un nuovo host dopo una migrazione la riprende (i giocatori entrati dopo
  una migrazione giocavano senza), e i giocatori ignorati restano ignorati dopo un ricaricamento.
  Contributo di yodha.
- **Copia del gioco non aggiornata**: un giocatore il cui gioco non è la versione Steam attuale
  viene annunciato nella chat al suo arrivo, perché le correzioni di rete di BetterGameExperience
  non possono funzionare sul suo PC.
- **Finestra «Partita in pausa»**: non si accumula più durante i caricamenti e non compare più sopra
  la schermata di caricamento.
- **Impostazione della partita**: i segnali di squadra non si possono più attivare o disattivare una
  volta iniziata la partita (la modifica non faceva nulla o lasciava i segnali attivi), salvataggi
  compresi. No First/Last moves e i segnali di squadra non si possono più attivare in una sala
  d'attesa dove un giocatore non ha BetterGameExperience o la versione giusta, ma si possono ancora
  disattivare. Contributo di mariusbw.

### No First/Last moves
- L'opzione resta attiva una volta attivata. L'host non aspetta più un giocatore che non è stato
  pronto per due turni di fila, e lo dice nella chat. Un giocatore che non riceve il segnale di
  inizio dall'host per 75 s inizia il proprio turno da solo. Contributo di yodha.
- **Chat più discreta**: il messaggio di attivazione si riduce a «No First/Last moves attivo.», e le
  righe degli ordini trattenuti e della partenza compaiono una volta per partita invece che a ogni
  turno. L'annuncio che BetterGameExperience è attivo viene inviato una volta per sala d'attesa, non
  a ogni riapertura della schermata della sala.

### Caricamenti più rapidi
- Nuove impostazioni nella scheda BetterGameExperience, tutte attive per impostazione predefinita,
  che accorciano i caricamenti senza cambiare la partita: ricerca più rapida dei file grafici (diversi
  secondi dal menu principale), database di gioco e testi delle mod conservati tra un caricamento e
  l'altro quando le mod sono le stesse (circa 1,5 s ciascuno), nessuna attesa del VSync nelle
  schermate di caricamento (circa 2 s, solo con il VSync attivo), una sola pulizia Lua alla chiusura
  dell'interfaccia (circa 2 s prima di un remap), un primo caricamento più leggero per l'host al
  remap (circa 10 s) e un'analisi dei colli di bottiglia più rapida alla generazione della mappa
  (circa 2 s, stesso risultato). Il registro dei colli di bottiglia dell'IA (AI_ChokePoint.csv,
  12 MB) non viene più scritto per impostazione predefinita.
- **Thread dei compiti**: i thread inattivi sprecano meno tempo di processore mentre aspettano
  (impostazioni nella stessa scheda).

### Interfaccia
- **Formazione più alta per prima**: nella lista di produzione, il pulsante principale di un'unità
  addestra la formazione più alta che la città può addestrare (armata, altrimenti corpo; in mare
  flotta da guerra, altrimenti flotta), e l'unità singola passa nel menu a tendina sotto. Gli
  acquisti con oro e fede non cambiano. Attiva per impostazione predefinita. Contributo di huchenlei.
- **Avviso anticipato sulle abitazioni**: gli stendardi delle tue città mostrano una casa arancione
  quando a una città manca un'abitazione al limite (crescita -50 %) e la casa rossa appena lo
  raggiunge (-75 %); il gioco mostrava la casa rossa solo oltre il limite. Attivo per impostazione
  predefinita. Contributo di huchenlei.
- **Carte politica**: i loro effetti non scompaiono più per il resto della partita quando la
  schermata del governo viene disegnata per la prima volta nel momento sbagliato (visto dopo aver
  ricaricato una partita); tornavano solo dopo un altro ricaricamento.
- **Stendardi delle unità**: le unità da combattimento con cariche (legione romana, toa, nau…)
  mostrano di nuovo le loro promozioni invece delle cariche; i costruttori, gli ingegneri militari e
  le altre unità civili e di supporto mostrano sempre le loro cariche.

### Segnalazione di bug
- I registri che contengono token di accesso (FiraxisLive.log, EOS.log) vengono esclusi, e i
  registri lunghi conservano l'inizio e la fine. Contributo di yodha.

## BetterGameExperience 0.11.0

In multigiocatore, tutti i giocatori umani devono avere la 0.11.0 per le correzioni **[tutti i
giocatori]**: una sala d'attesa che mescola 0.10.0 e 0.11.0 le disattiva.

### Correzioni multigiocatore [tutti i giocatori]
- **Bonus di produzione delle unità che si consumano**: rimuovere un bonus percentuale alla
  produzione delle unità (il +30 % ai costruttori di Ilkum, o il bonus di una città a un tipo di
  unità) toglieva un po' più di quanto avesse aggiunto, circa lo 0,4 % ogni volta, e la perdita
  cresceva a ogni scambio della carta. Rimuovere un bonus ora toglie esattamente ciò che aveva
  aggiunto. I salvataggi conservano la perdita già accumulata. Contributo di Serianol.

### Multigiocatore
- **Partita bloccata subito dopo il caricamento**: un giocatore con una connessione lenta poteva
  ricevere la partita una seconda volta dall'host subito dopo la fine del proprio caricamento,
  ricaricarla dalla mappa e restare bloccato. Quella seconda copia tardiva ora viene rifiutata;
  l'ingresso, la riconnessione e le risincronizzazioni funzionano come prima.
- **Crash caricando un salvataggio dopo un'altra partita**: la riconnessione dei giocatori
  instradati tramite l'host (0.10.0) poteva leggere la connessione della partita precedente, già
  chiusa, e far chiudere il gioco durante il caricamento della successiva. Contributo di yodha.
- **Configurazione della partita**: le opzioni di partita aggiunte da BetterGameExperience sono
  disattivate in grigio quando l'host ha BetterGameExperience spento.

### Segnali di squadra
- Nuove immagini e nuovi suoni per la ruota, gli indicatori e ogni richiamo, installati con
  BetterGameExperience. Vengono aggiunti a una partita solo se l'host attiva i segnali di squadra e
  tutti i giocatori hanno BetterGameExperience: un giocatore senza BGE può ancora entrare nella sala
  d'attesa. Contributo di mariusbw.
- Il **volume dei segnali di squadra** si trova subito sotto gli effetti sonori nelle opzioni audio,
  nel menu principale come in partita, e le scorciatoie dei segnali restano elencate nelle opzioni
  dei tasti. Contributo di mariusbw.

### Impostazioni
- **Scheda BetterGameExperience**: attivare o disattivare BetterGameExperience chiede sempre di
  riavviare il gioco. Riportare un'impostazione al valore precedente senza riaprire la schermata
  viene di nuovo salvato; prima veniva ignorato.

## BetterGameExperience 0.10.0

In multigiocatore, tutti i giocatori umani devono avere la 0.10.0 per le correzioni **[tutti i
giocatori]** e i segnali di squadra: una sala d'attesa che mescola 0.9.x e 0.10.0 li disattiva.

### Correzioni multigiocatore [tutti i giocatori]
- **Giocatori bloccati su « non pronto »**: un'azione diplomatica (ambasciata, accordo) ricevuta
  proprio alla fine del turno poteva far iniziare all'host il turno successivo troppo presto. Alcuni
  giocatori lo iniziavano allora già segnati come finiti e non potevano tornare pronti. Il turno
  successivo ora attende il controllo del gioco, e l'azione viene comunque applicata.
- **Spettatori (Better Spectator Mod)**: la revisione degli spettatori della 0.9.0 è sospesa in
  attesa di test più approfonditi, perché le partite con uno spettatore erano meno stabili.
  BetterGameExperience non cambia più il livello di civiltà degli spettatori e non sostituisce più
  gli script di Better Spectator Mod, e l'impostazione « Better Spectator Mod per gli spettatori »
  scompare per ora. Gli spettatori contano di nuovo come civiltà principali per script, vittorie e
  punteggio, come con il solo Better Spectator Mod. Turismo e votazioni del Congresso Mondiale
  continuano a escluderli.
- **Mantenuto per gli spettatori**: cambiare il giocatore osservato continua a non desincronizzare la
  partita, e il turno dello spettatore continua a terminare da solo dopo una pausa di MPH. Entrambe le
  correzioni si applicano ora agli script originali di Better Spectator Mod.

### Novità
- **Segnali di squadra (BGE)**: segna una casella per la tua squadra con **X**, o tieni premuto **X**
  per una ruota di avvisi (pericolo, sto arrivando, aiuto, nemico sparito); **Alt+1–4** li inviano
  direttamente. I compagni vedono e sentono il segnale con il nome di chi lo invia, gli spettatori
  vedono entrambe le squadre. Disattivato per impostazione predefinita: l'host spunta **Segnali di
  squadra (BGE)** nella configurazione della partita. Scorciatoie nelle opzioni dei tasti del gioco,
  volume nelle opzioni audio; `/mute nome` blocca chat e segnali di un giocatore. Contributo di
  mariusbw.

### Multigiocatore
- **Giocatori inoltrati dall'host**: due giocatori la cui connessione diretta è fallita all'ingresso
  passano per l'host per il resto della partita, e vengono entrambi disconnessi se l'host esce.
  Durante l'inizio del turno simultaneo, BetterGameExperience ora prova a ricollegarli direttamente
  (al massimo tre tentativi) e lo annuncia in chat. Contributo di yodha.
- **Ping bloccati a 0 ms**: il ping di un giocatore nell'elenco dei giocatori non resta più fermo a
  0 ms dopo l'ingresso; viene di nuovo misurato ogni 5 secondi. Non serve più uscire e rientrare per
  « sistemarlo », cosa che spesso causava una desincronizzazione. Contributo di yodha.
- **Messaggi di rete danneggiati**: la protezione aggiunta nella 0.9.0 funziona anche con la
  versione DirectX 11 del gioco. Contributo di yodha.
- **Giocatori senza BetterGameExperience**: l'avviso in partita su un giocatore entrato senza
  BetterGameExperience non si interrompe più per un errore di script. Contributo di yodha.

### Installazione e aggiornamenti
- Il programma di installazione scarica e riavvia il gioco senza avviare programmi ausiliari
  nascosti, e contiene informazioni di versione: gli antivirus dovrebbero segnalarlo meno spesso.

## BetterGameExperience 0.9.1

Compatibile con la 0.9.0 in multigiocatore: giocatori con 0.9.0 e 0.9.1 giocano insieme con tutte le
correzioni.

### Correzioni dell'interfaccia
- **Schermata dei rapporti**: le schede Rendite e Città funzionano di nuovo. Il calcolo dell'effetto
  delle carte politica, caricato nella stessa schermata, sostituiva alcuni dei suoi dati e le
  rompeva. Le schede Politiche e Città-stato non falliscono più su una riga con punti personaggio
  illustre, e ordinare una colonna della scheda Città non fallisce più quando la scheda Rendite non
  è stata aperta prima.
- **Distretti scontati**: lo sconto mostrato è ora quello che il gioco applica. Il gioco aggiorna il
  costo di un distretto solo in certi momenti (nuova tecnologia o nuovo progresso civico, nuova
  città, distretto dello stesso tipo posizionato o completato), quindi l'elenco poteva mostrare uno
  sconto che il gioco concedeva solo qualche turno dopo.

## BetterGameExperience 0.9.0

Comprende tutto il contenuto della pre-release 0.8.1. In multigiocatore, tutti i giocatori umani
devono avere la 0.9.0 per le correzioni **[tutti i giocatori]**: una sala d'attesa che mescola 0.8.x
e 0.9.0 le disattiva.

### Correzioni del multigiocatore [tutti i giocatori]
- **Spettatori (Better Spectator Mod)**: non contano più come civiltà maggiori ed escono dagli
  elenchi dei giocatori degli script, delle vittorie e del punteggio. BetterGameExperience include
  le proprie versioni degli script di Better Spectator Mod, fatte per questo. Contributo di
  banipouz.
- **Desincronizzazione causata da uno spettatore**: cambiare il giocatore osservato da uno
  spettatore non desincronizza più la partita (Better Spectator Mod lo scriveva nei dati della
  partita, solo sul computer dello spettatore).
- **Spettatori nella barra dei leader**: i giocatori non vedono più gli spettatori nella barra in
  alto a destra, dove apparivano come un'IA, con un ritratto « ? », il loro nome e le loro rese.
- **Turno dello spettatore dopo una pausa**: dopo una pausa di MPH, il turno dello spettatore torna
  a finire da solo, invece di aspettare che lo passi a mano.

### Multigiocatore
- **Messaggi di rete danneggiati**: un messaggio danneggiato, visto alla disconnessione di un
  giocatore, poteva bloccare il gioco fino all'esaurimento della memoria qualche minuto dopo. I
  valori impossibili di un tale messaggio ora vengono scartati e la partita continua; una riga in
  chat lo dice a tutti. Una configurazione di partita o di giocatore danneggiata non viene più
  applicata, invece di cancellare la configurazione. Protegge i giocatori che hanno
  BetterGameExperience. Contributo di yodha.
- **No First/Last moves con un host spettatore**: il turno ora parte appena i giocatori sono pronti,
  invece di trattenerli fino al tempo di sicurezza.

### Novità
- **Avanzamento di ricerca e civico**: nel pannello in alto a sinistra, accanto al nome della
  tecnologia e del civico in corso, **x/y** indica la scienza (la cultura) già investita e il costo
  totale, seguito da **(+z)** quando il gioco conserva scienza (cultura) in eccesso da una
  tecnologia (un civico) completata con più del suo costo. Un'impostazione permette di disattivarlo.
- **Disable Advanced UI indicators (BGE)**: nuova opzione di partita, subito sotto No First/Last
  moves, disattivata per impostazione predefinita. Se l'host la spunta, nessun giocatore vede
  l'avanzamento di ricerca e civico (**x/y (+z)**) né la produzione conservata dalle città,
  qualunque siano le sue impostazioni. Viene riletta a ogni partita: in una partita senza l'opzione
  ricompaiono, senza riavviare Civ VI.
- **Annullare la produzione dallo stendardo della città**: un clic destro sull'icona di produzione
  dello stendardo di una delle tue città rimuove l'elemento in corso, come nel pannello di
  produzione.
- **Distretti scontati**: nell'elenco di produzione, un distretto con costo ridotto (hai meno
  distretti di quel tipo della tua media) mostra lo sconto, per esempio **-40%**. Si aggiorna non
  appena viene posizionato un distretto, perché posizionarne uno può far perdere lo sconto. Anche i
  distretti che non contano nella media, come il Thành del Vietnam, sono indicati.
- **Produzione in riserva**: lo stendardo della città, il pannello della città e il pannello di
  produzione mostrano la produzione che la città tiene in riserva (eccedenza di un elemento
  completato, o un turno senza produrre; il gioco ne conserva al massimo un turno), aggiunta alla
  sua produzione del turno successivo. Sullo stendardo di una città senza produzione appare come
  **+N**.
- **BGE Check**: in una sala d'attesa multigiocatore, l'host ha un pulsante **BGE CHECK**, accanto
  al MOD CHECK di MPH, che chiede a ogni giocatore la sua versione di BetterGameExperience e scrive
  il risultato in chat: stessa versione, altra versione, installato ma disattivato o nessuna
  risposta.
- **Messaggio di arrivo**: all'apertura di una sala d'attesa con BetterGameExperience attivo, la
  chat lo annuncia, con la tua versione esatta.

### Correzioni dell'interfaccia
- **Pannello della città dopo aver rimosso la produzione**: il pannello in basso a destra si
  aggiorna quando si rimuove l'unico elemento della coda, invece di mostrarlo ancora.
- **Clic destro sulla produzione in corso**: ora la rimuove anche dalla scheda Produzione, non solo
  con la coda aperta.
- **Sala d'attesa di MPH**: fuori da un draft, l'elenco dei giocatori risale nello spazio vuoto che
  MPH riserva al suo draft, e il « . » mostrato sopra in una partita ricaricata scompare.
- **Schermata diplomatica**: dopo l'incontro con un giocatore la cui squadra mancava dall'elenco
  delle squadre del gioco, le icone dei leader fallivano a ogni turno, e aprire la schermata
  diplomatica poteva nascondere tutta l'interfaccia per sempre. Le icone funzionano di nuovo e, se
  la schermata diplomatica non si apre, l'interfaccia ritorna.
- **Imhotep**: il suo effetto mostra ora la quantità alla velocità della partita (87, o 175 per una
  meraviglia antica o classica, a velocità Online), nella schermata dei personaggi illustri e nella
  Civilopedia, invece di 175 in ogni caso.
- **Pausa di MPH**: il menu MULTIPLAYER HELPER e il voto di remap ora appaiono sopra la schermata di
  pausa di MPH, con pulsanti cliccabili.
- **Barra superiore**: i servizi medi per città sono arrotondati all'intero più vicino invece che
  per difetto.
- **Segnala un bug (BGE)**: il salvataggio è ora allegato alla segnalazione; partivano solo i
  salvataggi automatici.

### Impostazioni
- Le novità dell'interfaccia (annullare dallo stendardo, distretti scontati, produzione conservata,
  avanzamento di ricerca e civico) e gli script di Better Spectator Mod hanno ciascuno
  un'impostazione nella scheda BetterGameExperience, attiva per impostazione predefinita.

## BetterGameExperience 0.8.0

In multigiocatore, tutti i giocatori umani devono avere la 0.8.0. La correzione degli accordi a fine
turno protegge solo chi la ha: un solo giocatore rimasto alla 0.7.x può riportare il turno bloccato
per tutti. Nella lobby, l'host vede in rosso chi ha un'altra versione, e una lobby che mescola 0.7.x e
0.8.0 disattiva le correzioni **[tutti i giocatori]**.

### Correzioni del multigiocatore [tutti i giocatori]
- **Turno in loop dopo un accordo tra umani**: un accordo proposto o accettato proprio alla fine del
  tuo turno poteva arrivare all'host dopo la fine del turno. Il turno successivo ripartiva allora
  all'infinito per alcuni giocatori, bisognava tornare alla lobby e la partita spesso si
  desincronizzava. Un accordo del genere non viene più inviato una volta scaduto il tuo timer, né
  quando nessun umano ha più il turno attivo: una riga nella tua chat te lo segnala. Gli accordi con
  le IA non cambiano.

### Novità
- Pulsante **Segnala un bug (BGE)** nel menu Esc, sotto Opzioni. Descrivi il problema: BGE invia un
  salvataggio, gli ultimi salvataggi automatici e i registri del gioco (senza il tuo nome utente
  Windows), e una riga della tua chat dà il numero del rapporto. Gli altri giocatori vedono nella chat
  che un rapporto è in corso di invio. Se l'invio non riesce, lo zip viene copiato sul tuo Desktop.

### Correzioni dell'interfaccia
- **Effetto delle carte politica**: Razionalismo, Grand opéra, Simultaneum e Libero mercato contano
  anche le rese fisse aggiunte agli edifici che potenziano (governatori…), non solo la loro resa di
  base. I bonus delle città-stato su questi edifici restano esclusi, come nel gioco, che non li
  moltiplica.
- **Scelta delle rotte commerciali**: per una rotta interna, ora viene mostrato l'oro che l'abilità
  di Poundmaker dà alla città di destinazione (+1 per accampamento e per pascolo), con una riga del
  tooltip che nomina la città.
- **Barra superiore**: il pulsante della popolazione mostra anche la media dei servizi netti per città
  (in verde da +3, in rosso sotto 0).
- **Menu principale**: la versione di BetterGameExperience compare in basso a sinistra, dopo quella
  del gioco e quella di MPH (`… - MPH / … - BGE / 0.8.0`).

### Impostazioni
- Opzione di partita **«No First/Last moves (BGE)»**: ora attiva per impostazione predefinita. L'host
  può sempre disattivarla.

## BetterGameExperience 0.7.0

In multigiocatore, le correzioni **[tutti i giocatori]** richiedono che tutti i giocatori umani
abbiano la 0.7.0: una lobby che mescola 0.6.x e 0.7.0 le disattiva.

### Correzioni di gioco [tutti i giocatori]
- **Unità impilate**: due unità militari della stessa classe possono finire sulla stessa casella (unità
  acquistata in una città occupata, movimento interrotto, teletrasporto…). L'unità in eccesso non
  conta più nei bonus di fiancheggiamento e di supporto: due unità impilate accanto al bersaglio
  danno +2, non +4. La difesa delle città non cambia.

### Congresso Mondiale
- **Rimosse**: le correzioni della 0.6.x che impedivano la fine del turno durante il voto (niente fine
  turno automatica, niente fine turno forzata con una lista di risoluzioni vuota, 240 s sul timer di
  MPH). Il timer e la fine del turno del gioco e di MPH tornano ad applicarsi durante il voto. Il
  pulsante **Torna al voto**, la schermata di benvenuto una volta per sessione e il ricalcolo dei
  lussi restano.

### Correzioni dell'interfaccia
- **Schermata delle città-stato**: gli emissari piazzati ma non ancora confermati non vanno più persi
  quando la schermata si aggiorna (emissario di un altro giocatore, missione, guerra o pace).
  Vengono tolti solo se la città-stato viene distrutta o se la tua squadra le dichiara guerra.
- **Schermata degli accordi**: il pulsante dell'oro disponibile funziona di nuovo. Poteva restare non
  cliccabile dopo un accordo precedente (bug del gioco).
- **Mappa intera fin dall'inizio** (attiva di default): la minimappa e la telecamera coprono tutta
  la mappa dal primo turno, non servono più segnalini ai bordi della mappa. Le zone inesplorate
  restano nascoste. Puramente locale.
- **Area di movimento di un'unità su un distretto nemico**: niente più scatti quando la selezioni
  (accampamento nemico non finito), le zone di controllo (caselle rosse) vengono
  mostrate e le caselle d'acqua in cui l'unità non può ancora entrare (costa prima
  dell'imbarco, oceano prima della Cartografia) non vengono più proposte.

### Impostazioni
- Pulsante **Ripristina BGE** nella scheda BetterGameExperience: riporta tutte le impostazioni al
  loro valore predefinito.
- Nuova impostazione avanzata di diagnostica, disattivata di default: **Misura il costo dell'area di
  movimento (in tempo)**.

## BetterGameExperience 0.6.1

Include tutto della pre-release 0.6.0. In multigiocatore, le correzioni **[tutti i giocatori]**
richiedono che tutti i giocatori umani abbiano la 0.6.0 o la 0.6.1: una lobby che mescola 0.5.0 e
0.6.x le disattiva.

### Installazione e aggiornamenti
- Dopo l'installazione, l'installer non mostra più l'opzione di avvio di Steam: dice che è tutto
  pronto e puoi chiuderlo. L'avviso di aggiornamento del gioco basta per restare aggiornati.
  Un'opzione di avvio già aggiunta continua a funzionare.
- L'installer ora si chiama `BetterGameExperience_V<version>.exe`. All'avvio elimina gli installer
  più vecchi dalla stessa cartella (di solito Download).

### Multigiocatore
- **"No First/Last moves (BGE)"** **[tutti i giocatori]**: resti sulla schermata di passaggio del
  turno, pulsante di fine turno compreso, finché l'host non avvia il turno, invece di vedere il tuo
  turno aperto con gli ordini rifiutati.

### Congresso Mondiale
- *(sperimentale)* **[tutti i giocatori]** Mentre aspetti gli altri giocatori, un pulsante **Torna
  al voto** riapre la finestra di voto con i tuoi voti e la giusta quantità di Favore Diplomatico.
- *(sperimentale)* Il turno non termina più contro la tua volontà durante il voto: niente fine turno
  automatica, niente fine turno forzata con un elenco di risoluzioni vuoto, e il timer di MPH dà i
  240 s previsti per il voto.
- *(sperimentale)* **[tutti i giocatori]** I lussi colpiti da un divieto vengono ricalcolati a ogni
  sessione.
- La schermata di benvenuto del Congresso Mondiale e il suo suono compaiono una sola volta per
  sessione, invece di tornare ogni volta che un altro giocatore torna al voto.

### Correzioni dell'interfaccia
- Con Better Spectator Mod, la barra superiore mostra di nuovo le risorse strategiche dei tuoi
  compagni di squadra e le risorse che un compagno sblocca.

## BetterGameExperience 0.5.0: prima versione pubblica

BetterGameExperience (BGE) corregge e velocizza Civilization VI: Gathering Storm con due DLL posate accanto ai
file del gioco. **Nessun file del gioco viene sostituito**: né la verifica dei file di Steam né gli
aggiornamenti del gioco lo rimuovono. Funziona con DirectX 11 e DirectX 12, con BBG, Better Spectator
Mod e MPH.

Tutte le modifiche sono elencate qui sotto, per categoria. Quelle segnate **[tutti i giocatori]**
cambiano le regole della partita: si attivano solo quando tutti i giocatori umani della sala hanno la
stessa versione di BetterGameExperience. Tutto il resto riguarda solo il tuo computer. Si può giocare senza
rischi con chi non ha la mod.

### Installazione e aggiornamenti
- Programma di installazione `BetterGameExperience.exe`: installa, aggiorna, ripara e disinstalla. Trova il
  gioco nelle tue librerie di Steam e verifica il manifesto firmato e lo SHA-256 di ogni file prima di
  copiare qualsiasi cosa.
- Due file vengono aggiunti accanto a quelli del gioco: `winmm.dll` e `BGD_GameCore_XP2.dll`. Le
  installazioni precedenti (0.3.0 e prima) vengono ripulite automaticamente. Un `winmm.dll` di
  un'altra mod non viene mai sovrascritto.
- Avviso di aggiornamento nel menu principale, anche in quello di MPH. **Aggiorna** chiude il gioco,
  installa la nuova versione e propone di riavviarlo.
- Casella «Versione di prova» nel programma di installazione per provare le prossime versioni, con
  ritorno alla versione stabile in un clic.
- Opzione di avvio di Steam facoltativa, che cerca aggiornamenti a ogni avvio del gioco.
- Programma di installazione in 11 lingue, quelle di Better Balanced Game. Segue la lingua di Windows,
  e se ne può scegliere un'altra in fondo alla finestra.

### Impostazioni
- Nuova scheda **BetterGameExperience** nelle opzioni del gioco: un interruttore generale che disattiva tutto
  senza disinstallare, un'impostazione per funzione e opzioni avanzate nascoste per impostazione
  predefinita. Avvisa quando una modifica richiede un riavvio.
- Riconoscimenti per gli autori delle mod dell'interfaccia integrate.
- Tutti i testi del gioco sono disponibili nelle 11 lingue di Better Balanced Game: inglese, francese,
  tedesco, spagnolo, italiano, giapponese, coreano, polacco, portoghese brasiliano, russo e cinese
  semplificato.

### Multigiocatore
- **Controllo nella sala**: ogni computer comunica la sua versione di BetterGameExperience, e l'host decide
  per tutti. I messaggi di chat con il prefisso `BGE -` indicano a chi manca la mod o chi ha un'altra
  versione. Le riconnessioni sono gestite. Se qualcuno entra senza la mod mentre le correzioni
  **[tutti i giocatori]** sono attive, l'host viene avvisato.
- I messaggi di chat `BGE -` vengono inviati in inglese, così chi non ha la mod può leggerli. Chi ha la
  mod li vede nella lingua del proprio gioco.
- **Opzione di partita «No First/Last moves (BGE)»** **[tutti i giocatori]**:
  - Tutti i giocatori iniziano il turno insieme. Gli ordini vengono trattenuti, e il timer resta
    fermo, finché tutti non hanno finito di caricare (al massimo 60 s).
  - Il turno finisce per tutti quando scade il timer dell'host.
  - La vecchia sincronizzazione del turno di MPH viene disattivata.
- Partite caricate nella sala di MPH: le città-stato non causano più «Opzioni giocatore non valide»
  né il pulsante Pronto disattivato.

### Correzioni di gioco [tutti i giocatori]
- Caselle lavorate: una città non lavora più una casella 2/1 mentre una 2/2 è libera (priorità cibo e
  produzione).
- Gli spettatori di Better Spectator Mod non contano più nel turismo. Non possono votare al Congresso
  Mondiale né essere il bersaglio di una risoluzione. Possono comunque consultare la schermata del
  Congresso.
- Le unità navali possono teletrasportarsi in una città da qualsiasi distretto navale (porto, parco
  acquatico, canale…), non più solo dal centro cittadino, così come potevano già teletrasportarsi da
  una città a qualsiasi distretto navale (niente più ammiragli bloccati in un lago di una casella).

### Correzioni dell'interfaccia
- I pulsanti di attacco (città, accampamento, attacco nucleare da un silo) vengono disegnati sopra le
  bandiere delle unità, dove si possono cliccare.
- L'attacco a distanza da una città non selezionata richiede un clic, non due.
- In modalità mira per l'attacco a distanza di una città o di un distretto, cliccare sulla bandiera
  di un'unità nemica la attacca.
- La visuale non si centra più al clic su un pulsante di attacco (si può riattivare).
- Il contatore dei turni di produzione ora include i bonus di governo: fascismo, autocrazia e
  repubblica mercantile.
- Una meraviglia tolta dalla coda di produzione dopo due scambi viene rimessa.
- La produzione in corso si aggiorna correttamente quando si passa a un'altra città.
- Le rese dell'impero nella barra superiore si aggiornano dopo un'azione di un governatore o un grande
  personaggio.
- *(sperimentale)* Le scorciatoie da tastiera non smettono più di funzionare quando una schermata di
  diplomazia chiude il menu Esc, o dopo un doppio popup del Congresso.
- Esc ora chiude correttamente la schermata degli inviati: gli inviati in sospeso non bloccano più la
  fine del turno.
- *(sperimentale)* La lente del colono viene ridisegnata dopo la fondazione di una città, e le caselle
  troppo vicine a una città appaiono come vietate.
- Invio segue il tuo tasto per «Azione successiva»: puoi quindi toglierlo da lì per assegnarlo a
  un'altra scorciatoia. Maiusc+Invio forza sempre la fine del turno.
- L'area di movimento viene mostrata per un'unità su un distretto difendibile nemico.
- *(sperimentale)* I segnalini della mappa non vengono più ricostruiti quando nulla è cambiato: meno
  rallentamenti in multigiocatore.

### Mod dell'interfaccia integrate
Ognuna si può disattivare nella scheda BetterGameExperience. Se hai anche la mod del Workshop, la versione
integrata in BGE la sostituisce.
- **Cariche dei costruttori** sulle bandiere delle unità (da Better Builder Charges Tracking, di wltk).
- **Turni rimanenti delle rotte commerciali** sulle bandiere dei tuoi commercianti (nuovo).
- Pulsante **Cancella notifiche** (da NotificationClear, di 336tarot).
- **Barra superiore estesa**: cibo, produzione, popolazione e lussi, con il dettaglio per città (da
  TopPanel Extension Pro, di 号码菌 / Azukii).
- **Effetto delle carte politica**: ogni carta mostra il suo guadagno reale per il tuo impero (da
  Extended Policy Cards, di Aristos). Better Report Screen non serve più. Valori corretti per:
  - Raj, Quartiere della Medina, Monachesimo e Prestigio civile;
  - Coscrizione e Levée en Masse;
  - le carte Pretorio e Tasse coloniali;
  - i punti dei grandi personaggi, ora mostrati come [icona]+x.
- **Schermata dei rapporti migliorata** con le schede Accordi, Unità, Politiche, Città-stato e Città
  (da Better Report Screen, di Infixo), con le stesse correzioni.

### Prestazioni e comodità
- Cambio di turno più rapido:
  - Durante una cascata di dichiarazioni di guerra, i dati delle città e della diplomazia vengono
    aggiornati una sola volta. Il turno misurato è stato più rapido di 2,4 s (−82 % sulla cascata):
    molto meno lag quando le città-stato cambiano schieramento in una guerra.
  - Due cache accelerano il turno dell'IA: miglioramenti costruibili e rese delle caselle.
  - I risultati sono identici a quelli del gioco base: nessun rischio con chi non ha la mod.
- L'animazione degli attacchi nucleari è 20 volte più rapida con il combattimento rapido: circa 0,6 s
  invece di 11 s. Solo visualizzazione.
- Il limitatore di fotogrammi offre 45, 75, 90 e 100 FPS.

### Limiti noti
- La mod è fatta per la versione ufficiale attuale del gioco. Dopo un aggiornamento del gioco, le
  funzioni interessate si disattivano da sole finché BetterGameExperience non viene aggiornato.
- Un giocatore che entra a partita in corso senza la mod, mentre le correzioni **[tutti i
  giocatori]** sono attive, si desincronizza. L'host viene avvisato.
- Le correzioni segnate *(sperimentale)* non sono ancora state provate in una partita reale, o il
  loro effetto non è ancora stato misurato del tutto.
- Le traduzioni diverse da inglese e francese non sono ancora state riviste da madrelingua. Le
  correzioni sono benvenute.
