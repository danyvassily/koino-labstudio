# Benchmark Lab

## Exécuter une campagne

1. Choisir et charger un modèle compatible. Pour un essai Colab, utiliser une affectation créée par cette installation. Définir un plafond de session avant le premier essai.
2. Ouvrir Lab puis Benchmark Lab. La cible courte exécute trois contrôles par répétition. Ils vérifient un texte attendu, un objet JSON et un appel de fonction portant une valeur unique.
3. Choisir le nombre de clients, le plafond de temps et l’allocation en unités. La durée est bornée par le dernier tarif connu. Confirmer pour commencer. Interrompre conserve les résultats entièrement écrits.
4. Comparer les mesures à moteur, révision, poids, contexte, profil et matériel constants. Comparer séparément les séries où une seule variable change. Exporter le journal en JSON ou CSV. La campagne se termine sans éteindre la machine. Vérifier sa libération après utilisation.

```sh
koino profiles
koino diagnostics
koino benchmark
koino benchmark --confirm --units 0.1 --seconds 120 --clients '[1]' --contexts '[0]' --repeats 3
koino benchmark --cancel
```

La commande de lancement consomme des unités si une machine payante est utilisée. Le programme ne crée aucune machine pour ce test. Les deux commandes de consultation et l’annulation ne lancent aucune campagne. Le coût affiché par tâche ou par million de tokens générés est une projection du temps des requêtes au tarif relevé, hors démarrage et inactivité. Les durées simultanées sont réparties entre les clients du groupe.

## Lire les résultats

| Champ | Sens |
| --- | --- |
| target, prompt | Longueur visée et nombre réellement compté par le serveur |
| ttft_ms, visible_ms | Premier fragment utile et première sortie texte visible |
| prompt_tps, tps | Débits natifs du préremplissage et de la génération |
| sample | Rang de la requête dans la campagne. La première peut arriver sur un modèle déjà chaud |
| cold_s, load_s | Durées du bootstrap distant et du chargement du modèle |
| ok, error | Critère de qualité et éventuelle erreur de transport ou de décodage |
| cached, reasoning, acceptance | Réutilisation, raisonnement et acceptation spéculative si disponibles |
| peak_used_mib | Maximum observé sur la VM durant la vie du serveur, à la précision de l’échantillonnage |

P50 et P95 sont calculés par rang supérieur sur les durées des réponses sans erreur technique de la dernière série. Un échec de qualité peut rester dans la distribution. Pour une petite série, P95 peut être le maximum. Les courtes réponses ne caractérisent pas le débit soutenu.

Les paliers de contexte ordinaires vont de 2 048 à 131 072 tokens selon la fenêtre chargée. La génération réserve une partie du contexte. Un test de limite exacte utilise séparément des identifiants de tokens précomptés et vérifie le nombre évalué, la sortie et le drapeau de troncature. Le moteur peut signaler une saturation à la limite exacte.

Les campagnes de concurrence sont limitées par les slots actifs et par le quota par client. Recharger avec 2, 4 ou 8 slots augmente la mémoire. L’application ne change pas de moteur ni de GPU au cours d’une série.

## Comparateur côte à côte (V2.1)

L’onglet `Comparateur` (`GET/POST /lab/compare`, `koino compare`) agrège `benchmarks.jsonl` et `comparisons.jsonl` par `(model, gpu, quant, engine)`, calcule le gagnant pondéré par cas d’usage et permet d’envoyer un même prompt aux cibles déjà joignables. Les métriques natives `timings.predicted_per_second` sont privilégiées ; à défaut, le débit calculé est marqué `tps_estimated: true` (`*`). Ni le prompt ni la réponse ne sont persistés dans `comparisons.jsonl`.
