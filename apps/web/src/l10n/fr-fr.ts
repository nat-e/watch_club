export default {
  combobox: {
    remove: 'Retirer',
  },
  contents: {
    back: 'Retour',
  },
  copyText: {
    failed: "On n'a pas pu copier. Sélectionne le texte ci-dessous pour le copier toi-même.",
  },
  getApp: {
    address: 'Adresse de ton WatchClub',
    code: 'QR code pour installer WatchClub et te connecter sur ton téléphone ou ta tablette',
    codeLifetime: 'Il marche une seule fois, pendant 30 minutes.',
    description:
      'Scanne ce code avec ton téléphone ou ta tablette pour installer WatchClub et te connecter, sans rien taper.',
    download_android: 'Télécharger pour Android',
    download_ios: 'Obtenir avec TestFlight',
    failed: "On n'a pas pu te créer un code. Réessaie dans un instant.",
    install: "Installe l'application",
    installDescription_android:
      'Télécharge-la, puis ouvre le fichier. Ton téléphone demande si ton navigateur peut installer des applications : accepte.',
    installDescription_ios:
      "Elle s'installe avec TestFlight, une application d'Apple. La page d'Apple te fait d'abord installer TestFlight, puis WatchClub dedans.",
    linkFailed: "On n'a pas pu créer de lien de connexion. Réessaie dans un instant.",
    notInstalled:
      "WatchClub n'est pas encore sur cet appareil. Installe d'abord l'application, puis reviens ici.",
    openApp: 'Ouvrir WatchClub',
    openOnPhone:
      "L'application WatchClub est faite pour les téléphones et les tablettes. Ouvre cette page sur ton appareil :",
    signIn: 'Connecte-toi',
    signInDescription_android: "L'application s'ouvre avec ton compte : tu n'as rien à taper.",
    signInDescription_ios:
      "Une fois WatchClub installé, reviens ici pour l'ouvrir avec ton compte, sans rien taper. Avant, ce bouton affiche une erreur.",
    title: "Obtenir l'application",
    typeAddress: 'Ouvre WatchClub, puis connecte-toi avec cette adresse :',
    typeAddressInstead:
      "Si l'application ne s'ouvre pas, ouvre-la toi-même et connecte-toi avec cette adresse :",
  },
  instanceSettings: {
    description: 'Choisis comment ton instance se présente et envoie des e-mails.',
    general: 'Général',
    generalDescription:
      "Le nom affiché dans toute l'application, dans l'onglet du navigateur et dans les invitations.",
    name: "Nom de l'instance",
    nameEmpty: 'Donne un nom à ton instance',
    nameTooLong: "Le nom de l'instance ne peut pas dépasser {{max}} caractères",
    save: 'Enregistrer',
    saved: "Paramètres de l'instance mis à jour.",
    title: "Paramètres de l'instance",
  },
  invitations: {
    actions: "Actions de l'invitation",
    active: 'Invitations actives',
    copyLink: "Copier le lien d'invitation",
    create: 'Créer',
    created: 'Invitation créée',
    delete: 'Supprimer',
    deleteConfirmation:
      "Plus personne ne pourra s'inscrire avec {{code}}. Les comptes déjà créés avec restent.",
    deleted: 'Invitation supprimée',
    deleteInvitation: "Supprimer l'invitation",
    dialogDescription:
      "Partage le lien avec tes amis pour qu'ils créent leur compte. Il est valable 7 jours.",
    edit: 'Modifier',
    editInvitation: "Modifier l'invitation",
    expires: 'Expire',
    inviteFriends: 'Inviter des amis',
    linkCopied: "Lien d'invitation copié. Envoie-le à tes amis.",
    maxUses: 'Utilisations maximum',
    maxUsesAlreadyUsed: 'Elle a déjà été utilisée plus de fois que ça.',
    maxUsesHint:
      'Nombre maximal de comptes que cette invitation peut créer. Laisse vide pour ne pas fixer de limite.',
    maxUsesMinimum: "Le nombre maximal d'utilisations doit être d'au moins {{min}}",
    newInvitation: 'Nouvelle invitation',
    noneActive: 'Aucune invitation active',
    save: 'Enregistrer',
    unlimited: 'Illimité',
    updated: 'Invitation mise à jour',
    uses: 'Utilisations',
  },
  join: {
    askForNewLink: "Demande un nouveau lien à la personne qui te l'a envoyée.",
    description:
      'Une communauté privée pour regarder des films, des séries et plus encore, et en discuter entre amis.',
    noLongerWorks: "Cette invitation n'est plus valable",
    title: "On t'invite à rejoindre {{name}}",
  },
  mailServer: {
    connectionFailed:
      "On n'a pas pu se connecter à ce serveur. Vérifie le serveur, le port et la sécurité. Rien n'a été enregistré.",
    credentialsRefused:
      "Le serveur a refusé ce nom d'utilisateur et ce mot de passe. Rien n'a été enregistré.",
    description:
      'La boîte mail qui envoie les livres sur les Kindle. Ton fournisseur de messagerie te donne ces informations.',
    enterPassword: 'Saisis le mot de passe',
    enterServer: 'Saisis le serveur',
    enterUsername: "Saisis le nom d'utilisateur",
    password: 'Mot de passe',
    passwordHint: "Gmail demande un mot de passe d'application.",
    passwordKeepHint: 'Laisse ce champ vide pour garder le mot de passe actuel.',
    port: 'Port',
    portInvalid: 'Saisis un nombre entre 1 et 65535',
    save: 'Enregistrer',
    saved: 'Paramètres e-mail enregistrés.',
    saving: 'Vérification…',
    securities: {
      none: 'Aucune',
      starttls: 'STARTTLS',
      tls: 'TLS',
    },
    security: 'Sécurité',
    senderAddress: "Adresse d'expédition",
    senderAddressHint:
      'Tout le monde approuve cette adresse sur Amazon. Si tu la changes, chacun devra recommencer.',
    senderAddressInvalid: 'Saisis une adresse e-mail',
    server: 'Serveur',
    title: 'E-mail',
    turnedOff: 'E-mail désactivé.',
    turnOff: 'Désactiver',
    turnOffDescription:
      "Personne ne pourra envoyer de livres sur un Kindle tant que tu n'auras pas reconfiguré l'e-mail. On oubliera ces paramètres, y compris le mot de passe. Les Kindle de chacun restent connectés.",
    turnOffTitle: "Désactiver l'e-mail",
    username: "Nom d'utilisateur",
    usernameHint: "Laisse ce champ vide si ton serveur ne demande pas d'identifiants.",
  },
  mediaBrowser: {
    addSources: 'Ajouter des sources de médias',
    allSources: 'Toutes les sources',
    audioCount_one: 'Audio ({{count}})',
    audioCount_many: 'Audio ({{count}})',
    audioCount_other: 'Audio ({{count}})',
    clearFilters: 'Effacer les filtres',
    closeDetails: 'Fermer les détails',
    codec: 'Codec',
    columns: {
      added: 'Ajouté',
      audio: 'Audio',
      mediaType: 'Type de média',
      subtitles: 'Sous-titres',
      title: 'Titre',
    },
    container: 'Conteneur',
    correctTrack: {
      audioTitle: "Corriger l'audio",
      correctAudio: "Corriger l'audio : {{language}}",
      correctSubtitles: 'Corriger les sous-titres : {{language}}',
      detected: 'Détecté : {{details}}',
      failed: "Impossible d'enregistrer. Réessaie.",
      fileChanged: 'Ce fichier a changé. Ferme cette fenêtre et réessaie.',
      language: 'Langue',
      noLanguageMatches: 'Aucune langue trouvée',
      save: 'Enregistrer',
      searchLanguages: 'Rechercher une langue',
      subtitlesTitle: 'Corriger les sous-titres',
      unknownCode: '{{code}} (langue inconnue)',
      unknownLanguage: 'langue inconnue',
      useDetected: 'Utiliser ce qui a été détecté',
    },
    default: 'Par défaut',
    description:
      'Tous les fichiers de WatchClub : trouve ceux qui ne sont pas associés, associe-les à la main ou retire-les.',
    details: 'Détails du média',
    episodesFailed: 'Impossible de charger les épisodes.',
    file: 'Fichier',
    forced: 'Forcé',
    format: 'Format',
    frameRate: "Fréquence d'images",
    framesPerSecond: '{{rate}} i/s',
    match: 'Associer',
    matched: 'Associé à {{title}}.',
    matchFailed: "Impossible d'associer le fichier. Réessaie.",
    nextPage: 'Page suivante',
    noEpisodes: "TMDB n'a pas encore d'épisodes pour cette série.",
    noFiles: "Aucun média pour l'instant",
    noFilesDescription:
      'Ajoute une source pour amener tes vidéos et tes livres numériques dans WatchClub.',
    noFileSelected: 'Aucun fichier sélectionné',
    noMatch: 'Aucun média ne correspond à tes filtres',
    noMatchDescription: "Essaie d'effacer tes filtres ou de chercher autre chose",
    none: 'Aucun',
    notMatched: "Ce fichier n'est associé à aucun contenu.",
    page: 'Page {{page}}',
    pageOf: 'Page {{page}} sur {{pageCount}}',
    pages: 'Pages',
    previousPage: 'Page précédente',
    range: '{{first, number}}–{{last, number}} sur {{total, number}}',
    rematch: 'Réassocier',
    remove: 'Retirer',
    removeDialog: {
      description:
        'Retirer ce média de WatchClub ? Son fichier reste sur le disque, donc le prochain import le rajoutera.',
      removed: 'Média retiré.',
      title: 'Retirer le média',
    },
    resolution: 'Résolution',
    sdh: 'SME',
    search: 'Rechercher des médias',
    searchHint_ebook: 'Cherche parmi tous les livres.',
    searchHint_movie: 'Cherche parmi tous les films.',
    searchHint_sportsEvent: 'Cherche parmi tous les événements sportifs.',
    searchHint_tvShowEpisode: 'Cherche parmi toutes les séries.',
    searchPlaceholder: 'Rechercher un nom de fichier ou un titre',
    searchTitle_ebook: 'Titre du livre',
    searchTitle_movie: 'Titre du film',
    searchTitle_sportsEvent: "Titre de l'événement",
    searchTitle_tvShowEpisode: 'Titre de la série',
    seasons: 'Saisons',
    selectFile: 'Sélectionne un fichier pour voir ses détails.',
    size: 'Taille',
    source: 'Source',
    subtitlesCount_one: 'Sous-titres ({{count}})',
    subtitlesCount_many: 'Sous-titres ({{count}})',
    subtitlesCount_other: 'Sous-titres ({{count}})',
    title: 'Explorateur de médias',
    unknownLanguage: 'Inconnue',
    unmatched: 'Non associé',
    video: 'Vidéo',
  },
  newAccount: {
    chooseUsername: "Choisis un nom d'utilisateur",
    submit: 'Créer un compte',
    usernameCharacters: 'Utilise seulement des lettres minuscules, des chiffres et _',
    usernameHint: 'Tes amis le verront. Utilise des lettres minuscules, des chiffres et _.',
    usernameTaken: "Ce nom d'utilisateur est déjà pris",
    usernameTooLong: "Le nom d'utilisateur ne peut pas dépasser {{max}} caractères",
    usernameTooShort: "Le nom d'utilisateur doit contenir au moins {{min}} caractères",
  },
  playlists: {
    backToPlaylists: 'Retour à Playlists',
    save: 'Enregistrer',
  },
  problemReports: {
    archive: 'Archiver',
    archived: 'Archivés',
    backToReports: 'Retour aux signalements',
    emptyDescription:
      'Quand tes amis signalent un problème depuis le lecteur, il apparaît ici, avec ce que le lecteur affichait à ce moment-là.',
    noArchivedReports: 'Aucun signalement archivé',
    noOpenReports: 'Aucun signalement ouvert',
    notFound: "On n'a pas trouvé ce signalement.",
    open: 'Ouverts',
    reportArchived: 'Signalement archivé.',
    shown: 'Signalements à afficher',
    title: 'Signalements',
  },
  profilePicture: {
    cropDescription: "Fais glisser l'image pour la centrer.",
    cropTitle: 'Recadre ta photo de profil',
    moveWithArrows: 'Ta nouvelle photo de profil. Déplace-la avec les flèches du clavier.',
    save: 'Enregistrer la photo de profil',
    saving: 'Enregistrement…',
    zoom: 'Zoom',
    zoomIn: 'Zoomer',
    zoomOut: 'Dézoomer',
    zoomPercent: '{{percent}} %',
  },
  resetPassword: {
    askForNewLink:
      "Les liens de réinitialisation expirent au bout de 3 jours. Demande un nouveau lien à l'administrateur.",
    backToSignIn: 'Retour à la connexion',
    noLongerWorks: 'Ce lien ne marche plus',
    saved: 'Nouveau mot de passe enregistré.',
    submit: 'Enregistrer le mot de passe',
    title: 'Choisis un nouveau mot de passe',
  },
  search: {
    closeSearch: 'Fermer la recherche',
    seeAll: 'Voir tous les résultats pour « {{query}} »',
  },
  settings: {
    addLanguage: 'Ajoute une langue',
    noLanguageMatches: 'Aucune langue ne correspond',
  },
  setup: {
    administratorAccount:
      'Crée le compte administrateur. Il te servira à gérer WatchClub et à inviter tes amis.',
    keepItToYourself:
      'Garde-le pour toi : tes amis auront leur propre compte grâce aux invitations.',
    title: 'Bienvenue sur WatchClub !',
  },
  shell: {
    administration: 'Administration',
    navigation: 'Navigation principale',
    signOutFailed: "On n'a pas pu te déconnecter. Réessaie dans un instant.",
  },
  sidebar: {
    description: 'La navigation principale et ton menu.',
    title: 'Barre latérale',
    toggle: 'Afficher ou masquer la barre latérale',
  },
  sources: {
    actions: 'Actions pour {{source}}',
    add: 'Ajouter une source {{type}}',
    alreadyImporting:
      "Un import est déjà en cours pour cette source. Attends qu'il se termine avant d'en lancer un autre.",
    configured: 'Source configurée',
    connectionErrors: {
      invalidApiKey:
        'Cette clé API ne fonctionne pas avec {{app}}. Tu trouveras la tienne dans {{app}}, sous Paramètres > Général.',
      invalidServarrUrl: 'Impossible de se connecter à {{app}} à cette URL.',
      unsupportedServarrVersion:
        '{{app}} {{version}} est trop ancien pour WatchClub. Mets-le à jour vers la version {{minimumVersion}} ou plus récente, puis réessaie.',
    },
    delete: 'Supprimer',
    deleted: 'Source supprimée',
    deleteDialog: {
      confirm: 'Supprimer la source',
      consequence:
        'Ses médias seront aussi retirés de WatchClub. Leurs fichiers restent sur le disque.',
      deleting: 'Suppression…',
      intro: 'Cela supprimera cette source :',
      title: 'Supprimer la source',
    },
    description:
      "Les sources sont l'endroit où WatchClub trouve ses vidéos et ses livres numériques, et où il envoie les demandes de tes amis.",
    edit: 'Modifier',
    fileCount_one: '{{count, number}} fichier média',
    fileCount_many: '{{count, number}} fichiers médias',
    fileCount_other: '{{count, number}} fichiers médias',
    filesystemForm: {
      create: 'Créer la source',
      createDescription: "Choisis ce qu'il faut importer depuis ton système de fichiers.",
      createTitle: 'Configurer la source',
      directory: 'Dossier',
      directoryHint:
        'WatchClub cherche les fichiers de ce type dans le dossier et tous ses sous-dossiers.',
      editTitle: 'Modifier la source',
      enterPath: 'Saisis un chemin',
      mediaType: 'Type de média',
      mediaTypeLocked: 'Tu ne pourras plus changer le type de média ensuite.',
      save: 'Enregistrer les modifications',
    },
    folderErrors: {
      notAbsolute: 'Saisis le chemin complet du dossier, par exemple /media/movies.',
      notFound: 'On ne trouve pas ce dossier sur le serveur de WatchClub. Vérifie le chemin.',
    },
    importDialog: {
      allFiles: 'Tous les fichiers',
      allFilesDescription: "Tous les fichiers à nouveau, même ceux qui n'ont pas changé.",
      intro: 'On importe les fichiers de cette source :',
      newAndChanged: 'Fichiers nouveaux et modifiés',
      newAndChangedDescription:
        "Les fichiers qu'on n'a pas encore importés, et ceux qui ont changé depuis.",
      title: "Lancer l'import",
    },
    importFailed: "On n'a pas pu lancer l'import. Réessaie dans un instant.",
    importing: 'Import en cours',
    importStarted: 'Import lancé',
    mediaTypes: {
      ebook: 'Livre numérique',
      movie: 'Film',
      sportsEvent: 'Événement sportif',
      tvShowEpisode: 'Épisode de série',
    },
    metadataProfileErrors: {
      noneInApp:
        '{{app}} ne propose aucun profil de métadonnées. Ajoute-en un dans {{app}}, puis relance la connexion.',
    },
    none: 'Aucune source {{type}} pour le moment',
    qualityProfileErrors: {
      noneInApp:
        '{{app}} ne propose aucun profil de qualité. Ajoute-en un dans {{app}}, puis relance la connexion.',
    },
    rootFolderErrors: {
      noneInApp:
        '{{app}} ne propose aucun dossier racine. Ajoute-en un dans {{app}}, puis relance la connexion.',
    },
    runImport: "Lancer l'import",
    servarrForm: {
      add: 'Ajouter la source',
      apiKey: 'Clé API',
      apiKeyHint: 'Ta clé API {{app}}. Tu la trouveras dans {{app}}, sous Paramètres > Général.',
      apiKeyKeepHint:
        'Laisse ce champ vide pour garder la clé actuelle, ou saisis-en une nouvelle depuis Paramètres > Général dans {{app}}.',
      configureDescription:
        'Choisis le profil de qualité et le dossier racine que WatchClub utilise pour les demandes de tes amis.',
      configureDescription_chaptarr:
        'Choisis le profil de qualité, le dossier racine et le profil de métadonnées que WatchClub utilise pour les demandes de tes amis.',
      configureTitle: 'Configurer la source',
      connect: 'Connecter',
      connectDescription: 'Saisis les identifiants de connexion à ton serveur {{app}}.',
      connecting: 'Connexion…',
      connectTitle: 'Connecter le serveur {{app}}',
      enterApiKey: 'Saisis la clé API',
      enterUrl: "Saisis l'URL",
      localRootFolder: 'Chemin dans WatchClub (facultatif)',
      localRootFolderHint:
        "WatchClub doit accéder à ce dossier pour lire ses fichiers. S'il le voit à un autre chemin, par exemple avec Docker, saisis ce chemin.",
      metadataProfile: 'Profil de métadonnées',
      metadataProfileHint:
        "Les livres d'un auteur que Chaptarr garde quand il l'ajoute pour une demande.",
      qualityProfile: 'Profil de qualité',
      qualityProfileHint: 'La qualité utilisée pour les demandes envoyées à cette source.',
      rootFolder: 'Dossier racine',
      rootFolderHint: "Là où vont les fichiers demandés, et d'où WatchClub les importe.",
      save: 'Enregistrer les modifications',
      url: 'URL de {{app}}',
      urlHint: "L'adresse à laquelle WatchClub joint {{app}}.",
    },
    title: 'Sources',
    types: {
      chaptarr: {
        description:
          'Importe des livres numériques depuis Chaptarr et envoie-lui les demandes de livres.',
        empty:
          'Connecte un serveur Chaptarr pour importer des livres numériques et traiter les demandes de livres.',
        name: 'Chaptarr',
      },
      filesystem: {
        description:
          "Importe des médias depuis un dossier de ton disque dur ou d'un système de fichiers distant.",
        empty: 'Configure une source Système de fichiers pour chercher des médias dans un dossier.',
        name: 'Système de fichiers',
      },
      radarr: {
        description: 'Importe des films depuis Radarr et envoie-lui les demandes de films.',
        empty:
          'Connecte un serveur Radarr pour importer des films et traiter les demandes de films.',
        name: 'Radarr',
      },
      sonarr: {
        description: 'Importe des séries depuis Sonarr et envoie-lui les demandes de séries.',
        empty:
          'Connecte un serveur Sonarr pour importer des séries et traiter les demandes de séries.',
        name: 'Sonarr',
      },
      sportarr: {
        description:
          "Importe des événements sportifs depuis Sportarr et envoie-lui les demandes d'événements sportifs.",
        empty:
          "Connecte un serveur Sportarr pour importer des événements sportifs et traiter les demandes d'événements sportifs.",
        name: 'Sportarr',
      },
    },
    unmatchedFileCount_one: '{{count, number}} non associé',
    unmatchedFileCount_many: '{{count, number}} non associés',
    unmatchedFileCount_other: '{{count, number}} non associés',
    updated: 'Source mise à jour',
  },
  toaster: {
    closeNotification: 'Fermer la notification',
    notifications: 'Notifications',
  },
  users: {
    actions: 'Actions',
    actionsFor: 'Actions pour {{username}}',
    deleteConfirmation:
      "Supprimer {{username}} ? Cette personne ne pourra plus se connecter, et son historique et ses playlists seront supprimés. Ses messages et ses demandes restent, au nom d'un utilisateur supprimé. C'est définitif.",
    deleteUser: "Supprimer l'utilisateur",
    description: 'Invite tes amis sur {{name}} et gère qui y a accès.',
    memberSince: 'Membre depuis',
    resetLinkCopied:
      'Lien de réinitialisation copié. Envoie-le à {{username}} : il est valable 3 jours.',
    resetPassword: 'Réinitialiser le mot de passe',
    title: 'Utilisateurs',
    user: 'Utilisateur',
    userDeleted: 'Utilisateur supprimé',
  },
} as const;
