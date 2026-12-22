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
# Sous Se connecter. $name : le nom de l'auteur, affiché en lien.
sign-in-credit = Fait par { $name }

## Fenêtres d'erreur

error-keyring-heading = Trousseau système indisponible
error-keyring-windows = Bubble for Todoist conserve votre jeton Todoist dans le Gestionnaire d'identification Windows, qui a renvoyé une erreur.
error-keyring-linux = Bubble for Todoist conserve votre jeton Todoist dans le trousseau du système, via le Secret Service. Démarrez et déverrouillez un fournisseur Secret Service, comme GNOME Keyring ou KWallet, puis relancez Bubble for Todoist.
error-settings-heading = Impossible de lire les paramètres
# $path : le fichier des paramètres.
error-settings-text = Corrigez ou supprimez { $path }, puis relancez Bubble for Todoist.
error-start-heading = Bubble for Todoist ne peut pas démarrer
error-engine-stopped = Le moteur de synchronisation s'est arrêté.

## Panneau (docs/specs.md, sections 4.3, 4.5, 4.6, 4.7 et 4.12)

# Le nom du champ d'ajout rapide pour les lecteurs d'écran.
quick-add-label = Ajout rapide
# L'indication du champ d'ajout rapide quand la langue du compte Todoist n'a pas d'exemple.
quick-add-hint = Ajouter une tâche
# $example : un texte d'ajout rapide dans la langue du compte Todoist, que Todoist analyse.
quick-add-hint-example = Ajouter une tâche : { $example }
tab-today = Aujourd'hui
tab-upcoming = À venir
section-overdue = En retard
section-today = Aujourd'hui
section-pending = En attente
# Sous-titre de la section En attente, hors ligne.
pending-offline = Envoyées à Todoist au retour du réseau
# Sous-titre de la section En attente, en ligne.
pending-online = En attente de Todoist
pending-not-parsed = Pas encore analysée
# La marque d'une ligne dont une modification attend Todoist.
row-waiting = En attente de synchro
# $title : le titre de la tâche. Le nom de la case à cocher pour les lecteurs d'écran.
row-complete = Terminer « { $title } »
day-yesterday = Hier
day-tomorrow = Demain
list-nothing-due = Rien de prévu
list-all-clear = Plus rien pour aujourd'hui.
list-see-upcoming = Voir les tâches à venir
# $time : l'heure de la dernière synchronisation, formatée par le message time.
footer-synced = Synchronisé à { $time }
footer-syncing = Synchronisation…
footer-offline = Hors ligne
# $count : le nombre de modifications qui attendent Todoist, 1 ou plus.
footer-offline-queued = { $count ->
    [one] Hors ligne, 1 modification en attente
   *[other] Hors ligne, { $count } modifications en attente
}
footer-auth-error = Erreur d'authentification
footer-not-synced = Pas encore synchronisé

# $count : le nombre de modifications refusées, 1 ou plus. Ouvre la liste des modifications refusées.
footer-failed = { $count ->
    [one] 1 modification refusée
   *[other] { $count } modifications refusées
}

## Éditeur et sélecteur de date (docs/specs.md, section 4.8)

# $title : le titre de la tâche. Lecteurs d'écran : un clic sur la ligne ouvre l'éditeur.
row-edit = Modifier « { $title } »
editor-label = Modifier la tâche
editor-title = Titre
editor-description = Description
editor-due = Échéance
editor-due-empty = Aucune date
editor-pick-date = Choisir une date
editor-priority = Priorité
# $level : 1 à 4. L'infobulle et le nom pour les lecteurs d'écran de chaque bouton de priorité.
editor-priority-level = Priorité { $level }
editor-project = Projet
editor-labels = Étiquettes
editor-labels-empty = Aucune étiquette
editor-hint = Entrée enregistre, Échap annule
editor-cancel = Annuler
editor-save = Enregistrer
# $month : jan à dec ; $year : l'année.
picker-month = { $month ->
    [jan] janvier
    [feb] février
    [mar] mars
    [apr] avril
    [may] mai
    [jun] juin
    [jul] juillet
    [aug] août
    [sep] septembre
    [oct] octobre
    [nov] novembre
   *[dec] décembre
} { $year }
# $day : mon, tue, wed, thu, fri, sat ou sun. Les têtes des colonnes du sélecteur.
picker-weekday = { $day ->
    [mon] lu
    [tue] ma
    [wed] me
    [thu] je
    [fri] ve
    [sat] sa
   *[sun] di
}
picker-previous = Mois précédent
picker-next = Mois suivant
picker-time = Heure
picker-time-hint = 09:30
picker-recurring = Une date fixe supprime la récurrence.

## Modifications refusées (docs/specs.md, section 4.12)

failed-title = Modifications refusées
failed-back = Retour aux tâches
failed-kind-quick-add = Ajout rapide
# $fields : les champs modifiés, valeurs de failed-field séparées par des virgules.
failed-kind-edit = Modification : { $fields }
# $field : title, description, due, priority ou labels.
failed-field = { $field ->
    [title] titre
    [description] description
    [due] échéance
    [priority] priorité
   *[labels] étiquettes
}
# $project : le nom du projet.
failed-kind-move = Déplacement vers { $project }
failed-kind-move-unknown = Déplacement vers un autre projet
failed-kind-complete = Terminer
failed-discard = Abandonner
failed-retry = Réessayer
failed-unknown-task = Tâche inconnue
# $message : le message de Todoist, en anglais.
failed-refused = Todoist a refusé la modification : { $message }
failed-behind = Attend derrière la modification refusée.
failed-other-account = Faite avec un autre compte Todoist que celui connecté.
failed-no-task = Sa tâche n'a jamais été créée.
failed-maybe-applied = Todoist l'a peut-être déjà ajoutée : Réessayer la cherche d'abord.

## Dates et heures (docs/specs.md, section 4.13)

# $day : mon, tue, wed, thu, fri, sat ou sun. Noms des sections À venir.
weekday = { $day ->
    [mon] Lundi
    [tue] Mardi
    [wed] Mercredi
    [thu] Jeudi
    [fri] Vendredi
    [sat] Samedi
   *[sun] Dimanche
}
# $day : comme pour weekday.
weekday-short = { $day ->
    [mon] lun.
    [tue] mar.
    [wed] mer.
    [thu] jeu.
    [fri] ven.
    [sat] sam.
   *[sun] dim.
}
# $month : jan, feb, mar, apr, may, jun, jul, aug, sep, oct, nov ou dec.
month-short = { $month ->
    [jan] janv.
    [feb] févr.
    [mar] mars
    [apr] avr.
    [may] mai
    [jun] juin
    [jul] juil.
    [aug] août
    [sep] sept.
    [oct] oct.
    [nov] nov.
   *[dec] déc.
}
# Dates des sections Aujourd'hui et Demain : lun. 15 déc. $day : le jour du mois, un nombre ; $weekday et $month : weekday-short et month-short.
date-weekday-day-month = { $weekday } { $day ->
    [1] 1er
   *[other] { $day }
} { $month }
# Autres dates : 17 déc.
date-day-month = { $day ->
    [1] 1er
   *[other] { $day }
} { $month }
# Format 24 heures. $hour12 : 1 à 12 ; $hour24 : 00 à 23 ; $minute : 00 à 59 ; $period : am ou pm.
time = { $hour24 }:{ $minute }
# Une date du sélecteur : mer. 17 déc. 2025. $weekday et $month : weekday-short et month-short ; $day : un nombre ; $year : l'année.
date-full = { $weekday } { $day ->
    [1] 1er
   *[other] { $day }
} { $month } { $year }
# Une date du sélecteur avec son heure : mer. 17 déc. 2025 11:00.
date-time = { $date } { $time }

## Menus du tray et de la bulle (docs/specs.md, section 4.10)

menu-open-panel = Ouvrir le panneau
menu-quick-add = Ajout rapide
menu-show-bubble = Afficher la bulle
menu-open-logs = Ouvrir le dossier des journaux
tray-tasks-today = { $count ->
    [one] 1 tâche pour aujourd'hui
   *[other] { $count } tâches pour aujourd'hui
}
tray-nothing-today = Plus rien pour aujourd'hui
tray-hotkey-unavailable = Raccourci { $hotkey } indisponible
menu-settings = Paramètres

## Fenêtre des paramètres (docs/specs.md, section 4.9)

settings-title = Paramètres
settings-account = Compte
settings-token = Jeton d'API
settings-replace = Remplacer
settings-sign-out = Se déconnecter
settings-general = Général
settings-hotkey = Raccourci global
settings-recording = Appuyez sur un raccourci…
settings-hotkey-taken = { $hotkey } est déjà utilisé par une autre application.
settings-start-at-login = Lancer à l'ouverture de session
settings-show-bubble = Afficher la bulle
settings-appearance = Apparence
settings-bubble-size = Taille de la bulle
settings-theme = Thème
settings-theme-system = Système
settings-theme-light = Clair
settings-theme-dark = Sombre
settings-language = Langue
settings-language-system = Système
settings-language-en = English
settings-language-fr = Français
settings-advanced = Avancé
settings-log-level = Niveau des journaux
settings-open-logs = Ouvrir le dossier des journaux
settings-save-failed = Impossible d'enregistrer les paramètres : { $error }
settings-start-at-login-failed = Impossible de modifier le lancement à l'ouverture de session : { $error }
settings-sign-out-lost = { $count ->
    [one] 1 modification non envoyée sera perdue.
   *[other] { $count } modifications non envoyées seront perdues.
}
settings-sign-out-cache = Le cache local sera effacé.
settings-cancel = Annuler
settings-sign-out-failed = Impossible de supprimer le jeton du trousseau : { $error }
settings-about = Bubble for Todoist { $version } · Fait par { $name }
