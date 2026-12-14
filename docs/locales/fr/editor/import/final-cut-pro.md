# Final Cut Pro

Ouvrez un export XML Final Cut Pro (`.fcpxml`) ou un paquet (`.fcpxmld`). Si le
sélecteur de fichiers ouvre `.fcpxmld` comme un dossier, sélectionnez `Info.fcpxml`
à l’intérieur. Dans Final Cut Pro, activez la timeline et choisissez
**Fichier → Exporter XML**. Pour l’ancien format Final Cut Pro 7 XML (`.xml`, racine `xmeml`),
consultez [Adobe Premiere Pro](premiere.md). Consultez
[Importer](../import.md#media-handling-on-import) pour la gestion des fichiers MKV et WebM.

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont converties ; tout
le reste est omis.

| Fonctionnalité Final Cut Pro | État | Résultat |
| --- | --- | --- |
| Sélection du projet | Approximatif | Seule la timeline du premier projet de l’export est importée. Exportez un projet à la fois pour obtenir des projets Shrimply distincts. |
| Nom du projet, taille du canevas et fréquence d’images | Pris en charge | Le nom du projet provient de l’élément projet (avec repli sur le nom de fichier) ; la taille du canevas et la fréquence d’images proviennent du format de séquence (ou du nom de format prédéfini), avec repli sur les valeurs par défaut de Shrimply en leur absence. |
| Scénarios, clips connectés et espaces | Pris en charge | Scénario principal, scénarios secondaires, voies connectées et espaces commençant à zéro à partir de `tcStart`. Les coupes sous-image sont alignées sur la grille d’images ; les montages plus courts qu’une image sont ignorés. |
| Clips vidéo, d’image fixe et audio | Pris en charge | Les clips basés sur des fichiers conservent les rognages, les coupes audio décalées, la sélection de flux, l’état activé et le groupement vidéo/audio. Les pistes audio sont séparées par voie et par rôle. |
| Références média et proxys | Pris en charge | Résout les URL `file:` et les chemins relatifs au dossier XML. Privilégie les médias d’origine et se rabat sur les proxys lorsqu’aucun chemin d’origine n’est présent. Les fichiers locaux hors ligne conservent leur chemin pour la reconnexion. |
| Clips composés et synchronisés | Approximatif | Aplatis en clips modifiables sur la timeline. Les réglages visuels au niveau du conteneur sont omis. |
| Clips multicam | Approximatif | Aplatis selon les angles explicitement sélectionnés. Les clips sans sélection d’angle explicite sont ignorés. |
| Auditions | Approximatif | Seul le clip actif est importé. |
| Conformation spatiale et transformation | Approximatif | Valeurs statiques d’adaptation, de remplissage, d’absence de mise à l’échelle, d’échelle, de position, d’ancrage et de rotation sur les clips média. Les animations par images clés sont réduites à des valeurs statiques ; les réglages sur les conteneurs ou les titres sont omis. |
| Opacité et modes de fusion | Approximatif | L’opacité statique sur les clips média est conservée ; tous les modes de fusion deviennent Normal. |
| Volume du clip et canaux audio | Approximatif | Le volume statique en dB (y compris le gain du conteneur) est importé ; l’audio est coupé lorsque tous les canaux ou rôles sont désactivés. Le volume animé est réduit à des valeurs statiques. |
| Sous-titres et titres | Approximatif | Le minutage et le texte modifiable sont importés avec le style par défaut de Shrimply (sous-titres regroupés par rôle ; titres sous forme de clips de texte). Les titres sans texte sont ignorés. |
| Marqueurs et marqueurs de chapitre | Approximatif | Deviennent des commentaires avec leur texte et leur durée (au moins une image). |
| Transitions | Non importé | Deviennent des coupes franches. |
| Recalage temporel (`timeMap`, `conform-rate`) | Non importé | Omis. |
| Effets, masques, corrections colorimétriques, générateurs et modèles Motion | Non importé | Omis. |
