import Foundation

enum L10n {
    static func t(_ key: String, _ lang: String) -> String {
        let isFr = lang == "fr"
        switch key {
        case "tab.gateway": return isFr ? "Passerelle" : "Gateway"
        case "tab.hardware": return isFr ? "GPU & Modèles" : "GPU & Models"
        case "tab.connectors": return isFr ? "Connecteurs" : "Connectors"
        case "tab.system": return isFr ? "Système" : "System"

        case "gateway.title": return isFr ? "Passerelle IA" : "AI Gateway"
        case "gateway.start": return isFr ? "Démarrer GPU" : "Start GPU"
        case "gateway.stop": return isFr ? "Libérer GPU" : "Stop GPU"
        case "gateway.wizard": return isFr ? "Assistant" : "Setup Wizard"
        case "gateway.status.running": return isFr ? "En ligne" : "Online"
        case "gateway.status.working": return isFr ? "Requête en cours · GPU actif" : "Generating · GPU active"
        case "gateway.status.starting": return isFr ? "Démarrage Colab…" : "Booting Colab…"
        case "gateway.status.stopped": return isFr ? "Passerelle en veille" : "Gateway idle"
        case "gateway.status.error": return isFr ? "Attention" : "Needs attention"

        case "metric.balance": return isFr ? "Solde Colab" : "Colab Balance"
        case "metric.rate": return isFr ? "Consommation" : "Usage Rate"
        case "metric.uptime": return isFr ? "Durée de session" : "Session Time"
        case "metric.tokens": return isFr ? "Tokens produits" : "Tokens Produced"
        case "metric.units": return isFr ? "unités" : "units"
        case "metric.live": return isFr ? "en direct" : "live"

        case "loc.title": return isFr ? "Emplacement du modèle IA" : "AI Model Location"
        case "loc.model": return isFr ? "Modèle actif" : "Active Model"
        case "loc.runtime": return isFr ? "Exécution" : "Execution"
        case "loc.path": return isFr ? "Chemin fichier" : "File Path"
        case "loc.voice": return isFr ? "Voix (TTS)" : "Voice (TTS)"
        case "loc.ctx": return isFr ? "Contexte" : "Context"
        case "loc.change": return isFr ? "Configurer GPU / Modèle" : "Configure GPU / Model"

        case "tel.title": return isFr ? "Requêtes & tokens produits" : "Requests & Token Telemetry"
        case "tel.idle": return isFr ? "Prêt" : "Ready"
        case "tel.busy": return isFr ? "GPU au travail" : "GPU Working"
        case "tel.out": return isFr ? "Session (sortie)" : "Session Output"
        case "tel.in": return isFr ? "Session (entrée)" : "Session Input"
        case "tel.total": return isFr ? "Cumul total" : "All-Time Output"
        case "tel.speed": return isFr ? "Vitesse" : "Speed"
        case "tel.empty": return isFr
            ? "Aucune requête enregistrée. Connecte Hermès, Cursor ou curl vers http://127.0.0.1:18080/v1."
            : "No requests yet. Point Hermes, Cursor, Open WebUI, or curl to http://127.0.0.1:18080/v1."

        case "onb.title": return isFr ? "Configuration guidée KOINO labstudio" : "KOINO labstudio Guided Setup"
        case "onb.step1": return isFr ? "1. Bienvenue" : "1. Welcome"
        case "onb.step2": return isFr ? "2. Google Auth" : "2. Google Auth"
        case "onb.step3": return isFr ? "3. GPU & Python" : "3. GPU & Python"
        case "onb.step4": return isFr ? "4. Tous les modèles" : "4. All Models"
        case "onb.step5": return isFr ? "5. Connecteurs" : "5. Connectors"
        case "onb.next": return isFr ? "Continuer" : "Continue"
        case "onb.back": return isFr ? "Retour" : "Back"
        case "onb.finish": return isFr ? "Terminer et ouvrir le tableau de bord" : "Finish & Open Dashboard"
        case "onb.skip": return isFr ? "Passer pour l’instant" : "Skip for now"

        case "onb.welcome.sub": return isFr
            ? "Utilise n'importe quel modèle Hugging Face ou Ollama sur GPU Google Colab sans jamais copier de code Python dans un notebook."
            : "Run any Hugging Face or Ollama model on your Google Colab GPU — zero manual Python or terminal setup."
        case "onb.how.title": return isFr ? "Ce que KOINO fait automatiquement pour toi :" : "What KOINO automates for you:"
        case "onb.how.body": return isFr
            ? "1) Tu connectes ton compte Google via OAuth officiel.\n2) KOINO installe google-colab-cli & colab-mcp et alloue ton GPU choisi.\n3) KOINO déploie llama-server CUDA + Python automatiquement sur la VM Colab.\n4) Tous tes agents (Hermès, Claude Code, ChatGPT, Cursor) parlent à localhost avec arrêt automatique après inactivité."
            : "1) Sign in once with official Google OAuth.\n2) KOINO installs google-colab-cli & colab-mcp and allocates your chosen GPU.\n3) KOINO configures CUDA llama-server & Python automatically inside Colab.\n4) Your agents (Hermes, Claude Code, ChatGPT, Cursor) connect to localhost with an idle timeout."

        case "auth.install": return isFr ? "Installer Colab CLI & MCP" : "Install Colab CLI & MCP"
        case "auth.signin": return isFr ? "Se connecter avec Google Auth" : "Sign in with Google Auth"
        case "auth.signout": return isFr ? "Déconnecter" : "Sign out"
        case "auth.billing": return isFr ? "Créer / recharger un compte Colab" : "Create / Top up Colab Account"
        case "auth.refresh": return isFr ? "Actualiser l’état" : "Refresh Status"
        case "auth.explain": return isFr
            ? "Google impose que chaque utilisateur crée et autorise son propre compte Google. Clique sur « Se connecter avec Google Auth » : KOINO ouvre l’authentification officielle Google et détecte ton solde d’unités automatiquement."
            : "Google requires each user to sign in with their own Google account. Click 'Sign in with Google Auth' to complete official browser OAuth — KOINO detects your compute balance automatically."

        case "hw.explain": return isFr
            ? "Aucun code Python requis : choisis ta carte GPU, la mémoire (High-RAM) et la fenêtre de contexte. KOINO génère la configuration llama.cpp et Python optimale avant de démarrer."
            : "No Python code needed: pick your GPU, system memory (High-RAM), and context window. KOINO builds and uploads the optimal llama.cpp + Python runtime automatically."
        case "hw.highram": return isFr ? "Mémoire étendue VM (High-RAM Colab Pro)" : "High-RAM VM Shape (Colab Pro)"
        case "hw.tts": return isFr ? "Activer la voix IA (Qwen3-TTS) dans Python Colab" : "Enable AI Voice Server (Qwen3-TTS) in Colab Python"
        case "hw.mode.colab": return isFr ? "GPU Google Colab (Cloud)" : "Google Colab GPU (Cloud)"
        case "hw.mode.mac": return isFr ? "Mon Mac uniquement (Ollama local)" : "This Mac Only (Local Ollama)"

        case "models.search.ph": return isFr
            ? "Rechercher sur Hugging Face & Ollama ou coller une URL (ex: abliterated, uncensored, qwen3, llama)..."
            : "Search ALL Hugging Face & Ollama models or paste any URL (e.g. abliterated, uncensored, qwen3)..."
        case "models.search.btn": return isFr ? "Rechercher" : "Search"
        case "models.gguf.only": return isFr ? "GGUF uniquement" : "GGUF only"
        case "models.inspect": return isFr ? "Voir fichiers / quantifications" : "Inspect Files & Quantizations"
        case "models.use.colab": return isFr ? "Utiliser sur Colab" : "Use on Colab"
        case "models.pull.ollama": return isFr ? "Télécharger Ollama" : "Pull to Ollama"
        case "models.dl.mac": return isFr ? "Télécharger Mac" : "Download to Mac"
        case "models.unrestricted": return isFr
            ? "Accès 100 % ouvert : tous les dépôts publics ou privés (avec jeton HF) Hugging Face et Ollama sont accessibles sans filtrage, avec badge de compatibilité Colab."
            : "Unrestricted Hub access: browse ALL Hugging Face and Ollama models (including uncensored & abliterated variants, or gated repos with your HF token in the 0600 vault) with live Colab compatibility badges."
        case "models.sort.trending": return isFr ? "Tendances" : "Trending"
        case "models.sort.downloads": return isFr ? "Téléchargements" : "Downloads"
        case "models.sort.likes": return isFr ? "Likes" : "Likes"
        case "models.sort.recent": return isFr ? "Récents" : "Recent"
        case "models.loadmore": return isFr ? "Charger plus de modèles" : "Load More Models"
        case "models.find.gguf": return isFr ? "Chercher version GGUF" : "Find GGUF Version"
        case "models.incompatible.note": return isFr ? "Non compatible chat Colab (image, audio ou MLX Mac)" : "Not a Colab chat model (image, audio, or Mac MLX)"
        case "models.noguf.banner": return isFr
            ? "Aucun fichier .gguf trouvé dans ce dépôt : clique sur « Chercher version GGUF » pour charger une quantification compatible Colab."
            : "No .gguf weights found in this repo: click 'Find GGUF Version' to jump straight to a Colab-compatible GGUF release."
        case "models.back.results": return isFr ? "Retour aux résultats" : "Back to Results"
        case "models.back.search": return isFr ? "Précédent" : "Back"
        case "models.clear.search": return isFr ? "Effacer" : "Clear"
        case "models.active.label": return isFr ? "Modèle actif" : "Active Model"
        case "models.selected.badge": return isFr ? "Sélectionné" : "Selected"
        case "models.go.gateway": return isFr ? "Aller à la Passerelle" : "Open Gateway"
        case "models.continue.conn": return isFr ? "Continuer vers Connecteurs" : "Continue to Connectors"
        case "models.detail.hint": return isFr
            ? "Choisis un fichier .gguf ci-dessous (IQ4_XS ou Q4_K_M conseillés sur T4 16 Go), puis clique sur « Utiliser sur Colab »."
            : "Pick a .gguf quantization below (IQ4_XS or Q4_K_M recommended on 16 GB T4), then click 'Use on Colab'."
        case "models.loading.repo": return isFr
            ? "Chargement des quantifications Hugging Face…"
            : "Loading Hugging Face files & quantizations…"

        case "conn.explain": return isFr
            ? "Deux ponts complémentaires : la passerelle OpenAI locale (127.0.0.1:18080/v1) pour Hermès/Cursor/Open WebUI, et MCP (googlecolab/colab-mcp) pour piloter Colab depuis Claude Code, Antigravity ou ChatGPT."
            : "Two clean bridges: a local OpenAI gateway (127.0.0.1:18080/v1) for Hermes/Cursor/Open WebUI/SDKs, and MCP (googlecolab/colab-mcp) for Claude Code, Antigravity, and ChatGPT."
        case "conn.copy": return isFr ? "Copier config" : "Copy Config"
        case "conn.apply": return isFr ? "Configurer en 1 clic" : "Auto-Configure"
        case "conn.reveal": return isFr ? "Copier la clé API locale" : "Copy Local API Key"

        case "sys.title": return isFr ? "Système & Préférences" : "System & Preferences"
        case "sys.launchd": return isFr ? "Lancer KOINO labstudio à l’ouverture de session" : "Launch KOINO labstudio at Login"
        case "sys.lang": return isFr ? "Langue de l’interface" : "Interface Language"
        case "sys.theme": return isFr ? "Apparence" : "Appearance"
        case "sys.rerun": return isFr ? "Relancer l’assistant de configuration" : "Re-run Guided Setup Wizard"
        case "sys.hf": return isFr ? "Jeton Hugging Face (modèles privés / gated)" : "Hugging Face Token (optional, for gated models)"
        case "sys.save": return isFr ? "Enregistrer (Coffre 0600)" : "Save (0600 Vault)"
        case "sys.idle": return isFr ? "Arrêt automatique si inactif" : "Idle Auto-Stop Timeout"
        case "sys.wake": return isFr ? "Réveil automatique sur requête API" : "Auto-Wake GPU on API Request"
        case "sys.perm.title": return isFr ? "Autorisations macOS (Configuration unique)" : "macOS Authorizations (One-Time Setup)"
        case "sys.perm.body": return isFr
            ? "KOINO stocke votre connexion Google Colab ET vos jetons HF dans son propre coffre local 0600 (~/…/secrets) au lieu du Trousseau macOS : plus aucune fenêtre « python3.13 veut utiliser google-colab-cli ». Reconnectez-vous une fois avec Google Auth après la mise à jour. Pour garder une signature fixe après recompilation, lancez ./scripts/setup_local_cert.sh."
            : "KOINO stores your Google Colab sign-in AND HF tokens in its own private 0600 vault instead of macOS Keychain: no more 'python3.13 wants to use google-colab-cli' prompts. Sign in with Google Auth once after updating. Run ./scripts/setup_local_cert.sh to keep a stable local signing identity across rebuilds."
        case "auth.macos.title": return isFr ? "Autorisations macOS uniques — fini les mots de passe à répétition" : "One-Time macOS Permissions — Zero Repeated Prompts"
        case "auth.macos.body": return isFr
            ? "Zéro Trousseau : la connexion Google Colab est enregistrée dans le coffre privé 0600 de KOINO, jamais dans le Trousseau macOS. Aucun mot de passe ne sera redemandé."
            : "Zero Keychain: your Google Colab sign-in is saved in KOINO's private 0600 vault, never in macOS Keychain. No password prompts."
        case "colab.detected.title": return isFr ? "Notebooks Colab déjà actifs sur votre compte" : "Colab notebooks already running on your account"
        case "colab.detected.body": return isFr
            ? "Rattacher un notebook y déploie le modèle choisi. Seule la session créée par cette installation peut être libérée ici. Vérifiez les autres dans Colab."
            : "Attaching deploys your selected model. Only sessions created by this installation can be released here. Manage the others in Colab."
        case "colab.detected.none": return isFr ? "Aucun notebook actif détecté — KOINO en créera un au démarrage." : "No active notebook detected — KOINO will create one on start."
        case "colab.detected.attach": return isFr ? "Utiliser ce notebook" : "Use this notebook"
        case "colab.detected.release": return isFr ? "Libérer" : "Release"
        case "colab.detected.check": return isFr ? "Vérifier mes sessions" : "Check my sessions"
        case "colab.detected.orphan": return isFr ? "Ouvert dans le navigateur" : "Opened in browser"
        case "hw.drivecache": return isFr ? "Mettre en cache les modèles sur mon Google Drive (/content/drive)" : "Cache GGUF models on Google Drive (/content/drive)"
        case "conn.ai.title": return isFr ? "Demander à une IA de connecter KOINO automatiquement" : "Ask an AI Assistant to Connect KOINO Automatically"
        case "conn.ai.body": return isFr
            ? "Copie un prompt prêt à coller dans Hermes Agent, Claude Code, Codex, Cursor ou Antigravity pour qu’il configure lui-même ta connexion sans rien éditer à la main."
            : "Copy a ready-to-paste prompt into Hermes Agent, Claude Code, Codex, Cursor, or Antigravity so the AI wires KOINO labstudio for you automatically."
        case "conn.ai.hermes": return isFr ? "Prompt pour Hermès" : "Prompt for Hermes"
        case "conn.ai.claude": return isFr ? "Prompt Claude Code / Antigravity" : "Prompt Claude / Antigravity"
        case "conn.ai.universal": return isFr ? "Prompt Codex / Cursor / SDK" : "Prompt Codex / Cursor / SDK"
        case "gateway.test": return isFr ? "Tester le modèle" : "Test Model"
        case "gateway.booting": return isFr ? "Déploiement automatique sur Colab…" : "Automated Colab Boot in Progress…"
        case "gateway.open.notebook": return isFr ? "Ouvrir mon notebook Colab" : "Open Colab Notebook"
        case "gateway.help.title": return isFr ? "Besoin d’aide pour paramétrer ?" : "Need help configuring?"
        case "gateway.help.body": return isFr
            ? "Si tu ne sais pas régler l’application ou si un modèle bloque : (1) clique sur « Ouvrir mon notebook Colab » pour accéder directement à ta page Colab dans le navigateur, ou (2) va dans Connecteurs pour copier un prompt prêt à coller afin qu’une IA (Hermès, Claude Code, Codex, Antigravity) règle tout pour toi."
            : "Unsure how to configure settings or stuck on an error? (1) Click 'Open Colab Notebook' to jump straight to your Google Colab page in the browser, or (2) open Connectors to copy a 1-click prompt so an AI assistant (Hermes, Claude Code, Codex, Antigravity) configures everything for you."
        case "gateway.help.connectors": return isFr ? "Aide IA (Connecteurs)" : "AI Setup Help (Connectors)"
        case "advisor.cta": return isFr ? "Trouver ma meilleure configuration" : "Find My Best Setup"
        case "advisor.title": return isFr ? "Trouver ma meilleure configuration" : "Find My Best Setup"
        case "advisor.subtitle": return isFr
            ? "Choisis ton GPU et ton usage. KOINO classe les modèles compatibles selon les benchmarks mesurés (et indique clairement les estimations)."
            : "Pick your GPU and use case. KOINO ranks compatible models using measured benchmarks when available (and clearly flags estimates)."
        case "advisor.apply": return isFr ? "Appliquer cette configuration" : "Apply This Setup"
        case "advisor.measured": return isFr ? "Mesuré" : "Measured"
        case "advisor.estimated": return isFr ? "Estimé" : "Estimated"
        case "comp.title": return isFr ? "Comparateur de modèles" : "Model Comparator"
        case "comp.run": return isFr ? "Comparer ces modèles" : "Compare Selected Models"
        case "comp.winner": return isFr ? "Recommandation" : "Recommended"
        case "failover.title": return isFr ? "Secours automatique & Smart Router" : "Auto-Failover & Smart Router"
        case "failover.active": return isFr ? "Secours actif" : "Failover armed"
        case "keys.title": return isFr ? "Gestionnaire de clés API par logiciel" : "Per-App API Key Manager"
        case "keys.subtitle": return isFr
            ? "Crée une clé sk-koino-... dédiée pour Freefall, Cursor, n8n ou tout client compatible OpenAI (stockée en hash SHA-256, fichier local 0600)."
            : "Create dedicated sk-koino-... keys for Freefall, Cursor, n8n, or any OpenAI-compatible app (stored as SHA-256 hashes in a local 0600 file)."
        case "keys.create": return isFr ? "Créer une clé API" : "Create API Key"
        case "keys.revoke": return isFr ? "Révoquer" : "Revoke"
        case "keys.copy.config": return isFr ? "Copier config OpenAI" : "Copy OpenAI Config"
        case "keys.once": return isFr
            ? "Copie cette clé maintenant : elle ne sera plus affichée."
            : "Copy this key now — it will not be shown again."
        default: return key
        }
    }
}
