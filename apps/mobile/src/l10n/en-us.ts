export default {
  editScreen: {
    cancel: 'Cancel',
    done: 'Done',
  },
  openLink: {
    address: 'Address',
    cannotSignIn: "We can't sign you in",
    invalidAddress:
      "This link's address isn't one we can sign in to. Open “Get the app” in your browser for a new link.",
    linkNoLongerWorks: 'This link no longer works',
    openNewLink:
      'Links work once, for 30 minutes. Open “Get the app” again in your browser for a new one.',
    replacesAccount: 'This signs you out of {{username}} on {{address}}.',
    replacesUnknownAccount: 'This signs you out of {{address}}.',
    signInFailed: "We couldn't sign you in. Try again in a moment.",
    signInTo: 'Sign in to {{name}}?',
    signInWithPassword: 'Sign in with a password',
    unreachable:
      "We can't reach WatchClub at this address. Check your internet connection, then try again.",
  },
  player: {
    audioAndSubtitles: 'Audio and subtitles',
    hideControls: 'Hide the controls',
    showControls: 'Show the controls',
  },
  playlists: {
    remove: 'Remove',
  },
  settings: {
    noLanguages: 'None',
  },
  signIn: {
    address: 'Address of your WatchClub',
    addressPlaceholder: 'watchclub.example.com',
    description:
      'Sign in to the same WatchClub you use in your browser. Enter its address to get started.',
    enterAddress: 'Enter the address of your WatchClub, such as watchclub.example.com',
    needsSetup: "This WatchClub isn't set up yet. Open it in a browser to finish setting it up.",
    unreachable: "We can't reach WatchClub at this address. Check it and try again.",
  },
  unreachable: {
    description: 'Check your internet connection, then try again.',
    title: "We can't reach your WatchClub",
    tryAgain: 'Try again',
  },
  update: {
    description_android:
      'Your WatchClub now runs version {{version}}. Update the app to get the same one.',
    description_ios:
      'Your WatchClub now runs version {{version}}. Update the app in TestFlight to get the same one. Apple reviews it first, so it can take a day or two to get there.',
    later: 'Later',
    title: 'Update available',
    update: 'Update',
    updateApp: 'Update the app',
    version: 'Version {{version}}',
  },
  you: {
    photosRefused:
      "We can't open your photos. Allow WatchClub to use them in your phone's settings.",
    title: 'You',
  },
} as const;
