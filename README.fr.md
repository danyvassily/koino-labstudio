<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Poste de travail macOS open-source (MIT) reliant Google Colab GPU, les modèles Hugging Face &amp; Ollama sans restriction et vos agents IA (Hermès, Claude Code, Codex, Cursor, ChatGPT) — sans code Python manuel, sans Terminal, et avec autorisations macOS uniques.</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-blue.svg" alt="Licence MIT" /></a>
  <img src="https://img.shields.io/badge/Version-1.5.0-8b7cff" alt="Version 1.5.0" />
  <img src="https://img.shields.io/badge/Plateforme-macOS%2014%2B%20(SwiftUI%20%2B%20Rust)-black" alt="macOS 14+" />
  <a href="README.md"><strong>🇬🇧 Read English documentation (README.md)</strong></a>
</p>

---

## Sommaire

1. [Comment fonctionne KOINO labstudio ?](#comment-fonctionne-koino-labstudio-)
2. [Installation & Autorisations macOS (une seule fois)](#installation--autorisations-macos-une-seule-fois)
3. [Comment paramétrer GPU, mémoire, modèles et cache](#comment-paramétrer-gpu-mémoire-modèles-et-cache)
4. [Demander à une IA de connecter l’application automatiquement](#demander-à-une-ia-de-connecter-lapplication-automatiquement)
5. [Référence des connecteurs manuels](#référence-des-connecteurs-manuels)
6. [Tests, sécurité & pistes d’amélioration](#tests-sécurité--pistes-damélioration)
7. [Conditions Google Colab & Licence MIT](#conditions-google-colab--licence-mit)

---

## Comment fonctionne KOINO labstudio ?

**KOINO labstudio** réunit une interface native **macOS 14+ SwiftUI** et un démon **Rust sans dépendance externe (`koino-labstudio-daemon`)**.

Dès que vous cliquez sur **Démarrer GPU** (ou lors d’une requête entrante), KOINO orchestre toute l’infrastructure pour vous :

```text
+-----------------------------------------------------------------------------+
| Vos agents IA sur Mac (API OpenAI locale + MCP)                             |
| Hermes Agent · Claude Code · Codex · Cursor · Open WebUI · Antigravity      |
+--------------------------------------+--------------------------------------+
                                       | http://127.0.0.1:18080/v1 (+18081 TTS)
                                       v
+-----------------------------------------------------------------------------+
| KOINO labstudio (Application SwiftUI + Démon Rust)                          |
| • Assistant guidé en 5 étapes (Google Auth, GPU, RAM, Modèle, Connecteurs)  |
| • Coffre privé 0600 + clé SSH Ed25519 dédiée (fini les popups Trousseau)    |
| • Catalogue paginé Hugging Face & Ollama + badges compatibilité & GGUF multi-parts|
| • Compteur de tokens SSE/JSON en direct & veille automatique à 0,00 u/h     |
+--------------------------------------+--------------------------------------+
                                       | google-colab-cli + Tunnel SSH sécurisé
                                       v
+-----------------------------------------------------------------------------+
| Votre VM Google Colab (/content/koino-labstudio ou cache Google Drive)      |
| • Serveur llama-server CUDA + service vocal Python Qwen3-TTS optionnel      |
+-----------------------------------------------------------------------------+
```

- **Aucun notebook à ouvrir ni code Python à copier** : KOINO transfère [`koino_colab_server.py`](daemon/src/bootstrap/koino_colab_server.py) et [`koino_tts_server.py`](daemon/src/bootstrap/koino_tts_server.py), vérifie le GPU CUDA, télécharge `llama-server` et le modèle `.gguf` choisi, puis ouvre un tunnel SSH chiffré vers `127.0.0.1`.
- **Aucune mauvaise surprise de facturation** : le délai d’inactivité (`10–60 min`, `20 min` par défaut) exécute `colab stop` automatiquement pour ramener votre consommation à **`0,00 u/h`**. Avec **Réveil automatique**, la requête suivante de Hermès ou Cursor relance le GPU sans intervention.

---

## Installation & Autorisations macOS (une seule fois)

### Option A : Compiler depuis les sources
```bash
git clone https://github.com/danyvassily/koino-labstudio.git
cd koino-labstudio
./scripts/build.sh
open "dist/staging/KOINO labstudio.app"
```

### Option B : Depuis le `.dmg` téléchargé
KOINO labstudio est gratuit et open-source (sans certificat Apple payant à 99 $/an). Après avoir glissé `KOINO labstudio.app` dans `/Applications`, exécutez **une seule fois** :
```bash
xattr -cr "/Applications/KOINO labstudio.app"
open "/Applications/KOINO labstudio.app"
```

### Fini les demandes répétées de mot de passe macOS
Depuis la **`v1.5.0`**, KOINO n’utilise plus jamais le Trousseau macOS pour Google Colab :
1. **Connexion Google Colab (`google-colab-cli`) — zéro Trousseau** : KOINO lance chaque commande `colab` avec son propre backend de trousseau Python (`koino_keyring.PrivateFileKeyring`) ; le jeton OAuth est stocké dans `secrets/colab_oauth.json` (`0600`) au lieu du Trousseau. La fenêtre « python3.13 veut utiliser google-colab-cli » ne s’affiche plus. Après la mise à jour, cliquez une fois sur **Se connecter avec Google Auth** pour écrire le jeton dans le coffre privé.
3. **Réutilisation des notebooks Colab existants** : à la connexion Google et avant chaque démarrage GPU, KOINO liste les sessions déjà actives sur votre compte (`colab sessions`, y compris les notebooks ouverts dans le navigateur). Il réutilise automatiquement celle qui correspond — ou vous laisse **Utiliser ce notebook** / **Libérer** en 1 clic — donc plus d’erreur `Allocation refused` après une réinstallation. KOINO n’arrête jamais un notebook qu’il n’a pas créé en cas d’échec.
2. **Coffre privé local `0600`** : le jeton optionnel Hugging Face (`hf_...`) et la clé locale passerelle (`gateway.key`) sont stockés dans `~/Library/Application Support/KOINO labstudio/secrets/` (permissions `0700`/`0600` strictes). Aucune popup Trousseau répétitive après une mise à jour.
3. **Clé SSH dédiée (`koino_ed25519`)** : créée automatiquement sans mot de passe dans les données de l’app (`IdentitiesOnly=yes`).
4. **Certificat local persistant pour développeurs (facultatif)** : si vous recompilez souvent depuis les sources, exécutez une seule fois :
   ```bash
   ./scripts/setup_local_cert.sh
   ./scripts/build.sh
   ```
   `build.sh` utilisera automatiquement l’identité `"KOINO Labstudio Local"` afin que macOS conserve vos autorisations entre deux compilations.

---

## Comment paramétrer GPU, mémoire, modèles et cache

Tout se règle dans l’**Assistant guidé** au démarrage ou à tout moment dans **GPU & Modèles** et **Système** :

### 1. Choix du GPU & de la mémoire
| Carte | VRAM | High-RAM | Modèles conseillés | Usage idéal |
| :--- | :--- | :--- | :--- | :--- |
| **CPU** | RAM VM | Optionnel | `1B–4B` Q4 | Tests gratuits / scripts légers |
| **T4** | 16 Go | Oui | `7B–14B` (`IQ4_XS` / `Q4_K_M`) | Meilleur rapport unités (~1,3 u/h) |
| **L4 / G4** | 24 Go | Fixe | `14B Q6_K`, `24B–32B Q4` | Code rapide & contextes 64K |
| **A100** | 40 Go | Oui | `32B Q6/Q8`, `70B Q3/IQ4` | Gros modèles & contexte 128K |
| **H100** | 80 Go | Oui | `70B+ Q6/Q8` + Voix TTS | Précision et vitesse maximales |

KOINO calcule en temps réel **Poids + Cache KV (`8K–128K`) + Voix TTS** pour prévenir tout plantage mémoire (*OOM*), et active automatiquement la quantification KV Q4/Q8 ainsi que YaRN au-delà de `40K`.

### 2. Tous les modèles Hugging Face & Ollama (paginé + badges fiables)
- **Recherche libre paginée & tri en direct** : parcourez **tout** Hugging Face (**Tendances / Téléchargements / Likes / Récents** + bouton **Charger plus de modèles**, sans limite arbitraire) et `ollama.com` (bibliothèque officielle + dépôts communautaires comme `huihui_ai/...`), y compris les variantes **`abliterated`**, **non censurées**, spécialisées code ou raisonnement.
- **Badges de compatibilité honnêtes** : chaque carte indique clairement si le modèle tourne directement sur Colab (`Prêt GGUF · Colab`), s’il nécessite une version quantifiée (**bouton 1 clic `Chercher version GGUF`** pour les dépôts Safetensors), s’il est prêt pour Mac (`Prêt Ollama · Mac`), ou s’il s’agit d’un modèle non chat (`Non-LLM · Image/Audio` / `MLX uniquement`).
- **Import direct + GGUF multi-fichiers** : collez n’importe quel lien Hugging Face, inspectez **toutes** les quantifications y compris les modèles découpés en plusieurs morceaux (`-00001-of-00003.gguf`, assemblés et téléchargés automatiquement ensemble), et cliquez sur **Utiliser sur Colab** (ou **Télécharger Mac**).
- **Modèles privés / *gated* & Cache Google Drive** : ajoutez votre jeton `hf_...` dans **Système → Jeton Hugging Face** (coffre `0600`) et activez **Mettre en cache les modèles sur mon Google Drive** dans **GPU & Modèles** (`/content/drive/MyDrive/KOINO-labstudio`).

### 3. Bouton de secours Notebook, aide débutants & réveil automatique
- **Ouvrir mon notebook Colab (secours)** : accessible depuis l’en-tête de la **Passerelle**, dans les bannières d’erreur, dans l’étape **Google Auth** et dans la carte **Besoin d’aide pour paramétrer ?** — ouvre directement votre notebook Colab dans le navigateur (`colab url --session ...`) si besoin de dépannage.
- **Besoin d’aide pour paramétrer ?** : message d’accompagnement clair sur la **Passerelle** renvoyant soit vers votre notebook Colab, soit vers **Connecteurs** pour demander à une IA (Hermès, Claude Code, Codex, Antigravity) de configurer KOINO automatiquement.
- **Veille `0,00 u/h` & bascule Mac** : arrêt automatique configurable (**10 / 20 / 30 / 60 min**) dans **Système**, **Réveil automatique sur requête API**, et bascule complète sur **Mon Mac uniquement (Ollama local)** hors ligne.

---

## Demander à une IA de connecter l’application automatiquement

Vous pouvez demander directement à votre IA (**Hermes Agent**, **Claude Code**, **Codex**, **Cursor** ou **Antigravity**) de connecter et vérifier KOINO à votre place ! Dans l’onglet **Connecteurs** de l’app, 3 boutons copient ces prompts en 1 clic :

### Serveur MCP intégré (`koino --mcp`) & CLI (`koino`)
En complément de `colab-mcp`, le binaire `koino-labstudio-daemon` intègre un **serveur MCP JSON-RPC 2.0 (stdio)** et une **CLI `koino`** sans aucune dépendance externe pour permettre aux IA (**Claude Code, Antigravity, Codex, Cursor, Hermès**) de paramétrer KOINO pour l’utilisateur :
- **Installation en 1 clic** : onglet **Connecteurs → KOINO Control MCP & CLI → Configurer en 1 clic** (ou `koino-labstudio-daemon install-cli`) pour installer `~/.local/bin/koino` et enregistrer `koino-labstudio` dans Claude Code.
- **12 outils MCP (`koino --mcp`)** : `koino_status`, `koino_search_models`, `koino_inspect_repo`, `koino_check_vram`, `koino_configure`, `koino_apply_connector`, `koino_start_runtime` *(exige explicitement `confirmed: true` pour tout GPU Colab facturable)*, `koino_stop_runtime`, `koino_test_inference`, `koino_open_notebook`, `koino_attach_session`, `koino_release_session`. CLI : `koino sessions`, `koino attach [session]`, `koino release <session|all>`.
- **Commandes CLI** : `koino status [--json]`, `koino search <requête>`, `koino inspect <owner/repo>`, `koino vram [--gpu T4]`, `koino configure --gpu T4 --ctx 32768`, `koino connect <hermes|claude_code|koino_mcp>`, `koino start --confirm`, `koino stop`, `koino test`, `koino notebook`.
- **Sécurité garantie** : aucun jeton (`hf_token`) ni clé brute (`gateway.key`) n’est jamais exposé par le MCP ou la CLI.

### Pour connecter **Hermes Agent** *(à coller dans votre IA / terminal agent)*
> *« Connecte mon Hermes Agent à mon instance locale KOINO labstudio : ajoute ou configure le provider `koino-colab` dans `~/.hermes/config.yaml` avec `base_url=http://127.0.0.1:18080/v1`, `tts_url=http://127.0.0.1:18081/v1` et `model=koino-llm` (lis la clé locale dans `~/Library/Application Support/KOINO labstudio/gateway.key` si nécessaire), puis vérifie avec un message test que Hermès répond bien via KOINO. »*

### Pour connecter **Claude Code** / **Antigravity** / **Windsurf**
> *« Connecte mon agent (Claude Code / Antigravity) à Google Colab via KOINO labstudio : exécute `claude mcp add --scope user colab-mcp -- uvx git+https://github.com/googlecolab/colab-mcp` (ou ajoute `colab-mcp` dans `mcpServers` JSON), vérifie `colab usage` et teste l’API OpenAI locale `http://127.0.0.1:18080/v1`. »*

### Pour connecter **Codex** / **Cursor** / **Open WebUI** / **Continue** / **SDK**
> *« Configure mon outil IA (Codex, Cursor, Continue ou Open WebUI) sur ma passerelle OpenAI locale KOINO labstudio : `base_url=http://127.0.0.1:18080/v1` avec le modèle actif dans `~/Library/Application Support/KOINO labstudio/config.json` et la clé API locale dans `~/Library/Application Support/KOINO labstudio/gateway.key`. »*

---

## Référence des connecteurs manuels

| Outil IA | Protocole | Configuration rapide |
| :--- | :--- | :--- |
| **Hermes Agent** | OpenAI local + Voix TTS | Bouton **Configurer en 1 clic** dans **Connecteurs** (`~/.hermes/config.yaml` sauvegardé en `.koino.bak`) |
| **Claude Code** | MCP (`koino-labstudio` + `colab-mcp`) | Bouton **Configurer en 1 clic** sur **KOINO Control MCP & CLI** et **Claude Code** |
| **Antigravity / Gemini CLI / Windsurf** | MCP (`mcpServers`) | Bouton **Copier config** sur la carte MCP dans **Connecteurs** |
| **Codex / Cursor / Open WebUI / SDK** | API REST OpenAI | URL : `http://127.0.0.1:18080/v1` + bouton **Copier la clé API locale** |
| **ChatGPT (Web/Cloud)** | MCP HTTPS distant | Exige une URL publique `https://` (ex. Cloudflare Tunnel) — jamais `127.0.0.1` en direct |

---

## Tests, sécurité & pistes d’amélioration

```bash
./scripts/run_tests.sh     # Tests Rust + Python + Swift 6 + Smoke MCP/CLI + Audit zéro-secret
./scripts/package_dmg.sh   # Génère dist/KOINO-labstudio-v1.5.0-arm64.dmg
```

### Prochaines pistes d’amélioration (`v1.4+`)
- Option moteur `vLLM` / `Ollama` sur Colab pour exécuter directement les modèles `.safetensors` sans GGUF sur L4/A100/H100.
- Bouton tunnel HTTPS `cloudflared` intégré directement dans la carte ChatGPT.
- Profils rapides dans la barre des menus (*« T4 rapide »*, *« L4 code 32B »*, *« Mac hors ligne »*).
- Journal en direct des téléchargements multi-Go directement dans l’écran d’attente.

---

## Conditions Google Colab & Licence MIT

- Chaque utilisateur se connecte avec **son propre** compte Google via OAuth officiel (`google-colab-cli`) et gère ses propres unités Colab.
- **KOINO labstudio** est un projet open-source indépendant basé sur [`googlecolab/google-colab-cli`](https://github.com/googlecolab/google-colab-cli) et [`googlecolab/colab-mcp`](https://github.com/googlecolab/colab-mcp), sans affiliation avec Google LLC.
- Distribué sous licence [MIT](LICENSE).
