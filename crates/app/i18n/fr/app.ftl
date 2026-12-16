# Bubble for Todoist, catalogue français. Chaque message existe aussi dans en/app.ftl.

## Commandes des fenêtres

close = Fermer
quit = Quitter

## Fenêtre de premier lancement (docs/specs.md, section 4.11)

sign-in-heading = Se connecter à Todoist
sign-in-intro = Bubble for Todoist a besoin de votre jeton d'API personnel. Copiez-le depuis Todoist : Paramètres, Intégrations, Développeur.
sign-in-link = Ouvrir les paramètres d'intégration de Todoist
sign-in-token-rejected = Todoist n'accepte plus le jeton enregistré. Saisissez-en un nouveau.
sign-in-token-label = Jeton d'API
sign-in-show = Afficher
sign-in-hide = Masquer
sign-in-connect = Se connecter
sign-in-checking = Vérification…
sign-in-refused = Todoist a refusé ce jeton. Vérifiez que vous l'avez copié en entier.
sign-in-unreachable = Impossible de joindre Todoist. Vérifiez votre connexion et réessayez.
# $error : l'erreur, en anglais.
sign-in-failed = La connexion a échoué : { $error }

## Fenêtres d'erreur

error-keyring-heading = Trousseau système indisponible
error-keyring-windows = Bubble for Todoist conserve votre jeton Todoist dans le Gestionnaire d'identification Windows, qui a renvoyé une erreur.
error-keyring-linux = Bubble for Todoist conserve votre jeton Todoist dans le trousseau du système, via le Secret Service. Démarrez et déverrouillez un fournisseur Secret Service, comme GNOME Keyring ou KWallet, puis relancez Bubble for Todoist.
error-settings-heading = Impossible de lire les paramètres
# $path : le fichier des paramètres.
error-settings-text = Corrigez ou supprimez { $path }, puis relancez Bubble for Todoist.
error-start-heading = Bubble for Todoist ne peut pas démarrer
error-engine-stopped = Le moteur de synchronisation s'est arrêté.
