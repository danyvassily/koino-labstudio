# Architecture 2.0

## Processus

La fenêtre et la barre des menus partagent un contrôleur SwiftUI. Un service Rust par répertoire de données possède le verrou de démarrage, les ports, la configuration, les requêtes en cours et le tunnel. La fermeture de la fenêtre laisse ce service gérer les requêtes et l’inactivité. La CLI et le serveur MCP sur entrée et sortie standard utilisent la même API que SwiftUI.

| Interface de boucle locale | Rôle | Autorisation |
| --- | --- | --- |
| 18089 | État, modèles, politiques, démarrage et arrêt | admin.key |
| 18080/v1 | Texte et outils | gateway.key |
| 18081/v1 | Voix facultative | gateway.key |
| 18180 et 18181 | Redirections SSH vers la VM | Clé éphémère de la session |

Les trois premiers ports répondent à GET /health sans clé. Chaque autre requête nécessite un en-tête Authorization Bearer. Le contenu d’un prompt et les arguments d’un outil ne sont jamais nécessaires au calcul des coûts. Le proxy utilise la clé distante sur le tronçon SSH et une valeur locale indépendante pour Ollama.

## Cycle de vie

1. Vérifier la connexion Google et les affectations. Un nom seul ne donne aucun droit de libération.
2. Enregistrer le couple nom et endpoint dans lease.json après confirmation. Les rattachements externes ont le champ owned à false.
3. Déployer les scripts et la clé distincte. Préparer en parallèle CUDA, les poids et éventuellement la voix. Lire les en-têtes GGUF et les capacités du binaire.
4. Signaler le chargement, vérifier la santé puis ouvrir un tunnel lié à la boucle locale. OpenSSH mémorise la première clé d’hôte par session et refuse ses changements.
5. Le service arbitre les requêtes en attente. Un transfert démarré ne peut jamais être rejoué automatiquement. La reconnexion du transport vérifie la session, l’identité du modèle et la clé de reprise. Le redémarrage ne crée pas de machine.
6. Sur arrêt, vérifier la propriété et interroger à nouveau les affectations après la commande de libération. En cas d’incertitude conserver la preuve locale et afficher un état indéterminé.

L’état historique reste dans /status pour les connecteurs. Le champ phase de /lab détaille offline, authenticating, allocating, downloading, loading, connecting, ready, generating, reconnecting, stopping, error et unknown.

## Données

Le répertoire par défaut est `~/Library/Application Support/KOINO labstudio`. La variable `KOINO_DATA_DIR` permet d’isoler les essais avec des ports distincts. Les secrets, la preuve de session, les clés SSH et les paramètres sont privés. Les fichiers JSON critiques sont remplacés par renommage après synchronisation. Les clés locales sont lisibles par le compte macOS propriétaire. Elles ne sont pas chiffrées par KOINO.

Les 100 requêtes récentes restent en mémoire. Les benchmarks utilisent un journal JSONL local. Chaque résultat complet survit à une interruption et les lignes incomplètes sont ignorées à la lecture. Le tableau de bord consulte les 500 dernières lignes. Ce format facilite l’export et évite un service ou une migration de base de données. Le journal complet reste sur disque.

## Contrats de contrôle

| Méthode | Route | Objet |
| --- | --- | --- |
| GET | /lab | Matériel, plan, contexte, clients, file et budget |
| POST | /lab/policy | Mise à jour partielle avec validation des types et limites |
| GET ou POST | /lab/benchmark | Historique ou lancement borné |
| POST | /lab/cancel | Interrompre la campagne en cours |
| GET | /lab/engines | Capacités et sondes locales facultatives |
| GET | /lab/recommend | Modèle déjà chargé éligible |
| POST | /context/preview | Aperçu explicite de références dupliquées |

## Ajout V2.1 — Conseiller, Comparateur et Secours automatique

- `daemon/src/advisor.rs` (`GET/POST /lab/advisor`, `koino advisor`, `koino_advisor`) : recommande jusqu’à 3 configurations compatibles par GPU et cas d’usage (`coding`, `assistant`, `reasoning`, `content`, `agents`, `multimodal`). Distingue strictement `measured` (issu de `benchmarks.jsonl`) et `estimated`.
- `daemon/src/comparator.rs` (`GET/POST /lab/compare`, `koino compare`, `koino_compare`) : agrège `benchmarks.jsonl` et `comparisons.jsonl` sans jamais écrire les prompts ni les réponses sur disque. Le mode direct interroge uniquement les cibles déjà actives (Colab, Ollama, MLX, vLLM, serveur GPU personnel, API externe autorisée).
- `daemon/src/engines.rs` + `daemon/src/proxy.rs` (`GET /lab/failover`, `POST /secrets/fallback-key`) : chaîne de secours opt-in `colab → mac_local → personal_gpu → external_api`. Bascule uniquement avant le premier octet de réponse (pas de double exécution). `external_api` exige `allow_external_fallback=true`, une URL `https://` et l’absence de `X-Koino-Privacy: local`.
