# OpenTimelineIO

Öffne eine einfache `.otio`-Zeitleiste (`Timeline.1` / `Stack.1`) und wähle im
Importdialog die Leinwandgröße und Bildrate aus. Übernimm die Einstellungen der
Originalsequenz, um ein möglichst genaues Timing zu erhalten. Siehe
[Importieren](../import.md#media-handling-on-import) für die Handhabung von MKV
und WebM.

Nur die unten aufgeführten Zeilen mit dem Status **Unterstützt** und
**Annähernd** werden konvertiert; alles andere wird weggelassen.

| OTIO-Funktion | Status | Was du erhältst |
| --- | --- | --- |
| Projektname | Unterstützt | Wird vom Namen der Zeitleiste übernommen; falls nicht vorhanden, wird der Dateiname der `.otio`-Datei verwendet. |
| Leinwandgröße und Bildrate | Nicht importiert | Werden im Importdialog ausgewählt (das zentrale OTIO-Schema speichert sie nicht). |
| Video- und Audiospuren | Unterstützt | Spurreihenfolge und Aktivierungsstatus bleiben erhalten. Nicht unterstützte Spurarten werden übersprungen. |
| Clips und Lücken (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Unterstützt | Schnittpositionen summieren die Quellzeiten auf und runden auf das Ausgabeframe-Raster. Clips, die kürzer als ein Frame sind, werden übersprungen; eine abschließende Lücke verlängert die Zeitleiste möglicherweise nicht. |
| Quell-Trims und Medien-Timecode | Unterstützt | Verwendet `source_range` oder, falls weggelassen, `available_range`, wobei der Start-Timecode von `available_range` subtrahiert wird. |
| Lokale Medien (`ExternalReference.1`) | Unterstützt | Unterstützt absolute Pfade, Pfade relativ zur `.otio`-Datei sowie `file:`-URLs. Verwendet die aktive Medienreferenz, wenn mehrere vorhanden sind. Lokale Offline-Dateien behalten ihre Pfade für eine spätere Neuverknüpfung. |
| Verschachtelte Stacks und Spuren | Annähernd | Werden zu bearbeitbaren eingeklappten Sequenzen mit angewendeten Trims. Spielt nur die Medienart ab, die zur übergeordneten Spur passt. |
| SMPTE-Überblendungen (`Transition.1`) | Annähernd | Werden zu zentrierten Kreuzblenden zwischen angrenzenden Clips oder zu Ein-/Ausblendungen an Clip-Rändern. Asymmetrische Versätze werden angenähert und Dauern können auf benachbarte Clips begrenzt werden. |
| Wiedergabe mit konstanter Geschwindigkeit (`LinearTimeWarp.1`) | Annähernd | Aktivierte lineare Time-Warps ungleich null auf dateibasierten Clips ändern die Wiedergabegeschwindigkeit bei gleichbleibender Schnittlänge. Sind mehrere auf einem Clip vorhanden, gilt nur der letzte. |
| Kdenlive-Volltonfarbe (`GeneratorReference.1`) | Unterstützt | `kdenlive:SolidColor` auf einer Videospur wird zu einem einfarbigen Hintergrund in Shrimply. |
| Deaktivierte Clips | Nicht importiert | Bleiben als Lücken erhalten. |
| Fehlende Medien, Remote-URLs, Bildsequenzen und andere Generatoren | Nicht importiert | Bleiben als Lücken erhalten. |
| Standbilder (Geschwindigkeit null), Geschwindigkeitsrampen und andere Effekte | Nicht importiert | Werden weggelassen. |
| Andere Übergänge als Überblendungen | Nicht importiert | Werden zu harten Schnitten. |
| Marker und Start-Timecode der Zeitleiste | Nicht importiert | Werden weggelassen. |
| OTIO-Bundles (`.otioz`, `.otiod`) | Nicht importiert | Werden nicht akzeptiert; exportiere eine einfache `.otio`-Zeitleiste mit separaten Mediendateien. |
