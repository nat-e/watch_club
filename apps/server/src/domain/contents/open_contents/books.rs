//! The Books that are Open Content.

use crate::domain::contents::metadata::HardcoverId;

/// Well-known Books first published before 1931, which have a free edition in English at Standard
/// Ebooks or Project Gutenberg. The oldest come first.
///
/// Each ID is the original work's, the one with the most readers on Hardcover. Collections, annotated
/// editions and graphic novels are out, and so are works that people now read in a later rewrite,
/// which is protected.
pub(super) const BOOKS: &[HardcoverId] = &[
    HardcoverId::new(428_716), // The Iliad, Homer (750 BC): published before 1931
    HardcoverId::new(377_036), // The Odyssey, Homer (725 BC): published before 1931
    HardcoverId::new(435_465), // Aesop's Fables, Aesop (560 BC): published before 1931
    HardcoverId::new(80661),   // The Art of War, Sun Tzu (500 BC): published before 1931
    HardcoverId::new(281_851), // Prometheus Bound, Aeschylus (460 BC): published before 1931
    HardcoverId::new(54225),   // The Histories, Herodotus (450 BC): published before 1931
    HardcoverId::new(434_223), // Antigone, Sophocles (441 BC): published before 1931
    HardcoverId::new(351_712), // Oedipus Rex, Sophocles (429 BC): published before 1931
    HardcoverId::new(599_623), // Oedipus at Colonus, Sophocles (401 BC): published before 1931
    HardcoverId::new(435_829), // The Bhagavad Gita, Krishna-Dwaipayana Vyasa (400 BC): published before 1931
    HardcoverId::new(367_791), // Apology, Plato (399 BC): published before 1931
    HardcoverId::new(113_308), // Symposium, Plato (380 BC): published before 1931
    HardcoverId::new(93185),   // Republic, Plato (375 BC): published before 1931
    HardcoverId::new(510_272), // The Politics, Aristotle (350 BC): published before 1931
    HardcoverId::new(176_266), // The Nicomachean Ethics, Aristotle (340 BC): published before 1931
    HardcoverId::new(27640),   // Poetics, Aristotle (335 BC): published before 1931
    HardcoverId::new(438_926), // The Dhammapada, unknown author (300 BC): published before 1931
    HardcoverId::new(62817),   // The Aeneid, Virgil (19 BC): published before 1931
    HardcoverId::new(380_111), // Metamorphoses, Ovid (8 AD): published before 1931
    HardcoverId::new(428_124), // The Enchiridion, Epictetus (125 AD): published before 1931
    HardcoverId::new(442_127), // The Golden Ass, Apuleius (170 AD): published before 1931
    HardcoverId::new(157_096), // Meditations, Marcus Aurelius (180 AD): published before 1931
    HardcoverId::new(322_667), // Confessions, Augustine of Hippo (400 AD): published before 1931
    HardcoverId::new(435_556), // The Consolation of Philosophy, Boethius (524 AD): published before 1931
    HardcoverId::new(474_146), // The Tale of Genji, Murasaki Shikibu (1021): published before 1931
    HardcoverId::new(439_832), // The Song of Roland, unknown author (1115): published before 1931
    HardcoverId::new(467_293), // The Prose Edda, Snorri Sturluson (1220): published before 1931
    HardcoverId::new(30606),   // The Divine Comedy, Dante Alighieri (1321): published before 1931
    HardcoverId::new(318_541), // The Decameron, Giovanni Boccaccio (1353): published before 1931
    HardcoverId::new(439_894), // Sir Gawain and the Green Knight, unknown author (1400): published before 1931
    HardcoverId::new(223_882), // The Imitation of Christ, Thomas à Kempis (1427): published before 1931
    HardcoverId::new(137_004), // Le Morte Darthur, Thomas Malory (1485): published before 1931
    HardcoverId::new(375_390), // Utopia, Thomas More (1516): published before 1931
    HardcoverId::new(432_566), // The Prince, Niccolò Machiavelli (1532): published before 1931
    HardcoverId::new(29053),   // The Faerie Queene, Edmund Spenser (1590): published before 1931
    HardcoverId::new(212_007), // Titus Andronicus, William Shakespeare (1594): published before 1931
    HardcoverId::new(381_498), // Romeo and Juliet, William Shakespeare (1597): published before 1931
    HardcoverId::new(281_505), // The Tragedy of King Richard II, William Shakespeare (1597): published before 1931
    HardcoverId::new(850_537), // The Tragedy of King Richard the Third, William Shakespeare (1597): published before 1931
    HardcoverId::new(552_021), // The First Part of King Henry the Fourth, William Shakespeare (1598): published before 1931
    HardcoverId::new(477_855), // A Midsummer-Night’s Dream, William Shakespeare (1600): published before 1931
    HardcoverId::new(758), // Much Ado about Nothing, William Shakespeare (1600): published before 1931
    HardcoverId::new(553_028), // The Life of King Henry the Fifth, William Shakespeare (1600): published before 1931
    HardcoverId::new(174_002), // The Merchant of Venice, William Shakespeare (1600): published before 1931
    HardcoverId::new(255_674), // Hamlet, Prince of Denmark, William Shakespeare (1603): published before 1931
    HardcoverId::new(475_856), // The Tragical History of Doctor Faustus, Christopher Marlowe (1604): published before 1931
    HardcoverId::new(748_391), // Don Quixote, Miguel de Cervantes Saavedra (1605): published before 1931
    HardcoverId::new(40319),   // King Lear, William Shakespeare (1608): published before 1931
    HardcoverId::new(127_630), // Othello, the Moor of Venice, William Shakespeare (1622): published before 1931
    HardcoverId::new(293_067), // All’s Well that Ends Well, William Shakespeare (1623): published before 1931
    HardcoverId::new(344_121), // As You Like It, William Shakespeare (1623): published before 1931
    HardcoverId::new(376_270), // Coriolanus, William Shakespeare (1623): published before 1931
    HardcoverId::new(118_976), // Julius Cæsar, William Shakespeare (1623): published before 1931
    HardcoverId::new(383_496), // Macbeth, William Shakespeare (1623): published before 1931
    HardcoverId::new(338_237), // Measure for Measure, William Shakespeare (1623): published before 1931
    HardcoverId::new(466_445), // The Comedy of Errors, William Shakespeare (1623): published before 1931
    HardcoverId::new(380_816), // The Taming of the Shrew, William Shakespeare (1623): published before 1931
    HardcoverId::new(188_546), // The Tempest, William Shakespeare (1623): published before 1931
    HardcoverId::new(552_924), // The Two Gentlemen of Verona, William Shakespeare (1623): published before 1931
    HardcoverId::new(551_941), // The Winter’s Tale, William Shakespeare (1623): published before 1931
    HardcoverId::new(94299),   // Twelfth Night, William Shakespeare (1623): published before 1931
    HardcoverId::new(599_622), // Discourse on Method, René Descartes (1637): published before 1931
    HardcoverId::new(18697),   // Leviathan, Thomas Hobbes (1651): published before 1931
    HardcoverId::new(10130),   // Tartuffe, Molière (1664): published before 1931
    HardcoverId::new(377_089), // Paradise Lost, John Milton (1667): published before 1931
    HardcoverId::new(485_628), // Pensées, Blaise Pascal (1670): published before 1931
    HardcoverId::new(441_803), // Ethics, Baruch Spinoza (1677): published before 1931
    HardcoverId::new(115_301), // The Pilgrim's Progress, John Bunyan (1678): published before 1931
    HardcoverId::new(149_772), // Two Treatises of Government, John Locke (1689): published before 1931
    HardcoverId::new(157_431), // Robinson Crusoe, Daniel Defoe (1719): published before 1931
    HardcoverId::new(253_955), // A Journal of the Plague Year, Daniel Defoe (1722): published before 1931
    HardcoverId::new(444_706), // Moll Flanders, Daniel Defoe (1722): published before 1931
    HardcoverId::new(379_497), // Gulliver's Travels, Jonathan Swift (1726): published before 1931
    HardcoverId::new(430_097), // A Modest Proposal, Jonathan Swift (1729): published before 1931
    HardcoverId::new(428_162), // A Treatise of Human Nature, David Hume (1739): published before 1931
    HardcoverId::new(464_309), // An Enquiry concerning Human Understanding, David Hume (1748): published before 1931
    HardcoverId::new(350_233), // The History of Tom Jones, a Foundling, Henry Fielding (1749): published before 1931
    HardcoverId::new(312_500), // Candide, Voltaire (1759): published before 1931
    HardcoverId::new(1_599_365), // The Life and Opinions of Tristram Shandy Gentleman, Laurence Sterne (1759): published before 1931
    HardcoverId::new(431_751), // The Theory of Moral Sentiments, Adam Smith (1759): published before 1931
    HardcoverId::new(442_223), // The Social Contract, Jean-Jacques Rousseau (1762): published before 1931
    HardcoverId::new(250_207), // The Castle of Otranto, Horace Walpole (1764): published before 1931
    HardcoverId::new(1_078_847), // The Sorrows of Young Werther, Johann Wolfgang von Goethe (1774): published before 1931
    HardcoverId::new(547_211), // An Inquiry into the Nature and Causes of the Wealth of Nations, Adam Smith (1776): published before 1931
    HardcoverId::new(431_073), // Common Sense, Thomas Paine (1776): published before 1931
    HardcoverId::new(435_953), // Critique of Pure Reason, Immanuel Kant (1781): published before 1931
    HardcoverId::new(2_169_026), // Dangerous Liaisons, Pierre Choderlos de Laclos (1782): published before 1931
    HardcoverId::new(427_304), // The Federalist Papers, Alexander Hamilton (1788): published before 1931
    HardcoverId::new(441_759), // Reflections on the revolution in France, Edmund Burke (1790): published before 1931
    HardcoverId::new(504_848), // Rights of Man, Thomas Paine (1791): published before 1931
    HardcoverId::new(1_511_104), // The Autobiography of Benjamin Franklin, Benjamin Franklin (1791): published before 1931
    HardcoverId::new(81517), // A Vindication of the Rights of Woman, Mary Wollstonecraft (1792): published before 1931
    HardcoverId::new(435_422), // Songs of Innocence and of Experience, William Blake (1794): published before 1931
    HardcoverId::new(106_604), // The Age of Reason, Thomas Paine (1794): published before 1931
    HardcoverId::new(66890), // The Mysteries of Udolpho, Ann Radcliffe (1794): published before 1931
    HardcoverId::new(250_026), // The Monk: A Romance, Matthew Gregory Lewis (1796): published before 1931
    HardcoverId::new(964), // The Ancient Mariner, Samuel Taylor Coleridge (1798): published before 1931
    HardcoverId::new(428_714), // Faust, Johann Wolfgang von Goethe (1808): published before 1931
    HardcoverId::new(56717), // Sense and Sensibility, Jane Austen (1811): published before 1931
    HardcoverId::new(379_647), // Pride and Prejudice, Jane Austen (1813): published before 1931
    HardcoverId::new(168_565), // Mansfield Park, Jane Austen (1814): published before 1931
    HardcoverId::new(71168), // Emma, Jane Austen (1815): published before 1931
    HardcoverId::new(209_345), // Northanger Abbey, Jane Austen (1817): published before 1931
    HardcoverId::new(252_646), // Persuasion, Jane Austen (1817): published before 1931
    HardcoverId::new(28722), // Frankenstein, Mary Shelley (1818): published before 1931
    HardcoverId::new(289_116), // Don Juan, Lord Byron (1819): published before 1931
    HardcoverId::new(33437), // Ivanhoe, Walter Scott (1819): published before 1931
    HardcoverId::new(1_287_163), // Melmoth the Wanderer, Charles Maturin (1820): published before 1931
    HardcoverId::new(428_644), // The Legend of Sleepy Hollow, Washington Irving (1820): published before 1931
    HardcoverId::new(522_252), // The Private Memoirs and Confessions of a Justified Sinner, James Hogg (1824): published before 1931
    HardcoverId::new(294_619), // The Last Man, Mary Shelley (1826): published before 1931
    HardcoverId::new(196_102), // The Last of the Mohicans, James Fenimore Cooper (1826): published before 1931
    HardcoverId::new(478_279), // The Red and the Black, Stendhal (1830): published before 1931
    HardcoverId::new(15962), // The Hunchback of Notre Dame, Victor Hugo (1831): published before 1931
    HardcoverId::new(485_616), // Eugene Onegin: A Novel in Verse by Alexander Pushkin, Alexander Pushkin (1833): published before 1931
    HardcoverId::new(634_749), // The Queen of Spades, Alexander Pushkin (1834): published before 1931
    HardcoverId::new(278_456), // Democracy in America, Alexis de Tocqueville (1835): published before 1931
    HardcoverId::new(73271),   // Kalevala, Elias Lönnrot (1835): published before 1931
    HardcoverId::new(515_587), // Old Man Goriot, Honoré de Balzac (1835): published before 1931
    HardcoverId::new(3394),    // The Nose, Nikolai Gogol (1836): published before 1931
    HardcoverId::new(588_600), // The Pickwick Papers, Charles Dickens (1837): published before 1931
    HardcoverId::new(158_225), // Oliver Twist, Charles Dickens (1838): published before 1931
    HardcoverId::new(535_988), // The Narrative of Arthur Gordon Pym of Nantucket, Edgar Allan Poe (1838): published before 1931
    HardcoverId::new(482_148), // The Charterhouse of Parma, Stendhal (1839): published before 1931
    HardcoverId::new(439_899), // The Fall of the House of Usher, Edgar Allan Poe (1839): published before 1931
    HardcoverId::new(600_607), // The Voyage of the Beagle, Charles Darwin (1839): published before 1931
    HardcoverId::new(442_353), // A Hero of Our Time, Mikhail Lermontov (1840): published before 1931
    HardcoverId::new(536_253), // The Old Curiosity Shop, Charles Dickens (1840): published before 1931
    HardcoverId::new(474_479), // The Murders in the Rue Morgue - a C. Auguste Dupin Short Story, Edgar Allan Poe (1841): published before 1931
    HardcoverId::new(139_602), // Dead Souls, Nikolai Gogol (1842): published before 1931
    HardcoverId::new(1_073_462), // The Masque of the Red Death, Edgar Allan Poe (1842): published before 1931
    HardcoverId::new(762_192),   // The Overcoat, Nikolai Gogol (1842): published before 1931
    HardcoverId::new(999_596),   // A Christmas Carol, Charles Dickens (1843): published before 1931
    HardcoverId::new(441_871),   // Lost Illusions, Honoré de Balzac (1843): published before 1931
    HardcoverId::new(248_569), // The Tell-Tale Heart, Edgar Allan Poe (1843): published before 1931
    HardcoverId::new(277_543), // Martin Chuzzlewit, Charles Dickens (1844): published before 1931
    HardcoverId::new(598_289), // The Three Musketeers, Alexandre Dumas (1844): published before 1931
    HardcoverId::new(436_203), // Narrative of the Life of Frederick Douglass, Frederick Douglass (1845): published before 1931
    HardcoverId::new(447_477), // Poor Folk, Fyodor Dostoevsky (1845): published before 1931
    HardcoverId::new(817_346), // Twenty Years After, Alexandre Dumas (1845): published before 1931
    HardcoverId::new(354_686), // The Cask of Amontillado - an Edgar Allan Poe Short Story, Edgar Allan Poe (1846): published before 1931
    HardcoverId::new(473_869), // The Count of Monte Cristo, Alexandre Dumas (1846): published before 1931
    HardcoverId::new(447_674), // Agnes Grey, Anne Brontë (1847): published before 1931
    HardcoverId::new(386_180), // Jane Eyre, Charlotte Brontë (1847): published before 1931
    HardcoverId::new(116_705), // Vanity Fair, William Makepeace Thackeray (1847): published before 1931
    HardcoverId::new(386_401), // Wuthering Heights, Emily Brontë (1847): published before 1931
    HardcoverId::new(78736),   // Dombey and Son, Charles Dickens (1848): published before 1931
    HardcoverId::new(486_043), // The Communist Manifesto, Karl Marx (1848): published before 1931
    HardcoverId::new(145_080), // The Tenant of Wildfell Hall, Anne Brontë (1848): published before 1931
    HardcoverId::new(460_562), // White Nights, Fyodor Dostoevsky (1848): published before 1931
    HardcoverId::new(930_608), // Civil Disobedience, Henry David Thoreau (1849): published before 1931
    HardcoverId::new(296_399), // Shirley, Charlotte Brontë (1849): published before 1931
    HardcoverId::new(168_687), // David Copperfield, Charles Dickens (1850): published before 1931
    HardcoverId::new(645_495), // The Black Tulip, Alexandre Dumas (1850): published before 1931
    HardcoverId::new(355_918), // The Man in the Iron Mask, Alexandre Dumas (1850): published before 1931
    HardcoverId::new(243_729), // The Scarlet Letter, Nathaniel Hawthorne (1850): published before 1931
    HardcoverId::new(1_788_666), // Moby Dick, Herman Melville (1851): published before 1931
    HardcoverId::new(106_026), // The House of the Seven Gables, Nathaniel Hawthorne (1851): published before 1931
    HardcoverId::new(115_222), // Uncle Tom's Cabin, Harriet Beecher Stowe (1852): published before 1931
    HardcoverId::new(254_232), // Villette, Charlotte Brontë (1852): published before 1931
    HardcoverId::new(373_755), // Bartleby the Scrivener: A Story of Wall Street, Herman Melville (1853): published before 1931
    HardcoverId::new(327_108), // Bleak House, Charles Dickens (1853): published before 1931
    HardcoverId::new(482_492), // Cranford, Elizabeth Gaskell (1853): published before 1931
    HardcoverId::new(238_862), // Twelve Years a Slave, Solomon Northup (1853): published before 1931
    HardcoverId::new(37918),   // Hard Times, Charles Dickens (1854): published before 1931
    HardcoverId::new(241_154), // North and South, Elizabeth Gaskell (1854): published before 1931
    HardcoverId::new(674_541), // Walden, Henry David Thoreau (1854): published before 1931
    HardcoverId::new(347_798), // Leaves of Grass: The First (1855) Edition, Walt Whitman (1855): published before 1931
    HardcoverId::new(218_120), // The Warden, Anthony Trollope (1855): published before 1931
    HardcoverId::new(379_529), // Madame Bovary, Gustave Flaubert (1856): published before 1931
    HardcoverId::new(32053),   // Barchester Towers, Anthony Trollope (1857): published before 1931
    HardcoverId::new(16785),   // Little Dorrit, Charles Dickens (1857): published before 1931
    HardcoverId::new(435_375), // The Flowers of Evil, Charles Baudelaire (1857): published before 1931
    HardcoverId::new(116_649), // Phantastes, George MacDonald (1858): published before 1931
    HardcoverId::new(187_436), // A Tale of Two Cities, Charles Dickens (1859): published before 1931
    HardcoverId::new(250_614), // Adam Bede, George Eliot (1859): published before 1931
    HardcoverId::new(489_124), // Oblomov, Ivan Goncharov (1859): published before 1931
    HardcoverId::new(441_952), // On Liberty, John Stuart Mill (1859): published before 1931
    HardcoverId::new(440_162), // On the Origin of Species, Charles Darwin (1859): published before 1931
    HardcoverId::new(34264),   // The Mill on the Floss, George Eliot (1860): published before 1931
    HardcoverId::new(47082),   // The Woman in White, Wilkie Collins (1860): published before 1931
    HardcoverId::new(383_866), // Great Expectations, Charles Dickens (1861): published before 1931
    HardcoverId::new(451_371), // Incidents in the Life of a Slave Girl, Harriet A. Jacobs (1861): published before 1931
    HardcoverId::new(259_400), // Silas Marner, George Eliot (1861): published before 1931
    HardcoverId::new(258_976), // The House of the Dead, Fyodor Dostoevsky (1861): published before 1931
    HardcoverId::new(441_843), // Fathers and Sons, Ivan Turgenev (1862): published before 1931
    HardcoverId::new(370_972), // Les Misérables, Victor Hugo (1862): published before 1931
    HardcoverId::new(100_630), // Five Weeks in a Balloon, Jules Verne (1863): published before 1931
    HardcoverId::new(572_318), // The Cossacks, Leo Tolstoy (1863): published before 1931
    HardcoverId::new(445_859), // Journey to the Center of the Earth, Jules Verne (1864): published before 1931
    HardcoverId::new(42), // Notes from Underground, Fyodor Dostoevsky (1864): published before 1931
    HardcoverId::new(89859), // Uncle Silas, J. Sheridan Le Fanu (1864): published before 1931
    HardcoverId::new(374_377), // Alice's Adventures in Wonderland, Lewis Carroll (1865): published before 1931
    HardcoverId::new(479_785), // From the Earth to the Moon, Jules Verne (1865): published before 1931
    HardcoverId::new(62619),   // Our Mutual Friend, Charles Dickens (1865): published before 1931
    HardcoverId::new(469_783), // Crime and Punishment, Fyodor Dostoevsky (1866): published before 1931
    HardcoverId::new(177_754), // The Gambler, Fyodor Dostoevsky (1866): published before 1931
    HardcoverId::new(281_911), // Wives and Daughters, Elizabeth Gaskell (1866): published before 1931
    HardcoverId::new(442_202), // Thérèse Raquin, Émile Zola (1867): published before 1931
    HardcoverId::new(196_202), // In Search of the Castaways, Jules Verne (1868): published before 1931
    HardcoverId::new(374_551), // Little Women, Louisa May Alcott (1868): published before 1931
    HardcoverId::new(19196),   // The Moonstone, Wilkie Collins (1868): published before 1931
    HardcoverId::new(138_230), // Sentimental Education, Gustave Flaubert (1869): published before 1931
    HardcoverId::new(7490),    // The Idiot, Fyodor Dostoevsky (1869): published before 1931
    HardcoverId::new(178_638), // The Innocents Abroad, Mark Twain (1869): published before 1931
    HardcoverId::new(236_440), // Twenty Thousand Leagues Under the Sea, Jules Verne (1869): published before 1931
    HardcoverId::new(1_973_931), // War and Peace, Leo Tolstoy (1869): published before 1931
    HardcoverId::new(257_302), // The Mystery of Edwin Drood, Charles Dickens (1870): published before 1931
    HardcoverId::new(202_172), // Lady Susan, Jane Austen (1871): published before 1931
    HardcoverId::new(29190),   // Little Men, Louisa May Alcott (1871): published before 1931
    HardcoverId::new(311_751), // Middlemarch, George Eliot (1871): published before 1931
    HardcoverId::new(532_909), // Through the Looking-Glass, and What Alice Found There, Lewis Carroll (1871): published before 1931
    HardcoverId::new(456_589), // Carmilla, J. Sheridan Le Fanu (1872): published before 1931
    HardcoverId::new(385_633), // Devils, Fyodor Dostoevsky (1872): published before 1931
    HardcoverId::new(316_957), // Erewhon, Samuel Butler (1872): published before 1931
    HardcoverId::new(442_029), // The Birth of Tragedy, Friedrich Nietzsche (1872): published before 1931
    HardcoverId::new(142_950), // The Princess and the Goblin, George MacDonald (1872): published before 1931
    HardcoverId::new(338_756), // Around the World in Eighty Days, Jules Verne (1873): published before 1931
    HardcoverId::new(143_844), // Far from the Madding Crowd, Thomas Hardy (1874): published before 1931
    HardcoverId::new(110_801), // The Mysterious Island, Jules Verne (1875): published before 1931
    HardcoverId::new(376_523), // The Way We Live Now, Anthony Trollope (1875): published before 1931
    HardcoverId::new(303_037), // Daniel Deronda, George Eliot (1876): published before 1931
    HardcoverId::new(375_927), // The Adventures of Tom Sawyer, Mark Twain (1876): published before 1931
    HardcoverId::new(434_690), // Black Beauty, Anna Sewell (1877): published before 1931
    HardcoverId::new(376_783), // Anna Karenina, Leo Tolstoy (1878): published before 1931
    HardcoverId::new(515_738), // Nietzsche: Human, All Too Human: A Book for Free Spirits, Friedrich Nietzsche (1878): published before 1931
    HardcoverId::new(338_970), // The Return of the Native, Thomas Hardy (1878): published before 1931
    HardcoverId::new(691_859), // A Doll's House, Henrik Ibsen (1879): published before 1931
    HardcoverId::new(263_153), // A Confession, Leo Tolstoy (1880): published before 1931
    HardcoverId::new(15264), // Ben-Hur: A Tale of the Christ, Lew Wallace (1880): published before 1931
    HardcoverId::new(212_258), // The Brothers Karamazov, Fyodor Dostoevsky (1880): published before 1931
    HardcoverId::new(250_846), // Washington Square, Henry James (1880): published before 1931
    HardcoverId::new(251_363), // Heidi, Johanna Spyri (1881): published before 1931
    HardcoverId::new(317_857), // The Portrait of a Lady, Henry James (1881): published before 1931
    HardcoverId::new(232_245), // The Prince and the Pauper, Mark Twain (1881): published before 1931
    HardcoverId::new(442_702), // The Gay Science, Friedrich Nietzsche (1882): published before 1931
    HardcoverId::new(346_871), // Life on the Mississippi, Mark Twain (1883): published before 1931
    HardcoverId::new(47888), // The Adventures of Pinocchio, Carlo Collodi (1883): published before 1931
    HardcoverId::new(429_709), // Thus Spoke Zarathustra, Friedrich Nietzsche (1883): published before 1931
    HardcoverId::new(382_607), // Treasure Island, Robert Louis Stevenson (1883): published before 1931
    HardcoverId::new(247_712), // Against Nature, Joris-Karl Huysmans (1884): published before 1931
    HardcoverId::new(32073), // Flatland: A Romance of Many Dimensions, Edwin A. Abbott (1884): published before 1931
    HardcoverId::new(10466), // The Adventures of Huckleberry Finn, Mark Twain (1884): published before 1931
    HardcoverId::new(380_827), // Bel-Ami, Guy de Maupassant (1885): published before 1931
    HardcoverId::new(341_667), // Germinal, Émile Zola (1885): published before 1931
    HardcoverId::new(248_758), // King Solomon's Mines, H. Rider Haggard (1885): published before 1931
    HardcoverId::new(348_937), // Little Lord Fauntleroy, Frances Hodgson Burnett (1885): published before 1931
    HardcoverId::new(482_336), // Beyond Good and Evil, Friedrich Nietzsche (1886): published before 1931
    HardcoverId::new(86919),   // Jo's Boys, Louisa May Alcott (1886): published before 1931
    HardcoverId::new(106_577), // Kidnapped, Robert Louis Stevenson (1886): published before 1931
    HardcoverId::new(338_255), // The Death of Ivan Ilyich, Leo Tolstoy (1886): published before 1931
    HardcoverId::new(85582), // The Mayor of Casterbridge, Thomas Hardy (1886): published before 1931
    HardcoverId::new(2_332_122), // The Strange Case of Dr. Jekyll and Mr. Hyde, Robert Louis Stevenson (1886): published before 1931
    HardcoverId::new(383_924), // A Study in Scarlet, Arthur Conan Doyle (1887): published before 1931
    HardcoverId::new(961_948), // On the Genealogy of Morals, Friedrich Nietzsche (1887): published before 1931
    HardcoverId::new(356_804), // She: A History of Adventure, H. Rider Haggard (1887): published before 1931
    HardcoverId::new(208_030), // The Canterville Ghost, Oscar Wilde (1887): published before 1931
    HardcoverId::new(309_178), // The Woodlanders, Thomas Hardy (1887): published before 1931
    HardcoverId::new(72988), // Looking backward, 2000-1887, Edward Bellamy (1888): published before 1931
    HardcoverId::new(6548), // The Black Arrow, Robert Louis Stevenson (1888): published before 1931
    HardcoverId::new(132_541), // The Happy Prince, Oscar Wilde (1888): published before 1931
    HardcoverId::new(107_523), // A Connecticut Yankee in King Arthur's Court, Mark Twain (1889): published before 1931
    HardcoverId::new(431_715), // The Kreutzer Sonata, Leo Tolstoy (1889): published before 1931
    HardcoverId::new(436_890), // Three Men in a Boat, Jerome K. Jerome (1889): published before 1931
    HardcoverId::new(431_779), // Twilight of the Idols, Friedrich Nietzsche (1889): published before 1931
    HardcoverId::new(383_685), // Hedda Gabler, Henrik Ibsen (1890): published before 1931
    HardcoverId::new(372_082), // Hunger, Knut Hamsun (1890): published before 1931
    HardcoverId::new(436_692), // The Picture of Dorian Gray, Oscar Wilde (1890): published before 1931
    HardcoverId::new(645_716), // The Sign of Four, Arthur Conan Doyle (1890): published before 1931
    HardcoverId::new(377_139), // Tess of the d'Urbervilles, Thomas Hardy (1891): published before 1931
    HardcoverId::new(430_448), // The Adventures of Sherlock Holmes, Arthur Conan Doyle (1892): published before 1931
    HardcoverId::new(443_704), // The Conquest of Bread, Peter Kropotkin (1892): published before 1931
    HardcoverId::new(515_312), // The Diary of a Nobody, George Grossmith (1892): published before 1931
    HardcoverId::new(445_491), // The Yellow Wallpaper, Charlotte Perkins Gilman (1892): published before 1931
    HardcoverId::new(148_452), // A Woman of No Importance, Oscar Wilde (1893): published before 1931
    HardcoverId::new(104_966), // Lady Windermere's Fan, Oscar Wilde (1893): published before 1931
    HardcoverId::new(196_259), // Salomé, Oscar Wilde (1893): published before 1931
    HardcoverId::new(2_475_610), // The Memoirs of Sherlock Holmes, Arthur Conan Doyle (1893): published before 1931
    HardcoverId::new(432_601),   // The Great God Pan, Arthur Machen (1894): published before 1931
    HardcoverId::new(213_942),   // The Jungle Book, Rudyard Kipling (1894): published before 1931
    HardcoverId::new(500_141), // The Kingdom of God Is Within You, Leo Tolstoy (1894): published before 1931
    HardcoverId::new(322_692), // An Ideal Husband, Oscar Wilde (1895): published before 1931
    HardcoverId::new(385_394), // Jude the Obscure, Thomas Hardy (1895): published before 1931
    HardcoverId::new(435_614), // The Anti-Christ, Friedrich Nietzsche (1895): published before 1931
    HardcoverId::new(431_404), // The Importance of Being Earnest, Oscar Wilde (1895): published before 1931
    HardcoverId::new(451_938), // The King in Yellow, Robert W. Chambers (1895): published before 1931
    HardcoverId::new(69589),   // The Time Machine, H. G. Wells (1895): published before 1931
    HardcoverId::new(519_013), // The Island of Doctor Moreau, H. G. Wells (1896): published before 1931
    HardcoverId::new(489_164), // The Seagull, Anton Chekhov (1896): published before 1931
    HardcoverId::new(224_965), // Cyrano de Bergerac, Edmond Rostand (1897): published before 1931
    HardcoverId::new(428_657), // Dracula, Bram Stoker (1897): published before 1931
    HardcoverId::new(87093),   // The Invisible Man, H. G. Wells (1897): published before 1931
    HardcoverId::new(113_103), // Uncle Vanya, Anton Chekhov (1897): published before 1931
    HardcoverId::new(592_537), // The Turn of the Screw, Henry James (1898): published before 1931
    HardcoverId::new(335_598), // The War of the Worlds, H. G. Wells (1898): published before 1931
    HardcoverId::new(31677),   // Heart of Darkness, Joseph Conrad (1899): published before 1931
    HardcoverId::new(431_292), // Resurrection, Leo Tolstoy (1899): published before 1931
    HardcoverId::new(385_448), // Sailing Alone Around the World, Joshua Slocum (1899): published before 1931
    HardcoverId::new(283_254), // The Awakening, Kate Chopin (1899): published before 1931
    HardcoverId::new(474_455), // The Interpretation of Dreams, Sigmund Freud (1899): published before 1931
    HardcoverId::new(431_062), // The Theory of the Leisure Class, Thorstein Veblen (1899): published before 1931
    HardcoverId::new(111_846), // When the Sleeper Wakes, H. G. Wells (1899): published before 1931
    HardcoverId::new(229_223), // Lord Jim, Joseph Conrad (1900): published before 1931
    HardcoverId::new(210_938), // Sister Carrie, Theodore Dreiser (1900): published before 1931
    HardcoverId::new(429_549), // The Wonderful Wizard of Oz, L. Frank Baum (1900): published before 1931
    HardcoverId::new(177_506), // Buddenbrooks, Thomas Mann (1901): published before 1931
    HardcoverId::new(61788),   // Kim, Rudyard Kipling (1901): published before 1931
    HardcoverId::new(307_835), // The First Men in the Moon, H. G. Wells (1901): published before 1931
    HardcoverId::new(435_776), // Up from Slavery, Booker T. Washington (1901): published before 1931
    HardcoverId::new(23819),   // Just So Stories, Rudyard Kipling (1902): published before 1931
    HardcoverId::new(583_972), // Mutual Aid, Peter Kropotkin (1902): published before 1931
    HardcoverId::new(377_309), // The Hound of the Baskervilles, Arthur Conan Doyle (1902): published before 1931
    HardcoverId::new(437_766), // The Story of My Life, Helen Keller (1902): published before 1931
    HardcoverId::new(129_540), // The Tale of Peter Rabbit, Beatrix Potter (1902): published before 1931
    HardcoverId::new(431_280), // The Varieties of Religious Experience, William James (1902): published before 1931
    HardcoverId::new(37433),   // The Wings of the Dove, Henry James (1902): published before 1931
    HardcoverId::new(288_666), // The Ambassadors, Henry James (1903): published before 1931
    HardcoverId::new(374_556), // The Call of the Wild, Jack London (1903): published before 1931
    HardcoverId::new(6700), // The Souls of Black Folk, W. E. B. Du Bois (1903): published before 1931
    HardcoverId::new(126_268), // Nostromo, Joseph Conrad (1904): published before 1931
    HardcoverId::new(429_838), // The Cherry Orchard, Anton Chekhov (1904): published before 1931
    HardcoverId::new(741_107), // The Country of the Blind, H. G. Wells (1904): published before 1931
    HardcoverId::new(512_104), // The Golden Bowl, Henry James (1904): published before 1931
    HardcoverId::new(33966), // The Marvelous Land of Oz, L. Frank Baum (1904): published before 1931
    HardcoverId::new(88652), // The Protestant Ethic and the Spirit of Capitalism, Max Weber (1904): published before 1931
    HardcoverId::new(203_633), // The Sea Wolf, Jack London (1904): published before 1931
    HardcoverId::new(305_308), // A Little Princess, Frances Hodgson Burnett (1905): published before 1931
    HardcoverId::new(229_711), // De profundis, Oscar Wilde (1905): published before 1931
    HardcoverId::new(347_505), // The House of Mirth, Edith Wharton (1905): published before 1931
    HardcoverId::new(301_742), // The Return of Sherlock Holmes, Arthur Conan Doyle (1905): published before 1931
    HardcoverId::new(430_071), // The Scarlet Pimpernel, Emmuska Orczy (1905): published before 1931
    HardcoverId::new(498_469), // Where Angels Fear to Tread, E. M. Forster (1905): published before 1931
    HardcoverId::new(456_558), // The Book of Tea, Kakuzō Okakura (1906): published before 1931
    HardcoverId::new(334_394), // The Jungle, Upton Sinclair (1906): published before 1931
    HardcoverId::new(187_484), // The Railway Children, Edith Nesbit (1906): published before 1931
    HardcoverId::new(283_283), // White Fang, Jack London (1906): published before 1931
    HardcoverId::new(166_210), // Ozma of Oz, L. Frank Baum (1907): published before 1931
    HardcoverId::new(437_737), // The Mystery of the Yellow Room, Gaston Leroux (1907): published before 1931
    HardcoverId::new(40461),   // The Secret Agent, Joseph Conrad (1907): published before 1931
    HardcoverId::new(449_786), // The Willows, Algernon Blackwood (1907): published before 1931
    HardcoverId::new(431_110), // A Room with a View, E. M. Forster (1908): published before 1931
    HardcoverId::new(562_076), // Anne of Green Gables, L. M. Montgomery (1908): published before 1931
    HardcoverId::new(1_164_107), // Arsène Lupin vs. Herlock Sholmes, Maurice Leblanc (1908): published before 1931
    HardcoverId::new(337_776), // Dorothy and the Wizard in Oz, L. Frank Baum (1908): published before 1931
    HardcoverId::new(433_072), // Ecce Homo, Friedrich Nietzsche (1908): published before 1931
    HardcoverId::new(435_795), // Orthodoxy, G. K. Chesterton (1908): published before 1931
    HardcoverId::new(315_286), // The House on the Borderland, William Hope Hodgson (1908): published before 1931
    HardcoverId::new(187_380), // The Iron Heel, Jack London (1908): published before 1931
    HardcoverId::new(802_039), // The Man Who Was Thursday: A Nightmare, G. K. Chesterton (1908): published before 1931
    HardcoverId::new(115_289), // The Wind in the Willows, Kenneth Grahame (1908): published before 1931
    HardcoverId::new(346_054), // To Build a Fire, Jack London (1908): published before 1931
    HardcoverId::new(47944),   // Anne of Avonlea, L. M. Montgomery (1909): published before 1931
    HardcoverId::new(187_536), // Martin Eden, Jack London (1909): published before 1931
    HardcoverId::new(78123),   // The Road To Oz, L. Frank Baum (1909): published before 1931
    HardcoverId::new(170_118), // Howards End, E. M. Forster (1910): published before 1931
    HardcoverId::new(1_990_000), // The Emerald City of Oz, L. Frank Baum (1910): published before 1931
    HardcoverId::new(201_074), // The Phantom of the Opera, Gaston Leroux (1910): published before 1931
    HardcoverId::new(377_512), // Ethan Frome, Edith Wharton (1911): published before 1931
    HardcoverId::new(306_867), // My First Summer in the Sierra, John Muir (1911): published before 1931
    HardcoverId::new(350_237), // Peter Pan, J. M. Barrie (1911): published before 1931
    HardcoverId::new(655_453), // The Innocence of Father Brown, G. K. Chesterton (1911): published before 1931
    HardcoverId::new(377_730), // The Secret Garden, Frances Hodgson Burnett (1911): published before 1931
    HardcoverId::new(442_242), // Hadji Murad, Leo Tolstoy (1912): published before 1931
    HardcoverId::new(201_778), // Riders of the Purple Sage, Zane Grey (1912): published before 1931
    HardcoverId::new(300_181), // The Lost World, Arthur Conan Doyle (1912): published before 1931
    HardcoverId::new(482_216), // The Night Land, William Hope Hodgson (1912): published before 1931
    HardcoverId::new(58308), // The Problems of Philosophy, Bertrand Russell (1912): published before 1931
    HardcoverId::new(441_733), // O Pioneers!, Willa Cather (1913): published before 1931
    HardcoverId::new(317_859), // Pollyanna, Eleanor H. Porter (1913): published before 1931
    HardcoverId::new(101_952), // Pygmalion: A Romance in Five Acts, George Bernard Shaw (1913): published before 1931
    HardcoverId::new(435_584), // Sons and Lovers, D.H. Lawrence (1913): published before 1931
    HardcoverId::new(349_009), // Dubliners, James Joyce (1914): published before 1931
    HardcoverId::new(429_981), // Tarzan of the Apes, Edgar Rice Burroughs (1914): published before 1931
    HardcoverId::new(245_416), // Anne of the Island, L. M. Montgomery (1915): published before 1931
    HardcoverId::new(439_999), // Herland, Charlotte Perkins Gilman (1915): published before 1931
    HardcoverId::new(44968), // Of Human Bondage, W. Somerset Maugham (1915): published before 1931
    HardcoverId::new(378_704), // The 39 Steps, John Buchan (1915): published before 1931
    HardcoverId::new(447_883), // The Good Soldier, Ford Madox Ford (1915): published before 1931
    HardcoverId::new(431_713), // The Metamorphosis, Franz Kafka (1915): published before 1931
    HardcoverId::new(129_066), // The Valley of Fear, Arthur Conan Doyle (1915): published before 1931
    HardcoverId::new(429_802), // A Portrait of the Artist as a Young Man, James Joyce (1916): published before 1931
    HardcoverId::new(441_506), // Relativity, Albert Einstein (1916): published before 1931
    HardcoverId::new(356_502), // A Princess of Mars, Edgar Rice Burroughs (1917): published before 1931
    HardcoverId::new(35967), // Anne's House of Dreams, L. M. Montgomery (1917): published before 1931
    HardcoverId::new(86856), // His Last Bow, Arthur Conan Doyle (1917): published before 1931
    HardcoverId::new(11290), // Markens Grøde, Knut Hamsun (1917): published before 1931
    HardcoverId::new(383_351), // Summer, Edith Wharton (1917): published before 1931
    HardcoverId::new(434_791), // My Ántonia, Willa Cather (1918): published before 1931
    HardcoverId::new(213_850), // The Gods of Mars, Edgar Rice Burroughs (1918): published before 1931
    HardcoverId::new(218_082), // Demian, Hermann Hesse (1919): published before 1931
    HardcoverId::new(283_288), // Rainbow Valley, L. M. Montgomery (1919): published before 1931
    HardcoverId::new(488_255), // South: The Story of Shackleton's Last Expedition 1914-1917, Ernest Shackleton (1919): published before 1931
    HardcoverId::new(364_494), // Ten Days that Shook the World, John Reed (1919): published before 1931
    HardcoverId::new(1202), // The Moon and Sixpence, W. Somerset Maugham (1919): published before 1931
    HardcoverId::new(338_807), // The Warlord of Mars, Edgar Rice Burroughs (1919): published before 1931
    HardcoverId::new(434_213), // Winesburg, Ohio, Sherwood Anderson (1919): published before 1931
    HardcoverId::new(482_833), // A Voyage to Arcturus, David Lindsay (1920): published before 1931
    HardcoverId::new(469_659), // R.U.R., Karel Čapek (1920): published before 1931
    HardcoverId::new(441_860), // Storm of Steel, Ernst Jünger (1920): published before 1931
    HardcoverId::new(369_458), // The Age of Innocence, Edith Wharton (1920): published before 1931
    HardcoverId::new(385_180), // The Mysterious Affair at Styles, Agatha Christie (1920): published before 1931
    HardcoverId::new(433_776), // The Story of Doctor Dolittle, Hugh Lofting (1920): published before 1931
    HardcoverId::new(209_156), // This Side of Paradise, F. Scott Fitzgerald (1920): published before 1931
    HardcoverId::new(382_430), // Crome Yellow, Aldous Huxley (1921): published before 1931
    HardcoverId::new(213_725), // Rilla of Ingleside, L. M. Montgomery (1921): published before 1931
    HardcoverId::new(112_102), // Scaramouche, Rafael Sabatini (1921): published before 1931
    HardcoverId::new(487_290), // Six Characters in Search of an Author, Luigi Pirandello (1921): published before 1931
    HardcoverId::new(510_250), // Tractatus Logico-Philosophicus, Ludwig Wittgenstein (1921): published before 1931
    HardcoverId::new(21487),   // Babbitt, Sinclair Lewis (1922): published before 1931
    HardcoverId::new(39027), // Bambi: A Life in the Woods, Felix Salten (1922): published before 1931
    HardcoverId::new(157_001), // Captain Blood, Rafael Sabatini (1922): published before 1931
    HardcoverId::new(73862), // Jacob's Room, Virginia Woolf (1922): published before 1931
    HardcoverId::new(75637), // Siddhartha, Hermann Hesse (1922): published before 1931
    HardcoverId::new(41690), // The Beautiful and Damned, F. Scott Fitzgerald (1922): published before 1931
    HardcoverId::new(180_020), // The Curious Case of Benjamin Button, F. Scott Fitzgerald (1922): published before 1931
    HardcoverId::new(434_551), // The Enchanted April, Elizabeth von Arnim (1922): published before 1931
    HardcoverId::new(98707),   // The Red House Mystery, A.A. Milne (1922): published before 1931
    HardcoverId::new(380_370), // The Secret Adversary, Agatha Christie (1922): published before 1931
    HardcoverId::new(201_990), // The Velveteen Rabbit, Margery Williams Bianco (1922): published before 1931
    HardcoverId::new(468_960), // The Worm Ouroboros, E.R. Eddison (1922): published before 1931
    HardcoverId::new(897_034), // The Worst Journey in the World, Apsley Cherry-Garrard (1922): published before 1931
    HardcoverId::new(427_513), // Ulysses, James Joyce (1922): published before 1931
    HardcoverId::new(450_466), // Emily of New Moon, L. M. Montgomery (1923): published before 1931
    HardcoverId::new(431_379), // The Inimitable Jeeves, P.G. Wodehouse (1923): published before 1931
    HardcoverId::new(229_307), // The Murder on the Links, Agatha Christie (1923): published before 1931
    HardcoverId::new(318_294), // The Prophet, Kahlil Gibran (1923): published before 1931
    HardcoverId::new(442_321), // Whose Body?, Dorothy L. Sayers (1923): published before 1931
    HardcoverId::new(591_277), // Zeno's Conscience, Italo Svevo (1923): published before 1931
    HardcoverId::new(376_405), // A Passage to India, E. M. Forster (1924): published before 1931
    HardcoverId::new(132_477), // Billy Budd, Sailor, Herman Melville (1924): published before 1931
    HardcoverId::new(58006),   // Poirot Investigates, Agatha Christie (1924): published before 1931
    HardcoverId::new(447_537), // The King of Elfland's Daughter, Lord Dunsany (1924): published before 1931
    HardcoverId::new(431_177), // The Magic Mountain, Thomas Mann (1924): published before 1931
    HardcoverId::new(381_322), // The Man in the Brown Suit, Agatha Christie (1924): published before 1931
    HardcoverId::new(445_735), // We, Yevgeny Zamyatin (1924): published before 1931
    HardcoverId::new(341_364), // When We Were Very Young, A.A. Milne (1924): published before 1931
    HardcoverId::new(48148), // An American Tragedy, Theodore Dreiser (1925): published before 1931
    HardcoverId::new(223_755), // Carry On, Jeeves, P.G. Wodehouse (1925): published before 1931
    HardcoverId::new(441_705), // Manhattan Transfer, John Dos Passos (1925): published before 1931
    HardcoverId::new(285_812), // Mrs Dalloway, Virginia Woolf (1925): published before 1931
    HardcoverId::new(604_927), // The Everlasting Man, G. K. Chesterton (1925): published before 1931
    HardcoverId::new(377_193), // The Great Gatsby, F. Scott Fitzgerald (1925): published before 1931
    HardcoverId::new(434_661), // The Painted Veil, W. Somerset Maugham (1925): published before 1931
    HardcoverId::new(376_845), // The Secret of Chimneys, Agatha Christie (1925): published before 1931
    HardcoverId::new(29886),   // The Trial, Franz Kafka (1925): published before 1931
    HardcoverId::new(263_793), // Clouds Of Witness, Dorothy L. Sayers (1926): published before 1931
    HardcoverId::new(1474), // Lolly Willowes, Sylvia Townsend Warner (1926): published before 1931
    HardcoverId::new(199_066), // Lud-in-the-Mist, Hope Mirrlees (1926): published before 1931
    HardcoverId::new(194_614), // Seven Pillars of Wisdom: A Triumph, T.E. Lawrence (1926): published before 1931
    HardcoverId::new(190_302), // The Blue Castle, L. M. Montgomery (1926): published before 1931
    HardcoverId::new(184_764), // The Castle, Franz Kafka (1926): published before 1931
    HardcoverId::new(380_920), // The Murder of Roger Ackroyd, Agatha Christie (1926): published before 1931
    HardcoverId::new(39192),   // The Sun Also Rises, Ernest Hemingway (1926): published before 1931
    HardcoverId::new(4244),    // Winnie the Pooh, A.A. Milne (1926): published before 1931
    HardcoverId::new(701_501), // An Autobiography or The Story of My Experiments with Truth, Mahatma Gandhi (1927): published before 1931
    HardcoverId::new(431_146), // Death Comes for the Archbishop, Willa Cather (1927): published before 1931
    HardcoverId::new(633_127), // Oil!, Upton Sinclair (1927): published before 1931
    HardcoverId::new(439_891), // Red Harvest, Dashiell Hammett (1927): published before 1931
    HardcoverId::new(435_859), // Steppenwolf, Hermann Hesse (1927): published before 1931
    HardcoverId::new(66711),   // The Big Four, Agatha Christie (1927): published before 1931
    HardcoverId::new(116_230), // The Bridge of San Luis Rey, Thornton Wilder (1927): published before 1931
    HardcoverId::new(211_896), // The Case-Book Of Sherlock Holmes, Arthur Conan Doyle (1927): published before 1931
    HardcoverId::new(252_416), // To the Lighthouse, Virginia Woolf (1927): published before 1931
    HardcoverId::new(485_193), // Unnatural Death, Dorothy L. Sayers (1927): published before 1931
    HardcoverId::new(283_379), // All Quiet on the Western Front, Erich Maria Remarque (1928): published before 1931
    HardcoverId::new(447_561), // Decline and Fall, Evelyn Waugh (1928): published before 1931
    HardcoverId::new(457_600), // Lady Chatterley's Lover, D.H. Lawrence (1928): published before 1931
    HardcoverId::new(59356),   // Orlando, Virginia Woolf (1928): published before 1931
    HardcoverId::new(510_106), // Point Counter Point, Aldous Huxley (1928): published before 1931
    HardcoverId::new(468_787), // The Call of Cthulhu, H. P. Lovecraft (1928): published before 1931
    HardcoverId::new(1_085_393), // The House at Pooh Corner, A.A. Milne (1928): published before 1931
    HardcoverId::new(65199), // The Mystery of the Blue Train, Agatha Christie (1928): published before 1931
    HardcoverId::new(245_100), // The Well of Loneliness, Radclyffe Hall (1928): published before 1931
    HardcoverId::new(271_546), // A Farewell to Arms, Ernest Hemingway (1929): published before 1931
    HardcoverId::new(442_314), // A High Wind in Jamaica, Richard Hughes (1929): published before 1931
    HardcoverId::new(442_219), // Look Homeward, Angel, Thomas Wolfe (1929): published before 1931
    HardcoverId::new(143_862), // Partners in Crime, Agatha Christie (1929): published before 1931
    HardcoverId::new(785_159), // The Dunwich Horror, H. P. Lovecraft (1929): published before 1931
    HardcoverId::new(106_050), // The Seven Dials Mystery, Agatha Christie (1929): published before 1931
    HardcoverId::new(61065), // The Sound and the Fury, William Faulkner (1929): published before 1931
    HardcoverId::new(305_151), // As I Lay Dying, William Faulkner (1930): published before 1931
    HardcoverId::new(376_843), // Last and First Men, Olaf Stapledon (1930): published before 1931
    HardcoverId::new(197_370), // Murder at the Vicarage, Agatha Christie (1930): published before 1931
    HardcoverId::new(70235),   // Strong Poison, Dorothy L. Sayers (1930): published before 1931
    HardcoverId::new(300_224), // Swallows and Amazons, Arthur Ransome (1930): published before 1931
    HardcoverId::new(18510),   // The Maltese Falcon, Dashiell Hammett (1930): published before 1931
    HardcoverId::new(294_725), // Vile Bodies, Evelyn Waugh (1930): published before 1931
];
