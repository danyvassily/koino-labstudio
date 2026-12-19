# Audit technique de KOINO 1.5

Le dépôt distant pointe sur 2c2105f (1.4.2). Le point de départ local 1.5.0 ajoute 16 fichiers modifiés et deux nouveaux, dont le coffre et la carte des sessions. L'inspection de l'arbre a couvert 56 fichiers (sources et ressources comprises). Aucune instruction AGENTS.md dans cet arbre. L'original de développement reste séparé.

## Chemin des requêtes

SwiftUI (Controller et vues Gateway, ModelsAndHardware, ModelHubBrowser, onboarding et barre de menus) interroge le contrôle Rust sur 18089. Les mêmes routes pilotent la CLI et le serveur MCP. La passerelle reçoit texte et voix sur 18080/18081, réécrit la clé de la session sur une connexion vers 18180/18181, puis SSH transporte la requête vers la boucle locale de la VM. Python prépare les poids, CUDA et les deux processus. Les clés locales, le coffre et les préférences résident dans Application Support, distincts des sources.

## Points vérifiés avant changement

| Priorité | Composant | Constat et conséquence |
| --- | --- | --- |
| 0 | colab_runtime.rs | stop sans nom, arrêt global et codes ignorés peuvent libérer une autre machine ou afficher un faux zéro. La liste CLI peut être périmée. L'attache se fie au type de GPU et au préfixe du nom. Aucun justificatif durable de propriété. |
| 0 | proxy.rs, control.rs | les clés entrantes ne sont pas vérifiées avant réécriture, les routes locales de contrôle et de révélation sont ouvertes. Le tunnel désactive la vérification d'hôte et force la déconnexion SSH. |
| 0 | connecteurs | sur un fichier Hermès existant, la fusion ajoute une clé en commentaire et peut tronquer la fin après son marqueur. |
| 1 | Python et CLI | le CLI limite par défaut à 30 s le silence de exec. Le bootstrap bloque pendant les téléchargements et le chargement. Un processus mort peut sortir de la boucle comme si le chargement avait réussi. |
| 1 | cache | Drive peut devenir le répertoire d'exécution. Fichiers partiels sans reprise, téléchargements séquentiels, absence de choix selon mesures. |
| 1 | performances | estimations de presets sans métadonnées GGUF, YaRN générique au-dessus de 40960, un slot fixe. Le comptage des fragments SSE surestime ou sous-estime le débit. Réponse 503 au réveil. |
| 2 | interface | lecture périodique du statut complet toutes les 450 à 2000 ms. Le schéma Swift Codable requiert les champs historiques. |
| 2 | tests | CI macOS 15, Rust std, Swift 6, Python, test isolé et DMG. Les tests de la version initiale ne couvrent pas la perte de session ni le budget. |

## Sources vérifiées

- [Colab CLI](https://github.com/googlecolab/google-colab-cli) et [conditions des environnements hébergés](https://research.google.com/colaboratory/faq.html). L'affectation est éphémère. Le débit est celui du compte.
- [llama.cpp b13304](https://github.com/ggml-org/llama.cpp/blob/b13304/tools/server/README.md), version CUDA 12.8 épinglée. Les options doivent aussi être détectées dans le binaire exécuté.
- [Qwen4](https://huggingface.co/Qwen/Qwen4-35B-A3B), [guide Unsloth](https://unsloth.ai/docs/models/qwen4), [GGUF Unsloth](https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF), [AtomicChat](https://huggingface.co/AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF). Les variantes UD et AD observées ont deux parties. Qwen3.8-Flash-Next UD-Q3_K_XL en a quatre. La table et la quantification doivent être vérifiées sur les fichiers obtenus.
- [MLX LM](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/SERVER.md), [vLLM](https://docs.vllm.ai/en/latest/serving/openai_compatible_server/), [Ollama](https://docs.ollama.com/openai), [Swift Charts](https://developer.apple.com/documentation/charts).
