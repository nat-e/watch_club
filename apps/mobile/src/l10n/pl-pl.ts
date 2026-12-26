export default {
  editScreen: {
    cancel: 'Anuluj',
    done: 'Gotowe',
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
  you: {
    photosRefused:
      'Nie możemy otworzyć twoich zdjęć. Zezwól aplikacji WatchClub na dostęp do nich w ustawieniach telefonu.',
    title: 'Ty',
  },
} as const;
