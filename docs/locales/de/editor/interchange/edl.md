# CMX 3600 EDL

Shrimply exportiert CMX-3600-Edit-Decision-Lists (`.edl`) für klassische
Conform- und Farbkorrektur-Workflows. Shrimply importiert keine `.edl`-Dateien.
Siehe [Zeitleisten-Austausch](../interchange.md#media-handling) für Anforderungen
an lokale Medienpfade.

## Export

Wähle **CMX 3600 EDL (`.edl`)** unter **Exportieren → Dateityp**. Erfordert
eine einzelne aktivierte Videospur mit lokalen Medien, bis zu 999 Events sowie
eine Bildrate von 23,976, 24, 25, 29,97 oder 30 fps (Non-Drop-Timecode unter
24 Stunden).

| Shrimply-Funktion | Status | Was die EDL enthält |
| --- | --- | --- |
| Einzelne aktivierte Videospur | Unterstützt | Eine Videospur (`V`) mit fortlaufenden Event-Nummern (`001`–`999`). Mehrere Spuren oder Audiospuren werden abgelehnt – verwende stattdessen `.xml`, `.fcpxml`, `.kdenlive` oder `.otio`. |
| Schnitte, Lücken und Quell-Trims | Unterstützt | Quell-In/Out- und Record-In/Out-Timecodes sowie `* FROM CLIP NAME:`- und `* FROM CLIP:`-Datei-URL-Kommentare. |
| Schnittüberblendungen | Annähernd | Übergänge zwischen angrenzenden Clips werden als Dissolve-Schnittcodes (`D`) mit Frame-Dauer exportiert. |
| Konstante Vorwärtsgeschwindigkeit | Annähernd | Konstante Vorwärtsgeschwindigkeiten ungleich 1× werden als `M2`-Motion-Memory-Einträge exportiert. Rückwärtswiedergabe, Standbilder und variable Geschwindigkeitsrampen werden abgelehnt. |
| Zeitleisten-Kommentare und Clip-Marker | Annähernd | Werden als `* LOC:`-Kommentare mit Timecode, Farbname und Text exportiert. |
| Deaktivierte Spuren oder Clips | Nicht exportiert | Übersprungen. |
| Audiospuren, alternative Streams, Transformationen, Deckkraft, Effekte, Generatoren, Titel, Untertitel und eingeklappte Sequenzen | Nicht exportiert | Ausgelassen (oder bei alternativen Streams abgelehnt); verwende `.fcpxml`, `.xml`, `.kdenlive` oder `.otio` für umfangreichere Zeitleisten. |
