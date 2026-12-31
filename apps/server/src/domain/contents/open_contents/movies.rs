//! The Movies that are Open Content.

use crate::domain::contents::metadata::TmdbId;

/// Well-known Movies published before 1931, then those whose rights holder released them under a
/// Creative Commons license, then American ones without a valid copyright notice, or whose copyright
/// was never renewed. In each part, the oldest come first.
pub(super) const MOVIES: &[TmdbId] = &[
    // Published before 1931
    TmdbId::new(88013),   // Poor Pierrot (1892): published before 1931
    TmdbId::new(16624),   // Blacksmith Scene (1893): published before 1931
    TmdbId::new(105_160), // Annabelle Butterfly Dance (1894): published before 1931
    TmdbId::new(144_393), // Annie Oakley (1894): published before 1931
    TmdbId::new(159_896), // Around a Cabin (1894): published before 1931
    TmdbId::new(16612),   // Carmencita (1894): published before 1931
    TmdbId::new(105_158), // Edison Kinetoscopic Record of a Sneeze (1894): published before 1931
    TmdbId::new(186_019), // Sandow: The Strong Man (1894): published before 1931
    TmdbId::new(159_898), // The Boxing Cats (Prof. Welton's) (1894): published before 1931
    TmdbId::new(122_134), // Baby's Meal (1895): published before 1931
    TmdbId::new(127_792), // Cordeliers Square (1895): published before 1931
    TmdbId::new(144_410), // Danse serpentine (Annabelle) (1895): published before 1931
    TmdbId::new(127_764), // Fishing for Goldfish (1895): published before 1931
    TmdbId::new(127_773), // Jumping the Blanket (1895): published before 1931
    TmdbId::new(127_762), // Swimming in the Sea (1895): published before 1931
    TmdbId::new(127_777), // The Blacksmiths (1895): published before 1931
    TmdbId::new(34372),   // The Execution of Mary, Queen of Scots (1895): published before 1931
    TmdbId::new(189_571), // The Mechanical Butcher (1895): published before 1931
    TmdbId::new(208_234), // The Photographical Congress Arrives in Lyon (1895): published before 1931
    TmdbId::new(82120),   // The Sprinkler Sprinkled (1895): published before 1931
    TmdbId::new(127_157), // Voltige (1895): published before 1931
    TmdbId::new(774),     // Workers Leaving the Lumière Factory (1895): published before 1931
    TmdbId::new(104_469), // A Nightmare (1896): published before 1931
    TmdbId::new(104_462), // A Terrible Night (1896): published before 1931
    TmdbId::new(129_865), // Demolition of a Wall (1896): published before 1931
    TmdbId::new(133_063), // Le manoir du diable (1896): published before 1931
    TmdbId::new(104_460), // Playing Cards (1896): published before 1931
    TmdbId::new(160),     // The Arrival of a Train at La Ciotat (1896): published before 1931
    TmdbId::new(163_064), // The Card Game (1896): published before 1931
    TmdbId::new(94570),   // The Kiss (1896): published before 1931
    TmdbId::new(104_466), // The Vanishing Lady (1896): published before 1931
    TmdbId::new(104_477), // After the Ball (1897): published before 1931
    TmdbId::new(104_471), // Le château hanté (1897): published before 1931
    TmdbId::new(178_985), // Leaving Jerusalem by Railway (1897): published before 1931
    TmdbId::new(144_391), // Snowball Fight (1897): published before 1931
    TmdbId::new(104_476), // The Bewitched Inn (1897): published before 1931
    TmdbId::new(105_166), // The X-Ray Fiend (1897): published before 1931
    TmdbId::new(104_480), // Divers at Work on the Wreck of the "Maine" (1898): published before 1931
    TmdbId::new(105_168), // Santa Claus (1898): published before 1931
    TmdbId::new(104_700), // The Astronomer's Dream (1898): published before 1931
    TmdbId::new(49296),   // The Four Troublesome Heads (1898): published before 1931
    TmdbId::new(96186),   // The Magician (1898): published before 1931
    TmdbId::new(104_702), // The Temptation of St. Anthony (1898): published before 1931
    TmdbId::new(49295),   // An Up-to-Date Conjurer (1899): published before 1931
    TmdbId::new(114_108), // Cinderella (1899): published before 1931
    TmdbId::new(104_704), // The Devil in a Convent (1899): published before 1931
    TmdbId::new(114_128), // The Dreyfus Affair (1899): published before 1931
    TmdbId::new(143_819), // The Kiss in the Tunnel (1899): published before 1931
    TmdbId::new(104_706), // The Pillar of Fire (1899): published before 1931
    TmdbId::new(105_303), // Explosion of a Motor Car (1900): published before 1931
    TmdbId::new(106_809), // Going to Bed Under Difficulties (1900): published before 1931
    TmdbId::new(179_236), // Grandma's Reading Glass (1900): published before 1931
    TmdbId::new(106_030), // Joan of Arc (1900): published before 1931
    TmdbId::new(179_235), // Let Me Dream Again (1900): published before 1931
    TmdbId::new(144_432), // The Enchanted Drawing (1900): published before 1931
    TmdbId::new(49280),   // The One-Man Band (1900): published before 1931
    TmdbId::new(49275),   // Bluebeard (1901): published before 1931
    TmdbId::new(129_863), // Demolishing and Building Up the Star Theatre (1901): published before 1931
    TmdbId::new(171_430), // History of a Crime (1901): published before 1931
    TmdbId::new(96035),   // The Big Swallow (1901): published before 1931
    TmdbId::new(49279),   // The Man with the Rubber Head (1901): published before 1931
    TmdbId::new(144_139), // What Happened on Twenty-Third Street, New York City (1901): published before 1931
    TmdbId::new(775),     // A Trip to the Moon (1902): published before 1931
    TmdbId::new(41278),   // Alice in Wonderland (1903): published before 1931
    TmdbId::new(144_464), // Electrocuting an Elephant (1903): published before 1931
    TmdbId::new(44341),   // Life of an American Fireman (1903): published before 1931
    TmdbId::new(132_377), // Mary Jane's Mishap (1903): published before 1931
    TmdbId::new(5698),    // The Great Train Robbery (1903): published before 1931
    TmdbId::new(96701),   // The Infernal Cake-Walk (1903): published before 1931
    TmdbId::new(16465),   // The Infernal Cauldron (1903): published before 1931
    TmdbId::new(32673),   // The Kingdom of the Fairies (1903): published before 1931
    TmdbId::new(119_744), // The Life and Passion of Jesus Christ (1903): published before 1931
    TmdbId::new(49273),   // The Melomaniac (1903): published before 1931
    TmdbId::new(44449),   // The Monster (1903): published before 1931
    TmdbId::new(143_801), // The Sick Kitten (1903): published before 1931
    TmdbId::new(2963),    // The Impossible Voyage (1904): published before 1931
    TmdbId::new(44328),   // The Mermaid (1904): published before 1931
    TmdbId::new(94643),   // Rescued by Rover (1905): published before 1931
    TmdbId::new(44342),   // The Black Imp (1905): published before 1931
    TmdbId::new(94702),   // Dream of a Rarebit Fiend (1906): published before 1931
    TmdbId::new(134_750), // Humorous Phases of Funny Faces (1906): published before 1931
    TmdbId::new(120_026), // The Consequences of Feminism (1906): published before 1931
    TmdbId::new(142_026), // The Dancing Pig (1907): published before 1931
    TmdbId::new(49278), // The Eclipse: Courtship of the Sun and Moon (1907): published before 1931
    TmdbId::new(85221), // Fantasmagorie (1908): published before 1931
    TmdbId::new(44336), // Rescued from an Eagle's Nest (1908): published before 1931
    TmdbId::new(144_586), // The Assassination of the Duke de Guise (1908): published before 1931
    TmdbId::new(143_634), // The Electric Hotel (1908): published before 1931
    TmdbId::new(49270), // A Corner in Wheat (1909): published before 1931
    TmdbId::new(144_440), // Princess Nicotine (1909): published before 1931
    TmdbId::new(49271), // The Diabolic Tenant (1909): published before 1931
    TmdbId::new(127_105), // The Lonely Villa (1909): published before 1931
    TmdbId::new(118_943), // Those Awful Hats (1909): published before 1931
    TmdbId::new(2929),  // Frankenstein (1910): published before 1931
    TmdbId::new(77133), // The Abyss (1910): published before 1931
    TmdbId::new(53759), // The Wonderful Wizard of Oz (1910): published before 1931
    TmdbId::new(70512), // Dante's Inferno (1911): published before 1931
    TmdbId::new(100_247), // Little Nemo (1911): published before 1931
    TmdbId::new(130_450), // The Lonedale Operator (1911): published before 1931
    TmdbId::new(119_876), // From the Manger to the Cross (1912): published before 1931
    TmdbId::new(128_973), // How a Mosquito Operates (1912): published before 1931
    TmdbId::new(90056), // The Cameraman's Revenge (1912): published before 1931
    TmdbId::new(114_146), // The Conquest of the Pole (1912): published before 1931
    TmdbId::new(42553), // The Musketeers of Pig Alley (1912): published before 1931
    TmdbId::new(147_622), // Ingeborg Holm (1913): published before 1931
    TmdbId::new(114_166), // Quo Vadis? (1913): published before 1931
    TmdbId::new(105_408), // Suspense (1913): published before 1931
    TmdbId::new(28627), // The Student of Prague (1913): published before 1931
    TmdbId::new(159_878), // Twilight of a Woman's Soul (1913): published before 1931
    TmdbId::new(53384), // A Busy Day (1914): published before 1931
    TmdbId::new(53369), // A Film Johnnie (1914): published before 1931
    TmdbId::new(22858), // Between Showers (1914): published before 1931
    TmdbId::new(5153),  // Cabiria (1914): published before 1931
    TmdbId::new(33300), // Caught in a Cabaret (1914): published before 1931
    TmdbId::new(53376), // Caught in the Rain (1914): published before 1931
    TmdbId::new(22870), // Cruel, Cruel Love (1914): published before 1931
    TmdbId::new(22879), // Dough and Dynamite (1914): published before 1931
    TmdbId::new(53396), // Gentlemen of Nerve (1914): published before 1931
    TmdbId::new(100_246), // Gertie the Dinosaur (1914): published before 1931
    TmdbId::new(53400), // Getting Acquainted (1914): published before 1931
    TmdbId::new(53371), // His Favorite Pastime (1914): published before 1931
    TmdbId::new(53397), // His Musical Career (1914): published before 1931
    TmdbId::new(53392), // His New Profession (1914): published before 1931
    TmdbId::new(53401), // His Prehistoric Past (1914): published before 1931
    TmdbId::new(53398), // His Trysting Places (1914): published before 1931
    TmdbId::new(98078), // Judith of Bethulia (1914): published before 1931
    TmdbId::new(22885), // Kid Auto Races at Venice (1914): published before 1931
    TmdbId::new(22892), // Laughing Gas (1914): published before 1931
    TmdbId::new(53387), // Mabel's Married Life (1914): published before 1931
    TmdbId::new(22936), // Mabel's Strange Predicament (1914): published before 1931
    TmdbId::new(53368), // Making a Living (1914): published before 1931
    TmdbId::new(53391), // Recreation (1914): published before 1931
    TmdbId::new(53370), // Tango Tangles (1914): published before 1931
    TmdbId::new(28196), // The Avenging Conscience (1914): published before 1931
    TmdbId::new(53390), // The Face on the Barroom Floor (1914): published before 1931
    TmdbId::new(22938), // The Fatal Mallet (1914): published before 1931
    TmdbId::new(53385), // The Knockout (1914): published before 1931
    TmdbId::new(22940), // The Masquerader (1914): published before 1931
    TmdbId::new(22941), // The New Janitor (1914): published before 1931
    TmdbId::new(53393), // The Rounders (1914): published before 1931
    TmdbId::new(53372), // The Star Boarder (1914): published before 1931
    TmdbId::new(53394), // Those Love Pangs (1914): published before 1931
    TmdbId::new(22943), // Tillie's Punctured Romance (1914): published before 1931
    TmdbId::new(53375), // Twenty Minutes of Love (1914): published before 1931
    TmdbId::new(53415), // A Burlesque on Carmen (1915): published before 1931
    TmdbId::new(38730), // A Fool There Was (1915): published before 1931
    TmdbId::new(50775), // A Jitney Elopement (1915): published before 1931
    TmdbId::new(53403), // A Night Out (1915): published before 1931
    TmdbId::new(53412), // A Night in the Show (1915): published before 1931
    TmdbId::new(53409), // A Woman (1915): published before 1931
    TmdbId::new(132_397), // After Death (1915): published before 1931
    TmdbId::new(87300), // Alice in Wonderland (1915): published before 1931
    TmdbId::new(53406), // By the Sea (1915): published before 1931
    TmdbId::new(53402), // His New Job (1915): published before 1931
    TmdbId::new(53405), // In the Park (1915): published before 1931
    TmdbId::new(53411), // Shanghaied (1915): published before 1931
    TmdbId::new(53410), // The Bank (1915): published before 1931
    TmdbId::new(618),   // The Birth of a Nation (1915): published before 1931
    TmdbId::new(43678), // The Champion (1915): published before 1931
    TmdbId::new(70368), // The Cheat (1915): published before 1931
    TmdbId::new(86081), // The Regeneration (1915): published before 1931
    TmdbId::new(30982), // The Tramp (1915): published before 1931
    TmdbId::new(29082), // The Vampires or, The Arch Criminals of Paris (1915): published before 1931
    TmdbId::new(53408), // Work (1915): published before 1931
    TmdbId::new(30266), // 20,000 Leagues Under the Sea (1916): published before 1931
    TmdbId::new(53419), // Behind the Screen (1916): published before 1931
    TmdbId::new(3059), // Intolerance: Love's Struggle Throughout the Ages (1916): published before 1931
    TmdbId::new(32598), // Joan the Woman (1916): published before 1931
    TmdbId::new(53418), // One A.M. (1916): published before 1931
    TmdbId::new(53414), // Police (1916): published before 1931
    TmdbId::new(342_831), // Sherlock Holmes (1916): published before 1931
    TmdbId::new(2079), // The Count (1916): published before 1931
    TmdbId::new(137_230), // The End of the World (1916): published before 1931
    TmdbId::new(53417), // The Fireman (1916): published before 1931
    TmdbId::new(53416), // The Floorwalker (1916): published before 1931
    TmdbId::new(2078), // The Pawnshop (1916): published before 1931
    TmdbId::new(2077), // The Rink (1916): published before 1931
    TmdbId::new(13707), // The Vagabond (1916): published before 1931
    TmdbId::new(108_017), // A Man There Was (1917): published before 1931
    TmdbId::new(87589), // Bucking Broadway (1917): published before 1931
    TmdbId::new(38691), // Coney Island (1917): published before 1931
    TmdbId::new(47650), // Easy Street (1917): published before 1931
    TmdbId::new(38824), // His Wedding Night (1917): published before 1931
    TmdbId::new(51469), // Oh, Doctor! (1917): published before 1931
    TmdbId::new(135_551), // Satan's Rhapsody (1917): published before 1931
    TmdbId::new(31819), // The Adventurer (1917): published before 1931
    TmdbId::new(51468), // The Butcher Boy (1917): published before 1931
    TmdbId::new(53420), // The Cure (1917): published before 1931
    TmdbId::new(95242), // The Dying Swan (1917): published before 1931
    TmdbId::new(47653), // The Immigrant (1917): published before 1931
    TmdbId::new(95866), // The Poor Little Rich Girl (1917): published before 1931
    TmdbId::new(51355), // The Rough House (1917): published before 1931
    TmdbId::new(36208), // A Dog's Life (1918): published before 1931
    TmdbId::new(2964), // A Trip to Mars (1918): published before 1931
    TmdbId::new(47190), // Father Sergius (1918): published before 1931
    TmdbId::new(38791), // Good Night, Nurse! (1918): published before 1931
    TmdbId::new(174_924), // Hearts of the World (1918): published before 1931
    TmdbId::new(48263), // I Don't Want to Be a Man (1918): published before 1931
    TmdbId::new(51301), // Out West (1918): published before 1931
    TmdbId::new(53423), // Shoulder Arms (1918): published before 1931
    TmdbId::new(70753), // Stella Maris (1918): published before 1931
    TmdbId::new(76951), // Tarzan of the Apes (1918): published before 1931
    TmdbId::new(53422), // The Bond (1918): published before 1931
    TmdbId::new(51471), // The Cook (1918): published before 1931
    TmdbId::new(70800), // The Outlaw and His Wife (1918): published before 1931
    TmdbId::new(134_758), // The Sinking of the Lusitania (1918): published before 1931
    TmdbId::new(53425), // A Day's Pleasure (1919): published before 1931
    TmdbId::new(38531), // Back Stage (1919): published before 1931
    TmdbId::new(70806), // Blind Husbands (1919): published before 1931
    TmdbId::new(899), // Broken Blossoms or The Yellow Man and the Girl (1919): published before 1931
    TmdbId::new(44441), // Different from the Others (1919): published before 1931
    TmdbId::new(174_958), // Harakiri (1919): published before 1931
    TmdbId::new(70804), // J'accuse (1919): published before 1931
    TmdbId::new(48218), // Madame DuBarry (1919): published before 1931
    TmdbId::new(53761), // Male and Female (1919): published before 1931
    TmdbId::new(53424), // Sunnyside (1919): published before 1931
    TmdbId::new(48256), // The Doll (1919): published before 1931
    TmdbId::new(48591), // The Oyster Princess (1919): published before 1931
    TmdbId::new(36106), // True Heart Susie (1919): published before 1931
    TmdbId::new(55644), // Anna Boleyn (1920): published before 1931
    TmdbId::new(38705), // Convict 13 (1920): published before 1931
    TmdbId::new(3016), // Dr. Jekyll and Mr. Hyde (1920): published before 1931
    TmdbId::new(35075), // Leaves from Satan's Book (1920): published before 1931
    TmdbId::new(51358), // Neighbors (1920): published before 1931
    TmdbId::new(23282), // One Week (1920): published before 1931
    TmdbId::new(108_988), // Pollyanna (1920): published before 1931
    TmdbId::new(234), // The Cabinet of Dr. Caligari (1920): published before 1931
    TmdbId::new(51472), // The Garage (1920): published before 1931
    TmdbId::new(2972), // The Golem: How He Came into the World (1920): published before 1931
    TmdbId::new(71065), // The Last of the Mohicans (1920): published before 1931
    TmdbId::new(42657), // The Mark of Zorro (1920): published before 1931
    TmdbId::new(62982), // The Parson's Widow (1920): published before 1931
    TmdbId::new(27509), // The Penalty (1920): published before 1931
    TmdbId::new(51392), // The Saphead (1920): published before 1931
    TmdbId::new(51357), // The Scarecrow (1920): published before 1931
    TmdbId::new(31509), // Way Down East (1920): published before 1931
    TmdbId::new(77621), // Within Our Gates (1920): published before 1931
    TmdbId::new(29267), // Destiny (1921): published before 1931
    TmdbId::new(38812), // Hard Luck (1921): published before 1931
    TmdbId::new(96948), // Manhatta (1921): published before 1931
    TmdbId::new(44405), // Never Weaken (1921): published before 1931
    TmdbId::new(42511), // Orphans of the Storm (1921): published before 1931
    TmdbId::new(50704), // The Boat (1921): published before 1931
    TmdbId::new(31432), // The Four Horsemen of the Apocalypse (1921): published before 1931
    TmdbId::new(51360), // The Goat (1921): published before 1931
    TmdbId::new(6793), // The Haunted Castle (1921): published before 1931
    TmdbId::new(51359), // The Haunted House (1921): published before 1931
    TmdbId::new(46510), // The High Sign (1921): published before 1931
    TmdbId::new(42510), // The Idle Class (1921): published before 1931
    TmdbId::new(10098), // The Kid (1921): published before 1931
    TmdbId::new(58129), // The Phantom Carriage (1921): published before 1931
    TmdbId::new(51362), // The Play House (1921): published before 1931
    TmdbId::new(36841), // The Sheik (1921): published before 1931
    TmdbId::new(82731), // The Three Musketeers (1921): published before 1931
    TmdbId::new(55648), // The Wildcat (1921): published before 1931
    TmdbId::new(95134), // Blood and Sand (1922): published before 1931
    TmdbId::new(38742), // Cops (1922): published before 1931
    TmdbId::new(38787), // Day Dreams (1922): published before 1931
    TmdbId::new(42366), // Dr. Jack (1922): published before 1931
    TmdbId::new(5998), // Dr. Mabuse, the Gambler (1922): published before 1931
    TmdbId::new(35227), // Foolish Wives (1922): published before 1931
    TmdbId::new(22592), // Grandma's Boy (1922): published before 1931
    TmdbId::new(57283), // Häxan (1922): published before 1931
    TmdbId::new(38830), // My Wife's Relations (1922): published before 1931
    TmdbId::new(669), // Nanook of the North (1922): published before 1931
    TmdbId::new(653), // Nosferatu (1922): published before 1931
    TmdbId::new(53429), // Pay Day (1922): published before 1931
    TmdbId::new(28480), // Phantom (1922): published before 1931
    TmdbId::new(71066), // Robin Hood (1922): published before 1931
    TmdbId::new(53800), // Sherlock Holmes (1922): published before 1931
    TmdbId::new(37360), // The Blacksmith (1922): published before 1931
    TmdbId::new(51366), // The Electric House (1922): published before 1931
    TmdbId::new(51364), // The Frozen North (1922): published before 1931
    TmdbId::new(25770), // The Paleface (1922): published before 1931
    TmdbId::new(28974), // A Woman of Paris: A Drama of Fate (1923): published before 1931
    TmdbId::new(146_730), // Alice's Wonderland (1923): published before 1931
    TmdbId::new(67440), // Cœur fidèle (1923): published before 1931
    TmdbId::new(50182), // La Roue (1923): published before 1931
    TmdbId::new(701), // Our Hospitality (1923): published before 1931
    TmdbId::new(22596), // Safety Last! (1923): published before 1931
    TmdbId::new(96951), // Salomé (1923): published before 1931
    TmdbId::new(45807), // The Balloonatic (1923): published before 1931
    TmdbId::new(18987), // The Hunchback of Notre Dame (1923): published before 1931
    TmdbId::new(51367), // The Love Nest (1923): published before 1931
    TmdbId::new(53430), // The Pilgrim (1923): published before 1931
    TmdbId::new(49452), // The Smiling Madame Beudet (1923): published before 1931
    TmdbId::new(24805), // The Ten Commandments (1923): published before 1931
    TmdbId::new(75804), // The Toll of the Sea (1923): published before 1931
    TmdbId::new(32628), // Three Ages (1923): published before 1931
    TmdbId::new(2973), // Aelita: Queen of Mars (1924): published before 1931
    TmdbId::new(107_011), // Ballet Mécanique (1924): published before 1931
    TmdbId::new(44473), // Entr'acte (1924): published before 1931
    TmdbId::new(40574), // Girl Shy (1924): published before 1931
    TmdbId::new(1405), // Greed (1924): published before 1931
    TmdbId::new(27511), // He Who Gets Slapped (1924): published before 1931
    TmdbId::new(55587), // Michael (1924): published before 1931
    TmdbId::new(120_672), // Peter Pan (1924): published before 1931
    TmdbId::new(992), // Sherlock Jr. (1924): published before 1931
    TmdbId::new(32928), // The Extraordinary Adventures of Mr. West in the Land of the Bolsheviks (1924): published before 1931
    TmdbId::new(84880), // The Great White Silence (1924): published before 1931
    TmdbId::new(2974),  // The Hands of Orlac (1924): published before 1931
    TmdbId::new(5991),  // The Last Laugh (1924): published before 1931
    TmdbId::new(96713), // The Marriage Circle (1924): published before 1931
    TmdbId::new(32318), // The Navigator (1924): published before 1931
    TmdbId::new(38759), // The Saga of Gösta Berling (1924): published before 1931
    TmdbId::new(28963), // The Thief of Bagdad (1924): published before 1931
    TmdbId::new(27522), // Waxworks (1924): published before 1931
    TmdbId::new(643),   // Battleship Potemkin (1925): published before 1931
    TmdbId::new(31510), // Ben-Hur: A Tale of the Christ (1925): published before 1931
    TmdbId::new(51892), // Chess Fever (1925): published before 1931
    TmdbId::new(33015), // Go West (1925): published before 1931
    TmdbId::new(8462),  // Joyless Street (1925): published before 1931
    TmdbId::new(121_379), // Lady Windermere's Fan (1925): published before 1931
    TmdbId::new(55589), // Master of the House (1925): published before 1931
    TmdbId::new(32600), // Seven Chances (1925): published before 1931
    TmdbId::new(44967), // Strike (1925): published before 1931
    TmdbId::new(3060),  // The Big Parade (1925): published before 1931
    TmdbId::new(47579), // The Crazy Ray (1925): published before 1931
    TmdbId::new(98477), // The Eagle (1925): published before 1931
    TmdbId::new(42359), // The Freshman (1925): published before 1931
    TmdbId::new(962),   // The Gold Rush (1925): published before 1931
    TmdbId::new(71068), // The Iron Horse (1925): published before 1931
    TmdbId::new(2981),  // The Lost World (1925): published before 1931
    TmdbId::new(53230), // The Merry Widow (1925): published before 1931
    TmdbId::new(964),   // The Phantom of the Opera (1925): published before 1931
    TmdbId::new(64398), // The Pleasure Garden (1925): published before 1931
    TmdbId::new(27505), // The Unholy Three (1925): published before 1931
    TmdbId::new(47508), // The Wizard of Oz (1925): published before 1931
    TmdbId::new(94803), // Variety (1925): published before 1931
    TmdbId::new(32716), // 3 Bad Men (1926): published before 1931
    TmdbId::new(94525), // A Page of Madness (1926): published before 1931
    TmdbId::new(51371), // Battling Butler (1926): published before 1931
    TmdbId::new(126_644), // By the Law (1926): published before 1931
    TmdbId::new(10728), // Faust (1926): published before 1931
    TmdbId::new(38687), // Flesh and the Devil (1926): published before 1931
    TmdbId::new(94727), // Moana (1926): published before 1931
    TmdbId::new(98914), // Mother (1926): published before 1931
    TmdbId::new(66812), // Nana (1926): published before 1931
    TmdbId::new(55544), // Tartuffe (1926): published before 1931
    TmdbId::new(19354), // The Adventures of Prince Achmed (1926): published before 1931
    TmdbId::new(50075), // The Black Pirate (1926): published before 1931
    TmdbId::new(961),   // The General (1926): published before 1931
    TmdbId::new(85689), // The Son of the Sheik (1926): published before 1931
    TmdbId::new(51263), // The Strong Man (1926): published before 1931
    TmdbId::new(82474), // 7th Heaven (1927): published before 1931
    TmdbId::new(98200), // Bed and Sofa (1927): published before 1931
    TmdbId::new(222),   // Berlin: Symphony of a Great City (1927): published before 1931
    TmdbId::new(44657), // Chang: A Drama of the Wilderness (1927): published before 1931
    TmdbId::new(34847), // College (1927): published before 1931
    TmdbId::new(52782), // Downhill (1927): published before 1931
    TmdbId::new(82283), // It (1927): published before 1931
    TmdbId::new(120_831), // Love (1927): published before 1931
    TmdbId::new(19),    // Metropolis (1927): published before 1931
    TmdbId::new(42536), // Napoleon (1927): published before 1931
    TmdbId::new(631),   // Sunrise: A Song of Two Humans (1927): published before 1931
    TmdbId::new(50859), // The Battle of the Century (1927): published before 1931
    TmdbId::new(76804), // The Cat and the Canary (1927): published before 1931
    TmdbId::new(106_254), // The End of St. Petersburg (1927): published before 1931
    TmdbId::new(47590), // The Girl with the Hat Box (1927): published before 1931
    TmdbId::new(939),   // The Jazz Singer (1927): published before 1931
    TmdbId::new(16661), // The Kid Brother (1927): published before 1931
    TmdbId::new(49633), // The King of Kings (1927): published before 1931
    TmdbId::new(2760),  // The Lodger: A Story of the London Fog (1927): published before 1931
    TmdbId::new(189_921), // The Peasant Women of Ryazan (1927): published before 1931
    TmdbId::new(36056), // The Ring (1927): published before 1931
    TmdbId::new(85638), // The Scarlet Letter (1927): published before 1931
    TmdbId::new(27503), // The Unknown (1927): published before 1931
    TmdbId::new(106_555), // Trolley Troubles (1927): published before 1931
    TmdbId::new(102_384), // Two Arabian Knights (1927): published before 1931
    TmdbId::new(42565), // Underworld (1927): published before 1931
    TmdbId::new(28966), // Wings (1927): published before 1931
    TmdbId::new(42615), // A Woman of Affairs (1928): published before 1931
    TmdbId::new(36054), // Champagne (1928): published before 1931
    TmdbId::new(36055), // Easy Virtue (1928): published before 1931
    TmdbId::new(83989), // In Old Arizona (1928): published before 1931
    TmdbId::new(101_482), // Lonesome (1928): published before 1931
    TmdbId::new(697),   // October (Ten Days that Shook the World) (1928): published before 1931
    TmdbId::new(42614), // Our Dancing Daughters (1928): published before 1931
    TmdbId::new(42538), // Sadie Thompson (1928): published before 1931
    TmdbId::new(31404), // Show People (1928): published before 1931
    TmdbId::new(22595), // Speedy (1928): published before 1931
    TmdbId::new(78507), // Spies (1928): published before 1931
    TmdbId::new(25768), // Steamboat Bill, Jr. (1928): published before 1931
    TmdbId::new(53565), // Steamboat Willie (1928): published before 1931
    TmdbId::new(84273), // Storm Over Asia (1928): published before 1931
    TmdbId::new(28391), // Street Angel (1928): published before 1931
    TmdbId::new(31411), // The Cameraman (1928): published before 1931
    TmdbId::new(28978), // The Circus (1928): published before 1931
    TmdbId::new(3061),  // The Crowd (1928): published before 1931
    TmdbId::new(104_214), // The Divine Lady (1928): published before 1931
    TmdbId::new(885),   // The Docks of New York (1928): published before 1931
    TmdbId::new(28189), // The Fall of the House of Usher (1928): published before 1931
    TmdbId::new(35832), // The Farmer's Wife (1928): published before 1931
    TmdbId::new(48816), // The Finishing Touch (1928): published before 1931
    TmdbId::new(113_252), // The Gallopin' Gaucho (1928): published before 1931
    TmdbId::new(128_090), // The House on Trubnaya (1928): published before 1931
    TmdbId::new(52679), // The Last Command (1928): published before 1931
    TmdbId::new(36260), // The Little Match Girl (1928): published before 1931
    TmdbId::new(27517), // The Man Who Laughs (1928): published before 1931
    TmdbId::new(108_923), // The Mysterious Lady (1928): published before 1931
    TmdbId::new(780),   // The Passion of Joan of Arc (1928): published before 1931
    TmdbId::new(27777), // The Racket (1928): published before 1931
    TmdbId::new(118_014), // The Seashell and the Clergyman (1928): published before 1931
    TmdbId::new(85876), // The Student Prince in Old Heidelberg (1928): published before 1931
    TmdbId::new(42537), // The Wedding March (1928): published before 1931
    TmdbId::new(31416), // The Wind (1928): published before 1931
    TmdbId::new(50916), // Two Tars (1928): published before 1931
    TmdbId::new(53161), // White Shadows in the South Seas (1928): published before 1931
    TmdbId::new(50922), // You're Darn Tootin' (1928): published before 1931
    TmdbId::new(82088), // Zvenigora (1928): published before 1931
    TmdbId::new(120_833), // Applause (1929): published before 1931
    TmdbId::new(85715), // Arsenal (1929): published before 1931
    TmdbId::new(55584), // Asphalt (1929): published before 1931
    TmdbId::new(50861), // Berth Marks (1929): published before 1931
    TmdbId::new(48649), // Big Business (1929): published before 1931
    TmdbId::new(543),   // Blackmail (1929): published before 1931
    TmdbId::new(81829), // Bulldog Drummond (1929): published before 1931
    TmdbId::new(85507), // Coquette (1929): published before 1931
    TmdbId::new(42637), // Diary of a Lost Girl (1929): published before 1931
    TmdbId::new(84274), // Disraeli (1929): published before 1931
    TmdbId::new(167_354), // Fragment of an Empire (1929): published before 1931
    TmdbId::new(72856), // Hallelujah (1929): published before 1931
    TmdbId::new(16591), // Hell's Bells (1929): published before 1931
    TmdbId::new(48734), // Liberty (1929): published before 1931
    TmdbId::new(26317), // Man with a Movie Camera (1929): published before 1931
    TmdbId::new(905),   // Pandora's Box (1929): published before 1931
    TmdbId::new(48736), // Perfect Day (1929): published before 1931
    TmdbId::new(45665), // Plane Crazy (1929): published before 1931
    TmdbId::new(51303), // Spite Marriage (1929): published before 1931
    TmdbId::new(113_254), // The Barn Dance (1929): published before 1931
    TmdbId::new(65203), // The Broadway Melody (1929): published before 1931
    TmdbId::new(20625), // The Cocoanuts (1929): published before 1931
    TmdbId::new(106_394), // The Fall of the House of Usher (1929): published before 1931
    TmdbId::new(110_741), // The General Line (1929): published before 1931
    TmdbId::new(77022), // The Haunted House (1929): published before 1931
    TmdbId::new(31678), // The Hollywood Revue of 1929 (1929): published before 1931
    TmdbId::new(50899), // The Hoose-Gow (1929): published before 1931
    TmdbId::new(79761), // The Iron Mask (1929): published before 1931
    TmdbId::new(99037), // The Karnival Kid (1929): published before 1931
    TmdbId::new(147_846), // The Letter (1929): published before 1931
    TmdbId::new(51759), // The Love Parade (1929): published before 1931
    TmdbId::new(20213), // The Manxman (1929): published before 1931
    TmdbId::new(151_068), // The New Babylon (1929): published before 1931
    TmdbId::new(88018), // The Skeleton Dance (1929): published before 1931
    TmdbId::new(50909), // They Go Boom! (1929): published before 1931
    TmdbId::new(27456), // Thunderbolt (1929): published before 1931
    TmdbId::new(626),   // Un Chien Andalou (1929): published before 1931
    TmdbId::new(50917), // Unaccustomed as We Are (1929): published before 1931
    TmdbId::new(190_262), // When the Cat's Away (1929): published before 1931
    TmdbId::new(3007),  // Woman in the Moon (1929): published before 1931
    TmdbId::new(130_816), // Abraham Lincoln (1930): published before 1931
    TmdbId::new(143),   // All Quiet on the Western Front (1930): published before 1931
    TmdbId::new(13913), // Animal Crackers (1930): published before 1931
    TmdbId::new(42812), // Anna Christie (1930): published before 1931
    TmdbId::new(50856), // Another Fine Mess (1930): published before 1931
    TmdbId::new(48562), // Below Zero (1930): published before 1931
    TmdbId::new(50862), // Blotto (1930): published before 1931
    TmdbId::new(50828), // Brats (1930): published before 1931
    TmdbId::new(34796), // City Girl (1930): published before 1931
    TmdbId::new(46594), // Earth (1930): published before 1931
    TmdbId::new(22301), // Hell's Angels (1930): published before 1931
    TmdbId::new(50928), // Hog Wild (1930): published before 1931
    TmdbId::new(47695), // Juno and the Paycock (1930): published before 1931
    TmdbId::new(108_213), // King of Jazz (1930): published before 1931
    TmdbId::new(5729),  // L'Âge d'or (1930): published before 1931
    TmdbId::new(85505), // Min and Bill (1930): published before 1931
    TmdbId::new(42641), // Morocco (1930): published before 1931
    TmdbId::new(31930), // Murder! (1930): published before 1931
    TmdbId::new(347),   // People on Sunday (1930): published before 1931
    TmdbId::new(47250), // The Big House (1930): published before 1931
    TmdbId::new(42640), // The Big Trail (1930): published before 1931
    TmdbId::new(228),   // The Blue Angel (1930): published before 1931
    TmdbId::new(81847), // The Dawn Patrol (1930): published before 1931
    TmdbId::new(80708), // The Divorcee (1930): published before 1931
    TmdbId::new(48822), // The Laurel-Hardy Murder Case (1930): published before 1931
    TmdbId::new(54419), // Under the Roofs of Paris (1930): published before 1931
    TmdbId::new(72602), // Up the River (1930): published before 1931
    TmdbId::new(80705), // Westfront 1918 (1930): published before 1931
    TmdbId::new(47831), // À propos de Nice (1930): published before 1931
    // Released under a Creative Commons license by their rights holder
    TmdbId::new(14091), // Code Rush (2000): CC BY-NC-SA 3.0, https://web.archive.org/web/20110107021456/http://clickmovement.org/coderush
    TmdbId::new(498_198), // Reticulum Rex (2003): CC BY-SA 1.0, https://creativecommons.org/reticulum-rex/
    TmdbId::new(15493), // Star Wreck: In the Pirkinning (2005): CC BY-NC-ND 1.0, https://web.archive.org/web/20130113224458/http://www.starwreck.com/
    TmdbId::new(9761), // Elephants Dream (2006): CC BY 2.5, https://orange.blender.org/blog/creative-commons-license-2/
    TmdbId::new(20529), // Sita Sings the Blues (2008): CC0, https://www.sitasingstheblues.com/license.html
    TmdbId::new(10378), // Big Buck Bunny (2008): CC BY 3.0, https://peach.blender.org/about/
    TmdbId::new(45745), // Sintel (2010): CC BY 3.0, https://durian.blender.org/about/
    TmdbId::new(510_913), // Eskimal (2011): CC BY 3.0, https://commons.wikimedia.org/wiki/File:ESKIMAL.webm
    TmdbId::new(259_800), // Little Tombstone (2011): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Little_tombstone.ogv
    TmdbId::new(125_619), // The Forbidden Education (2012): CC BY-NC-SA 3.0, https://web.archive.org/web/20140106090017/http://www.educacionprohibida.com/distribucion/aspectos-legales/
    TmdbId::new(133_701), // Tears of Steel (2012): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm
    TmdbId::new(139_893), // Panopticon (2012): CC BY 3.0, https://commons.wikimedia.org/wiki/File:FULL_DOCUMENTARY_-_Panopticon_privacy_-_Peter_Vlemmix.webm
    TmdbId::new(148_644), // Decay (2012): CC BY-NC 3.0, https://web.archive.org/web/20121219113534/http://www.decayfilm.com/
    TmdbId::new(50275), // TPB AFK: The Pirate Bay - Away from Keyboard (2013): CC BY-NC-ND, https://tpbafk.tv/2013/01/why-i-chose-creative-commons-for-tpb-afk/
    TmdbId::new(253_777), // Caminandes: Llama Drama (2013): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Caminandes-_Llama_Drama_-_Short_Movie.ogv
    TmdbId::new(253_774), // Caminandes: Gran Dillama (2013): CC BY-SA 3.0, https://commons.wikimedia.org/wiki/File:Caminandes_-_Gran_Dillama_-_Blender_Foundation's_new_Open_Movie.webm
    TmdbId::new(435_712), // Midnight Snack (2014): CC BY 3.0, https://commons.wikimedia.org/wiki/File:David_Romero_-_Midnight_Snack_(2014).webm
    TmdbId::new(386_502), // Fox Tale (2015): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Fox_Tale_-_Official_(2015).webm
    TmdbId::new(1_605_817), // Beware of Bunny (2015): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Becky_Gill_-_Beware_of_Bunny_(2015).webm
    TmdbId::new(358_332), // Cosmos Laundromat (2015): CC BY-SA 3.0, https://commons.wikimedia.org/wiki/File:Cosmos_Laundromat_-_First_Cycle_-_Official_Blender_Foundation_release.webm
    TmdbId::new(420_577), // Glass Half (2015): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(406_956), // Caminandes: Llamigos (2016): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Caminandes_3_-_Llamigos_-_Blender_Animated_Short.webm
    TmdbId::new(435_704), // Pine Devil (2016): CC BY 3.0, https://commons.wikimedia.org/wiki/File:David_Romero_-_Pine_Devil_(2016).webm
    TmdbId::new(1_119_357), // Spirit Chaser (2016): CC BY-SA 3.0, https://commons.wikimedia.org/wiki/File:Karl_Pajak_-_Spirit_Chaser_(2016).webm
    TmdbId::new(505_920), // Other Lily (2017): CC BY 3.0, https://commons.wikimedia.org/wiki/File:David_Romero_-_Other_Lily_(2015).webm
    TmdbId::new(498_193), // My Moon (2017): CC BY 4.0, https://commons.wikimedia.org/wiki/File:Nikolay_Prodanov_-_My_Moon.webm
    TmdbId::new(477_375), // Orang-U: An Ape Goes to College (2017): CC BY-SA 4.0, https://commons.wikimedia.org/wiki/File:Orang-U_--_An_Ape_Goes_To_College_(2017).ogv
    TmdbId::new(498_482), // The Daily Dweebs (2017): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(472_796), // Dominion (2018): CC BY 4.0, https://commons.wikimedia.org/wiki/File:Dominion_(2018)_–_full_documentary.webm
    TmdbId::new(615_324), // HERO (2018): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(885_487), // Butterflies (2018): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Abby_Boyce_-_Butterflies_(2018).webm
    TmdbId::new(548_013), // Paywall: The Business of Scholarship (2018): CC BY 4.0, https://web.archive.org/web/20200101012423/https://paywallthemovie.com/
    TmdbId::new(1_123_203), // Colourful (2018): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Seryung_Lee_-_Colourful_(2018).webm
    TmdbId::new(593_048), // Spring (2019): CC BY 4.0, https://commons.wikimedia.org/wiki/File:Spring_-_Blender_Open_Movie.webm
    TmdbId::new(596_433), // Roadkill (2019): CC BY-SA 3.0, https://commons.wikimedia.org/wiki/File:Leszek_Mozga_-_Roadkill_(2018).webm
    TmdbId::new(1_696_028), // 096 (2020): CC BY 3.0, https://commons.wikimedia.org/wiki/File:096_-_SCP_Short_Film.webm
    TmdbId::new(688_900),   // Sol Levante (2020): CC BY 4.0, https://opencontent.netflix.com/
    TmdbId::new(717_986), // Coffee Run (2020): CC BY 4.0, https://commons.wikimedia.org/wiki/File:Coffee_Run_-_Blender_Open_Movie-full_movie.webm
    TmdbId::new(1_631_991), // No Need to Rush Life (2022): CC BY 3.0, https://commons.wikimedia.org/wiki/File:Jona_Melvin_Grobe_-_No_Need_to_Rush_Life_(2022).webm
    TmdbId::new(1_062_079), // Charge (2022): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(1_177_628), // Wing It! (2023): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(1_072_528), // Pendatang (2023): CC BY 3.0, https://commons.wikimedia.org/wiki/File:PENDATANG_(2023)_full_movie.webm
    TmdbId::new(891_761), // Sprite Fright (2024): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    TmdbId::new(1_385_292), // Ada & Zangemann: A Tale of Software, Skateboards, and Raspberry Icre Cream (2024): CC BY-SA 4.0, https://fsfe.org/activities/ada-zangemann/movie.en.html
    TmdbId::new(1_687_677), // Singularity (2026): CC BY 4.0, https://studio.blender.org/terms-and-conditions/
    // American, without a valid copyright notice, or whose copyright was never renewed
    TmdbId::new(22649), // A Farewell to Arms (1932): copyright not renewed, https://en.wikipedia.org/wiki/A_Farewell_to_Arms_(1932_film)
    TmdbId::new(92341), // Bird of Paradise (1932): copyright not renewed, https://en.wikipedia.org/wiki/Bird_of_Paradise_(1932_film)
    TmdbId::new(61369), // Rain (1932): copyright not renewed, https://en.wikipedia.org/wiki/Rain_(1932_film)
    TmdbId::new(26860), // White Zombie (1932): copyright not renewed, https://en.wikipedia.org/wiki/White_Zombie_(film)
    TmdbId::new(43594), // Emperor Jones (1933): copyright not renewed, https://en.wikipedia.org/wiki/The_Emperor_Jones_(1933_film)
    TmdbId::new(101_806), // The Mad Doctor (1933): copyright not renewed, https://en.wikipedia.org/wiki/The_Mad_Doctor_(1933_film)
    TmdbId::new(43905), // Of Human Bondage (1934): copyright not renewed, https://en.wikipedia.org/wiki/Of_Human_Bondage_(1934_film)
    TmdbId::new(43888), // Becky Sharp (1935): copyright not renewed, https://en.wikipedia.org/wiki/Becky_Sharp_(film)
    TmdbId::new(22950), // Disorder in the Court (1936): copyright not renewed, https://en.wikipedia.org/wiki/Disorder_in_the_Court
    TmdbId::new(22692), // A Star Is Born (1937): copyright not renewed, https://en.wikipedia.org/wiki/A_Star_Is_Born_(1937_film)
    TmdbId::new(37833), // Tell Your Children (1938): invalid copyright notice, https://en.wikipedia.org/wiki/Reefer_Madness
    TmdbId::new(43739), // Love Affair (1939): copyright not renewed, https://en.wikipedia.org/wiki/Love_Affair_(1939_film)
    TmdbId::new(26531), // The Little Princess (1939): copyright not renewed, https://en.wikipedia.org/wiki/The_Little_Princess_(1939_film)
    TmdbId::new(3085), // His Girl Friday (1940): copyright not renewed, https://en.wikipedia.org/wiki/His_Girl_Friday
    TmdbId::new(1718), // Santa Fe Trail (1940): copyright not renewed, https://en.wikipedia.org/wiki/Santa_Fe_Trail_(film)
    TmdbId::new(32574), // Meet John Doe (1941): copyright not renewed, https://en.wikipedia.org/wiki/Meet_John_Doe
    TmdbId::new(44875), // Topper Returns (1941): copyright not renewed, https://en.wikipedia.org/wiki/Topper_Returns
    TmdbId::new(22613), // The Outlaw (1943): copyright not renewed, https://en.wikipedia.org/wiki/The_Outlaw
    TmdbId::new(75888), // Blood on the Sun (1945): copyright not renewed, https://en.wikipedia.org/wiki/Blood_on_the_Sun
    TmdbId::new(15401), // Captain Kidd (1945): copyright not renewed, https://en.wikipedia.org/wiki/Captain_Kidd_(film)
    TmdbId::new(20246), // The Stranger (1946): copyright not renewed, https://en.wikipedia.org/wiki/The_Stranger_(1946_film)
    TmdbId::new(22356), // Angel and the Badman (1947): copyright not renewed, https://en.wikipedia.org/wiki/Angel_and_the_Badman
    TmdbId::new(72012), // Brideless Groom (1947): copyright not renewed, https://en.wikipedia.org/wiki/Brideless_Groom
    TmdbId::new(18649), // My Favorite Brunette (1947): copyright not renewed, https://en.wikipedia.org/wiki/My_Favorite_Brunette
    TmdbId::new(72010), // Sing a Song of Six Pants (1947): copyright not renewed, https://en.wikipedia.org/wiki/Sing_a_Song_of_Six_Pants
    TmdbId::new(20278), // Africa Screams (1949): copyright not renewed, https://en.wikipedia.org/wiki/Africa_Screams
    TmdbId::new(18995), // D.O.A. (1949): copyright not renewed, https://en.wikipedia.org/wiki/D.O.A._(1950_film)
    TmdbId::new(72007), // Malice in the Palace (1949): copyright not renewed, https://en.wikipedia.org/wiki/Malice_in_the_Palace
    TmdbId::new(37214), // Go for Broke! (1951): copyright not renewed, https://en.wikipedia.org/wiki/Go_for_Broke!_(1951_film)
    TmdbId::new(61855), // The Painted Hills (1951): copyright not renewed, https://en.wikipedia.org/wiki/The_Painted_Hills
    TmdbId::new(21296), // Kansas City Confidential (1952): copyright not renewed, https://en.wikipedia.org/wiki/Kansas_City_Confidential
    TmdbId::new(10165), // Fear and Desire (1953): copyright not renewed, https://en.wikipedia.org/wiki/List_of_films_in_the_public_domain_in_the_United_States
    TmdbId::new(41462), // The Hitch-Hiker (1953): no copyright notice, https://commons.wikimedia.org/wiki/File:Hitch-Hiker1953-square.mpeg
    TmdbId::new(23620), // Salt of the Earth (1954): copyright not renewed, https://en.wikipedia.org/wiki/Salt_of_the_Earth_(1954_film)
    TmdbId::new(22718), // Attack of the Giant Leeches (1959): copyright not renewed, https://en.wikipedia.org/wiki/Attack_of_the_Giant_Leeches
    TmdbId::new(35139), // Teenagers from Outer Space (1959): copyright not renewed, https://en.wikipedia.org/wiki/Teenagers_from_Outer_Space_(film)
    TmdbId::new(24452), // The Little Shop of Horrors (1960): copyright not renewed, https://davidpiercefilm.com/wp-content/uploads/2019/05/2007_film_history_pierce_forgotten_faces_copyright-pd.pdf
    TmdbId::new(16093), // Carnival of Souls (1962): no copyright notice, https://en.wikipedia.org/wiki/Carnival_of_Souls
    TmdbId::new(33468), // The Brain That Wouldn't Die (1962): invalid copyright notice, https://en.wikipedia.org/wiki/The_Brain_That_Wouldn't_Die
    TmdbId::new(31655), // The Terror (1963): no copyright notice, https://en.wikipedia.org/wiki/The_Terror_(1963_film)
    TmdbId::new(10331), // Night of the Living Dead (1968): no copyright notice, https://davidpiercefilm.com/wp-content/uploads/2019/05/2007_film_history_pierce_forgotten_faces_copyright-pd.pdf
];
