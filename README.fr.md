<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Application macOS pour agents locaux et inférence privée sur Colab</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-blue.svg" alt="Licence MIT" /></a>
  <img src="https://img.shields.io/badge/Version-2.2.0-8b7cff" alt="Version 2.2.0" />
  <img src="https://img.shields.io/badge/Plateforme-macOS%2014%2B%20(SwiftUI%20%2B%20Rust)-black" alt="macOS 14+" />
  <a href="README.md"><strong>🇬🇧 Read English documentation (README.md)</strong></a>
</p>

## Utiliser un modèle depuis son Mac

L’application SwiftUI communique avec un service Rust sur le Mac. Pour exécuter des poids GGUF, KOINO utilise llama.cpp sur un GPU Colab et un tunnel SSH. Ollama permet l’exécution locale. Hermès Agent, Claude Code, Cursor, Codex et les clients compatibles OpenAI peuvent accéder à la passerelle. [Consulter l’architecture](docs/ARCHITECTURE.md).

### Compiler ou mettre à jour

La compilation cible Apple Silicon et macOS 14 ou supérieur. Prévoir Swift 6, Rust avec prise en charge de l’édition 2024, Python 3 et les outils de ligne de commande Xcode. Le service Rust utilise serde et serde_json. La voix facultative est installée dans Colab.

```sh
git clone --branch feature/koino-performance-engine https://github.com/danyvassily/koino-labstudio.git
cd koino-labstudio
./scripts/build.sh
./scripts/run_tests.sh
./scripts/package_dmg.sh
```

L’application compilée se trouve dans `dist/staging/KOINO labstudio.app`. L’image disque porte le nom `dist/KOINO-labstudio-v2.2.0-arm64.dmg`. Le script utilise la signature locale configurée ou une signature ad hoc. Il ne soumet pas l’application à la notarisation Apple.

Pour une mise à jour, terminer les requêtes en cours et vérifier les sessions Colab avant d’arrêter le service précédent. Deux versions ne peuvent pas écouter les mêmes ports. Conserver le répertoire Application Support. Pour un essai indépendant, choisir un autre KOINO_DATA_DIR et des ports de contrôle, de passerelle et de redirection distincts.

### Première connexion

1. Ouvrir Passerelle et terminer la connexion Google en local. Vérifier les sessions existantes. Une passerelle en veille peut coexister avec une machine Colab active.
2. Dans GPU & Modèles, rechercher un dépôt Hugging Face, inspecter ses fichiers et choisir la quantification GGUF exacte. Système permet d’ajouter une clé pour un modèle à accès restreint. Le catalogue Ollama concerne les modèles locaux.
3. Dans Lab, fixer un plafond de session. Le démarrage d’un GPU requiert une confirmation. Rattacher uniquement un notebook sur lequel on souhaite déployer le modèle. KOINO ne libère automatiquement que ses propres machines vérifiées.
4. Ouvrir Connecteurs. L’adresse du texte est `http://127.0.0.1:18080/v1`. La voix facultative utilise `http://127.0.0.1:18081/v1/audio/speech`. Garder la clé de la passerelle privée. Le service de contrôle dispose d’une clé différente.
5. Dans Lab, vérifier le GPU obtenu, le contexte et les mesures. Après usage, libérer la machine et vérifier les affectations et la consommation Colab. L’inactivité est réglée par défaut à 20 minutes. Le réveil automatique nécessite une autorisation explicite dans Lab et un budget de session positif.

### Mesures et agents

Lab regroupe le suivi des performances, Benchmark Lab, l’inventaire du cache, le budget et les paramètres avancés. Les mesures du matériel, les métadonnées et les estimations de mémoire sont distinctes. Consulter le [rapport de tests](docs/TEST_REPORT.md) et les [limites](docs/LIMITATIONS.md) pour connaître les configurations réellement essayées.

Connecteurs propose l’installation de la commande `koino`. Le même service fournit 26 outils MCP sur les flux standard avec `koino --mcp`. Nouveautés **`v2.2.0`** : **Gemma 4 Vision (`--mmproj` automatique)** et **Gestionnaire de clés API par logiciel** (`GET/POST /keys`, `koino keys`, `koino_keys`, stockage SHA-256 `0600`, `X-API-Key` + `Authorization: Bearer`, droits & limites RPM par clé). Nouveautés **`v2.1.0`** : **Trouver ma meilleure configuration** (`koino advisor` / `koino_advisor`), **Comparateur de modèles** (`koino compare` / `koino_compare`, sans stockage des prompts) et **Système de secours automatique / Smart Router** (Colab → Mac local → Serveur GPU personnel → API externe HTTPS autorisée). Pour examiner la configuration, utiliser `koino diagnostics`, `koino profiles`, `koino engines`, `koino latency` ou `koino budget`. La commande `koino help` liste les autres possibilités. Réserver ces outils aux agents autorisés.

### Guides

[Google Colab](docs/GOOGLE_COLAB.md) · [Hermès](docs/HERMES.md) · [Benchmarks](docs/BENCHMARKS.md) · [Optimisations](docs/OPTIMIZATIONS.md) · [Changements](CHANGELOG.md)

Les captures ci-dessous présentent l’interface antérieure. KOINO est un projet indépendant sous [licence MIT](LICENSE). Consulter la [FAQ Colab](https://research.google.com/colaboratory/faq.html) avant utilisation.

## Captures

| Guided Setup · Google Auth | GPU, Memory & Automated Python | Open HF & Ollama Model Hub |
| :---: | :---: | :---: |
| ![Google Auth](dist/screenshots/01-onboarding-google-auth.png) | ![GPU & Memory](dist/screenshots/02-onboarding-gpu-memory.png) | ![Models Hub](dist/screenshots/03-onboarding-models-hub.png) |

| AI Gateway & Live Telemetry | AI Agent Connectors |
| :---: | :---: |
| ![Gateway](dist/screenshots/04-gateway-dark-en.png) | ![Connectors](dist/screenshots/05-connectors-fr.png) |
