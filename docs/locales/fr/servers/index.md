# Serveurs

Shrimply édite et exporte localement sans serveur. Deux serveurs auto-hébergés
optionnels, tous deux configurés dans **Paramètres → Serveurs**, ajoutent
l’édition partagée et l’inférence GPU distante.

| Serveur | Section des paramètres | Objectif | Port par défaut | Connexion |
| --- | --- | --- | --- | --- |
| [Serveur de projets](project-server.md) | Serveurs de projets | Projets partagés, historique des révisions, médias synchronisés et relais de capture en direct | `27486` | Nom d’utilisateur et mot de passe |
| [Serveur de calcul](compute-server.md) | Serveurs d’inférence | Reconnaissance vocale, synthèse vocale, conversion de voix, OCR en aperçu, segmentation SAM 2, suivi de caméra 3D et génération vidéo | `27487` | Aucune (réseau de confiance ou proxy) |

## Quel serveur exécuter

- L’édition locale en solo ne nécessite aucun serveur.
- Exécutez un [Serveur de projets](project-server.md) pour collaborer sur des
  timelines partagées, synchroniser les médias entre machines ou gérer les
  révisions de projet depuis la [CLI](../editor/cli.md).
- Exécutez un [Serveur de calcul](compute-server.md) sur une machine Linux
  x86-64 (avec un GPU NVIDIA pour les modèles CUDA, ou uniquement sur CPU pour
  les modèles pris en charge) et ajoutez-le dans
  **Paramètres → Serveurs → Serveurs d’inférence**. Pour générer de la vidéo et
  de l’audio dans le cloud sans héberger de serveur, utilisez une
  [clé API Google AI](../editor/integrations/google-ai.md).

Pour compiler ou exécuter l’un ou l’autre serveur depuis les sources, consultez
[Développement des serveurs](development.md).
