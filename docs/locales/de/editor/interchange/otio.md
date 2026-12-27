# OpenTimelineIO

Shrimply importiert und exportiert einfache `.otio`-Zeitleisten (`Timeline.1` /
`Stack.1`). Wähle beim Import im Importdialog die Leinwandgröße und Bildrate
aus (übernimm die Einstellungen der Originalsequenz, um ein möglichst genaues
Timing zu erhalten). Siehe
[Zeitleisten-Austausch](../interchange.md#media-handling) für Medienpfade und
die Handhabung von MKV/WebM.

Nur Zeilen mit dem Status **Unterstützt** und **Annähernd** werden
übertragen; alles andere wird ausgelassen.

| OTIO-Funktion | Import | Export | Hinweise |
| --- | --- | --- | --- |
| Projektname | Unterstützt | Unterstützt | Wird als Zeitleistenname gespeichert (der Import fällt auf den `.otio`-Dateinamen zurück). |
| Leinwandgröße und Bildrate | Nicht importiert | Annähernd | Das zentrale OTIO-Schema speichert keine Leinwandgröße; der Export schreibt die Projekt-Bildrate in `RationalTime.1`-Werte, und beim Import lassen sich Leinwandgröße und Bildrate auswählen. |
| Video- und Audiospuren | Unterstützt | Unterstützt | Spurreihenfolge, Aktivierungsstatus und Shrimply-Spur-Gain-Metadaten werden in beide Richtungen übertragen. |
| Clips, deaktivierte Clips und Lücken (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Unterstützt | Unterstützt | Schnitte, Trims, Deaktivierungsstatus und Lücken werden sauber übertragen. Der Import rastet am Ausgabeframe-Raster ein und überspringt Clips, die kürzer als ein Frame sind. |
| Quell-Trims und Medien-Timecode | Unterstützt | Unterstützt | Verwendet `source_range` und `available_range`. |
| Lokale Medien (`ExternalReference.1`) | Unterstützt | Unterstützt | Unterstützt absolute Pfade, relative Pfade und `file:`-URLs. Lokale Offline-Dateien behalten beim Import ihre Pfade für eine spätere Neuverknüpfung. |
| Verschachtelte Stacks und Spuren | Annähernd | Annähernd | Eingeklappte Sequenzen werden als verschachtelte `Stack.1`-Knoten mit angewendeten Trims übertragen. |
| Übergänge (`Transition.1`) | Annähernd | Annähernd | Überblendungen (`SMPTE_Dissolve`), benannte Übergänge (`Custom_Transition`) und Randblenden werden zwischen angrenzenden Clips oder an Clip-Rändern übertragen. |
| Konstante Geschwindigkeit, Rückwärtswiedergabe und Standbild (`LinearTimeWarp.1`, `FreezeFrame.1`) | Annähernd | Unterstützt | Konstante Geschwindigkeit, Rückwärtswiedergabe und Standbilder werden über Standard-OTIO-Zeiteffekte übertragen. |
| Generatoren (`GeneratorReference.1`) | Annähernd | Annähernd | Volltonfarbe (`kdenlive:SolidColor`), SMPTE-Balken (`SMPTEBars`), weißes Rauschen (`WhiteNoise`) und Shrimply-Text (`shrimply:Text`) werden in beide Richtungen übertragen. |
| Clip- und Zeitleisten-Marker (`Marker.2`) | Annähernd | Annähernd | Clip-Marker werden an Clips angehängt; Zeitleisten-Kommentare werden als Stack-Marker mit Farbnamen übertragen. |
| Shrimply-Clip-Metadaten | Annähernd | Annähernd | Statische Deckkraft, Mischmodus, Gain, Panorama und Stream-Index bleiben über `metadata.shrimply` beim Roundtrip erhalten. |
| Transformation, Zuschneiden, Keyframes, Video-/Audioeffekte und Untertitel | Nicht importiert | Nicht exportiert | Ausgelassen; verwende [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) oder [FCP7 XML](premiere.md) für Effekte und Keyframes. |
| OTIO-Bundles (`.otioz`, `.otiod`) | Nicht importiert | Nicht exportiert | Nur einfache `.otio`-Dateien mit separaten lokalen Medien. |
