# Plan de livraison

Tous les changements sont isolés sur feature/koino-performance-engine. La branche principale ne sera pas fusionnée automatiquement.

1. Protéger l'API, suivre la propriété et la disponibilité réelle, borner attente et consommation.
2. Sonder la carte et les GGUF puis établir les profils de mémoire.
3. Détecter les capacités Qwen, Engram, raisonnement et spéculation.
4. Mettre les fichiers vérifiés sur le disque de la VM et séparer le cache Drive.
5. Mesurer les flux texte et voix sans rejouer les appels.
6. Mesurer le contexte utile et respecter les décisions de compression d'Hermès.
7. Créer un banc répétable et des exports sans prompts privés.
8. Réguler les clients et les slots.
9. Suivre les unités et les seuils.
10. Déclarer les capacités des moteurs et leurs limites.
11. Classer les modèles déjà accessibles sous contraintes explicites.
12. Afficher les données dans SwiftUI et Swift Charts.
13. Exposer les commandes et les outils MCP, vérifier l'ensemble, signer le paquet et produire l'image disque.

Les tests hors ligne précèdent les essais matériels. Ne jamais fermer une session sans justificatif local ni présenter un refus de connexion comme une libération. Les essais supplémentaires sont plafonnés par l'autorisation de l'opérateur, indépendante des exemples de ce dépôt.

### 01 · guard gateway and control routes, queue wakeups and verify session ownership

Authentification distincte sur les deux API, fichier de session privé et vérification de la liste distante avant et après arrêt. Le premier contact SSH utilise accept-new et une empreinte par session. Le réveil exige une autorisation et un budget. Vérification initiale des 21 tests Rust réussie.

### 02 · inspect GPU and GGUF tensors before sizing KV memory

Les métadonnées sont lues dans chaque partie avec contrôle des bornes. Le rapport sépare la mémoire estimée et les mesures avant/après lancement. Validation sur en-tête synthétique, saturation et GPU absent.

### 03 · gate Engram, thinking and experimental speculation on actual capabilities

Les indicateurs réels du serveur b13304 et les noms de tenseurs conditionnent les options. Les variantes T4 UD-Q3_K_XL 8192, L4 UD-IQ4_XS 16384, A100 UD-Q4_K_XL 32768 sont des hypothèses à mesurer avec un slot et sans voix. Test des options incompatibles et du retrait de la spéculation.

### 04 · resume and verify versioned multipart weights on VM storage

Le disque de la VM sert à l’exécution. Le cache Drive est facultatif. Les temps proviennent des transferts observés. Validation de la reprise HTTP 206 et de l’annulation par simulation.

### 05 · measure queue latency and first visible SSE output using native token counts

Décodage des trames chunked fragmentées et flux Unicode. Chaque appel garde ses mesures en mémoire sans stocker son texte. La connexion locale à SSH ne représente pas le temps réseau complet. Aucun rejeu après écriture.

### 06 · track cached context and add a reversible reference preview

Utilisation et taux de réemploi issus des compteurs natifs. L’aperçu facultatif ne modifie aucun historique et ne touche qu’aux références dupliquées explicitement signalées. Les requêtes Hermès ne sont pas recompressées.

### 07 · run bounded repeatable benchmarks and persist measurements locally

Le journal JSONL est append-only et lisible après interruption. Il ne contient pas les prompts. L’API limite les essais aux slots et contextes du modèle déjà chargé et exige une confirmation et un plafond pour Colab. Le nombre cible et le nombre de tokens effectivement mesurés sont distincts.

### 08 · isolate concurrent requests and age priority tickets

Les limites par client et le vieillissement des priorités s’appliquent aux requêtes en attente. Le serveur fixe un contexte par slot et un total multiplié par le nombre de slots. Aucune conversation n’est fusionnée. Concurrence et ordre validés hors ligne.

### 09 · persist account deltas and enforce explicit GPU limits

Le suivi s’appuie sur les variations du solde communiqué par Colab. Une attribution par modèle n’est proposée que pour une seule session. Le débit sert aux durées estimées. Les seuils de 50, 75, 90 et 100 % sont persistés. Validation du changement de jour et de mois en simulation.

### 10 · declare inference capabilities and probe local OpenAI adapters

llama.cpp et Ollama restent pilotés. Les sondes MLX et vLLM interrogent uniquement les ports locaux 8080 et 8000, sans installation ni lancement de ces moteurs. Le test vérifie la séparation des modes gérés.

### 11 · route opted-in requests to eligible loaded models

Le routage nécessite une politique active et une demande explicite par requête. Le choix reste manuel par défaut. Les tests couvrent les restrictions de confidentialité et la disponibilité locale.

### 12 · add native performance charts, benchmark controls, storage and budgets

Le panneau Lab regroupe les mesures disponibles, le coût, les réglages et l’export JSON ou CSV. Les valeurs absentes restent vides. Les 8 tests Swift et les 26 tests Rust passent. Le démarrage transmet les marqueurs du sous-processus au notebook et vérifie le rapport matériel. Le tunnel utilise le dossier privé et conserve le processus enfant pour une fermeture ciblée.

### 13 · expose performance controls in CLI and MCP and ship the macOS 2.0 build

Onze commandes partagées entre la CLI et MCP. Les modifications de politique exigent une confirmation par ces deux voies. Les tests de bout en bout vérifient 23 outils et les refus des appels non autorisés. Compilation release et signature locale réussies sur Apple Silicon. Le test de voix sur T4 a motivé une vérification audio au démarrage.

### 14 · V2.1 advisor, model comparator, and multi-backend failover router

- Correctif `proxy.rs` sur l’admission `mac_local` quand `X-Koino-Route` est absent.
- Presets enrichis (`Qwen3.5-9B-Uncensored-Q8_0`, `Qwen4-35B-A3B` candidats MoE, `Qwen3-Coder-30B-A3B`, `Qwen2.5-VL-7B`).
- Conseiller (« Trouver ma meilleure configuration »), Comparateur de modèles et Smart Router de secours automatique exposés en HTTP, CLI, MCP (25 outils) et SwiftUI.
