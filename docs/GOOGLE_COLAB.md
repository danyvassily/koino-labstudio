# Google Colab

## Connexion et reprise

Dans l’assistant de KOINO, installer les outils puis autoriser Google depuis la fenêtre ouverte pour cette tentative. Si Google affiche un code, le saisir uniquement dans la fenêtre locale qui attend la réponse. Une erreur de vérificateur impose de recommencer avec une nouvelle demande. Ne jamais réutiliser un code précédent.

Dans Passerelle, choisir **Vérifier mes sessions** avant le démarrage. Deux états indépendants sont possibles. La passerelle peut être en veille pendant que le compte Google possède une machine active. La présence d’un notebook dans Drive ne prouve pas qu’un GPU lui est attribué.

* Pour utiliser une affectation existante, choisir le notebook correspondant. KOINO y installe son moteur et les poids. Une session étrangère rattachée reste gérée par son propriétaire après déconnexion.
* Une allocation créée par KOINO reçoit une preuve locale de propriété. Après interruption, vérifier l’identité du notebook avant la reprise. En cas d’identité inconnue, consulter les sessions actives de Google.
* Pour fermer, libérer la machine depuis l’installation qui l’a créée puis vérifier la liste et le débit du compte. Un débit positif peut aussi provenir d’autres machines.

## Matériel et consommation

La demande de GPU est une préférence. Le panneau Lab présente le GPU réellement interrogé. High-RAM concerne la mémoire système. Lire le débit Colab affiché pour la session avant de lancer un essai. Les tarifs peuvent changer.

Le délai d’inactivité par défaut est de 20 minutes. Les requêtes en cours ou en attente, le démarrage et les benchmarks empêchent l’arrêt pour inactivité. Le budget peut bloquer les nouvelles requêtes ou libérer la machine une fois l’activité terminée. Les limites utilisent les variations du solde et le dernier débit disponible. Les mesures de Google arrivent parfois avec retard. Les limites locales ne constituent pas une garantie de facturation si le Mac est en veille, hors réseau ou arrêté.

Le réveil automatique nécessite le réglage Système, la permission dans Lab, un plafond de session positif et un solde récent. Les sondes de santé et de découverte ne déclenchent pas de démarrage.

## Stockage

L’option Drive autorise la conservation de poids sous `MyDrive/KOINO-labstudio/models`. Sans montage disponible, le téléchargement se poursuit sur le SSD éphémère. Vérifier les droits de téléchargement des modèles restreints avant le démarrage. La clé Hugging Face est facultative pour les dépôts publics.

Consulter la [FAQ Colab](https://research.google.com/colaboratory/faq.html) et la [CLI officielle](https://github.com/googlecolab/google-colab-cli) pour les limites d’usage. KOINO est un projet indépendant.
