# Optimisations et mesures

## Du GPU à la configuration

Le bootstrap interroge nvidia-smi, nvcc, la mémoire système et le stockage. La puissance, la bande passante et les températures indisponibles ne sont pas reconstruites à partir du nom commercial. Les relevés du GPU et le maximum observé sont échantillonnés. Un pic plus bref que l’intervalle peut leur échapper.

Les en-têtes GGUF indiquent la géométrie des couches, les dimensions K/V, les experts et le contexte d’entraînement. Les tailles des tenseurs proviennent des offsets. Pour les architectures hybrides le calcul KV exclut les blocs récurrents identifiés. La mémoire des buffers, les réserves CUDA et la voix sont des estimations. Les valeurs après chargement et le pic observé permettent de les confronter aux mesures.

| Profil | Décision initiale |
| --- | --- |
| AUTO | Choisir le cache KV le plus précis compatible avec la marge estimée |
| FAST | Favoriser Flash Attention lorsque disponible |
| QUALITY | Privilégier la précision F16 |
| ECO | Commencer par un KV quantifié |
| EXPERT | Permettre le choix explicite de la précision et des options avancées |

Ces profils restent heuristiques. Le modèle sélectionné et ses poids sont conservés. Quand une limite est dépassée, diminuer la fenêtre ou le nombre de clients avant de tester une quantification différente.

## Qwen et MoE

Le moteur vérifie l’existence de per_layer_token_embd dans chaque jeu de poids et les options du binaire. Les modes mmap, chargement différé et placement CPU de la table sont réservés aux modèles compatibles. Le SSD de la VM sert de support au fichier mappé. Les niveaux de raisonnement exigent un modèle et un moteur capables de les interpréter. Le test MTP ou n-gram reste facultatif. Une baisse de la médiane de plus de 5 % sur au moins trois générations de 16 tokens ou plus dans chaque groupe comparable empêche sa réactivation au chargement suivant du même fichier. Aucun modèle de brouillon externe n’est téléchargé automatiquement.

| Candidat Qwen4 à vérifier | Quantification | Fenêtre initiale |
| --- | --- | --- |
| T4 | UD-Q3_K_XL | 8 192 |
| L4 | UD-IQ4_XS | 16 384 |
| A100 | UD-Q4_K_XL | 32 768 |

Ces trois lignes sont des hypothèses à valider avec un seul slot et la voix désactivée. Le moteur vérifie le GPU réel même si la demande portait sur une G4. Les variantes communautaires d’un même modèle peuvent différer.

## Stockage et transport

Drive conserve les poids si le montage est disponible et autorisé. Le SSD contient les exécutables, les poids utilisés, les fichiers partiels et les logs. Les fichiers sont indexés par dépôt et révision. Les reprises HTTP vérifient le Content-Range et le SHA-256 disponible avant renommage. Deux transferts simultanés au maximum sont autorisés pour les poids. Le choix de la copie Drive ou du téléchargement utilise l’historique disponible.

Le tunnel SSH reste ouvert entre les requêtes. Le proxy HTTP ferme chaque échange après la réponse pour isoler l’authentification, les mesures et la gestion du budget. Le streaming est transféré au fil de l’eau. La mesure de connexion TCP locale ne permet pas de déduire à elle seule la latence aller-retour du tunnel. Les statistiques natives fournissent les débits de décodage. La première sortie visible exclut la réflexion et les appels d’outil.

## Contexte et routage

Conserver le préfixe système stable facilite la réutilisation du cache. Le ratio affiché exige un décompte natif. L’aperçu de compression n’affecte que les références de texte explicitement désignées par reference_only. Il refuse un historique signalé comme déjà géré par Hermès. Le client conserve la version originale.

La sélection reste manuelle. Activer router puis ajouter `X-Koino-Route: auto` à une requête de chat pour demander un routage. Par défaut, la recherche privilégie les modèles Ollama déjà chargés sur le Mac. La destination Colab nécessite aussi `X-Koino-Privacy: colab`. Les en-têtes facultatifs X-Koino-Task et X-Koino-Context permettent de préciser la tâche et le nombre de tokens. Une tâche nécessitant des outils exige un résultat d’outil réussi. Aucune allocation supplémentaire ne découle d’une recommandation.

## Pipeline bas-niveau et débit Hermes ↔ Colab

- **Pool HTTP/1.1 Keep-Alive** (`daemon/src/proxy.rs`) : réutilise jusqu’à 4 sockets chauds par port (TTL 45 s) dans le tunnel SSH afin d’éviter une reconnexion TCP/SSH à chaque appel d’outil Hermès. Vidé lors de `stop_runtime` et `reconnect`. Rejeu unique sur socket neuf uniquement si le socket en pool retourne EOF avant le premier octet.
- **Livraison SSE prioritaire** : `client.set_nodelay(true)` + écriture/flush immédiat vers Hermès avant le parsing JSON de télémétrie.
- **Réveil `Condvar`** (`daemon/src/lab.rs`) : remplace le `sleep(40 ms)` passif par un réveil instantané dès qu’un slot se libère ou que l’état passe à `Running`.
- **Tunnel SSH optimisé** (`daemon/src/colab_runtime.rs`) : chiffrement accéléré `aes128-gcm@openssh.com,chacha20-poly1305@openssh.com`, keepalive `ServerAliveInterval=15` / `TCPKeepAlive=yes`, et compression SSH activable (`ssh_compression`, `true` par défaut dans **Lab → Avancé**).
- **Réglages `llama-server`** (`autotune.py`, `koino_colab_server.py`) :
  - KV cache `q8_0` + FlashAttention (`-fa on`) privilégié en `FAST` et en `AUTO` dès `ctx >= 8192`.
  - Préremplissage par lots `-b 2048 -ub 1024` (ou `-ub 2048` à `free >= 22000 MiB`).
  - Déport GPU complet `-ngl 999` (avec `--fit off` en `FAST` si `full_gpu` est vrai pour éviter un déport CPU silencieux).
  - Réutilisation de préfixe `--cache-reuse 256` étendue aux modèles `MoE` non hybrides, `--slot-prompt-similarity 0.5` et `--cache-ram 1024`.
