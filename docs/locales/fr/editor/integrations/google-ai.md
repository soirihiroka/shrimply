# Google AI

Connectez une clé API Google AI pour exécuter des plans de Génération vidéo et
de Génération audio dans le cloud sans héberger de
[serveur de calcul](../../servers/compute-server.md) local. Pour la voix, la
segmentation, le suivi de caméra 3D, l’OCR et la génération locale
auto-hébergés, consultez [IA locale](local-ai.md).

## Configurer une clé API

Ouvrez **Paramètres → Intégrations → Google AI** et collez une clé API Google
AI, ou définissez la variable d’environnement `GEMINI_API_KEY` avant de lancer
Shrimply. Une fois la clé configurée, Shrimply interroge automatiquement les
modèles de génération vidéo et audio Google AI disponibles.

## Génération vidéo et audio

Sur une piste vidéo ou audio, choisissez **Ajouter → Ajouter un plan… →
Génération vidéo** ou **Génération audio**. Choisissez un modèle Google AI dans
l’onglet Effet de l’Inspecteur, saisissez votre prompt et les éventuels plans
média de référence, puis cliquez sur **Générer** (**Régénérer** remplace le plan
généré).
