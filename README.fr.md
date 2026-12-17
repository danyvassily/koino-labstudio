<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Poste de travail macOS open-source (MIT) reliant Google Colab GPU, Hugging Face et Ollama à vos agents IA (Hermès, Claude Code, ChatGPT, Cursor, Antigravity) — sans jamais copier de code Python dans un notebook.</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-blue.svg" alt="Licence MIT" /></a>
  <a href="README.md">English version (EN)</a>
</p>

---

## Parcours utilisateur (zéro Python manuel, zéro Terminal)

1. **Télécharger l’application** et suivre l’assistant de premier démarrage.
2. **Se connecter via Google Auth** : un clic ouvre l’authentification officielle Google ; KOINO installe [`googlecolab/google-colab-cli`](https://github.com/googlecolab/google-colab-cli) et [`googlecolab/colab-mcp`](https://github.com/googlecolab/colab-mcp) automatiquement.
3. **Choisir GPU, mémoire et modèle** :
   - Cartes : `CPU`, `T4 (16 Go)`, `L4 (24 Go)`, `G4`, `A100 (40 Go)`, `H100 (80 Go)` + option `High-RAM` + contexte `8K–128K` + vérification VRAM anti-crash.
   - Catalogue **100 % ouvert Hugging Face & Ollama** : recherche en direct sans restriction (y compris modèles `abliterated`, non censurés, code, ou privés avec jeton Trousseau), ou exécution locale sur Mac via Ollama.
4. **Déploiement Python automatique** : KOINO transfère le lanceur sur la VM Colab, télécharge `llama-server` CUDA et les poids GGUF, lance Python + voix TTS optionnelle, et ouvre `http://127.0.0.1:18080/v1`.
5. **Connecter vos agents IA** en 1 clic : **Hermes Agent**, **Claude Code (MCP)**, **Antigravity / Gemini CLI / Windsurf**, **Cursor / Open WebUI (OpenAI API)** et **ChatGPT (MCP HTTPS)**.

## Compilation & tests

```bash
chmod +x scripts/*.sh
./scripts/build.sh
./scripts/run_tests.sh
./scripts/package_dmg.sh
```

Si macOS Gatekeeper bloque un `.dmg` téléchargé sans notarisation Apple payante :
```bash
xattr -cr "/Applications/KOINO labstudio.app"
```
