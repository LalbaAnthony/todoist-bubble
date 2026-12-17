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
