// Fixed interface copy only. Never translate user data, chats or stream keys.
;(()=>{
  const words={
    'Betrieb':'Studio','Verwaltung':'Management','Schnellstart':'Quick start','Erweitert':'Advanced',
    'Senden':'Send','Empfangen':'Receive','Empfangsstelle':'Relay','Bildquelle':'Video source',
    'Eingang':'Input','Eingang wird geöffnet …':'Opening input …','Eingang wird gesucht …':'Looking for an input …',
    'Automatisch':'Automatic','Testbild':'Test pattern','Videodatei (Echtzeit)':'Video file (real time)',
    'USB-Video (UVC, z. B. AJA U-TAP)':'USB video (UVC, e.g. AJA U-TAP)','RTMP abholen':'Pull RTMP',
    'Vorschau':'Preview','Vorschau · nicht live':'Preview · offline','Noch nicht auf Sendung':'Not on air',
    'Stream einrichten':'Stream setup','Bild':'Video','Ziel':'Destination','Studio öffnen ↗':'Open Studio ↗',
    'Lokaler Test · ohne Upload':'Local test · no upload','Lokaler Test':'Local test','Eigenes RTMP(S)-Ziel':'Custom RTMP(S) server',
    'Stream-URL':'Stream URL','Stream-Key':'Stream key','Zweiter Key für 9:16':'Second key for portrait',
    'Key einfügen':'Paste key','✓ Key gespeichert':'✓ Key saved','Zeigen':'Show','Verbergen':'Hide','Ändern':'Change',
    'Abbrechen':'Cancel','Bildqualität':'Video quality','Video-Codec':'Video codec','Lokale Latenz':'Local latency',
    'Echtzeit · Gespräche':'Real time · interviews','Ausgewogen · Veranstaltungen':'Balanced · events',
    'Broadcast · mehr Pufferreserve':'Broadcast · extra buffering','Auch im Hochformat senden':'Also stream in portrait',
    '16:9 zusätzlich an YouTube-Backup senden':'Also send landscape to YouTube backup',
    'Bewegung automatisch folgen':'Follow movement automatically','Upload prüfen und Bitrate anpassen':'Test upload and adjust bitrate',
    'Upload in Mbit/s':'Upload in Mbps','Upload testen':'Test upload','Signal und Latenz':'Signal and latency',
    'Stream starten':'Start stream','Stream stoppen':'Stop stream','Test starten':'Start test','Test stoppen':'Stop test',
    'Bitte warten …':'Please wait …','Senden starten':'Start sending','Signalverlust testen':'Simulate signal loss',
    'Eingang abhören':'Monitor audio','Abhören starten':'Start listening','Abhören stoppen':'Stop listening',
    'Links':'Left','Rechts':'Right','Beide':'Both','Lautstärke':'Volume','Ausgabe':'Output','Gerät':'Device',
    'Testbild mit Prüfton. Für Kamerabild bitte eine Videoquelle wählen.':'Test pattern with tone. Select a camera for live video.',
    'Lokale Probe ohne Upload':'Local rehearsal without upload','Test · kein Upload':'Test · offline','Test läuft':'Testing',
    'Prüft Bild, Ton und Encoder auf diesem Rechner. Kein Stream-Key und kein Upload erforderlich.':'Check picture, sound and encoder locally. No upload or key required.',
    'Beim Start wird der Schlüssel lokal gespeichert. Andere Streaming-Ziele des Hauptkanals werden deaktiviert.':'Starting saves the key on this computer and disables other destinations of the main channel.',
    'RTMP bestätigt den Transport. Vorschau und Freigabe beim Anbieter prüfen.':'RTMP confirms transport. Verify preview and visibility on the platform.',
    'Stream-Key fehlt oder Ziel ist ungültig. Adresse und Key im Schnellstart eingeben.':'Enter a valid server address and key in Quick start.',
    'Bitte nur den Stream-Key ohne Adresse oder Leerzeichen einfügen.':'Paste the stream key only, without the URL or spaces.',
    'Die YouTube-URL muss auf /live2 enden. Den Key separat eingeben.':'The YouTube URL must end in /live2. Enter the key separately.',
    'Upload zu knapp. Kleinere Auflösung wählen oder Hochformat abschalten.':'Not enough upload capacity. Reduce resolution or turn off portrait.',
    'Upload zu knapp. Qualität reduzieren.':'Insufficient bandwidth. Lower the quality.',
    'Für Hochformat brauchst du einen zweiten Stream-Key.':'Use a different stream key for portrait.',
    'YouTube-Konto und Events':'YouTube account and events','Konto verbinden / wechseln':'Connect or switch account',
    'Trennen':'Disconnect','Aktualisieren':'Refresh','Event auswählen':'Select event','Auf YouTube ansehen':'Watch on YouTube',
    'Testen':'Test','Live schalten':'Go live','Event beenden':'End event','Event planen oder ändern':'Schedule or edit event',
    'Titel':'Title','Beschreibung':'Description','Beginn vor Ort':'Local start time','Sichtbarkeit':'Visibility','Öffentlich':'Public',
    'Privat':'Private','Nicht gelistet':'Unlisted','Speziell für Kinder?':'Made for kids?','Bitte wählen':'Select','Ja':'Yes','Nein':'No',
    'Neu anlegen':'Create new','Löschen':'Delete','Key erstellen':'Create key','Key auswählen':'Choose key',
    'Stream-Key aus dem Konto':'Account stream key','Übernehmen':'Apply','Mit Event verbinden':'Bind to event','Livechat':'Live chat',
    'Zuschauer und Likes als CSV':'Export viewers and likes as CSV','Anmeldung im Browser abschließen …':'Complete sign-in in your browser …',
    'Optionaler Desktop-Zugang fehlt. LZS_YOUTUBE_CLIENT auf die Google-Client-JSON setzen. Manuelle Keys funktionieren weiterhin.':'Optional account access requires LZS_YOUTUBE_CLIENT pointing to the desktop client JSON. Manual keys are available.',
    'Untertitel auf dem Handy oder Bühnenmonitor':'Captions on a phone or stage display','Untertitel öffnen':'Open captions',
    'Untertitel':'Captions','Zweite Sprache auf CC3':'Second language on CC3','Mehr Einstellungen':'More settings',
    'SRT-Passwort':'SRT password','Ziel (SRT)':'Destination (SRT)','Auflösung':'Resolution','Bildrate':'Frame rate',
    'Bitrate':'Bitrate','Aufnahme':'Recording','Aufnahmen':'Recordings','Einstellungen':'Settings','Ton':'Audio','Tonspuren':'Audio tracks',
    'Schalter':'Controls','Grafik':'Graphics','Löschen bestätigen':'Confirm deletion','Benutzer':'Users','Benutzername':'User name','Passwort':'Password',
    'Anmelden':'Sign in','Abmelden':'Sign out','Speichern':'Save','Gespeichert':'Saved','Verbindung wird aufgebaut …':'Connecting …',
    'Encoder startet …':'Starting encoder …','Start oder Verbindung fehlgeschlagen':'Start or connection failed','Fehler':'Error','Startet':'Starting','Sendet':'Sending',
    'Sendezeit':'Elapsed','Verarbeitung':'Processing','Encoderpfad':'Encoding path','Intern gesamt':'Local total',
    'Sendepuffer':'Send queue','Puffergrenze':'Queue limit','Tonabstand':'Audio timestamp offset','Neuverbindungen':'Reconnects',
    'Eingangsalter':'Input age','Bildtakt-Jitter':'Frame jitter','Keine Verbindung':'Disconnected','Diagnose-Paket herunterladen':'Download diagnostics',
    'Kanal exportieren':'Export channel','Kanal importieren':'Import channel','Zugangsdaten nach dem Import erneut eintragen.':'Re-enter credentials after import.'
  };
  const chooser=document.querySelector('#language');
  try{chooser.value=localStorage.getItem('language')==='en'?'en':'de';}catch{}
  const original=new WeakMap();
  function localize(el){
    if(!el || el.closest('script,style,textarea,#yt-messages,#site-log,#site-cues,#yt-events,#yt-streams,#caption-line,#events,[contenteditable]'))return;
    const en=chooser.value==='en';
    for(const n of el.childNodes){
      if(n.nodeType===1){localize(n);continue;}
      if(n.nodeType!==3)continue;
      const text=n.data.trim(),old=original.get(n);
      if(!en && old && old[1]===n.data){n.data=old[0];original.delete(n);continue;}
      if(!en || !Object.hasOwn(words,text) || old?.[1]===n.data)continue;
      const next=n.data.replace(text,words[text]);
      original.set(n,[n.data,next]);n.data=next;
    }
  }
  function apply(){document.documentElement.lang=chooser.value;localize(document.body);}
  chooser.onchange=()=>{try{localStorage.setItem('language',chooser.value);}catch{}apply();};
  apply();
  new MutationObserver(records=>{
    if(chooser.value==='en')for(const el of new Set(records.map(r=>r.target.nodeType===3?r.target.parentElement:r.target))) localize(el);
  }).observe(document.body,{subtree:true,childList:true,characterData:true});
})();
