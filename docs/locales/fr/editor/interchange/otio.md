# OpenTimelineIO

Shrimply importe et exporte les timelines `.otio` simples (`Timeline.1` /
`Stack.1`). À l’importation, choisissez la taille du canevas et la fréquence
d’images dans la boîte de dialogue d’importation (faites correspondre les
paramètres de la séquence d’origine pour obtenir la synchronisation la plus
fidèle). Consultez [Échange de timelines](../interchange.md#media-handling) pour
la gestion des chemins de médias et des fichiers MKV/WebM.

Seules les lignes **Pris en charge** et **Approximatif** sont transférées ;
tout le reste est omis.

| Fonctionnalité OTIO | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Nom du projet | Pris en charge | Pris en charge | Stocké comme nom de la timeline (l’importation se rabat sur le nom du fichier `.otio`). |
| Taille du canevas et fréquence d’images | Non importé | Approximatif | Le schéma OTIO de base ne stocke pas la taille du canevas ; l’exportation écrit la fréquence d’images du projet dans les valeurs `RationalTime.1` et l’importation vous permet de choisir la taille du canevas et la fréquence d’images. |
| Pistes vidéo et audio | Pris en charge | Pris en charge | L’ordre des pistes, l’état d’activation et les métadonnées de gain de piste Shrimply sont transférés dans les deux sens. |
| Clips, clips désactivés et espaces (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Pris en charge | Pris en charge | Les coupes, rognages, l’état désactivé et les espaces sont transférés proprement. L’importation s’aligne sur la grille d’images de sortie et ignore les clips plus courts qu’une image. |
| Coupes sources et timecode média | Pris en charge | Pris en charge | Utilise `source_range` et `available_range`. |
| Médias locaux (`ExternalReference.1`) | Pris en charge | Pris en charge | Prend en charge les chemins absolus, relatifs et les URL `file:`. Les fichiers locaux hors ligne conservent leurs chemins pour la reconnexion à l’importation. |
| Piles et pistes imbriquées | Approximatif | Approximatif | Les séquences repliées sont transférées comme nœuds `Stack.1` imbriqués avec les coupes appliquées. |
| Transitions (`Transition.1`) | Approximatif | Approximatif | Les fondus enchaînés (`SMPTE_Dissolve`), les transitions nommées (`Custom_Transition`) et les fondus de bord sont transférés entre des clips contigus ou aux extrémités des clips. |
| Vitesse constante, lecture inversée et arrêt sur image (`LinearTimeWarp.1`, `FreezeFrame.1`) | Approximatif | Pris en charge | La vitesse constante, la lecture inversée et les arrêts sur image sont transférés via les effets temporels OTIO standard. |
| Générateurs (`GeneratorReference.1`) | Approximatif | Approximatif | Couleur unie (`kdenlive:SolidColor`), barres SMPTE (`SMPTEBars`), bruit blanc (`WhiteNoise`) et texte Shrimply (`shrimply:Text`) sont transférés dans les deux sens. |
| Marqueurs de clip et de timeline (`Marker.2`) | Approximatif | Approximatif | Les marqueurs de clip s’attachent aux clips ; les commentaires de timeline sont transférés comme marqueurs au niveau de la pile avec noms de couleur. |
| Métadonnées de clip Shrimply | Approximatif | Approximatif | L’opacité statique, le mode de fusion, le gain, le panoramique et l’index de flux effectuent un aller-retour via `metadata.shrimply`. |
| Transformation, recadrage, images clés, effets visuels/audio et sous-titres | Non importé | Non exporté | Omis ; utilisez [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md) ou [FCP7 XML](premiere.md) pour les effets et images clés. |
| Paquets OTIO (`.otioz`, `.otiod`) | Non importé | Non exporté | Fichiers `.otio` simples avec médias locaux distincts uniquement. |
