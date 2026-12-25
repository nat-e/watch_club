export default {
  editScreen: {
    cancel: 'Cancel',
    done: 'Done',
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
  you: {
    photosRefused:
      "We can't open your photos. Allow WatchClub to use them in your phone's settings.",
    title: 'You',
  },
} as const;
