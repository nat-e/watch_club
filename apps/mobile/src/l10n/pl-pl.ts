export default {
  editScreen: {
    cancel: 'Anuluj',
    done: 'Gotowe',
  },
  openLink: {
    address: 'Adres',
    cannotSignIn: 'Nie możemy cię zalogować',
    invalidAddress:
      'Nie możemy zalogować się pod adresem z tego linku. Otwórz „Pobierz aplikację” w przeglądarce, aby dostać nowy link.',
    linkNoLongerWorks: 'Ten link już nie działa',
    openNewLink:
      'Linki działają jeden raz, przez 30 minut. Otwórz ponownie „Pobierz aplikację” w przeglądarce, aby dostać nowy.',
    replacesAccount: 'Wylogujemy cię z konta {{username}} pod adresem {{address}}.',
    replacesUnknownAccount: 'Wylogujemy cię z {{address}}.',
    signInFailed: 'Nie udało nam się ciebie zalogować. Spróbuj ponownie za chwilę.',
    signInTo: 'Zalogować się do {{name}}?',
    signInWithPassword: 'Zaloguj się hasłem',
    unreachable:
      'Nie możemy połączyć się z klubem WatchClub pod tym adresem. Sprawdź połączenie z internetem, a potem spróbuj ponownie.',
  },
  player: {
    audioAndSubtitles: 'Dźwięk i napisy',
    hideControls: 'Ukryj elementy sterujące',
    showControls: 'Pokaż elementy sterujące',
  },
  playlists: {
    remove: 'Usuń',
  },
  settings: {
    noLanguages: 'Brak',
  },
  signIn: {
    address: 'Adres twojego klubu WatchClub',
    addressPlaceholder: 'watchclub.example.com',
    description:
      'Zaloguj się do tego samego klubu WatchClub co w przeglądarce. Na początek wpisz jego adres.',
    enterAddress: 'Wpisz adres twojego klubu WatchClub, na przykład watchclub.example.com',
    needsSetup:
      'Ten klub WatchClub nie jest jeszcze skonfigurowany. Otwórz go w przeglądarce, aby dokończyć konfigurację.',
    unreachable:
      'Nie możemy połączyć się z klubem WatchClub pod tym adresem. Sprawdź go i spróbuj ponownie.',
  },
  unreachable: {
    description: 'Sprawdź połączenie z internetem, a potem spróbuj ponownie.',
    title: 'Nie możemy połączyć się z twoim klubem WatchClub',
    tryAgain: 'Spróbuj ponownie',
  },
  update: {
    description_android:
      'Twój klub WatchClub działa już w wersji {{version}}. Zaktualizuj aplikację, aby mieć tę samą.',
    description_ios:
      'Twój klub WatchClub działa już w wersji {{version}}. Zaktualizuj aplikację w TestFlight, aby mieć tę samą. Apple najpierw ją sprawdza, więc może się tam pojawić po dniu lub dwóch.',
    later: 'Później',
    title: 'Dostępna aktualizacja',
    update: 'Zaktualizuj',
    updateApp: 'Zaktualizuj aplikację',
    version: 'Wersja {{version}}',
  },
  you: {
    photosRefused:
      'Nie możemy otworzyć twoich zdjęć. Zezwól aplikacji WatchClub na dostęp do nich w ustawieniach telefonu.',
    title: 'Ty',
  },
} as const;
