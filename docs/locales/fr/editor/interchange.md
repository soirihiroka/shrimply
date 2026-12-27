# Échange de timelines

Shrimply importe des fichiers de projet et de timeline provenant d’autres
logiciels de montage vidéo et réexporte des timelines modifiables sans décoder
ni réencoder vos médias.

- **Importation** : Sur ordinateur, sélectionnez **Ouvrir un projet**,
  choisissez un fichier de projet ou de timeline provenant d’un autre logiciel
  de montage, puis choisissez où enregistrer le projet `.shrimplydb` converti.
  Vérifiez les éventuels avertissements de conversion et comparez la timeline
  au montage original avant de continuer.
- **Exportation** : Cliquez sur **Exporter** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>)
  et choisissez un format de timeline sous **Exporter → Type de fichier** pour
  poursuivre le montage dans une autre application. Pour les fichiers rendus
  vidéo, audio ou de sous-titres, consultez [Exportation](export.md).

## Logiciels de montage et formats pris en charge

Ouvrez n’importe quelle page d’éditeur ou de format pour consulter les tableaux
détaillés d’importation et d’exportation, les règles de conversion exactes et
les limitations.

| Éditeur ou format | Importation | Exportation |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Aucune |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Aucune | `.edl` |

Si votre sélecteur de fichiers ouvre un paquet `.fcpxmld` comme un dossier,
sélectionnez `Info.fcpxml` à l’intérieur.

## Matrice des fonctionnalités d’importation

| Fonctionnalité | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Pistes, coupes, espaces, rognages | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Pris en charge |
| Activation des pistes / clips | Pris en charge | Pris en charge | Pris en charge | Approximatif | Pris en charge | Pris en charge | Pris en charge |
| Flux média alternatifs | Non importé | Pris en charge | Pris en charge | Pris en charge | Approximatif | Pris en charge | Approximatif |
| Vitesse, lecture inversée, arrêt sur image | Approximatif | Approximatif | Approximatif | Non importé | Approximatif | Pris en charge | Approximatif |
| Transitions de coupe et fondus | Approximatif | Approximatif | Approximatif | Approximatif | Approximatif | Approximatif | Approximatif |
| Transformation et recadrage (avec images clés) | Non importé | Approximatif | Approximatif | Non importé | Non importé | Approximatif | Non importé |
| Opacité et modes de fusion | Non importé | Pris en charge | Pris en charge | Non importé | Approximatif | Pris en charge | Approximatif |
| Effets visuels et couleur | Non importé | Approximatif | Approximatif | Non importé | Non importé | Approximatif | Non importé |
| Gain audio, panoramique et effets | Non importé | Approximatif | Approximatif | Non importé | Approximatif | Approximatif | Approximatif |
| Titres et générateurs | Non importé | Approximatif | Approximatif | Non importé | Non importé | Approximatif | Approximatif |
| Sous-titres | Non importé | Non importé | Approximatif | Approximatif | Non importé | Approximatif | Non importé |
| Séquences imbriquées / repliées | Non importé | Approximatif | Approximatif | Approximatif | Non importé | Approximatif | Approximatif |
| Marqueurs et commentaires | Non importé | Approximatif | Approximatif | Non importé | Approximatif | Approximatif | Approximatif |

## Matrice des fonctionnalités d’exportation

| Fonctionnalité | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Pistes, coupes, espaces, rognages | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Une seule piste vidéo |
| Activation des pistes et clips | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Clips activés uniquement |
| Flux média alternatifs | Pris en charge | Pris en charge | Pris en charge | Approximatif | Non exporté |
| Vitesse, lecture inversée, arrêt sur image | Pris en charge | Pris en charge | Pris en charge | Pris en charge | Vitesse avant (`M2`) |
| Rampes de vitesse variable | Non exporté | Approximatif | Non exporté | Non exporté | Non exporté |
| Transitions de coupe et fondus | Approximatif | Approximatif | Fondus aux extrémités uniquement | Approximatif | Fondus enchaînés (`D`) |
| Transformation et recadrage (avec images clés) | Approximatif | Approximatif | Approximatif | Non exporté | Non exporté |
| Opacité et modes de fusion | Pris en charge | Pris en charge | Pris en charge | Approximatif | Non exporté |
| Effets visuels et couleur | Approximatif | Approximatif | Approximatif | Non exporté | Non exporté |
| Gain audio, panoramique et effets | Approximatif | Approximatif | Approximatif | Approximatif | Non exporté |
| Titres et générateurs | Approximatif | Approximatif | Approximatif | Approximatif | Non exporté |
| Sous-titres | Non exporté | Approximatif | Non exporté | Non exporté | Non exporté |
| Séquences imbriquées / repliées | Approximatif | Approximatif | Approximatif | Approximatif | Non exporté |
| Marqueurs et commentaires | Approximatif | Approximatif | Approximatif | Approximatif | Approximatif (`* LOC:`) |
| Limites de fréquence d’images | Entière ou NTSC | Toute fréquence rationnelle | Toute fréquence rationnelle | Toute fréquence rationnelle | 23,976, 24, 25, 29,97, 30 ips |

<span id="media-handling-on-import"></span>

## Gestion des médias

- **À l’importation** : Conservez les médias référencés aux chemins
  enregistrés dans la timeline source (ou dans les mêmes dossiers relatifs
  lorsque vous déplacez un projet entre machines). L’enregistrement du projet
  converti copie les flux de chaque fichier MKV ou WebM référencé sans les
  réencoder. Shrimply utilise MP4 lorsqu’il peut conserver toutes les pistes, et
  MKV pour VP8 ou d’autres flux nécessitant Matroska. Les clips qui partagent
  une source utilisent une seule copie à côté du nouveau fichier `.shrimplydb`.
  Vous pouvez réassocier les médias manquants dans Shrimply.
- **À l’exportation** : Les timelines exportées pointent directement vers les
  fichiers médias locaux d’origine ; transmettez donc les fichiers sources avec
  la timeline exportée et rétablissez les liens si vous les déplacez. Les
  médias liés ou intégrés doivent être réassociés à des fichiers locaux avant
  d’exporter une timeline.

Pour effectuer le rendu d’une timeline importée depuis le terminal, ouvrez-la et
enregistrez-la d’abord au format `.shrimplydb` dans l’éditeur ; voir
[CLI](cli.md#render-a-project).
