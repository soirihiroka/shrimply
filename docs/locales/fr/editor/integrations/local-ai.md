# IA locale

Shrimply fonctionne en local sans aucun service d’IA activé. Les outils
optionnels de voix, de génération, de segmentation, de suivi de caméra et d’OCR
s’exécutent sur un [serveur de calcul](../../servers/compute-server.md)
auto-hébergé. Pour la génération vidéo et audio dans le cloud sans héberger de
serveur GPU, consultez [Google AI](google-ai.md).

## Connecter un serveur d’inférence

Lancez un [serveur de calcul](../../servers/compute-server.md) et ajoutez son
URL (par exemple `http://127.0.0.1:27487`) dans **Paramètres → Serveurs →
Serveurs d’inférence**, puis sélectionnez l’appareil actif sous **Calcul**.

## Parole et voix

| Outil | Utilisation | Moteur |
| --- | --- | --- |
| Transcrire | Faites un clic droit sur un plan audio ou une piste audio de la timeline et choisissez **Transcrire** pour générer des [sous-titres](../media.md#captions) horodatés. | Serveur d’inférence (CUDA ou CPU) |
| Synthèse vocale | Sur une piste audio, choisissez **Ajouter → Ajouter un plan… → Synthèse vocale**, sélectionnez un modèle et un plan de référence facultatif dans Effet, puis cliquez sur **Générer**. | Serveur d’inférence (CUDA ou CPU) |
| Générer la parole | Sélectionnez des plans de sous-titres (ou faites un clic droit sur une piste de sous-titres) et choisissez **Générer la parole** pour synthétiser un audio correspondant à la durée de chaque sous-titre. | Serveur d’inférence (CUDA ou CPU) |
| Changement de voix | Ajoutez le [modificateur](../effects.md#modifier-catalog) audio Changement de voix à un plan audio et sélectionnez un modèle de voix Pneuma. | Serveur d’inférence (CUDA ou CPU) |

## Génération vidéo et audio

Sur une piste vidéo ou audio, choisissez **Ajouter → Ajouter un plan… →
Génération vidéo** ou **Génération audio**. Choisissez un modèle de serveur
d’inférence (CUDA) dans l’onglet Effet de l’Inspecteur, saisissez votre prompt
et les éventuels plans média de référence, puis cliquez sur **Générer**
(**Régénérer** remplace le plan généré).

## Segmentation, suivi et OCR

| Outil | Utilisation | Moteur |
| --- | --- | --- |
| Segment Anything 2 | Ajoutez le [modificateur](../effects.md#three-ways-to-mask) matriciel Segment Anything 2 (ou Remplissage transparent), placez des points d’avant-plan/d’arrière-plan ou un cadre sur le canevas d’aperçu, puis cliquez sur **Analyser**. | Serveur d’inférence (CUDA ou CPU) |
| Suivi de caméra 3D | Sur une [scène 3D, un fichier `.obj` ou un plan Gaussian Splatting](../media.md#3d-content), passez **Source de caméra** de Personnalisé à une piste visuelle, choisissez COLMAP ou VGGT-SLAM, puis cliquez sur **Analyser**. | Serveur d’inférence (COLMAP : CUDA/CPU ; VGGT-SLAM : CUDA) |
| Sélection de texte dans l’aperçu | Mettez la lecture en pause, cliquez sur Sélection de texte dans la [barre gauche de l’aperçu](../index.md#preview-tool-rail) et faites glisser sur le texte de l’image vidéo pour le copier (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Serveur d’inférence (CUDA ou CPU) |
