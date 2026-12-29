export default {
  editScreen: {
    cancel: 'Annuler',
    done: 'Terminé',
  },
  openLink: {
    address: 'Adresse',
    cannotSignIn: "On n'arrive pas à te connecter",
    invalidAddress:
      "On ne peut pas se connecter à l'adresse de ce lien. Ouvre « Obtenir l'application » dans ton navigateur pour avoir un nouveau lien.",
    linkNoLongerWorks: 'Ce lien ne marche plus',
    openNewLink:
      "Les liens marchent une seule fois, pendant 30 minutes. Rouvre « Obtenir l'application » dans ton navigateur pour en avoir un nouveau.",
    replacesAccount: 'Ça te déconnectera de {{username}} sur {{address}}.',
    replacesUnknownAccount: 'Ça te déconnectera de {{address}}.',
    signInFailed: "On n'a pas pu te connecter. Réessaie dans un instant.",
    signInTo: 'Te connecter à {{name}} ?',
    signInWithPassword: 'Se connecter avec un mot de passe',
    unreachable:
      "On n'arrive pas à joindre WatchClub à cette adresse. Vérifie ta connexion à internet, puis réessaie.",
  },
  player: {
    audioAndSubtitles: 'Audio et sous-titres',
    hideControls: 'Masquer les commandes',
    showControls: 'Afficher les commandes',
  },
  playlists: {
    remove: 'Retirer',
  },
  settings: {
    noLanguages: 'Aucune',
  },
  signIn: {
    address: 'Adresse de ton WatchClub',
    addressPlaceholder: 'watchclub.example.com',
    description:
      'Connecte-toi au même WatchClub que dans ton navigateur. Saisis son adresse pour commencer.',
    enterAddress: "Saisis l'adresse de ton WatchClub, par exemple watchclub.example.com",
    needsSetup:
      "Ce WatchClub n'est pas encore configuré. Ouvre-le dans un navigateur pour terminer sa configuration.",
    unreachable: "On n'arrive pas à joindre WatchClub à cette adresse. Vérifie-la et réessaie.",
  },
  unreachable: {
    description: 'Vérifie ta connexion à internet, puis réessaie.',
    title: "On n'arrive pas à joindre ton WatchClub",
    tryAgain: 'Réessayer',
  },
  update: {
    description_android:
      "Ton WatchClub est passé à la version {{version}}. Mets l'application à jour pour avoir la même.",
    description_ios:
      "Ton WatchClub est passé à la version {{version}}. Mets l'application à jour dans TestFlight pour avoir la même. Apple la vérifie d'abord : elle peut mettre un jour ou deux à y arriver.",
    later: 'Plus tard',
    title: 'Mise à jour disponible',
    update: 'Mettre à jour',
    updateApp: "Mettre l'application à jour",
    version: 'Version {{version}}',
  },
  you: {
    photosRefused:
      "On n'arrive pas à ouvrir tes photos. Autorise WatchClub à y accéder dans les réglages de ton téléphone.",
    title: 'Moi',
  },
} as const;
