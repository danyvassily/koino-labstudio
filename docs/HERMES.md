# Hermès Agent et KOINO

1. Dans Passerelle, vérifier le modèle, le GPU et la session Colab. Une session détectée peut appartenir à un autre programme. Réserver le rattachement au notebook que l’on souhaite réellement utiliser.
2. Configurer les limites dans Lab puis démarrer le modèle. Dans Connecteurs, choisir Hermès Agent. Le connecteur sauvegarde le YAML existant et ajoute son bloc au groupe providers. Si une définition koino-colab personnelle existe, KOINO refuse de la remplacer automatiquement.
3. Vérifier le nom de modèle et l’URL `http://127.0.0.1:18080/v1`. Une configuration Hermès existante peut utiliser une variable du fichier .env pour la clé. Conserver cette référence. Le secret attendu est celui du fichier gateway.key de cette installation. Ne jamais le coller dans une conversation.
4. Si le fournisseur par défaut est différent, sélectionner explicitement koino-colab et l’alias configuré. Le bloc géré ne change pas les autres fournisseurs, les outils, les règles ni les mémoires.

```sh
koino diagnostics
koino gpu
hermes chat --provider koino-colab -m 'ALIAS_DU_MODELE' --oneshot -q 'Réponds uniquement par BONJOUR'
koino latency
```

Remplacer ALIAS_DU_MODELE par le nom affiché dans KOINO. Pour vérifier une action, utiliser un profil Hermès temporaire avec seulement le jeu d’outils todo. Demander la création de trois tâches portant un identifiant unique. Vérifier les événements tool_use et tool_result avec le même identifiant d’appel et contrôler le contenu renvoyé. Un texte affirmant la réussite ne suffit pas.

## Diagnostic

| Symptôme | Vérification |
| --- | --- |
| 401 | Contrôler la clé de la passerelle dans le fournisseur et le bon profil Hermès |
| 503 | Vérifier le budget, l’état de chargement, la file et le réveil autorisé |
| Deux sessions détectées | Identifier le propriétaire et rattacher uniquement la bonne session |
| Texte sans appel d’outil | Vérifier les outils autorisés dans Hermès, le modèle et son gabarit de chat |
| Réponse initiale lente | Comparer les temps du premier prompt, les tokens réutilisés et les mesures à chaud |

Le service vocal facultatif utilise `http://127.0.0.1:18081/v1/audio/speech`. Une requête authentifiée doit produire un WAV non vide. La validation vocale se fait séparément du texte. Le profil de test vocal utilise une voix française. La désactivation de ce service réduit la mémoire réservée.

Pour revenir en arrière, retirer uniquement le bloc délimité par les marqueurs KOINO ou restaurer config.yaml.koino.bak après comparaison avec les modifications ultérieures.
